"""Exercise linksets on an existing default AURORA_DEMO=1 viewer only.

Run with cypher-mcp[.exe] --pid PID [--discovery DIR]. The viewer must
already have --mcp-api enabled. No login, launch or settings commands.
Stops on the first failure and never retries a change.
"""

import argparse
import json
import math
import subprocess
from pathlib import Path
from threading import Timer
from uuid import UUID, uuid4

# demo.rs::prim and alpha_panels, default plaza only. Never choose objects
# from nearby results or use an ID supplied by the grid as a mutation target.
PANELS = tuple(str(UUID(int=(0xA0E0 << 112) | i)) for i in range(120, 126))


def require(ok, message):
    if not ok:
        raise SystemExit("FAIL " + message)


class Demo:
    def __init__(self, proc, pid):
        self.proc = proc
        self.seq = 0
        self.rpc(
            "initialize",
            {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "Cypher demo link check", "version": "1"},
            },
        )
        scope = self.call("viewer_list")
        require(
            scope["scope"] == {"pid": pid} and len(scope["viewers"]) == 1,
            "Expected one viewer in the requested PID scope",
        )
        row = scope["viewers"][0]
        self.session = row.get("viewer_session")
        require(
            row["pid"] == pid and row["logged_in"] and self.session,
            "Requested viewer is not bound to a login",
        )
        # Pin the login as well as the process so a logout/restart cannot
        # silently redirect subsequent calls to a different session.
        selected = self.call("viewer_select", viewer_session=self.session)
        require(
            selected["pid"] == pid
            and selected["selected"]
            and selected["viewer_session"] == self.session,
            "Cannot pin the requested login",
        )
        self.verify()

    def rpc(self, method, params):
        self.seq += 1
        msg = {"jsonrpc": "2.0", "id": self.seq, "method": method, "params": params}
        self.proc.stdin.write(json.dumps(msg) + "\n")
        self.proc.stdin.flush()
        reply = json.loads(self.proc.stdout.readline())
        require(reply["id"] == self.seq and "result" in reply, "Invalid MCP response")
        return reply["result"]

    def call(self, name, **args):
        result = self.rpc("tools/call", {"name": name, "arguments": args})
        if result.get("isError"):
            # Raw MCP errors can contain identities. Print known codes only.
            code = result["content"][0]["text"].partition(":")[0]
            if code not in {
                "not_ready",
                "permission_denied",
                "not_found",
                "session_changed",
                "unsupported",
                "invalid_arguments",
                "not_allowed",
                "stale",
                "busy",
                "timeout",
            }:
                code = "tool error"
            raise SystemExit(f"FAIL {name} ({code})")
        return result["structuredContent"]

    def verify(self):
        status = self.call("viewer_status")
        require(
            status["session"] == "demo" and status["viewer_session"] == self.session,
            "Refusing to change objects outside the pinned demo",
        )
        require(status["capabilities"]["building"] >= 3, "Viewer needs building v3")

    def inspect(self, groups):
        # The expected partition includes all six panels after every edit.
        rows = {}
        for group in groups:
            for i in group:
                row = self.call(
                    "build_object_get", object_id=PANELS[i], permissions=True
                )
                require(
                    row["object_id"] == PANELS[i]
                    and row["root_id"] == PANELS[group[0]],
                    "Unexpected prim or root",
                )
                require(
                    sorted(row["prim_ids"]) == sorted(PANELS[k] for k in group),
                    "Wrong family membership",
                )
                require(
                    row["revision"]
                    and row["owner"]["modify"]
                    and not row["physical"]
                    and "attachment_point" not in row,
                    "Panel is not editable",
                )
                rows[i] = row
        require(len(rows) == len(PANELS), "Incomplete partition")
        return rows


def exercise(demo):
    singles = ("0", "1", "2", "3", "4", "5")

    def inspect(groups):
        return demo.inspect([list(map(int, group)) for group in groups])

    initial = rows = inspect(singles)
    for row in initial.values():
        require(
            row["may_move"] and math.dist(row["scale"], [0.06, 1.8, 1.8]) < 0.001,
            "Expected the default demo panels",
        )
    # Selection begins with the target. Omitted children on unlink name a
    # single child unless the whole-linkset selector is explicitly present.
    for label, action, target, children, groups in [
        ("link pair", "link", 0, [1], ("01", "2", "3", "4", "5")),
        ("link group", "link", 2, [3, 4], ("01", "234", "5")),
        ("merge linksets", "link", 0, [2, 5], ("012345",)),
        ("detach group", "unlink", 0, [1, 3], ("0245", "1", "3")),
        ("detach child", "unlink", 4, [], ("025", "1", "3", "4")),
        ("relink", "link", 0, [1, 3, 4], ("012345",)),
        ("dissolve", "unlink", 0, None, singles),
    ]:
        refs = [
            {"object_id": panel, "revision": rows[i]["revision"]}
            for i, panel in enumerate(PANELS)
        ]
        args = refs[target]
        if children is None:
            args["all"] = True
        elif children:
            args["children"] = [refs[i] for i in children]
        demo.verify()
        result = demo.call(
            "build_object_" + action, **args, client_request_id=str(uuid4())
        )
        require(result.get("done") is True, label + " was not confirmed")
        rows = inspect(groups)
        print("PASS " + label, flush=True)
    for i, row in initial.items():
        for field in ("position", "scale"):
            require(math.dist(row[field], rows[i][field]) < 0.001, "Changed " + field)
        dot = sum(
            a * b for a, b in zip(row["rotation"], rows[i]["rotation"], strict=True)
        )
        require(abs(dot) > 0.9999, "Changed rotation")
    print("PASS six separate demo panels with original transforms")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("--pid", type=int, required=True)
    parser.add_argument("--discovery", type=Path)
    args = parser.parse_args()
    require(0 < args.pid < 2**32, "Invalid PID")
    cmd = [str(args.executable.resolve(strict=True)), "--viewer-pid", str(args.pid)]
    if args.discovery:
        cmd.extend(["--discovery", str(args.discovery.resolve(strict=True))])
    with subprocess.Popen(
        cmd,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        encoding="utf-8",
    ) as proc:
        timeout = Timer(120, proc.kill)
        timeout.start()
        try:
            exercise(Demo(proc, args.pid))
        finally:
            timeout.cancel()
            proc.stdin.close()


if __name__ == "__main__":
    try:
        main()
    except (KeyError, TypeError, ValueError, AttributeError, OSError, IndexError):
        raise SystemExit(
            "FAIL unexpected MCP response or unavailable executable"
        ) from None
