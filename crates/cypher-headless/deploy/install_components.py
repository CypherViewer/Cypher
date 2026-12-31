#!/usr/bin/env python3
"""Install optional hosted-viewer components after deploy/install.sh.

Run as the service user. This installer never invokes a service manager or
starts a viewer. The admin service and the base unit have separate installers.
"""

import argparse
import filecmp
import os
import re
import shutil
import sys
import tempfile
from contextlib import ExitStack
from dataclasses import dataclass
from pathlib import Path

DEPLOY = Path(__file__).resolve().parent


@dataclass(frozen=True)
class Change:
    dest: Path
    source: Path | None
    shared: bool


def options(argv):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--profile", required=True, help="one existing service profile")
    parser.add_argument(
        "--bin-dir", type=Path, default=DEPLOY, help="trusted prebuilt Linux binaries"
    )
    parser.add_argument(
        "--luau-dir",
        type=Path,
        help="include the offline compiler prepared by scripts/prepare-luau.py",
    )
    viewer = parser.add_mutually_exclusive_group()
    viewer.add_argument("--desktop", action="store_true", help="host the full viewer")
    viewer.add_argument(
        "--worker", action="store_true", help="return to the base worker"
    )
    assistant = parser.add_mutually_exclusive_group()
    assistant.add_argument("--assistant", action="store_true", help="enable hosted MCP")
    assistant.add_argument(
        "--disable-assistant",
        action="store_true",
        help="remove this profile's MCP opt-in",
    )
    parser.add_argument(
        "--update-shared", action="store_true", help="allow replacing shared binaries"
    )
    parser.add_argument(
        "--apply", action="store_true", help="write the previewed changes"
    )
    args = parser.parse_args(argv)
    if not re.fullmatch("[a-z0-9][a-z0-9-]{0,31}", args.profile):
        parser.error("invalid profile name")
    if not (args.desktop or args.worker or args.assistant or args.disable_assistant):
        parser.error("choose a component to change")
    if args.worker and args.assistant:
        parser.error("hosted MCP requires a desktop profile")
    if args.luau_dir and not args.assistant:
        parser.error("--luau-dir requires --assistant")
    return args


def plan(home, args):
    binary = home / ".local/bin"
    units = home / ".config/systemd/user"
    if (
        not (units / "cypher@.service").is_file()
        or not (binary / "cypher-headless").is_file()
    ):
        raise ValueError("install the worker with deploy/install.sh first")
    drop = units / f"cypher@{args.profile}.service.d"
    if drop.is_symlink() or (drop.exists() and not drop.is_dir()):
        raise ValueError(f"expected a dedicated directory at {drop}")
    desktop = drop / "desktop.conf"
    assistant = drop / "assistant.conf"
    changes = []

    notices = home / ".local/share/cypher-luau"

    def add(dest, source):
        shared = dest.parent in (binary, notices)
        if dest.is_symlink() or (dest.exists() and not dest.is_file()):
            raise ValueError(f"refusing non-regular destination {dest}")
        if source is not None and (not source.is_file() or not source.stat().st_size):
            raise ValueError(f"missing or empty component {source}")
        if dest.exists():
            if (
                source
                and filecmp.cmp(source, dest, shallow=False)
                and (
                    dest.parent != binary
                    or os.name != "posix"
                    or os.access(dest, os.X_OK)
                )
            ):
                return
            if not shared and not filecmp.cmp(DEPLOY / dest.name, dest, shallow=False):
                raise ValueError(
                    f"preserve custom drop-in {dest} and review it manually"
                )
            if shared and not args.update_shared and args.apply:
                raise ValueError(
                    f"{dest.name} affects other profiles, review --update-shared"
                )
        elif source is None:
            return
        changes.append(Change(dest, source, shared))

    if args.worker and assistant.exists() and not args.disable_assistant:
        raise ValueError(
            "also specify --disable-assistant to remove the profile's MCP opt-in"
        )
    if (
        args.desktop
        and not desktop.exists()
        and assistant.exists()
        and not (args.assistant or args.disable_assistant)
    ):
        raise ValueError(
            "choose --assistant or --disable-assistant for the existing opt-in"
        )
    if args.assistant and not args.desktop:
        if (
            not desktop.is_file()
            or desktop.is_symlink()
            or not (binary / "cypher-desktop").is_file()
        ):
            raise ValueError("use --desktop to install the hosted viewer first")
        add(desktop, DEPLOY / desktop.name)
    if args.desktop:
        viewer = args.bin_dir / "aurora-viewer"
        if not viewer.exists():
            viewer = args.bin_dir / "cypher-desktop"
        add(binary / "cypher-desktop", viewer)
    if args.desktop or args.assistant:
        add(binary / "cypher-restart-viewer", DEPLOY / "cypher-restart-viewer")
        add(binary / "cypher-start-desktop", DEPLOY / "cypher-start-desktop")
    if args.assistant:
        add(binary / "cypher-mcp", args.bin_dir / "cypher-mcp")
        add(binary / "cypher-host-mcp", DEPLOY / "cypher-host-mcp")
        if args.luau_dir:
            if notices.is_symlink():
                raise ValueError("expected a dedicated Luau notices directory")
            for name in ("LICENSE.txt", "lua_LICENSE.txt"):
                add(
                    notices / name, DEPLOY.parents[2] / "packaging/licenses/luau" / name
                )
            add(binary / "luau-compile", args.luau_dir / "luau-compile")
    if args.disable_assistant:
        add(assistant, None)
    if args.desktop or args.worker:
        add(desktop, DEPLOY / desktop.name if args.desktop else None)
    if args.assistant:
        add(assistant, DEPLOY / assistant.name)
    return changes


def apply(changes):
    # Stage on each destination filesystem so os.replace is atomic even when
    # the viewer still runs. Keep the old inodes until all writes succeed.
    staged = []
    with ExitStack() as stack:
        for change in changes:
            dest = change.dest
            dest.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
            folder = Path(
                stack.enter_context(tempfile.TemporaryDirectory(dir=dest.parent))
            )
            old = folder / "previous"
            new = folder / "component"
            if dest.exists():
                os.link(dest, old)
            if change.source:
                shutil.copyfile(change.source, new)
                new.chmod(
                    0o700 if change.shared and dest.parent.name == "bin" else 0o600
                )
            staged.append((dest, old, new))
        done = []
        try:
            for dest, old, new in staged:
                if new.exists():
                    new.replace(dest)
                else:
                    dest.unlink()
                done.append((dest, old))
        except BaseException:
            for dest, old in reversed(done):
                if old.exists():
                    old.replace(dest)
                else:
                    dest.unlink(missing_ok=True)
            raise


def main(argv=None):
    args = options(argv)
    changes = plan(Path.home(), args)
    if not changes:
        print("Components already match.")
        return
    for change in changes:
        action = "install" if change.source else "remove"
        scope = "shared" if change.shared else args.profile
        print(f"{action} ({scope}) {change.dest}")
    if not args.apply:
        if (
            any(c.shared and c.dest.exists() for c in changes)
            and not args.update_shared
        ):
            print(
                "Replacing shared components requires --update-shared and affects other profiles."
            )
        print("Preview only. Repeat with --apply to install.")
        return
    apply(changes)
    print("Sessions keep their existing permissions until restarted. When ready, run")
    print("systemctl --user daemon-reload")
    print(f"~/.local/bin/cypher-restart-viewer {args.profile}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as error:
        sys.exit(str(error))
