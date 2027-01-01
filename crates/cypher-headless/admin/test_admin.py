"""Linux integration tests. Synthetic worker, fresh state, real systemd credentials."""

import asyncio
import os
import subprocess
import fcntl
import json
import secrets
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import server
from aiohttp.test_utils import TestClient, TestServer


class PromotionScript(unittest.TestCase):
    def test_transaction_restores_worker_when_full_start_fails(self):
        helper = Path(__file__).resolve().parents[1] / "deploy/cypher-promote-viewer"
        with tempfile.TemporaryDirectory() as folder:
            home = Path(folder)
            binary = home / ".local/bin"
            binary.mkdir(parents=True)
            path = home / "commands"
            path.mkdir()
            templates = home / ".local/share/cypher-admin"
            templates.mkdir(parents=True)
            for name in ("desktop.conf", "assistant.conf"):
                (templates / name).write_text("[Service]\n")
            for name in ("cypher-desktop", "cypher-start-desktop", "cypher-mcp", "cypher-host-mcp", "cypher-headless"):
                script = binary / name
                script.write_text("#!/bin/sh\nexit 0\n")
                script.chmod(0o700)
            (path / "sleep").write_text("#!/bin/sh\nexit 0\n")
            (path / "systemctl").write_text(
                '#!/bin/sh\nprintf "%s\\n" "$*" >> "$HOME/calls"\n'
                'if [ "$2" = start ] && [ "${FAIL_START:-0}" = 1 ]; then exit 1; fi\n'
            )
            for script in path.iterdir():
                script.chmod(0o700)
            env = dict(os.environ, HOME=folder, XDG_RUNTIME_DIR=folder,
                       PATH=str(path) + ":" + os.environ["PATH"], FAIL_START="1")
            result = subprocess.run(["sh", str(helper), "qa-account"], env=env, check=False)
            drop = home / ".config/systemd/user/cypher@qa-account.service.d"
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse((drop / "desktop.conf").exists())
            self.assertFalse((drop / "assistant.conf").exists())
            self.assertIn("--user restart cypher@qa-account.service", (home / "calls").read_text())
            env["FAIL_START"] = "0"
            result = subprocess.run(["sh", str(helper), "qa-account"], env=env, check=False)
            self.assertEqual(result.returncode, 0)
            self.assertTrue((drop / "desktop.conf").is_file())
            self.assertTrue((drop / "assistant.conf").is_file())


class Supervisor(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.enterContext(patch.object(server, "STATE", Path(directory.name)))
        self.worker = {"phase": "idle", "instance": "initial"}
        self.calls = []
        self.receipt = secrets.token_hex()
        self.secret = secrets.token_hex()
        self.login_hash = secrets.token_hex()
        self.enterContext(patch.object(server, "command", self.command))
        self.fleet = server.Fleet()

    async def command(self, name, op, args=None):
        self.calls.append((op, args))
        if op == "status":
            return self.worker.copy()
        self.assertEqual(args["instance"], self.worker["instance"])
        if op == "prepare":
            self.assertTrue(args["password"] == self.secret)
            return {"hash": self.login_hash}
        if op == "login":
            self.assertTrue(args["password"] == self.login_hash)
            self.worker.update(phase="logging_in", instance=secrets.token_hex())
            return {}
        if op == "authorization":
            return {"value": self.receipt}
        if op == "logout":
            self.worker.update(phase="idle")
            return {}
        self.fail("Unexpected worker operation")

    async def enroll(self):
        await self.fleet.action(
            "main",
            "enroll",
            {"instance": "initial", "username": "Example", "password": self.secret},
        )

    async def test_account_name_migration_and_generated_id(self):
        old = {"account": server.digest("example resident"), "desired": False}
        self.fleet.profiles["main"] = old.copy()
        self.fleet.save()
        async def cred(name):
            return {"username": "Example"}
        async def unit(name, op):
            self.assertEqual(op, "start")
        self.enterContext(patch.object(server, "credential", cred))
        self.enterContext(patch.object(server, "unit", unit))
        await self.fleet.migrate_accounts()
        self.assertEqual(self.fleet.state()["profiles"][0]["username"], "example resident")
        self.assertEqual(server.Fleet().profiles["main"]["account"], old["account"])
        result = await self.fleet.action(None, "add_account", {})
        self.assertRegex(result["name"], r"^account-[a-f0-9]{20}$")
        self.assertIn(result["name"], server.Fleet().profiles)

    async def test_promotion_uses_one_account_and_preserves_auto_login(self):
        self.worker.update(phase="in_world", avatar="Example Resident")
        p = self.fleet.profiles["main"]
        p.update(account=server.digest("example resident"), desired=False)
        self.fleet.profiles["other"] = {"desired": True}
        async def cred(name, data=None):
            self.assertEqual(name, "main")
            return {"username": "Example", "hash": self.login_hash}
        def sample():
            self.fleet.metrics = {"free": 9000, "cpu": 10}
        async def execute(*args, **kwargs):
            self.assertEqual(args, ("systemctl", "--user", "start", "cypher-promote@main.service"))
            self.worker.update(phase="idle", instance="new", desktop=True)
        self.enterContext(patch.object(server, "credential", cred))
        self.enterContext(patch.object(server, "execute", execute))
        self.enterContext(patch.object(self.fleet, "sample", sample))
        await self.fleet.action("main", "enable_full_viewport", {"instance": "initial"})
        self.assertTrue(self.fleet.status["main"]["desktop"])
        self.assertTrue(p["resume"])
        self.assertFalse(p["desired"])
        self.assertEqual(self.fleet.profiles["other"], {"desired": True})
        self.assertTrue(server.Fleet().profiles["main"]["resume"])
        await self.fleet.reconcile("main")
        self.assertEqual(self.worker["phase"], "logging_in")
        self.assertFalse(p["desired"])
        self.worker.update(phase="in_world", avatar="Example Resident")
        await self.fleet.reconcile("main")
        self.assertNotIn("resume", p)
        self.assertFalse(p["desired"])
        self.assertEqual(self.fleet.profiles["other"], {"desired": True})

    async def test_promotion_refuses_low_memory_before_restart(self):
        self.worker.update(phase="demo", demo=True)
        def sample():
            self.fleet.metrics = {"free": 100, "cpu": 10}
        self.enterContext(patch.object(self.fleet, "sample", sample))
        with self.assertRaisesRegex(server.Refused, "memory"):
            await self.fleet.action("main", "enable_full_viewport", {"instance": "initial"})
        self.assertEqual(self.worker["instance"], "initial")

    async def test_host_route_snapshots_are_private_and_never_execute(self):
        self.worker.update(phase="in_world")
        owner = "agni:example"

        async def viewer(name, op, args=None):
            if op == "route_owner":
                self.assertEqual(args, {"instance": "initial"})
                return owner
            return await self.command(name, op, args)

        self.enterContext(patch.object(server, "command", viewer))

        async def call(action, **changes):
            return await self.fleet.action(
                "main", "routes", {"action": action, "instance": "initial", **changes}
            )

        first = await call("list")
        self.assertEqual(first["routes"], [])
        route = {
            "name": "Home",
            "points": [
                {"region": "Demo", "position": [0, 255.99, 4096], "grid": [0, 65535]}
            ],
        }
        current = await call("save", route=route, revision=first["revision"])
        self.assertNotIn(owner, json.dumps(current))
        self.assertNotIn(owner, json.dumps(self.fleet.state()))
        self.assertEqual(current["routes"][0]["points"][0]["label"], "")
        self.fleet = server.Fleet()
        self.assertEqual(await call("list"), current)
        with self.assertRaisesRegex(server.Refused, "changed"):
            await call("delete", routeName="Home", revision=first["revision"])
        with self.assertRaisesRegex(server.Refused, "Session changed"):
            await call("list", instance="stale")

        self.fleet.profiles["alt"] = {"desired": False}
        other = await self.fleet.action(
            "alt", "routes", {"action": "list", "instance": "initial"}
        )
        self.assertEqual(other, first)
        owner = "agni:different"
        self.assertEqual(await call("list"), first)
        owner = "agni:example"
        replaced = await call(
            "save", route={**route, "name": "HOME"}, revision=current["revision"]
        )
        self.assertEqual(len(replaced["routes"]), 1)
        deleted = await call("delete", routeName="HOME", revision=replaced["revision"])
        self.assertEqual(deleted["routes"], [])
        self.assertTrue(all(op == "status" for op, _ in self.calls))

    async def test_host_route_validation(self):
        point = {"region": "Example", "position": [0, 2.25, 4096], "grid": [1, 2]}
        route = {"name": "Walk", "points": [point]}
        for change in (
            {"position": [False, 0, 1]},
            {"position": [256, 0, 20]},
            {"position": [1, 1, float("nan")]},
            {"position": [0, 0, 4097]},
            {"grid": [0, 65536]},
            {"grid": [False, 0]},
            {"grid": [0, 0, 0]},
            {"label": "a" * 49},
            {"region": " "},
            {"region": "a" * 65},
            {"region": "X\n"},
            {"label": None},
            {"op": "route"},
        ):
            with self.subTest(change=change), self.assertRaises(server.Refused):
                server.validate_route({**route, "points": [{**point, **change}]})
        for invalid in (
            None,
            {"name": ""},
            {"name": "a" * 65, "points": [point]},
            {**route, "points": [point] * 33},
            {**route, "autostart": True},
        ):
            with self.assertRaises(server.Refused):
                server.validate_route(invalid)
        with self.assertRaisesRegex(server.Refused, "Connect an avatar"):
            await self.fleet.action(
                "main", "routes", {"action": "list", "instance": "initial"}
            )

    async def test_im_does_not_expose_channel_commands(self):
        for text in ["/7private", " /-42 private", "// private", "/0 local"]:
            with self.assertRaisesRegex(server.Refused, "Nearby chat"):
                await self.fleet.action(
                    "main", "im", {"instance": "initial", "message": text}
                )
        self.assertFalse(any(op == "im" for op, _ in self.calls))

    async def test_camera_dispatch_is_one_tick_and_session_bound(self):
        self.worker.update(phase="in_world", camera_input=True)
        self.fleet.status["main"] = self.worker.copy()
        payload = {"instance": "initial", "input": [{"action": "state"}]}

        async def viewer(name, op, args=None):
            self.calls.append(op)
            if op == "status":
                return self.worker.copy()
            self.assertEqual(op, "camera")
            self.assertEqual(args, payload)
            if args["instance"] != self.worker["instance"]:
                raise server.Refused("worker changed")
            return {"mouselook": False}

        self.enterContext(patch.object(server, "command", viewer))
        await self.fleet.action("main", "camera", payload)
        self.assertEqual(self.calls, ["camera"])
        self.worker.update(instance="fresh")
        with self.assertRaisesRegex(server.Refused, "worker changed"):
            await self.fleet.action("main", "camera", payload)
        with self.assertRaisesRegex(server.Refused, "Session changed"):
            await self.fleet.action(
                "main", "camera", {**payload, "instance": "unrelated"}
            )
        self.assertEqual(self.calls, ["camera", "camera", "status"])

    async def test_motion_preserves_browser_press_interval(self):
        self.worker.update(phase="in_world", camera_input=True, desktop=True)
        self.fleet.status["main"] = self.worker
        press = dict(instance="initial", input=[0, 1, 0, 0], shifted=True, tap=["left", 121.5])
        with patch.object(server, "command", return_value={}) as command:
            await self.fleet.action("main", "motion", press)
            command.assert_awaited_once_with("main", "motion", press)

    async def test_input_does_not_wait_for_inventory(self):
        self.worker.update(phase="in_world", camera_input=True, desktop=True)
        self.fleet.status["main"] = self.worker
        waiting = asyncio.Event()
        unblock = asyncio.Event()

        async def viewer(name, op, args):
            self.assertEqual(args["instance"], "initial")
            if op == "inventory":
                waiting.set()
                await unblock.wait()
            return op

        with patch.object(server, "command", viewer):
            a = {"instance": "initial"}
            lookup = asyncio.create_task(self.fleet.action("main", "inventory", a))
            try:
                await asyncio.wait_for(waiting.wait(), 1)
                for op in ["camera", "audio", "motion"]:
                    res = await asyncio.wait_for(self.fleet.action("main", op, a), 1)
                    self.assertEqual(res, op)
                    self.assertFalse(lookup.done())
            finally:
                unblock.set()
                await lookup

    async def test_desktop_frame_matches_session(self):
        runtime = self.enterContext(patch.object(server, "RUNTIME", server.STATE))
        directory = runtime / "cypher-viewport-main"
        directory.mkdir()
        self.worker.update(phase="in_world")
        self.fleet.status["main"] = self.worker
        rays = [[1, 2, 3], [0, 1, 0], [1, 0, 0], [0, 0, 1]]
        video = b"example synthetic frame"
        received = []

        async def frame(reader, writer):
            received.append(json.loads(await reader.readline()))
            writer.write(b"C" + json.dumps(rays).encode() + b"\nH" + video)
            await writer.drain()
            writer.close()
            await writer.wait_closed()

        body = {
            "name": "main",
            "instance": "initial",
            "yaw": 0,
            "pitch": 0.25,
            "distance": 6,
            "quality": "high",
            "displayHeight": 810,
            "h264": True,
        }
        async with await asyncio.start_unix_server(frame, directory / "frames.sock"):
            result = await server.viewport_frame(body, self.fleet)
            self.assertEqual(result.content_type, "video/h264")
            self.assertEqual(result.body, video)
            self.assertEqual(json.loads(result.headers["X-Cypher-Camera"]), rays)
            self.assertEqual(received[0]["size"], [1280, 720])
            self.assertEqual(received[0]["displayHeight"], 810)
            for buffered in (False, True, "true"):
                await server.viewport_frame(
                    {**body, "streamFps": 30, "buffered": buffered}, self.fleet
                )
                self.assertEqual(
                    received[-1].get("streamFps"), 30 if buffered is True else None
                )
            for invalid in (0, 16385, 1.5, True):
                with self.assertRaises(server.Refused):
                    await server.viewport_frame(
                        {**body, "displayHeight": invalid}, self.fleet
                    )
            for square, size in ((False, [1920, 1080]), (True, [1024, 1024])):
                await server.viewport_frame(
                    {**body, "quality": "fullhd", "square": square}, self.fleet
                )
                self.assertEqual(received[-1]["size"], size)
            self.worker["instance"] = "next"
            with self.assertRaises(server.Refused):
                await server.viewport_frame(body, self.fleet)
            self.assertEqual(len(received), 6)

    async def test_stream_binds_each_frame_to_active_session_and_camera(self):
        self.worker.update(phase="in_world")
        self.fleet.status["main"] = self.worker
        payload = {"name": "main", "instance": "initial", "streamFps": 30}
        token = self.fleet.issue()["token"]
        headers = {"Origin": server.ORIGIN, "Authorization": "Bearer " + token}
        calls = []

        async def capture(body, fleet):
            idx = len(calls)
            calls.append(idx)
            if idx == 2:
                fleet.sessions.clear()
            return server.web.Response(
                content_type="video/h264" if idx == 0 else "image/jpeg",
                body=bytes([idx]) * 128,
                headers={"X-Cypher-Camera": json.dumps([[idx, 1, 2]] * 4)},
            )

        with patch.object(server, "viewport_frame", capture):
            async with TestClient(TestServer(server.application(self.fleet))) as client:
                for bad in [True, 0, -1, 61, "60"]:
                    result = await client.post(
                        "/api/frame",
                        headers=headers,
                        json={**payload, "streamFps": bad},
                    )
                    self.assertEqual(result.status, 400)
                self.assertEqual(calls, [])
                result = await client.post("/api/frame", headers=headers, json=payload)
                self.assertEqual(result.content_type, "application/x-cypher-frames")
                self.assertEqual(result.headers["Cache-Control"], "no-store")
                for i, tag in enumerate(b"HJ"):
                    header = await result.content.readexactly(7)
                    size = int.from_bytes(header[:4], "big")
                    info = int.from_bytes(header[4:6], "big")
                    self.assertEqual((size, header[-1]), (128, tag))
                    self.assertEqual(
                        json.loads(await result.content.readexactly(info)),
                        [[i, 1, 2]] * 4,
                    )
                    self.assertEqual(
                        await result.content.readexactly(size), bytes([i]) * 128
                    )
                self.assertEqual(await result.content.read(), b"")
                self.assertEqual(len(calls), 3)
                self.assertEqual(
                    (
                        await client.post("/api/frame", headers=headers, json=payload)
                    ).status,
                    401,
                )

    async def test_persistence(self):
        await self.enroll()
        self.worker.update(phase="mfa_required")
        await self.fleet.reconcile("main")
        self.assertFalse(self.fleet.profiles["main"]["desired"])
        otp = secrets.token_hex(4)
        await self.fleet.action(
            "main", "login", {"instance": self.worker["instance"], "mfa": otp}
        )
        self.worker.update(phase="in_world", avatar="Example Resident")
        await self.fleet.reconcile("main")
        encrypted = server.STATE / "main.cred"
        self.assertEqual(encrypted.stat().st_mode & 0o777, 0o600)
        stored = await server.credential("main")
        self.assertEqual(set(stored), {"username", "hash", "authorization", "expires"})
        for secret in [self.secret, self.login_hash, otp, self.receipt]:
            self.assertFalse(
                any(secret.encode() in f.read_bytes() for f in server.STATE.iterdir())
            )
            self.assertFalse(secret in json.dumps(self.fleet.state()))
        self.calls.clear()
        fleet = server.Fleet()
        await fleet.reconcile("main")
        self.assertEqual([op for op, _ in self.calls], ["status"])
        self.worker = {"phase": "idle", "instance": "after-reboot"}
        await fleet.reconcile("main")
        logins = [a for op, a in self.calls if op == "login"]
        self.assertEqual(len(logins), 1)
        self.assertTrue(logins[0]["authorization"] == self.receipt)
        self.assertFalse(logins[0]["mfa"])
        self.worker.update(phase="in_world", avatar="Example Resident")
        await fleet.reconcile("main")
        await fleet.action("main", "logout", {"instance": self.worker["instance"]})
        self.worker.update(instance="after-logout")
        fleet = server.Fleet()
        await fleet.reconcile("main")
        self.assertFalse(fleet.profiles["main"]["desired"])
        await fleet.action("main", "forget", {"instance": "after-logout"})
        self.assertFalse(encrypted.exists())

    async def test_handoff_preserves_login_and_status(self):
        self.enterContext(patch.object(server, "RUNTIME", server.STATE))
        await self.enroll()
        self.worker.update(phase="idle")
        with (server.RUNTIME / "cypher-handoff-main").open("wb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            await self.fleet.reconcile("main")
            self.assertEqual(self.fleet.status["main"]["phase"], "restarting")
            self.assertTrue(self.fleet.profiles["main"]["desired"])
            with self.assertRaises(server.Refused):
                await self.fleet.action("main", "logout", {})
        self.worker.update(instance="fresh")
        await self.fleet.reconcile("main")
        self.assertEqual(self.worker["phase"], "logging_in")

    async def test_reconnect_and_pause(self):
        await self.enroll()
        self.worker.update(phase="connection_lost")
        await self.fleet.reconcile("main")
        p = self.fleet.profiles["main"]
        self.assertGreater(p["retry"], server.clock())
        await self.fleet.reconcile("main")
        self.assertEqual(self.worker["phase"], "connection_lost")
        p["retry"] = 1
        await self.fleet.reconcile("main")
        self.assertEqual(self.worker["phase"], "logging_in")
        self.worker.update(phase="credentials_required")
        await self.fleet.reconcile("main")
        self.assertFalse(server.Fleet().profiles["main"]["desired"])
        with self.assertRaises(server.Refused):
            await self.fleet.action("main", "login", {"instance": "stale"})

    async def test_tailscale_identity(self):
        identity = "admin@example.invalid"
        origin = "https://example.invalid"
        self.enterContext(patch.object(server, "ORIGIN", origin))
        server.write_private(
            server.STATE / "tailscale-owner", server.digest(identity).encode()
        )
        async with TestClient(TestServer(server.application(self.fleet))) as client:

            async def signin(name):
                headers = {"Origin": origin}
                if name:
                    headers["Tailscale-User-Login"] = name
                return await client.post("/api/tailscale", headers=headers, json={})

            with patch.object(server, "proxy_is_root", return_value=False):
                self.assertEqual((await signin(identity)).status, 400)
            with patch.object(server, "proxy_is_root", return_value=True):
                self.assertEqual((await signin(None)).status, 400)
                self.assertEqual((await signin("other@example.invalid")).status, 400)
                response = await signin(identity)
                self.assertEqual(response.status, 200)
                headers = {
                    "Authorization": "Bearer " + (await response.json())["token"]
                }
                self.assertEqual(
                    (await client.get("/api/state", headers=headers)).status, 401
                )
                headers["Tailscale-User-Login"] = identity
                self.assertEqual(
                    (await client.get("/api/state", headers=headers)).status, 200
                )

    async def test_controller(self):
        self.worker.update(phase="demo")
        self.fleet.status["main"] = self.worker.copy()
        self.enterContext(patch.object(self.fleet, "sample"))
        actions = {
            "map": {"center": [1, 2], "query": "Example", "refresh": True},
            "route": {
                "points": [{"region": "Demo", "grid": [0, 0], "position": [8, 12, 25]}],
                "cross_regions": True,
            },
            "inventory": {
                "folder": "opaque",
                "changes": {
                    "action": "rename",
                    "token": "temporary",
                    "name": "Example",
                },
            },
            "teleport": {
                "center": [1, 2],
                "region": "Example",
                "position": [128, 128, 30],
            },
            "fly": {"enabled": True},
            "stand": {},
            "seat": {"target": "temporary"},
            "search": {"category": "places", "query": "fixture"},
            "area": {"radius": 32, "filter": "fixture"},
            "experiences": {"refresh": True},
            "sit": {},
            "home": {},
        }

        async def stub(name, op, args=None):
            if op == "status":
                return self.worker.copy()
            self.assertEqual(name, "main")
            self.assertEqual(args, {"instance": "initial", **actions[op]})
            return {"accepted": op}

        self.enterContext(patch.object(server, "command", stub))
        headers = {
            "Origin": server.ORIGIN,
            "Authorization": "Bearer " + self.fleet.issue()["token"],
        }
        async with TestClient(TestServer(server.application(self.fleet))) as client:
            for operation, fields in actions.items():
                body = {
                    "name": "main",
                    "op": operation,
                    "instance": "initial",
                    **fields,
                }
                result = await client.post("/api/action", headers=headers, json=body)
                self.assertEqual(await result.json(), {"accepted": operation})
            self.assertEqual(len(self.fleet.events), 7)
            self.assertIn("Waypoint walk started", str(self.fleet.events))
            camera = {
                "name": "main",
                "instance": "initial",
                "yaw": 0,
                "pitch": 0.3,
                "distance": 4,
            }
            unsigned = await client.post(
                "/api/frame", headers={"Origin": server.ORIGIN}, json=camera
            )
            self.assertEqual(unsigned.status, 401)
            for bad in (
                {"instance": "stale"},
                {"distance": 150},
                {"pitch": True},
                {"name": "../main"},
            ):
                denied = await client.post(
                    "/api/frame", headers=headers, json={**camera, **bad}
                )
                self.assertEqual(denied.status, 400)
            private = await client.post(
                "/api/action", headers=headers, json={**camera, "op": "native"}
            )
            self.assertEqual(private.status, 400)
            stale = await client.post(
                "/api/action",
                headers=headers,
                json={"name": "main", "op": "home", "instance": "stale"},
            )
            self.assertEqual(stale.status, 400)
            self.assertEqual(
                (
                    await client.post(
                        "/api/maptile", headers={"Origin": server.ORIGIN}, json={}
                    )
                ).status,
                401,
            )
            self.assertEqual(
                (
                    await client.post(
                        "/api/maptile",
                        headers=headers,
                        json={"name": "main", "instance": "stale", "x": 1, "y": 2},
                    )
                ).status,
                403,
            )

    async def test_access(self):
        async with TestClient(TestServer(server.application(self.fleet))) as client:
            self.assertEqual((await client.get("/api/state")).status, 401)
            key = secrets.token_hex()
            server.write_private(
                server.STATE / "pair",
                json.dumps([server.digest(key), server.clock() + 300]).encode(),
            )

            async def pair(origin):
                return await client.post(
                    "/api/pair", headers={"Origin": origin}, json={"code": key}
                )

            self.assertEqual((await pair("https://invalid.example")).status, 403)
            token = (await (await pair(server.ORIGIN)).json())["token"]
            self.assertEqual((await pair(server.ORIGIN)).status, 400)
            headers = {"Origin": server.ORIGIN, "Authorization": "Bearer " + token}
            self.assertEqual(
                (await client.get("/api/state", headers=headers)).status, 200
            )
            settings = dict(server.DEFAULT_OPTIONS, label="Test host", retries=2)
            self.assertEqual(
                (
                    await client.post(
                        "/api/settings",
                        headers={"Origin": server.ORIGIN},
                        json=settings,
                    )
                ).status,
                401,
            )
            for invalid in (
                dict(settings, label=" "),
                dict(settings, cpu=True),
                dict(settings, reserve=-1),
                dict(settings, retries=11),
                dict(settings, memory=0),
                dict(settings, other=True),
            ):
                self.assertEqual(
                    (
                        await client.post(
                            "/api/settings", headers=headers, json=invalid
                        )
                    ).status,
                    400,
                )
            self.assertEqual(
                (
                    await client.post("/api/settings", headers=headers, json=settings)
                ).status,
                200,
            )
            self.assertEqual(server.Fleet().options, settings)
            self.assertEqual(
                (await (await client.get("/api/state", headers=headers)).json())[
                    "options"
                ],
                settings,
            )
            self.assertEqual(
                (await client.post("/api/logout", headers=headers, json={})).status, 200
            )
            self.assertEqual(
                (await client.get("/api/state", headers=headers)).status, 401
            )


if __name__ == "__main__":
    unittest.main()
