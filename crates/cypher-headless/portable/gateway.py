"""Validate or start an optional private Docker gateway on the Debian worker host."""

import argparse
import ipaddress
import os
import re
import subprocess
import sys
from pathlib import Path
from urllib.parse import urlsplit

from connect import origin

PRIVATE = tuple(
    ipaddress.ip_network(block)
    for block in (
        "10.0.0.0/8",
        "172.16.0.0/12",
        "192.168.0.0/16",
        "100.64.0.0/10",
    )
)
LOOPBACK = "127.0.0.1"


def endpoint(address, bind):
    url = origin(address)
    parts = urlsplit(url)
    if not parts.port or parts.port < 1024 or parts.port == 8794:
        raise ValueError(
            "Choose an unprivileged HTTPS port other than the backend port 8794."
        )
    ip = ipaddress.IPv4Address(bind)
    if str(ip) != LOOPBACK and not any(ip in network for network in PRIVATE):
        raise ValueError("Choose loopback or a private IPv4 interface address.")
    if ":" in parts.hostname or (
        re.fullmatch("[0-9.]+", parts.hostname) and parts.hostname != str(ip)
    ):
        raise ValueError("Use the bind IPv4 address or a DNS name pointing to it.")
    return url, str(ip)


def mount(path, target):
    p = path.resolve(strict=True)
    if not p.is_file() or any(c in str(p) for c in ',\r\n"'):
        raise ValueError("Expected a file path without commas, newlines or quotes.")
    return ["--mount", f"type=bind,src={p},dst={target},readonly"]


def command(action, url, bind, cert, key, uid, gid, image):
    url, bind = endpoint(url, bind)
    if uid == 0 or gid == 0:
        raise ValueError("Run the gateway as a non-root operator.")
    if not re.fullmatch(r"caddy:2-alpine(?:@sha256:[a-f0-9]{64})?", image):
        raise ValueError(
            "Use the Caddy Alpine image, optionally pinned by SHA-256 digest."
        )
    args = [
        "docker",
        "run",
        "--user",
        f"{uid}:{gid}",
        "--read-only",
        "--cap-drop=ALL",
        "--security-opt=no-new-privileges",
        "--tmpfs",
        "/tmp:rw,noexec,nosuid,size=16m",
        "--env",
        "XDG_CONFIG_HOME=/tmp/config",
        "--env",
        "XDG_DATA_HOME=/tmp/data",
        "--env",
        "CYPHER_GATEWAY_ORIGIN=" + url,
        "--env",
        "CYPHER_GATEWAY_BIND=" + bind,
        *mount(Path(__file__).with_name("Caddyfile"), "/etc/caddy/Caddyfile"),
        *mount(cert, "/etc/cypher/fullchain.pem"),
        *mount(key, "/etc/cypher/key.pem"),
    ]
    if action == "validate":
        args += ["--rm", "--network", "none"]
    elif action == "run":
        args += [
            "--detach",
            "--restart",
            "unless-stopped",
            "--name",
            "cypher-gateway",
            "--network",
            "host",
        ]
    else:
        raise ValueError("Unknown gateway action.")
    return [
        *args,
        image,
        "caddy",
        action,
        "--adapter",
        "caddyfile",
        "--config",
        "/etc/caddy/Caddyfile",
    ]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["validate", "start"])
    parser.add_argument("--origin", required=True)
    parser.add_argument("--bind", default=LOOPBACK)
    parser.add_argument("--cert", type=Path, required=True)
    parser.add_argument("--key", type=Path, required=True)
    parser.add_argument("--image", default="caddy:2-alpine")
    args = parser.parse_args()
    try:
        if sys.platform != "linux":
            raise ValueError("Run on the Debian worker host.")
        url, bind = endpoint(args.origin, args.bind)
        if args.key.stat().st_mode & 0o077:
            raise ValueError("Keep the TLS key owner-only (mode 0600 or 0400).")
        options = url, bind, args.cert, args.key, os.getuid(), os.getgid(), args.image
        subprocess.run(command("validate", *options), check=True)
        if args.action == "start":
            config = Path.home() / ".local/state/cypher-admin/config"
            if config.read_text(encoding="utf-8").splitlines() != [
                "CYPHER_ORIGIN=" + url
            ]:
                raise ValueError(
                    "Configure cypher-admin for the exact HTTPS origin first."
                )
            subprocess.run(command("run", *options), check=True)
            print("Check the dashboard at " + url + "/")
    except (OSError, ValueError, subprocess.CalledProcessError) as e:
        parser.error(str(e))


if __name__ == "__main__":
    main()
