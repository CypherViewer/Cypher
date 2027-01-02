"""Reject private PNG metadata in branding, including images embedded in executables."""

import argparse
from pathlib import Path
import tarfile
import zipfile

PNG = b"\x89PNG\r\n\x1a\n"
HEADER = PNG + b"\0\0\0\rIHDR"
PRIVATE = {b"tEXt", b"iTXt", b"zTXt", b"eXIf", b"tIME"}


def inspect_png(data, start):
    offset = start + len(PNG)
    while offset + 12 <= len(data):
        size = int.from_bytes(data[offset:offset + 4], "big")
        kind = data[offset + 4:offset + 8]
        if kind in PRIVATE:
            return "PNG text, timestamp or EXIF metadata"
        offset += size + 12
        if kind == b"IEND" and offset <= len(data):
            return None
    return "incomplete PNG"


def check(name, data):
    # Third-party art can carry required credit. Apply the strict policy to
    # branding and to embedded PNGs in the viewer, not unrelated artwork.
    path = Path(name)
    if path.suffix.lower() == ".png" and "branding" in path.parts:
        if not data.startswith(HEADER):
            raise ValueError(f"{path.name}: invalid PNG")
        if reason := inspect_png(data, 0):
            raise ValueError(f"{path.name}: {reason}")
    elif path.stem.lower() in {"aurora-viewer", "cypher-viewer", "cypher-desktop", "cypher viewer"}:
        start = data.find(HEADER)
        while start >= 0:
            if reason := inspect_png(data, start):
                raise ValueError(f"{path.name}: embedded {reason}")
            start = data.find(HEADER, start + len(HEADER))


def scan(path):
    if path.is_dir():
        for file in path.rglob("*"):
            if file.is_file():
                check(str(file), file.read_bytes())
    elif path.name.endswith(".tar.gz"):
        with tarfile.open(path, "r|gz") as archive:
            for member in archive:
                if member.isfile():
                    check(member.name, archive.extractfile(member).read())
    elif path.suffix == ".zip":
        with zipfile.ZipFile(path) as archive:
            for member in archive.infolist():
                check(member.filename, archive.read(member))
    else:
        check(str(path), path.read_bytes())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paths", nargs="+", type=Path)
    for target in parser.parse_args().paths:
        scan(target)
