#!/usr/bin/env python3
"""Exercise two temporary offline workers. Existing user profiles are untouched."""

import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

binary = Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as runtime:
    env = {**os.environ, "XDG_RUNTIME_DIR": runtime}
    for name in ("DISPLAY", "WAYLAND_DISPLAY"):
        env.pop(name, None)

    def run(profile, command, data=""):
        return subprocess.run(
            [binary, profile, command],
            env=env,
            input=data,
            text=True,
            capture_output=True,
            timeout=15,
            check=True,
        ).stdout

    def call(profile, command, **args):
        return json.loads(run(profile, command, json.dumps(args) + "\n"))["result"]

    workers = []
    try:
        for profile in ("first", "second"):
            worker = subprocess.Popen([binary, profile, "demo"], env=env)
            workers.append(worker)
            for _ in range(100):
                if (Path(runtime) / ("cypher-" + profile) / "control.sock").exists():
                    break
                time.sleep(0.05)
            assert call(profile, "status")["demo"]
        call("first", "say", message="offline")
        assert call("first", "chat")["messages"] == ["offline"]
        assert call("second", "chat")["messages"] == []
        assert call("first", "folders")["source"] == "login_snapshot"
        call("first", "walk", ms=350, degrees=90)
        time.sleep(0.55)
        status = call("first", "status")
        assert not status["moving"] and abs(status["position"][1] - 0.35) < 0.001
        assert call("second", "status")["position"] == [0, 0, 0]
        call("second", "walk", ms=5000, degrees=0)
        call("second", "stop")
        assert not call("second", "status")["moving"]
        requests = [
            {"method": "initialize", "params": {"protocolVersion": "2025-06-18"}},
            {"method": "tools/list"},
            {"method": "tools/call", "params": {"name": "status", "arguments": {}}},
            {"method": "tools/call", "params": {"name": "login", "arguments": {}}},
        ]
        wire = "".join(
            json.dumps(dict(req, id=i, jsonrpc="2.0")) + "\n"
            for i, req in enumerate(requests)
        )
        replies = [
            json.loads(line)["result"]
            for line in run("first", "mcp", wire).splitlines()
        ]
        assert replies[2]["structuredContent"]["demo"] and replies[3]["isError"]
        workers[0].terminate()
        workers[0].wait(timeout=12)
        assert workers[0].returncode == 0 and call("second", "status")["ticks"] > 0
        print(
            "PASS: isolated profiles, chat, folders, timed walk, stop, MCP restrictions, graceful exit"
        )
    finally:
        for worker in workers:
            if worker.poll() is None:
                worker.terminate()
                worker.wait(timeout=12)
