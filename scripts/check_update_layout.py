"""Gate release package roots against the shipped Cypher 0.2.0 updater."""

import argparse
import stat
from pathlib import Path

# Frozen compatibility contract from v0.2.0:
# crates/aurora-updater/src/install.rs, PACKAGE and validate_package().
COMMON = {
    "docs", "third-party-licenses.md", "assets", "license", "notice.md",
    "readme.md", "version.txt", "aurora-install.json",
}
PLATFORM = {
    "windows": {"cypher-viewer.exe", "cypher-mcp.exe", "tailslide.exe"},
    "linux": {"aurora-viewer", "cypher-mcp", "tailslide",
              "cypher-viewer.desktop", "cypher-viewer.svg"},
}


def check(root: Path, platform: str) -> None:
    allowed = COMMON | PLATFORM[platform]
    unexpected = sorted(p.name for p in root.iterdir() if p.name.lower() not in allowed)
    if unexpected:
        raise ValueError(f"0.2.0 updater rejects package root entries: {', '.join(unexpected)}")
    windows = platform == "windows"
    viewer = "cypher-viewer.exe" if windows else "aurora-viewer"
    compiler = root / "assets" / "luau" / ("luau-compile.exe" if windows else "luau-compile")
    for path in (root / viewer, root / "LICENSE", root / "aurora-install.json", compiler):
        if not path.is_file():
            raise ValueError(f"Missing package file: {path.relative_to(root)}")
    if not windows and not compiler.stat().st_mode & stat.S_IXUSR:
        raise ValueError("Packaged Luau compiler is not executable")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--platform", choices=PLATFORM, required=True)
    args = parser.parse_args()
    try:
        check(args.root, args.platform)
    except (OSError, ValueError) as exc:
        parser.exit(1, f"{exc}\n")
    print(f"Package layout accepted by the 0.2.0 {args.platform} updater")
