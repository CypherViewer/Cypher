"""Stage the pinned Luau bytecode compiler for Cypher. Never install the interpreter."""

import argparse
import hashlib
import io
import platform
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
VERSION = "0.751"
DIGESTS = {
    "windows": "07381c4c45006cbf4e26082729163ad89a7dea41430430c5dbb1322ab99e1752",
    "ubuntu": "5078ded062b0fbc9a9250974b4bcaa6cd10886c24ca4cefa75ef6ab6bd4af1e9",
    "macos": "446153455a46a700fd7edecb3b73df98e773735d4fb8fee7bc50c6af308d7091",
}


def prepare(flavor, archive):
    name = "luau-compile.exe" if flavor == "windows" else "luau-compile"
    folder = ROOT / "target" / "luau"
    folder.mkdir(parents=True, exist_ok=True)
    target = folder / name
    digest = DIGESTS[flavor]
    cached = folder / f"luau-{flavor}-{VERSION}.zip"
    if not archive and cached.exists():
        archive = cached
    if archive:
        data = archive.read_bytes()
    else:
        url = f"https://github.com/luau-lang/luau/releases/download/{VERSION}/luau-{flavor}.zip"
        with urllib.request.urlopen(url, timeout=60) as reply:
            data = reply.read(16 * 1024 * 1024)
    if hashlib.sha256(data).hexdigest() != digest:
        raise SystemExit("Unexpected Luau archive hash. Check the pinned release.")
    with zipfile.ZipFile(io.BytesIO(data)) as package:
        compiler = package.read(name)
    with tempfile.TemporaryDirectory(dir=folder) as scratch:
        temp = Path(scratch)
        staged = temp / name
        staged.write_bytes(compiler)
        staged.chmod(0o755)
        if not target.is_file() or target.read_bytes() != compiler:
            staged.replace(target)
        if archive != cached:
            copy = temp / "compiler.zip"
            copy.write_bytes(data)
            copy.replace(cached)
    print(f"Verified Luau {VERSION} for {flavor}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--archive", type=Path, help="previously downloaded release zip"
    )
    args = parser.parse_args()
    os_name = {"win32": "windows", "linux": "ubuntu", "darwin": "macos"}.get(
        sys.platform
    )
    if not os_name or (
        os_name != "macos" and platform.machine().lower() not in ("x86_64", "amd64")
    ):
        parser.error("no pinned Luau compiler package for this system")
    prepare(os_name, args.archive)
