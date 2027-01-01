"""Cypher administration. Only a local operator can issue a browser pairing code."""

import asyncio
import collections
import fcntl
import hashlib
import json
import logging
import os
import re
import secrets
import sys
import tempfile
import time
from pathlib import Path

import maptiles
from aiohttp import web

logger = logging.getLogger("cypher.admin")
SESSION_KEY = web.RequestKey("session", str)

ROOT = Path(__file__).resolve().parent
STATE = Path.home() / ".local/state/cypher-admin"
RUNTIME = Path(os.environ.get("XDG_RUNTIME_DIR", "/run/user/" + str(os.getuid())))
ORIGIN = os.getenv("CYPHER_ORIGIN", "http://127.0.0.1:8794")
NAME = re.compile(r"[a-z0-9][a-z0-9-]{0,31}")
BLOCK = {
    "credentials_required",
    "viewer_action_required",
    "already_online",
    "disconnected",
    "mfa_required",
}
BUSY = {"logging_in", "logging_out", "connecting", "in_world"}
ALLOWED = {
    "walk",
    "route",
    "say",
    "im",
    "stop",
    "graphics",
    "avatar",
    "calculate",
    "panel",
    "items",
    "motion",
    "ground",
    "audio",
    "build",
    "director",
    "notifications",
    "viewer",
    "social",
    "places",
    "camera",
    "people",
    "chat",
    "folders",
    "messages",
    "scene",
    "jump",
    "crouch",
    "touch",
    "seat",
    "search",
    "area",
    "experiences",
    "map",
    "inventory",
    "teleport",
    "home",
    "sit",
    "stand",
    "fly",
}
clock = time.time


class Refused(Exception):
    pass


def write_private(path, data):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        f.write(data)
        f.flush()
        os.fsync(f.fileno())
    os.replace(f.name, path)


def digest(value):
    return hashlib.sha256(value.encode()).hexdigest()


def normalize(username):
    parts = re.split(r"[. ]+", username.strip().lower())
    if not 1 <= len(parts) <= 2 or not all(
        re.fullmatch(r"[a-z0-9_-]{1,63}", x) for x in parts
    ):
        raise Refused("Enter an avatar username, not a display name.")
    return " ".join(parts) if len(parts) == 2 else parts[0] + " resident"


def pairing():
    code = secrets.token_hex(8)
    write_private(STATE / "pair", json.dumps([digest(code), clock() + 600]).encode())
    print("Cypher sign-in code (one use, ten minutes)")
    print("-".join(code[i : i + 4] for i in range(0, len(code), 4)))


async def execute(*argv, data=b"", timeout=18):
    proc = await asyncio.create_subprocess_exec(
        *argv,
        stdin=asyncio.subprocess.PIPE,
        stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.DEVNULL,
    )
    try:
        out, _ = await asyncio.wait_for(proc.communicate(data), timeout)
    except (TimeoutError, asyncio.CancelledError):
        if proc.returncode is None:
            proc.kill()
        await proc.wait()
        raise
    if proc.returncode:
        raise Refused("The service or credential store did not complete the request.")
    return out


async def credential(name, data=None):
    writing = data is not None
    result = await execute(
        "systemd-creds",
        "encrypt" if writing else "decrypt",
        "--user",
        "--name=cypher-" + name,
        "-",
        "-",
        data=json.dumps(data).encode()
        if writing
        else (STATE / (name + ".cred")).read_bytes(),
    )
    if writing:
        write_private(STATE / (name + ".cred"), result)
    else:
        return json.loads(result)


async def command(name, op, args=None):
    if not NAME.fullmatch(name):
        raise Refused("Invalid profile.")
    path = RUNTIME / ("cypher-" + name) / "control.sock"
    async with asyncio.timeout(16 if op == "login" else 3):
        reader, writer = await asyncio.open_unix_connection(str(path), limit=2000000)
        try:
            wire = (
                json.dumps({"op": op, "args": args or {}}, ensure_ascii=False).encode()
                + b"\n"
            )
            if len(wire) > 32768:
                raise Refused("Request too large.")
            writer.write(wire)
            await writer.drain()
            response = json.loads(await reader.readline())
            if "error" in response:
                raise Refused(response["error"])
            return response["result"]
        finally:
            writer.close()
            await writer.wait_closed()


async def unit(name, action):
    if not NAME.fullmatch(name) or action not in {"start", "restart", "stop"}:
        raise Refused("Invalid service request.")
    await execute(
        "systemctl", "--user", action, "cypher@" + name + ".service", timeout=25
    )


DEFAULT_OPTIONS = {
    "label": "Cypher",
    "retries": 6,
    "reserve": 1024,
    "cpu": 20,
    "memory": 512,
}


def validate_options(data):
    if not isinstance(data, dict) or set(data) != set(DEFAULT_OPTIONS):
        raise Refused("Invalid settings.")
    label = data["label"]
    if (
        not isinstance(label, str)
        or not label.strip()
        or len(label) > 48
        or not label.isprintable()
    ):
        raise Refused("Invalid host label.")
    for name, lo, hi in (
        ("retries", 0, 10),
        ("reserve", 0, 65536),
        ("cpu", 0, 90),
        ("memory", 64, 16384),
    ):
        if type(data[name]) is not int or not lo <= data[name] <= hi:
            raise Refused("Setting outside the allowed range.")
    return data


def validate_route(route):
    """Check saved editor data independently of the worker's walk validation."""

    def text(value, limit, *, optional=False):
        return (
            isinstance(value, str)
            and (optional or value.strip())
            and not re.search(r"[\x00-\x1f\x7f\ud800-\udfff]", value)
            and len(value.encode("utf-16-le")) <= 2 * limit
        )

    if (
        not isinstance(route, dict)
        or set(route) != {"name", "points"}
        or not text(route["name"], 64)
        or not isinstance(route["points"], list)
        or not 1 <= len(route["points"]) <= 32
    ):
        raise Refused("Choose a named set of 1 to 32 waypoints.")
    for point in route["points"]:
        if (
            not isinstance(point, dict)
            or point.keys() - {"region", "position", "label", "grid"}
            or not text(point.get("region"), 64)
            or not text(point.get("label", ""), 48, optional=True)
            or not isinstance(point.get("position"), list)
            or len(point["position"]) != 3
            or any(
                type(v) not in (int, float)
                or not (0 <= v <= 4096 if i == 2 else 0 <= v < 256)
                for i, v in enumerate(point["position"])
            )
        ):
            raise Refused("Check waypoint labels, regions and coordinates.")
        if "grid" in point and (
            not isinstance(point["grid"], list)
            or len(point["grid"]) != 2
            or any(type(v) is not int or not 0 <= v <= 65535 for v in point["grid"])
        ):
            raise Refused("Check waypoint grid coordinates.")
        point.setdefault("label", "")
    return route["name"].strip().lower()


def saved_routes(profile, owner, request):
    # Fleet holds this profile's lock. The worker supplies the account key
    # privately. Neither the request nor the profile's display name selects it.
    if not NAME.fullmatch(profile) or not isinstance(owner, str) or not owner:
        raise Refused("Waypoint storage unavailable.")
    path = STATE / f"routes-{profile}-{digest(owner)}.json"
    if path.is_symlink():
        raise Refused("Waypoint storage unavailable.")
    raw = b""
    routes = []
    if path.exists():
        with path.open("rb") as file:
            raw = file.read(524289)
        if not raw or len(raw) > 524288:
            raise Refused("Check the host waypoint store.")
        document = json.loads(raw)
        if not isinstance(document, dict) or document.get("version") != 1:
            raise Refused("Unsupported waypoint store.")
        routes = document.get("routes")
    if not isinstance(routes, list) or len(routes) > 32:
        raise Refused("Check the host waypoint store.")
    names = [validate_route(route) for route in routes]
    if len(set(names)) != len(names):
        raise Refused("Duplicate waypoint sets on the host.")
    revision = hashlib.sha256(raw).hexdigest()
    action = request.get("action")
    if action == "list":
        return {"routes": routes, "revision": revision}
    if request.get("revision") != revision:
        raise Refused("Host copies changed. Refresh and review them again.")
    if action == "save":
        route = request.get("route")
        key = validate_route(route)
        if key in names:
            routes[names.index(key)] = route
        elif len(routes) >= 32:
            raise Refused("Up to 32 waypoint sets can be saved on the host.")
        else:
            routes.append(route)
    elif action == "delete":
        names = [route["name"] for route in routes]
        if request.get("routeName") not in names:
            raise Refused("Host copy unavailable.")
        routes.pop(names.index(request["routeName"]))
    else:
        raise Refused("Unknown waypoint action.")
    raw = json.dumps({"version": 1, "routes": routes}, ensure_ascii=False).encode()
    if len(raw) > 524288:
        raise Refused("Waypoint storage full.")
    write_private(path, raw)
    return {"routes": routes, "revision": hashlib.sha256(raw).hexdigest()}


class Fleet:
    def __init__(self):
        path = STATE / "profiles.json"
        self.profiles = (
            json.loads(path.read_bytes())
            if path.exists()
            else {"main": {"desired": False}}
        )
        self.locks = collections.defaultdict(asyncio.Lock)
        self.interactive = collections.defaultdict(asyncio.Lock)
        self.enrolling = asyncio.Lock()
        self.promoting = asyncio.Lock()
        self.sessions = {}
        settings = STATE / "options.json"
        self.options = (
            validate_options(json.loads(settings.read_bytes()))
            if settings.exists()
            else DEFAULT_OPTIONS.copy()
        )
        self.status = {}
        self.events = collections.deque(maxlen=100)
        self.attempts = collections.deque()
        self.samples = collections.deque(maxlen=45)
        self.previous = None
        self.metrics = {}
        self.started = clock()

    async def migrate_accounts(self):
        for name, p in list(self.profiles.items()):
            if p.get("account") and not p.get("username"):
                try:
                    saved = (await credential(name))["username"]
                    if not isinstance(saved, str):
                        raise Refused("Invalid saved account name.")
                    username = normalize(saved)
                    if digest(username) == p["account"]:
                        p["username"] = username
                        self.save()
                except (OSError, ValueError, KeyError, TypeError, Refused):
                    self.log(name, "Saved account name unavailable; check credentials")

    def save(self):
        write_private(STATE / "profiles.json", json.dumps(self.profiles).encode())

    def log(self, name, action):
        self.events.appendleft({"profile": name, "text": action, "time": int(clock())})
        logger.info("%s %s", name, action)

    @staticmethod
    def updating(name):
        # A bounded, process-owned deployment lock lets the web UI stay up
        # across an intentional worker logout. A crash releases it immediately.
        try:
            with (RUNTIME / f"cypher-handoff-{name}").open("rb") as marker:
                fcntl.flock(marker, fcntl.LOCK_SH | fcntl.LOCK_NB)
        except BlockingIOError:
            return True
        except FileNotFoundError:
            pass
        return False

    async def inspect(self, name):
        try:
            s = await command(name, "status")
        except (OSError, ValueError, Refused):
            s = {"phase": "offline"}
        self.status[name] = s
        return s

    def pause(self, name, reason):
        p = self.profiles[name]
        p.pop("resume", None)
        p.update(desired=False, issue=reason, retry=0, failures=0)
        self.log(name, reason)
        self.save()

    def retry(self, name):
        p = self.profiles[name]
        failures = p.get("failures", 0) + 1
        if failures > self.options["retries"]:
            self.pause(
                name,
                "Automatic login paused at the configured retry limit. Check the account and network.",
            )
            return
        delay = min(600, 15 * 2 ** (failures - 1)) + secrets.randbelow(6)
        p.update(failures=failures, retry=clock() + delay)
        self.save()
        self.log(name, f"Retry scheduled in {delay} seconds")

    async def reconcile(self, name):
        if name not in self.profiles or self.locks[name].locked():
            return
        async with self.locks[name]:
            p = self.profiles[name]
            if self.updating(name):
                self.status[name] = {"phase": "restarting"}
                return
            old = self.status.get(name, {}).get("phase")
            s = await self.inspect(name)
            phase = s["phase"]
            if self.updating(name):
                return
            if old != phase:
                self.log(name, phase.replace("_", " ").capitalize())
            if not (p.get("desired") or p.get("resume")) or not p.get("account"):
                return
            if phase in BLOCK:
                self.pause(
                    name,
                    {
                        "credentials_required": "Update the saved password.",
                        "viewer_action_required": "Complete required notices in the desktop viewer.",
                        "already_online": "Account may already be online. Check before retrying.",
                        "mfa_required": "A new MFA code is required.",
                        "disconnected": "Grid ended the session. Manual login required.",
                    }[phase],
                )
                return
            if phase == "in_world":
                if digest(normalize(s["avatar"])) != p["account"]:
                    self.pause(
                        name, "Different account active. Automatic login paused."
                    )
                    return
                if p.pop("resume", False):
                    self.save()
                if p.get("confirmed") != s["instance"]:
                    receipt = (
                        await command(
                            name, "authorization", {"instance": s["instance"]}
                        )
                    ).get("value")
                    if receipt:
                        data = await credential(name)
                        if receipt != data.get("authorization"):
                            data.update(
                                authorization=receipt, expires=clock() + 30 * 86400
                            )
                            await credential(name, data)
                    p.update(confirmed=s["instance"], failures=0, retry=0, issue="")
                    self.save()
                return
            if phase in BUSY or phase == "demo":
                return
            if phase == "idle" and p.get("last") == s.get("instance") and p.get("last"):
                self.pause(name, "Logged out. Automatic login is off.")
                return
            if p.get("retry", 0) > clock():
                return
            if phase == "offline":
                try:
                    await unit(name, "start")
                except (OSError, Refused):
                    self.retry(name)
                return
            if phase in {"login_failed", "connection_lost"} and not p.get("retry"):
                self.retry(name)
                return
            await self.login(name, p, s)

    async def login(self, name, p, s, mfa=""):
        data = await credential(name)
        if digest(normalize(data["username"])) != p["account"]:
            raise Refused("Credential does not match profile.")
        auth = (
            data.get("authorization", "")
            if 0 < data.get("expires", 0) - clock() <= 30 * 86400 and not mfa
            else ""
        )
        await command(
            name,
            "login",
            {
                "username": data["username"],
                "password": data["hash"],
                "authorization": auth,
                "mfa": mfa,
                "instance": s["instance"],
            },
        )
        fresh = await self.inspect(name)
        p.update(last=fresh.get("instance"), retry=0, issue="")
        if not p.get("resume"):
            p["desired"] = True
        self.save()
        self.log(name, "Login requested")

    async def monitor(self, name):
        try:
            await self.reconcile(name)
        except Exception as e:  # noqa: BLE001 - isolate failures without logging sensitive request data
            logger.error("Profile %s: %s", name, type(e).__name__)
            if name in self.profiles:
                self.pause(
                    name,
                    "Login needs attention. Check the worker and saved credentials.",
                )

    async def promote(self, name, p, s):
        if s.get("desktop"):
            return {}
        if s.get("phase") not in ("in_world", "demo"):
            raise Refused("Connect the account before enabling the full viewport.")
        if not s.get("demo"):
            if not p.get("account"):
                raise Refused("Save the account login before enabling the full viewport.")
            data = await credential(name)
            if digest(normalize(data["username"])) != p["account"] or digest(normalize(s["avatar"])) != p["account"]:
                raise Refused("The saved account does not match the connected avatar.")
        async with self.promoting:
            fresh = await self.inspect(name)
            if fresh.get("instance") != s.get("instance") or fresh.get("phase") != s.get("phase"):
                raise Refused("Session changed while waiting for the full viewport. Try again.")
            self.sample()
            if self.metrics["free"] < self.options["reserve"] + max(2048, self.options["memory"]):
                raise Refused("Insufficient available memory for another full viewport.")
            if self.metrics["cpu"] > 100 - self.options["cpu"]:
                raise Refused("Host CPU is busy. Try enabling the full viewport again shortly.")
            if not p.get("desired") and not s.get("demo"):
                p["resume"] = True
            p.update(last=None, retry=0, failures=0, issue="")
            self.save()
            self.status[name] = {"phase": "restarting"}
            try:
                await execute(
                    "systemctl",
                    "--user",
                    "start",
                    "cypher-promote@" + name + ".service",
                    timeout=440,
                )
                fresh = await self.inspect(name)
                if not fresh.get("desktop"):
                    raise Refused("The full viewer did not start.")
            except (OSError, Refused, TimeoutError):
                self.log(name, "Full viewport could not start; check host configuration and resources")
                raise Refused("Full viewport startup failed. The account will reconnect when available.") from None
            self.log(name, "Full viewport enabled")
            return {}

    async def action(self, name, op, a):
        if op == "add_account":
            async with self.enrolling:
                if name is not None:
                    raise Refused("An account identifier is assigned automatically.")
                name = "account-" + secrets.token_hex(10)
                if name in self.profiles:
                    raise Refused("Try adding the account again.")
                await unit(name, "start")
                self.profiles[name] = {"desired": False}
                self.save()
                return {"name": name}
        if not isinstance(name, str) or not NAME.fullmatch(name):
            raise Refused("Use 1 to 32 lowercase letters, digits or hyphens.")
        # Keep each ordered input channel independent from background
        # inventory/panel requests. The desktop rechecks the instance, phase
        # and restrictions on its own thread before any dispatch.
        lane = (
            op
            if op in ("motion", "audio", "camera")
            and self.status.get(name, {}).get("desktop")
            else None
        )
        lock = self.interactive[name, lane] if lane else self.locks[name]
        async with lock:
            if self.updating(name):
                raise Refused("Viewer restarting. Try again shortly.")
            if op == "create":
                if name in self.profiles:
                    raise Refused("Profile already exists.")
                await unit(name, "start")
                self.profiles[name] = {"desired": False}
                self.save()
                self.log(name, "Profile added")
                return {}
            if name not in self.profiles:
                raise Refused("Unknown profile.")
            p = self.profiles[name]
            # A status round trip costs a viewer tick for every mouse
            # sample or inventory page. Hosted::turn and Worker::call
            # validate the instance again before dispatch.
            s = self.status.get(name, {})
            if not (
                (
                    op
                    in {
                        "inventory",
                        "panel",
                        "audio",
                        "motion",
                        "scene",
                        "chat",
                        "messages",
                        "people",
                    }
                    or (op == "camera" and s.get("camera_input"))
                )
                and s.get("instance")
                and s["instance"] == a.get("instance")
            ):
                s = await self.inspect(name)
            instance = s.get("instance")
            if a.get("instance") != instance:
                raise Refused("Session changed. Refresh before retrying.")
            if op == "enable_full_viewport":
                return await self.promote(name, p, s)
            if op == "routes":
                if not instance or s.get("phase") not in ("in_world", "demo"):
                    raise Refused("Connect an avatar before using host copies.")
                owner = await command(name, "route_owner", {"instance": instance})
                return await asyncio.to_thread(saved_routes, name, owner, a)
            if op in ALLOWED:
                # Native ui/chat.rs redirects numeric IM prefixes to a
                # channel. Keep the recipient explicit on the remote client.
                if op == "im" and re.match(r"\s*/(?:-?[0-9]|/)", a.get("message", "")):
                    raise Refused(
                        "Use Nearby chat for channel commands. No message was sent."
                    )
                args = {"instance": instance}
                for key in (
                    "message",
                    "to",
                    "ms",
                    "degrees",
                    "points",
                    "cross_regions",
                    "target",
                    "action",
                    "value",
                    "index",
                    "query",
                    "center",
                    "region",
                    "position",
                    "folder",
                    "offset",
                    "refresh",
                    "category",
                    "radius",
                    "filter",
                    "enabled",
                    "input",
                    "tap",
                    "shifted",
                    "changes",
                    "preset",
                ):
                    if key in a:
                        args[key] = a[key]
                value = await command(name, op, args)
                if op not in {
                    "graphics",
                    "avatar",
                    "calculate",
                    "panel",
                    "items",
                    "motion",
                    "ground",
                    "audio",
                    "build",
                    "director",
                    "notifications",
                    "viewer",
                    "social",
                    "places",
                    "camera",
                    "people",
                    "chat",
                    "folders",
                    "messages",
                    "scene",
                    "search",
                    "area",
                    "experiences",
                    "map",
                    "inventory",
                }:
                    self.log(
                        name,
                        {
                            "walk": "Walk queued",
                            "route": "Waypoint walk started",
                            "jump": "Jump queued",
                            "crouch": "Crouch queued",
                            "seat": "Seat requested",
                            "touch": "Touch queued",
                            "teleport": "Teleport requested",
                            "home": "Return home requested",
                            "sit": "Sit requested",
                            "stand": "Stand requested",
                            "fly": "Flight change requested",
                            "say": "Nearby message queued",
                            "im": "IM queued",
                            "stop": "Movement stopped",
                        }[op],
                    )
                return value
            if op == "logout":
                self.pause(name, "Automatic login disabled")
                if s["phase"] in BUSY:
                    await command(name, "logout", {"instance": instance})
            elif op == "restart":
                await unit(name, "restart")
                self.log(name, "Worker restarted")
            elif op == "start":
                await unit(name, "start")
                self.log(name, "Worker started")
            elif op == "forget":
                if s["phase"] in BUSY:
                    raise Refused("Log out before forgetting the account.")
                self.pause(name, "Automatic login disabled")
                (STATE / (name + ".cred")).unlink(missing_ok=True)
                self.profiles[name] = {"desired": False}
                self.save()
                self.log(name, "Account forgotten")
            elif op == "remove":
                if name == "main" or p.get("account") or s["phase"] in BUSY:
                    raise Refused("Only empty secondary profiles can be removed.")
                await unit(name, "stop")
                del self.profiles[name]
                self.status.pop(name, None)
                self.save()
                self.log(name, "Profile removed")
            elif op in {"enroll", "login"}:
                if not instance or s.get("demo") or s["phase"] in BUSY:
                    raise Refused("Start an idle worker first.")
                mfa = a.get("mfa", "")
                if not isinstance(mfa, str) or len(mfa) > 32:
                    raise Refused("Invalid MFA code.")
                async with self.enrolling:
                    if op == "enroll":
                        username = a.get("username", "")
                        password = a.get("password", "")
                        if (
                            not isinstance(username, str)
                            or not isinstance(password, str)
                            or not 1 <= len(password) <= 512
                        ):
                            raise Refused("Enter a username and password.")
                        account = digest(normalize(username))
                        if any(
                            x != name and y.get("account") == account
                            for x, y in self.profiles.items()
                        ):
                            raise Refused("This account belongs to another profile.")
                        prepared = await command(
                            name,
                            "prepare",
                            {"password": password, "instance": instance},
                        )
                        p.update(desired=False)
                        self.save()
                        await credential(
                            name,
                            {"username": username.strip(), "hash": prepared["hash"]},
                        )
                        p.clear()
                        p.update(account=account, username=normalize(username), desired=False)
                        self.save()
                    if not p.get("account"):
                        raise Refused("Save an account first.")
                    p.update(failures=0)
                    await self.login(name, p, s, mfa)
            else:
                raise Refused("Unknown command.")
            if name in self.profiles:
                await self.inspect(name)
            return {}

    def sample(self):
        counts = list(
            map(int, Path("/proc/stat").read_text().splitlines()[0].split()[1:9])
        )
        total = sum(counts)
        idle = sum(counts[3:5])
        mem = {
            k.rstrip(":"): int(v)
            for k, v, *_ in (
                l.split() for l in Path("/proc/meminfo").read_text().splitlines()
            )
        }
        available = mem["MemAvailable"] / 1024
        size = mem["MemTotal"] / 1024
        rx = tx = 0
        for line in Path("/proc/net/dev").read_text().splitlines()[2:]:
            dev, values = line.split(":")
            if dev.strip() == "lo":
                continue
            fields = values.split()
            rx += int(fields[0])
            tx += int(fields[8])
        now = time.monotonic()
        cpu = down = up = 0
        if self.previous:
            t, i, r, w, when = self.previous
            cpu = round(max(0, 100 - 100 * (idle - i) / max(1, total - t)), 1)
            down = max(0, round((rx - r) / 1024 / (now - when), 1))
            up = max(0, round((tx - w) / 1024 / (now - when), 1))
        self.previous = total, idle, rx, tx, now
        cores = os.cpu_count() or 1
        # Initial planning budget only. Neither this estimate nor load limits enrollment.
        extra = max(
            0,
            int(
                min(
                    (available - self.options["reserve"]) / self.options["memory"],
                    cores * ((100 - self.options["cpu"] - cpu) / 100) / 0.25,
                )
            ),
        )
        self.metrics = {
            "cpu": cpu,
            "cores": cores,
            "free": round(available),
            "total": round(size),
            "rx": down,
            "tx": up,
            "extra": extra,
            "uptime": int(float(Path("/proc/uptime").read_text().split()[0])),
        }
        self.samples.append(cpu)

    async def run(self):
        await self.migrate_accounts()
        while True:
            try:
                self.sample()
                await asyncio.gather(
                    *(self.monitor(name) for name in list(self.profiles))
                )
            except Exception as e:  # noqa: BLE001 - isolate failures without logging sensitive request data
                logger.error("Monitor: %s", type(e).__name__)
            await asyncio.sleep(2)

    def state(self):
        profiles = []
        for name, p in self.profiles.items():
            s = self.status.get(name, {"phase": "offline"})
            profiles.append(
                {
                    "name": name,
                    "saved": bool(p.get("account")),
                    "username": p.get("username", ""),
                    "desired": p["desired"],
                    "issue": p.get("issue", ""),
                    "retry": max(0, round(p.get("retry", 0) - clock())),
                    "status": s,
                }
            )
        return {
            "profiles": profiles,
            "options": self.options,
            "events": list(self.events),
            "metrics": self.metrics,
            "samples": list(self.samples),
        }

    def issue(self, identity=None):
        now = clock()
        self.sessions = {k: v for k, v in self.sessions.items() if v[0] > now}
        token = secrets.token_urlsafe(32)
        self.sessions[digest(token)] = (now + 43200, identity)
        return {"token": token}

    def pair(self, code):
        now = clock()
        while self.attempts and now - self.attempts[0] > 60:
            self.attempts.popleft()
        if len(self.attempts) >= 6:
            raise Refused("Too many attempts. Try again in a minute.")
        self.attempts.append(now)
        path = STATE / "pair"
        if isinstance(code, str) and path.exists():
            expected, expires = json.loads(path.read_bytes())
            if 0 < expires - now <= 600 and secrets.compare_digest(
                expected, digest(code.strip().replace("-", "").lower())
            ):
                path.unlink()
                self.attempts.clear()
                return self.issue()
        raise Refused("Invalid or expired code. Generate a new code on the server.")


async def proxy_is_root(peer, local):
    # Serve strips and replaces identity headers. Any ordinary local account
    # can connect to loopback directly, so verify the reverse socket's UID too.
    if not peer or not local or peer[0] != "127.0.0.1" or local[0] != "127.0.0.1":
        return False
    client = f"0100007F:{peer[1]:04X}"
    backend = f"0100007F:{local[1]:04X}"
    # A hardened systemd user unit maps every other UID to nobody. Have
    # the user's service manager run a short, unprivileged read-only check
    # in the host UID namespace. Never accept the unmapped UID as root.
    try:
        result = await execute(
            "systemd-run",
            "--expand-environment=no",
            "--user",
            "--quiet",
            "--wait",
            "--pipe",
            "--property=NoNewPrivileges=yes",
            "/usr/bin/awk",
            "-v",
            "client=" + client,
            "-v",
            "backend=" + backend,
            '$2 == client && $3 == backend && $4 == "01" && $8 == "0" {print "trusted"; exit}',
            "/proc/net/tcp",
            timeout=5,
        )
    except (OSError, Refused):
        return False
    return result.strip() == b"trusted"


def serve_identity(request):
    logins = request.headers.getall("Tailscale-User-Login", [])
    if len(logins) != 1 or not logins[0].strip() or not ORIGIN.startswith("https://"):
        return None
    try:
        owner = (STATE / "tailscale-owner").read_text().strip()
    except OSError:
        return None
    identity = digest(logins[0].strip().lower())
    if re.fullmatch("[a-f0-9]{64}", owner) and secrets.compare_digest(identity, owner):
        return identity
    return None


async def viewport_frame(body, fleet):
    name = body.get("name")
    if (
        not isinstance(name, str)
        or not NAME.fullmatch(name)
        or name not in fleet.profiles
    ):
        raise Refused("Unknown profile.")
    state = fleet.status.get(name, {})
    instance = state.get("instance")
    if (
        not instance
        or instance != body.get("instance")
        or state.get("phase") not in {"in_world", "demo"}
    ):
        raise Refused("Avatar session changed.")
    for field, lo, hi in (
        ("yaw", -10000, 10000),
        ("pitch", 0, 1.58),
        ("distance", 3, 75),
    ):
        v = body.get(field)
        if type(v) not in (float, int) or not lo <= v <= hi:
            raise Refused("Invalid camera.")
    sizes = {
        "low": (640, 360, 480),
        "medium": (960, 540, 640),
        "high": (1280, 720, 768),
        "fullhd": (1920, 1080, 1024),
    }
    w, h, s = sizes.get(str(body.get("quality")), sizes["medium"])
    payload = {k: body[k] for k in ("instance", "yaw", "pitch", "distance")}
    # Burst pacing and GPU readback are independent. Low-latency direct
    # capture wins on a saturated card. Only opt in to prefetch on request.
    if body.get("buffered") is True and "streamFps" in body:
        payload["streamFps"] = body["streamFps"]
    if "displayHeight" in body:
        height = body["displayHeight"]
        if type(height) is not int or not 1 <= height <= 16384:
            raise Refused("Invalid display height.")
        payload["displayHeight"] = height
    payload.update(
        size=[s, s] if body.get("square") is True else [w, h],
        h264=body.get("h264") is True,
    )
    socket = RUNTIME / ("cypher-viewport-" + name) / "frames.sock"
    waiting = web.Response(status=202)
    try:
        reader, writer = await asyncio.open_unix_connection(str(socket))
    except (FileNotFoundError, ConnectionRefusedError):
        await execute(
            "systemctl", "--user", "start", "cypher-viewport@" + name + ".service"
        )
        return waiting
    try:
        writer.write(json.dumps(payload).encode() + b"\n")
        await writer.drain()
        async with asyncio.timeout(5):
            packet = bytearray()
            while chunk := await reader.read(65536):
                packet.extend(chunk)
                if len(packet) > 5000000:
                    raise Refused("Unexpected frame size.")
    except TimeoutError:
        return waiting
    finally:
        writer.close()
    if packet == b"B":
        return waiting
    headers = {}
    if packet[:1] == b"C":
        # Private desktop frames include camera rays, never grid object IDs.
        camera, marker, packet = packet[1:].partition(b"\n")
        if not marker or len(camera) > 512:
            raise Refused("Invalid camera frame.")
        headers["X-Cypher-Camera"] = json.dumps(json.loads(camera), allow_nan=False)
    if len(packet) < 16 or packet[:1] not in (b"J", b"H"):
        raise Refused(
            "Renderer unavailable. Check the host GPU or choose This device in Preferences."
        )
    if fleet.status.get(name, {}).get("instance") != instance:
        raise Refused("Avatar session changed.")
    return web.Response(
        body=bytes(packet[1:]),
        headers=headers,
        content_type="video/h264" if packet[0] == 72 else "image/jpeg",
    )


async def viewport_stream(request, body, fleet):
    """Short, paced bursts keep the GPU drawing across HTTPS round trips.
    Every packet is independently decodable and carries its own camera.
    Never queue a second capture while the previous write is backpressured.
    """
    fps = body["streamFps"]
    if type(fps) is not int or not 1 <= fps <= 60:
        raise Refused("Invalid frame rate.")
    key = request[SESSION_KEY]
    name, instance = body.get("name"), body.get("instance")
    first = await viewport_frame(body, fleet)
    if first.status != 200 or "X-Cypher-Camera" not in first.headers:
        return first
    response = web.StreamResponse(
        headers={
            "Content-Type": "application/x-cypher-frames",
            "Cache-Control": "no-store",
            "X-Content-Type-Options": "nosniff",
            "X-Frame-Options": "DENY",
            "X-Accel-Buffering": "no",
        }
    )

    def valid():
        transport = request.transport
        return (
            transport is not None
            and not transport.is_closing()
            and fleet.sessions.get(key, (0,))[0] > clock()
            and fleet.status.get(name, {}).get("instance") == instance
            and fleet.status.get(name, {}).get("phase") in {"in_world", "demo"}
        )

    if not valid():
        raise web.HTTPUnauthorized()
    packet = first
    await response.prepare(request)
    deadline = time.monotonic() + 2
    try:
        for index in range(2 * fps):
            began = time.monotonic()
            if not valid() or began >= deadline:
                break
            if index:
                packet = await viewport_frame(body, fleet)
                if packet.status != 200 or not valid():
                    break
            camera = packet.headers.get("X-Cypher-Camera", "").encode("ascii")
            payload = packet.body
            if not camera or len(camera) > 512 or not payload:
                break
            # Big endian: video bytes, camera JSON bytes, codec, JSON, video.
            header = len(payload).to_bytes(4, "big") + len(camera).to_bytes(2, "big")
            tag = b"H" if packet.content_type == "video/h264" else b"J"
            async with asyncio.timeout(2):
                await response.write(header + tag + camera + payload)
            wait = began + 1 / fps - time.monotonic()
            if wait > 0 and index + 1 < 2 * fps:
                await asyncio.sleep(wait)
    except (ConnectionError, TimeoutError, Refused, OSError, ValueError):
        # Client may have resized, switched profiles or hidden the viewport.
        # Never write an error page into the middle of binary frame data.
        pass
    return response


def application(fleet):
    @web.middleware
    async def guard(request, handler):
        try:
            origin = request.headers.get("Origin")
            if (origin and origin != ORIGIN) or (
                request.method == "POST"
                and (origin != ORIGIN or request.content_type != "application/json")
            ):
                raise web.HTTPForbidden()
            if request.path.startswith("/api/") and request.path not in (
                "/api/access",
                "/api/pair",
                "/api/tailscale",
            ):
                auth = request.headers.get("Authorization", "")
                key = digest(auth.removeprefix("Bearer "))
                expires, identity = fleet.sessions.get(key, (0, None))
                if (
                    not auth.startswith("Bearer ")
                    or expires <= clock()
                    or (identity and serve_identity(request) != identity)
                ):
                    raise web.HTTPUnauthorized()
                request[SESSION_KEY] = key
            response = await handler(request)
        except web.HTTPException as e:
            response = web.json_response({"error": e.reason}, status=e.status)
        except Refused as e:
            response = web.json_response({"error": str(e)}, status=400)
        except (ValueError, TypeError):
            response = web.json_response({"error": "Invalid request."}, status=400)
        except Exception as e:  # noqa: BLE001 - isolate failures without logging sensitive request data
            logger.error("Request failed: %s", type(e).__name__)
            response = web.json_response(
                {"error": "Worker unavailable. Check its status before retrying."},
                status=503,
            )
        if response.prepared:
            return response
        response.headers.update(
            {
                "Cache-Control": "no-store",
                "X-Content-Type-Options": "nosniff",
                "Referrer-Policy": "no-referrer",
                "X-Frame-Options": "DENY",
                "Content-Security-Policy": "default-src 'self'; img-src 'self' blob:; media-src 'self' blob:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'; object-src 'none'",
            }
        )
        return response

    async def api(request):
        if request.path == "/api/access":
            return web.json_response(
                {
                    "tailscale": (STATE / "tailscale-owner").is_file()
                    and ORIGIN.startswith("https://")
                }
            )
        if request.path == "/api/state":
            return web.json_response(fleet.state())
        body = await request.json()
        if not isinstance(body, dict):
            raise web.HTTPBadRequest()
        if request.path == "/api/pair":
            result = fleet.pair(body.get("code"))
        elif request.path == "/api/tailscale":
            identity = serve_identity(request)
            sock = request.transport
            if (
                not identity
                or sock is None
                or not await proxy_is_root(
                    sock.get_extra_info("peername"),
                    sock.get_extra_info("sockname"),
                )
            ):
                raise Refused(
                    "This device did not identify the authorised Tailscale account. Check your Tailscale connection or use a recovery code."
                )
            result = fleet.issue(identity)
        elif request.path == "/api/frame":
            if "streamFps" in body:
                return await viewport_stream(request, body, fleet)
            return await viewport_frame(body, fleet)
        elif request.path == "/api/maptile":
            return await maptiles.tile(body, fleet, request.app)
        elif request.path == "/api/settings":
            options = validate_options(body)
            write_private(STATE / "options.json", json.dumps(options).encode())
            fleet.options = options
            result = {}
        elif request.path == "/api/logout":
            fleet.sessions.pop(request[SESSION_KEY], None)
            result = {}
        else:
            result = await fleet.action(body.get("name"), body.get("op"), body)
        return web.json_response(result)

    async def file(request):
        return web.FileResponse(ROOT / (request.path.strip("/") or "index.html"))

    async def lifecycle(app):
        task = asyncio.create_task(fleet.run())
        yield
        task.cancel()
        await asyncio.gather(task, return_exceptions=True)

    app = web.Application(middlewares=[guard], client_max_size=16384)
    app.cleanup_ctx.append(lifecycle)
    app.cleanup_ctx.append(maptiles.lifecycle)
    for path in (
        "/",
        "/panels.js",
        "/panels.css",
        "/toolbar.js",
        "/toolbar.css",
        "/places.js",
        "/places.css",
        "/social.js",
        "/social.css",
        "/notifications.js",
        "/notifications.css",
        "/viewer-actions.js",
        "/viewer-actions.css",
        "/build-tools.js",
        "/build-tools.css",
        "/director.js",
        "/director.css",
        "/audio.js",
        "/audio.css",
        "/ground.js",
        "/app.js",
        "/viewport.js",
        "/stream.js",
        "/graphics.js",
        "/floaters.js",
        "/floaters.css",
        "/prefs-pointer.js",
        "/prefs.js",
        "/prefs-input.js",
        "/avatar.js",
        "/avatar.css",
        "/prefs.css",
        "/pathing.js",
        "/pathing.css",
        "/camera-tools.js",
        "/people.js",
        "/people.css",
        "/globe.js",
        "/sectors.js",
        "/sectors.json",
        "/stars.bin",
        "/milky_way.bin",
        "/LICENSE-TYCHO2.md",
        "/nearby.js",
        "/nearby.css",
        "/conversations.js",
        "/conversations.css",
        "/controller.js",
        "/controller.css",
        "/style.css",
        "/cypher-animation.frames",
        "/cypher-icon.png",
        "/cypher-rain-atlas.png",
    ):
        app.router.add_get(path, file)
    app.router.add_get("/api/access", api)
    app.router.add_get("/api/state", api)
    for op in ("pair", "tailscale", "logout", "action", "settings", "maptile", "frame"):
        app.router.add_post("/api/" + op, api)
    return app


if __name__ == "__main__":
    os.umask(0o077)
    STATE.mkdir(mode=0o700, parents=True, exist_ok=True)
    if sys.argv[1:] == ["code"]:
        pairing()
    else:
        logging.basicConfig(level=logging.INFO, format="%(message)s")
        web.run_app(application(Fleet()), host="127.0.0.1", port=8794, access_log=None)
