"""Regression checks for the release branding gate."""

from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
import zipfile

from check_branding import check, scan

ICON = Path(__file__).resolve().parents[1] / "assets/branding/cypher-icon.png"


class BrandingTests(unittest.TestCase):
    def test_clean_assets_and_embedded_copies(self):
        scan(ICON.parent)
        check("cypher-desktop", b"binary" + ICON.read_bytes() * 2)

    def test_reject_metadata_without_logging_content(self):
        clean = ICON.read_bytes()
        for kind in (b"tEXt", b"iTXt", b"zTXt", b"eXIf", b"tIME"):
            # Insert a synthetic chunk before IEND. No image decoder is needed.
            dirty = clean[:-12] + b"\0\0\0\6" + kind + b"secret" + bytes(4) + clean[-12:]
            for name, data in [
                ("assets/branding/icon.png", dirty),
                ("cypher-viewer.exe", clean + dirty),
                ("aurora-viewer", dirty),
                ("cypher-desktop", dirty),
            ]:
                with self.subTest(kind=kind, name=name), self.assertRaises(ValueError) as error:
                    check(name, data)
                self.assertNotIn("secret", str(error.exception))

    def test_fail_closed_inside_installer_payload(self):
        with TemporaryDirectory() as folder:
            path = Path(folder) / "payload.zip"
            with zipfile.ZipFile(path, "w") as archive:
                archive.writestr("cypher-viewer.exe", ICON.read_bytes()[:-1])
            with self.assertRaisesRegex(ValueError, "incomplete PNG"):
                scan(path)


if __name__ == "__main__":
    unittest.main()
