"""Offline component installation tests. Only temporary homes are used."""

import io
import os
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

import install_components as installer


class ComponentTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.home = self.root / "service user"
        self.src = self.root / "trusted"
        self.units = self.home / ".config/systemd/user"
        self.binary = self.home / ".local/bin"
        self.drop = self.units / "cypher@test.service.d"
        self.desktop = self.drop / "desktop.conf"
        self.assistant = self.drop / "assistant.conf"
        for folder in (self.units, self.binary, self.src):
            folder.mkdir(parents=True)
        (self.units / "cypher@.service").write_bytes(b"base")
        (self.binary / "cypher-headless").write_bytes(b"worker")
        for tool in ("aurora-viewer", "cypher-mcp"):
            (self.src / tool).write_text(tool)
        self.flags = ["--profile", "test", "--bin-dir", str(self.src)]

    def invoke(self, *flags):
        output = io.StringIO()
        with (
            patch.object(Path, "home", return_value=self.home),
            redirect_stdout(output),
        ):
            installer.main([*self.flags, *flags])
        return output.getvalue()

    def test_compiler_is_separately_selected_and_carries_licenses(self):
        opts = ("--desktop", "--assistant", "--luau-dir", str(self.src), "--apply")
        with self.assertRaises(ValueError):
            self.invoke(*opts)
        self.assertFalse(self.desktop.exists())
        (self.src / "luau-compile").write_bytes(b"compiler")
        self.invoke(*opts)
        self.assertEqual((self.binary / "luau-compile").read_bytes(), b"compiler")
        self.assertFalse((self.binary / "luau").exists())
        for name in ("LICENSE.txt", "lua_LICENSE.txt"):
            self.assertTrue((self.home / ".local/share/cypher-luau" / name).is_file())

    def test_preview_is_read_only_and_assistant_is_opt_in(self):
        preview = self.invoke("--desktop")
        self.assertIn("Preview only", preview)
        self.assertFalse(self.drop.exists())
        self.assertFalse((self.binary / "cypher-desktop").exists())
        self.invoke("--desktop", "--apply")
        self.assertTrue(self.desktop.is_file())
        self.assertFalse(self.assistant.exists())
        self.assertFalse((self.binary / "cypher-mcp").exists())
        self.assertEqual((self.binary / "cypher-desktop").read_text(), "aurora-viewer")
        self.invoke("--assistant", "--apply")
        self.assertIn("CYPHER_HOST_MCP=1", self.assistant.read_text())
        self.assertEqual((self.binary / "cypher-mcp").read_text(), "cypher-mcp")
        self.assertTrue((self.binary / "cypher-host-mcp").is_file())
        if os.name == "posix":
            self.assertEqual(self.desktop.stat().st_mode & 0o777, 0o600)
            self.assertEqual(
                (self.binary / "cypher-host-mcp").stat().st_mode & 0o777, 0o700
            )
        self.assertIn(
            "already match", self.invoke("--desktop", "--assistant", "--apply")
        )

    def test_disable_preserves_siblings_and_shared_tools(self):
        self.invoke("--desktop", "--assistant", "--apply")
        sibling = self.units / "cypher@other.service.d/assistant.conf"
        sibling.parent.mkdir()
        sibling.write_bytes(b"unrelated")
        with self.assertRaisesRegex(ValueError, "disable-assistant"):
            self.invoke("--worker", "--apply")
        self.invoke("--disable-assistant", "--apply")
        self.assertTrue(self.desktop.exists())
        self.assertFalse(self.assistant.exists())
        self.invoke("--worker", "--apply")
        self.assertFalse(self.desktop.exists())
        self.assertTrue((self.binary / "cypher-mcp").is_file())
        self.assertEqual(sibling.read_bytes(), b"unrelated")
        self.assertEqual((self.units / "cypher@.service").read_bytes(), b"base")

    def test_explicit_shared_upgrade_and_custom_drop_ins(self):
        current = self.binary / "cypher-desktop"
        current.write_bytes(b"older")
        self.assertIn("--update-shared", self.invoke("--desktop"))
        with self.assertRaisesRegex(ValueError, "update-shared"):
            self.invoke("--desktop", "--apply")
        self.assertEqual(current.read_bytes(), b"older")
        self.invoke("--desktop", "--update-shared", "--apply")
        self.assertEqual(current.read_bytes(), b"aurora-viewer")
        self.desktop.write_bytes(b"custom")
        for action in ("--worker", "--desktop", "--assistant"):
            with self.assertRaisesRegex(ValueError, "custom"):
                self.invoke(action, "--update-shared", "--apply")
        self.assertEqual(self.desktop.read_bytes(), b"custom")

    def test_invalid_profile_and_incompatible_modes(self):
        with redirect_stderr(io.StringIO()):
            for bad in ("", "../../other", "a@b", "-", "A", "a" * 33):
                with self.subTest(bad=bad), self.assertRaises(SystemExit):
                    installer.options(["--profile", bad, "--desktop"])
            with self.assertRaises(SystemExit):
                self.invoke("--worker", "--assistant", "--apply")
        with self.assertRaisesRegex(ValueError, "desktop"):
            self.invoke("--assistant", "--apply")
        (self.src / "cypher-mcp").unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            self.invoke("--desktop", "--assistant", "--apply")
        self.assertFalse(self.drop.exists())
        self.assertFalse((self.binary / "cypher-desktop").exists())

    def test_must_choose_profile_defaults_and_worker_first(self):
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            self.invoke("--desktop", "--ap")
        self.drop.mkdir()
        self.assistant.write_bytes((installer.DEPLOY / "assistant.conf").read_bytes())
        with self.assertRaisesRegex(ValueError, "existing opt-in"):
            self.invoke("--desktop", "--apply")
        self.invoke("--desktop", "--disable-assistant", "--apply")
        self.assertTrue(self.desktop.exists())
        self.assertFalse(self.assistant.exists())
        (self.binary / "cypher-headless").unlink()
        with self.assertRaisesRegex(ValueError, "install the worker"):
            self.invoke("--assistant", "--apply")

    def test_refuses_symlink_to_another_profile(self):
        other = self.units / "cypher@other.service.d"
        other.mkdir()
        try:
            self.drop.symlink_to(other, target_is_directory=True)
        except OSError:
            self.skipTest("Cannot create a symbolic link")
        with self.assertRaisesRegex(ValueError, "dedicated directory"):
            self.invoke("--desktop", "--assistant", "--apply")
        self.assertEqual(list(other.iterdir()), [])

    def test_prebuilt_names_and_explicit_return_to_worker(self):
        # Pre-staged Linux packages can use cypher-desktop as the viewer name.
        (self.src / "aurora-viewer").rename(self.src / "cypher-desktop")
        self.invoke("--desktop", "--assistant", "--apply")
        for name in (
            "cypher-host-mcp",
            "cypher-start-desktop",
            "cypher-restart-viewer",
        ):
            self.assertEqual(
                (self.binary / name).read_bytes(),
                (installer.DEPLOY / name).read_bytes(),
            )
        for drop in (self.assistant, self.desktop):
            self.assertEqual(
                drop.read_bytes(), (installer.DEPLOY / drop.name).read_bytes()
            )
        self.invoke("--disable-assistant", "--worker")
        self.assertTrue(self.desktop.is_file())
        self.assertTrue(self.assistant.is_file())
        self.invoke("--disable-assistant", "--worker", "--apply")
        self.assertFalse(self.desktop.exists())
        self.assertFalse(self.assistant.exists())
        self.assertEqual((self.binary / "cypher-headless").read_bytes(), b"worker")
        self.assertEqual((self.binary / "cypher-desktop").read_text(), "aurora-viewer")

    def test_failed_assistant_upgrade_preserves_previous_opt_in(self):
        self.invoke("--desktop", "--assistant", "--apply")
        agent = self.binary / "cypher-mcp"
        original = agent.read_bytes()
        (self.src / "cypher-mcp").write_bytes(b"")
        with self.assertRaisesRegex(ValueError, "empty"):
            self.invoke("--assistant", "--update-shared", "--apply")
        self.assertEqual(agent.read_bytes(), original)
        self.assertTrue(self.assistant.exists())
        self.assistant.write_bytes(b"custom service settings")
        (self.src / "cypher-mcp").write_bytes(b"different component")
        with self.assertRaisesRegex(ValueError, "custom"):
            self.invoke("--assistant", "--update-shared", "--apply")
        with self.assertRaisesRegex(ValueError, "custom"):
            self.invoke("--disable-assistant", "--worker", "--apply")
        self.assertEqual(agent.read_bytes(), original)
        self.assertEqual(self.assistant.read_bytes(), b"custom service settings")
        self.assertTrue(self.desktop.exists())

    def test_write_failure_rolls_back_shared_files_and_profile(self):
        current = self.binary / "cypher-desktop"
        current.write_bytes(b"older")
        original = Path.replace

        def fail_last(path, destination):
            if destination == self.assistant:
                raise OSError("simulated failure")
            return original(path, destination)

        with (
            patch.object(Path, "replace", fail_last),
            self.assertRaisesRegex(OSError, "simulated"),
        ):
            self.invoke("--desktop", "--assistant", "--update-shared", "--apply")
        self.assertEqual(current.read_bytes(), b"older")
        self.assertFalse(self.desktop.exists())
        self.assertFalse(self.assistant.exists())
        self.assertFalse((self.binary / "cypher-mcp").exists())


if __name__ == "__main__":
    unittest.main()
