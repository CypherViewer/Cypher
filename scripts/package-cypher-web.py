"""Package the tagged Cypher Web runtime and reviewed dashboard sources."""

import argparse
import hashlib
import io
import json
import re
import tarfile
import zipfile
from pathlib import Path, PurePosixPath


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifact", type=Path)
    parser.add_argument("desktop_archive", type=Path)
    parser.add_argument("tag_sources", type=Path)
    parser.add_argument("web_sources", type=Path)
    parser.add_argument("tag")
    parser.add_argument("viewer_commit")
    parser.add_argument("web_commit")
    parser.add_argument("artifact_digest")
    args = parser.parse_args()
    if not re.fullmatch(r"v\d+\.\d+\.\d+", args.tag):
        raise ValueError("Expected a stable release tag")
    if not all(re.fullmatch(r"[0-9a-f]{40}", commit) for commit in (args.viewer_commit, args.web_commit)):
        raise ValueError("Expected full Git commit IDs")
    with args.artifact.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    if digest != args.artifact_digest:
        raise ValueError("Hosted artifact digest mismatch")
    label = f"Cypher-Web-{args.tag}-linux-x64"
    output = Path(label + ".tar.gz")
    binaries = {"cypher-desktop", "cypher-mcp", "cypher-headless", "cypher-viewport"}
    with (
        zipfile.ZipFile(args.artifact) as hosted,
        tarfile.open(args.desktop_archive, "r:gz") as desktop,
        tarfile.open(output, "w:gz", compresslevel=3) as archive,
    ):
        names = set(hosted.namelist())
        if not binaries | {"pr-build.json"} <= names:
            raise ValueError("Incomplete hosted build artifact")
        metadata = json.loads(hosted.read("pr-build.json"))
        if metadata["head_sha"] != args.viewer_commit or metadata["build_commit"] != args.viewer_commit:
            raise ValueError("Hosted binaries were built from a different commit")

        def add(name, stream, size, executable=False):
            path = PurePosixPath(name)
            if path.is_absolute() or ".." in path.parts:
                raise ValueError("Invalid archive path")
            item = tarfile.TarInfo(label + "/" + str(path))
            item.size = size
            item.mode = 0o755 if executable else 0o644
            archive.addfile(item, stream)

        def add_bytes(name, data, executable=False):
            add(name, io.BytesIO(data), len(data), executable)

        # Keep the native binaries and data from the exact tagged build. The
        # reviewed Web sources can include an admin-only fix after publication.
        for info in hosted.infolist():
            if info.is_dir() or info.filename.startswith(("admin/", "deploy/")):
                continue
            if info.filename not in binaries | {"pr-build.json"} and not info.filename.startswith("assets/"):
                continue
            with hosted.open(info) as stream:
                add(info.filename, stream, info.file_size, info.filename in binaries)

        web = args.web_sources / "crates/cypher-headless"
        for area in ("admin", "deploy"):
            for file in sorted((web / area).rglob("*")):
                if file.is_file():
                    name = file.relative_to(web).as_posix()
                    add_bytes(name, file.read_bytes(), file.suffix == ".sh" or not file.suffix)
        for name in ("cypher-animation.frames", "cypher-icon.png", "cypher-rain-atlas.png"):
            add_bytes("admin/" + name, hosted.read("assets/branding/" + name))
        for name in ("stars.bin", "milky_way.bin", "LICENSE-TYCHO2.md"):
            add_bytes("admin/" + name, hosted.read("assets/stars/" + name))

        # The regular signed Linux release carries both pinned offline compilers.
        tools = set()
        for item in desktop.getmembers():
            parts = PurePosixPath(item.name).parts
            if not item.isfile() or len(parts) < 2:
                continue
            name = str(PurePosixPath(*parts[1:]))
            # The desktop updater requires Luau under assets; hosted installs
            # still install the compiler beside the shared MCP executable.
            if name == "assets/luau/luau-compile":
                name = "luau-compile"
            if name in ("luau-compile", "tailslide") or name.startswith(("assets/luau/", "assets/tailslide/")):
                if name in tools:
                    raise ValueError(f"Duplicate offline compiler: {name}")
                with desktop.extractfile(item) as stream:
                    add(name, stream, item.size, name in ("luau-compile", "tailslide"))
                if name in ("luau-compile", "tailslide"):
                    tools.add(name)
        if tools != {"luau-compile", "tailslide"}:
            raise ValueError("The Linux desktop release is missing offline compilers")

        for name in ("LICENSE", "NOTICE.md", "THIRD-PARTY-LICENSES.md"):
            add_bytes(name, (args.tag_sources / name).read_bytes())
        add_bytes("HOSTING.md", (web / "README.md").read_bytes())
        add_bytes("cypher-web-build.json", json.dumps({
            "tag": args.tag,
            "viewer_commit": args.viewer_commit,
            "web_commit": args.web_commit,
            "hosted_artifact_sha256": digest,
        }, indent=2).encode() + b"\n")
        add_bytes("README.md", f"""# Cypher Web {args.tag}

Linux hosted edition, including the native GPU viewer, lightweight worker,
viewport renderer, browser dashboard and MCP sidecar. See HOSTING.md for
host prerequisites, account configuration, runtime requirements and permissions.

The native binaries come from the release tag. Dashboard and deployment sources
are identified in cypher-web-build.json.

For a new installation, from this unpacked directory, as the service user:

```sh
ln -f cypher-headless cypher-viewport deploy/
sh deploy/install.sh
python3 deploy/install_components.py --profile main --bin-dir "$PWD" --desktop --assistant --apply
install -m 700 luau-compile tailslide "$HOME/.local/bin/"
sh admin/install-admin.sh https://YOUR-DASHBOARD-ORIGIN
```

For an existing installation, preserve the account state and service IDs. Review
shared component replacement with `--update-shared`, then use
`cypher-restart-viewer` to restart each account with the matching binaries.
Enable viewport in Cypher Web to promote an authorized account on demand.
""".encode())
    with output.open("rb") as stream:
        checksum = hashlib.file_digest(stream, "sha256").hexdigest()
    output.with_name(output.name + ".sha256").write_text(checksum + "  " + output.name + "\n", encoding="ascii")
    print(f"Packaged {output.name}")


if __name__ == "__main__":
    main()
