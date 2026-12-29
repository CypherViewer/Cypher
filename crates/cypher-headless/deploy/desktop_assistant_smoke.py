"""Check display tools in a PID-pinned, offline desktop viewer."""

import argparse
from pathlib import Path
from subprocess import PIPE, Popen
from threading import Timer

from mcp_link_demo_smoke import Demo, exercise, require


def check(demo):
    demo.verify()
    catalogue = demo.rpc("tools/list", {})["tools"]
    names = {t["name"] for t in catalogue}
    require("viewer_routes" not in names, "Hosted-only tool exposed locally")
    data = demo.call("viewer_windows")
    require(
        data["display"] == "desktop" and "inventory" in data["windows"],
        "Expected desktop display",
    )
    current = demo.call("viewer_preferences_get", section="camera")["camera"]["values"]
    key = "reset_on_movement"
    before = {key: current[key]}
    after = {key: not current[key]}

    def apply(old, new):
        demo.verify()
        return demo.call(
            "viewer_preferences_set", section="camera", expected=old, changes=new
        )["camera"]["values"]

    try:
        require(apply(before, after)[key] == after[key], "Edit failed")
        args = {"section": "camera", "expected": before, "changes": before}
        response = demo.rpc(
            "tools/call", {"name": "viewer_preferences_set", "arguments": args}
        )
        require(response.get("isError") is True, "Accepted a stale edit")
    finally:
        if (
            demo.call("viewer_preferences_get", section="camera")["camera"]["values"][
                key
            ]
            == after[key]
        ):
            require(apply(after, before)[key] == before[key], "Restore failed")
    exercise(demo)
    demo.verify()
    require(
        demo.call("viewer_window_open", window="inventory")["state"] == "requested",
        "No window response",
    )
    print(
        "PASS desktop preferences, stale edit, restore, window request,",
        len(names),
        "tools",
    )
    demo.verify()
    demo.call("viewer_shutdown")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("--discovery", type=Path, required=True)
    parser.add_argument("--pid", type=int, required=True)
    args = parser.parse_args()
    cmd = [
        str(args.executable.resolve(strict=True)),
        "--discovery",
        str(args.discovery.resolve(strict=True)),
        "--viewer-pid",
        str(args.pid),
    ]
    with Popen(cmd, stdin=PIPE, stdout=PIPE, encoding="utf8") as child:
        timeout = Timer(160, child.kill)
        timeout.start()
        try:
            check(Demo(child, args.pid))
        finally:
            child.stdin.close()
            timeout.cancel()
