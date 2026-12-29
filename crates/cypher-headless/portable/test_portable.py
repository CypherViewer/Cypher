"""Offline boundary checks. No Docker daemon, network or installed viewer required."""

import unittest
from pathlib import Path
from unittest.mock import patch

import connect
import gateway


class ClientTests(unittest.TestCase):
    @patch("connect.subprocess.Popen")
    @patch("connect.webbrowser.open_new_tab", return_value=True)
    def test_remote_opens_only_the_dashboard(self, browser, process):
        connect.connect("remote", "https://Viewer.Example:8443/")
        browser.assert_called_once_with("https://viewer.example:8443/")
        process.assert_not_called()

    @patch("connect.subprocess.Popen")
    @patch("connect.webbrowser.open_new_tab")
    def test_local_uses_only_the_selected_executable(self, browser, process):
        import sys

        local = Path(sys.executable).resolve()
        connect.connect("local", str(local))
        process.assert_called_once_with([str(local)], cwd=str(local.parent))
        browser.assert_not_called()

    def test_bad_origins(self):
        for value in [
            "http://example.org",
            "javascript:",
            "file:///launch",
            "https://a.example/#fragment",
            "https://a.example/api/action",
            "https://user@example.org",
            "https://x.example?code=a",
            "https://host.example:65536",
            "https://x.example:0",
            "https://host.example:",
            "https://host.example/\n",
            "https://{example}",
            "https://x.example\\share",
            "https://127.1",
            "https://host.example=oops",
            "https://#x",
            "https://[::1]example.org",
        ]:
            with self.subTest(value=value), self.assertRaises(ValueError):
                connect.origin(value)


class GatewayTests(unittest.TestCase):
    def test_default_and_private_addresses(self):
        self.assertEqual(gateway.LOOPBACK, "127.0.0.1")
        for addr in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.4",
            "172.16.1.4",
            "100.64.0.9",
        ]:
            self.assertEqual(gateway.endpoint(f"https://{addr}:8443", addr)[1], addr)

    def test_no_public_or_wildcard_bind(self):
        for bind in [
            "0.0.0.0",
            "::",
            "::1",
            "8.8.8.8",
            "169.254.1.1",
            "172.32.1.4",
            "*",
            "example.org",
            "127.0.0.1 0.0.0.0",
        ]:
            with self.subTest(bind=bind), self.assertRaises(ValueError):
                gateway.endpoint("https://cypher.example:8443", bind)

    def test_backend_and_privileged_ports_are_reserved(self):
        for url in [
            "https://cypher.example",
            "https://cypher.example:8794",
            "https://cypher.example:443",
            "https://192.168.1.4:8443",
        ]:
            with self.assertRaises(ValueError):
                gateway.endpoint(url, "127.0.0.1")

    def test_validation_has_no_network_and_run_uses_only_readonly_mounts(self):
        fixture = Path(__file__)
        opts = (
            "https://cypher.example:8443",
            "127.0.0.1",
            fixture,
            fixture,
            1000,
            1000,
            "caddy:2-alpine",
        )
        for action, network in [("validate", "none"), ("run", "host")]:
            args = gateway.command(action, *opts)
            self.assertEqual(args[args.index("--network") + 1], network)
            self.assertIn("--cap-drop=ALL", args)
            self.assertNotIn("-p", args)
            self.assertIn("CYPHER_GATEWAY_BIND=127.0.0.1", args)
            mounts = [x for x in args if x.startswith("type=bind,")]
            self.assertEqual(len(mounts), 3)
            self.assertTrue(all(m.endswith(",readonly") for m in mounts))
            self.assertEqual(args[args.index("caddy") + 1], action)
        with self.assertRaises(ValueError):
            gateway.command("run", *opts[:4], 0, 0, opts[-1])

    def test_caddy_file_uses_loopback_and_removes_identity_headers(self):
        caddy = Path(__file__).with_name("Caddyfile").read_text(encoding="utf-8")
        for directive in [
            "admin off",
            "auto_https off",
            "bind {$CYPHER_GATEWAY_BIND:127.0.0.1}",
            "reverse_proxy 127.0.0.1:8794",
            "header_up -Tailscale-*",
            "tls /etc/cypher/",
        ]:
            self.assertIn(directive, caddy)


if __name__ == "__main__":
    unittest.main()
