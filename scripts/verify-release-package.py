"""Verify a released package against its signed checksum and trusted key list."""

import hashlib
import re
import subprocess
import sys
import tempfile
from pathlib import Path


def main():
    key_file, package = map(Path, sys.argv[1:])
    key_section = key_file.read_text(encoding="utf-8").split("// release-keys-begin")[1].split("// release-keys-end")[0]
    keys = re.findall(r'"([0-9a-f]{64})"', key_section)
    checksum = package.with_name(package.name + ".sha256")
    signatures = checksum.with_name(checksum.name + ".sig").read_bytes()
    if not keys or len(signatures) % 64 or not 64 <= len(signatures) <= 256:
        raise ValueError("Invalid trusted keys or signatures")
    with tempfile.TemporaryDirectory() as directory:
        public_key = Path(directory) / "public.der"
        signature = Path(directory) / "signature"
        valid = False
        for key in keys:
            public_key.write_bytes(bytes.fromhex("302a300506032b6570032100" + key))
            for offset in range(0, len(signatures), 64):
                signature.write_bytes(signatures[offset:offset + 64])
                result = subprocess.run(
                    ["openssl", "pkeyutl", "-verify", "-pubin", "-keyform", "DER",
                     "-inkey", str(public_key), "-rawin", "-in", str(checksum), "-sigfile", str(signature)],
                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False,
                )
                valid |= result.returncode == 0
        if not valid:
            raise ValueError("No trusted release signature verified")
    expected = checksum.read_text().split()[0].lower()
    with package.open("rb") as stream:
        actual = hashlib.file_digest(stream, "sha256").hexdigest()
    if expected != actual:
        raise ValueError("Package differs from the signed checksum")
    print(f"Verified {package.name}")


if __name__ == "__main__":
    main()
