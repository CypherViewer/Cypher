"""Regression for the root allow-list used by already installed Cypher 0.2.0."""

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

from check_update_layout import COMMON, PLATFORM, check


class UpdateLayoutTests(unittest.TestCase):
    def test_frozen_allowlist_matches_original_updater_source(self):
        result = subprocess.run(
            ["git", "show", "38a3f19c07354b05c570c23bc95168ba9282d255:crates/aurora-updater/src/install.rs"],
            capture_output=True, text=True, check=False,
        )
        if result.returncode:
            self.skipTest("0.2.0 source commit is unavailable in this checkout")
        block = result.stdout.split("const PACKAGE: &[&str] = &[", 1)[1].split("];", 1)[0]
        for platform, viewer in (("windows", "cypher-viewer.exe"), ("linux", "aurora-viewer")):
            allowed = set()
            include = True
            for line in map(str.strip, block.splitlines()):
                if line.startswith("#[cfg("):
                    include = {
                        "#[cfg(windows)]": platform == "windows",
                        "#[cfg(not(windows))]": platform != "windows",
                        '#[cfg(target_os = "linux")]': platform == "linux",
                    }[line]
                elif line == "EXE,":
                    if include:
                        allowed.add(viewer)
                    include = True
                elif match := re.match(r'"([^"]+)",', line):
                    if include:
                        allowed.add(match.group(1).lower())
                    include = True
            self.assertEqual(allowed, COMMON | PLATFORM[platform])

    def fixture(self, root, platform):
        windows = platform == "windows"
        root.joinpath("cypher-viewer.exe" if windows else "aurora-viewer").write_bytes(b"viewer")
        root.joinpath("LICENSE").write_text("license")
        root.joinpath("aurora-install.json").write_text('{"schema":1,"version":"0.2.2"}')
        compiler = root / "assets" / "luau" / ("luau-compile.exe" if windows else "luau-compile")
        compiler.parent.mkdir(parents=True)
        compiler.write_bytes(b"compiler")
        compiler.chmod(0o755)
        return compiler

    def test_windows_legacy_updater_accepts_nested_compiler(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            self.fixture(root, "windows")
            check(root, "windows")
            root.joinpath("luau-compile.exe").write_bytes(b"legacy package")
            with self.assertRaisesRegex(ValueError, "0.2.0 updater rejects.*luau-compile.exe"):
                check(root, "windows")

    @unittest.skipIf(os.name == "nt", "Linux executable bit requires POSIX")
    def test_linux_nested_compiler_keeps_executable_bit(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            compiler = self.fixture(root, "linux")
            check(root, "linux")
            compiler.chmod(0o644)
            with self.assertRaisesRegex(ValueError, "not executable"):
                check(root, "linux")
            compiler.chmod(0o755)
            root.joinpath("luau-compile").write_bytes(b"legacy package")
            with self.assertRaisesRegex(ValueError, "0.2.0 updater rejects.*luau-compile"):
                check(root, "linux")

    def test_unrelated_root_entry_is_still_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            self.fixture(root, "windows")
            root.joinpath("foreign.dll").write_bytes(b"foreign")
            with self.assertRaisesRegex(ValueError, "foreign.dll"):
                check(root, "windows")

    def test_compiler_must_be_shipped_inside_assets(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            self.fixture(root, "windows").unlink()
            with self.assertRaisesRegex(ValueError, "Missing package file"):
                check(root, "windows")


if __name__ == "__main__":
    unittest.main()
