"""Check real, isolated hosted viewers with independent MCP activity and preferences."""

import argparse
import json
import os
import socket
import subprocess
import time
from pathlib import Path


def status(profile, operation="status", **args):
    path = Path(os.environ["XDG_RUNTIME_DIR"]) / f"cypher-{profile}" / "control.sock"
    with socket.socket(socket.AF_UNIX) as conn:
        conn.settimeout(12)
        conn.connect(str(path))
        conn.sendall(json.dumps({"op": operation, "args": args}).encode() + b"\n")
        reply = json.loads(conn.makefile("rb").readline())
    if "error" in reply:
        raise RuntimeError(str(reply["error"]))
    return reply["result"]


def demo_status(profile):
    state = status(profile)
    if not state.get("demo") or not state.get("desktop"):
        raise RuntimeError("Refusing a non-demo hosted profile")
    return state


class Assistant:
    def __init__(self, executable, profile):
        self.seq = 0
        discovery = Path(os.environ["XDG_RUNTIME_DIR"]) / f"cypher-{profile}" / "assistant"
        self.process = subprocess.Popen(
            [str(executable), "--hosted", "--discovery", str(discovery)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
        )
        self.rpc("initialize", protocolVersion="2025-06-18", clientInfo={"name": "Cypher hosted isolation fixture", "version": "1"}, capabilities={})
        self.session = self.tool("viewer_status")["viewer_session"]

    def rpc(self, method, **params):
        self.seq += 1
        self.process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.seq, "method": method, "params": params}) + "\n")
        self.process.stdin.flush()
        reply = json.loads(self.process.stdout.readline())
        assert reply["id"] == self.seq, method
        if "error" in reply:
            raise RuntimeError(str(reply["error"]))
        return reply["result"]

    def tool(self, name, **args):
        result = self.rpc("tools/call", name=name, arguments=args)
        if result.get("isError"):
            raise RuntimeError(f"{name}: {result['content'][0]['text']}")
        return result["structuredContent"]

    def close(self):
        if self.process.poll() is None:
            self.process.stdin.close()
            self.process.wait(timeout=10)


def wait_for(predicate, timeout=15):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if predicate():
            return
        time.sleep(0.2)
    raise RuntimeError("expected hosted observation was not confirmed")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("sidecar", type=Path)
    parser.add_argument("first")
    parser.add_argument("second")
    args = parser.parse_args()
    if args.first == args.second or not all(p.startswith("qa39-") for p in (args.first, args.second)):
        raise RuntimeError("Requires two distinct qa39- offline demo profiles")
    a, b = args.first, args.second
    sa, sb = demo_status(a), demo_status(b)
    assert sa["instance"] != sb["instance"]
    assert not sa["mcp_activity"] and not sb["mcp_activity"]
    first = second = None
    try:
        first, second = Assistant(args.sidecar.resolve(), a), Assistant(args.sidecar.resolve(), b)
        assert first.session != second.session
        ai = first.tool("assistant_activity", action="begin")["activity_id"]
        bi = second.tool("assistant_activity", action="begin")["activity_id"]
        assert ai != bi
        assert demo_status(a)["mcp_activity"] and demo_status(b)["mcp_activity"]
        key = "reset_on_movement"
        orig_a = first.tool("viewer_preferences_get", section="camera")["camera"]["values"][key]
        orig_b = second.tool("viewer_preferences_get", section="camera")["camera"]["values"][key]
        first.tool("viewer_preferences_set", section="camera", expected={key: orig_a}, changes={key: not orig_a})
        time.sleep(2)
        assert demo_status(a)["mcp_activity"] and demo_status(b)["mcp_activity"]
        assert first.tool("viewer_preferences_get", section="camera")["camera"]["values"][key] is (not orig_a)
        assert second.tool("viewer_preferences_get", section="camera")["camera"]["values"][key] is orig_b
        first.tool("viewer_preferences_set", section="camera", expected={key: not orig_a}, changes={key: orig_a})
        first.tool("assistant_activity", action="finish", activity_id=ai)
        wait_for(lambda: not demo_status(a)["mcp_activity"])
        assert demo_status(b)["mcp_activity"]
        ai = first.tool("assistant_activity", action="begin")["activity_id"]
        assert demo_status(a)["mcp_activity"]
        assert status(a, "viewer", instance=sa["instance"], action="cancel_mcp_activity")["cancelled"]
        wait_for(lambda: not demo_status(a)["mcp_activity"])
        assert demo_status(b)["mcp_activity"]
        second.close()
        wait_for(lambda: not demo_status(b)["mcp_activity"])
        assert first.tool("viewer_status")["viewer_session"] == first.session
        assert demo_status(a)["instance"] == sa["instance"]
        first.close()
        wait_for(lambda: not demo_status(a)["mcp_activity"])
        print(json.dumps({"profiles": [a, b], "independent_viewer_sessions": True, "independent_preferences": True, "planning_gap_continuous": True, "explicit_finish": True, "scoped_cancel": True, "disconnect_cleanup": True}))
    finally:
        for client in (first, second):
            if client is not None:
                client.close()


if __name__ == "__main__":
    main()
