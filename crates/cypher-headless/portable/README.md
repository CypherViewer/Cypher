# Cypher local and remote connections

This preview separates the choice of client from the way a server is reached.
A local viewer needs no host or container. A remote client opens the existing
HTTPS dashboard and starts with account cards. The headless worker and its
login survive closing either client. A Linux operator can choose an existing
private HTTPS proxy, Tailscale Serve, or the optional Docker gateway below.

## Client

Run `python connect.py` in this directory with Python 3.11+ and Tk available.
Choose your installed viewer executable or enter the remote HTTPS origin.
Phones and tablets can open the URL directly in a browser. A shortcut can
select a mode on startup, including on installations without Tk.

```sh
python connect.py --local /path/to/installed/viewer
python connect.py --remote https://cypher.home.arpa:8443
```

Only the root HTTPS address belongs here. The launcher rejects credentials,
queries and API paths. It passes no password or avatar name on the command line.
Only choose an executable you trust. The launcher is a stand-alone prototype.
The existing desktop executable still uses its normal local session flow.

## Private Docker gateway on Debian

Run the [worker installation](../README.md#build-and-install) first. The
worker and supervisor stay under their existing systemd user services.
The container terminates HTTPS for the dashboard. This preserves the worker's
private control socket, systemd credential storage, profile locks, and reboot
recovery. Only the proxy configuration and two TLS files are mounted into
Docker. No Docker socket or host credential directory is mounted.

Use a dedicated Linux host with a local Docker Engine that supports
[host networking](https://docs.docker.com/engine/network/drivers/host/).
Run the commands as a trusted non-root operator who already has Docker
access. The container runs under that operator's numeric UID and GID.
Host networking is necessary here to reach the existing loopback backend.
It gives the container access to other host listeners. Use a trusted image
and restrict access with a host firewall. Rootless networking or user
namespace remapping can affect host loopback and file access.

1. Choose a private interface IP on the server and a spare HTTPS port
   above 1023. The backend reserves 8794. For example, configure local
   DNS for `cypher.home.arpa` to resolve to `192.168.1.50` on your LAN.
   Limit the port to your private client network. Avoid public port
   forwarding. Off-site clients can reach this same address through a
   private VPN that routes to the LAN.
2. Supply the certificate chain and matching unencrypted PEM key for this
   DNS name from your certificate issuer. Trust the issuer on all client
   devices. Keep the key owner-readable only, outside the project. Use
   a dedicated TLS key. Do not bypass browser certificate warnings.
3. From the repository root, validate the gateway and install the dashboard
   with the exact same origin. This example uses the official Caddy 2 Alpine
   image. Docker can pull it if absent. Validation runs Caddy without a
   network. For a release, pass the same reviewed immutable
   `--image caddy:2-alpine@sha256:DIGEST` at both steps.

```sh
gateway=crates/cypher-headless/portable/gateway.py
origin=https://cypher.home.arpa:8443
address=192.168.1.50
cert="$HOME/.config/cypher-tls/fullchain.pem"
key="$HOME/.config/cypher-tls/key.pem"
python3 "$gateway" validate --origin "$origin" --bind "$address" --cert "$cert" --key "$key"
sh crates/cypher-headless/admin/install-admin.sh "$origin"
python3 "$gateway" start --origin "$origin" --bind "$address" --cert "$cert" --key "$key"
```

Omitting `--bind` selects `127.0.0.1` for host-local HTTPS. Explicit
addresses must be loopback, RFC 1918, or in the shared 100.64.0.0/10 range.
The gateway refuses wildcard and public binds. The dashboard currently
accepts **one** browser origin. Changing that origin restarts the dashboard,
invalidates active browser sessions and retires the previous URL for writes.
It leaves avatar workers running. Keep a record of the earlier origin before
switching providers.

4. From a client with a trusted certificate chain, check the dashboard and
   the protected API. Expect 200 and 401 respectively.

```sh
curl -sS -o /dev/null -w '%{http_code}\n' https://cypher.home.arpa:8443/
curl -sS -o /dev/null -w '%{http_code}\n' https://cypher.home.arpa:8443/api/state
```

5. Use the dashboard's pairing or recovery option. Issue a one-time code
   on the server in a private terminal with `~/.local/bin/cypher-code`.
   The current provider-independent pairing requires another code on expiry
   or sign-out. The [Caddy proxy](https://caddyserver.com/docs/caddyfile/directives/reverse_proxy#headers)
   removes forwarded Tailscale identity headers, so this route does not
   assert another provider's identity. Never share codes or TLS keys.

For a failed startup, check `docker logs cypher-gateway` and
`systemctl --user status cypher-admin`. After replacing certificate files,
recreate the container so the file mounts follow the replacements.
To remove only this gateway, run `docker stop cypher-gateway` followed by
`docker rm cypher-gateway`. Rerun the dashboard installer with the original
origin to return to a previous proxy.

## Release integration

- Put **Local viewer** and **Remote host** in the packaged client's account
  screen. Store only an operator-chosen host label and HTTPS origin per
  connection. Keep authentication in the viewer or browser. Never pass a
  grid password, browser token or capability URL between applications.
- Add per-device, revocable browser authentication before treating the
  pairing flow as a terminal-free alternative to provider sign-in. Keep
  pairing available for recovery.
- A full host container needs a separate process supervisor, encrypted
  credential provider, persistent profile state and account lock lifecycle.
  Test crash recovery and duplicate login prevention before replacing the
  native services. Avoid granting a container access to the host systemd
  user bus or system credential store.

## Offline checks

Run `python -B test_portable.py -v` here. These checks exercise connection
selection, origin parsing, bind restrictions, command construction and the
proxy policy. Run the Linux validation and smoke checks above before release.
