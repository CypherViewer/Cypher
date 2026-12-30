"""End-to-end assistant + viewer test on the isolated Debian desktopdemo profile."""

import json
import os
import subprocess
import time
from pathlib import Path
from threading import Timer

from assistant_face_smoke import check_face
from desktop_smoke import request, status
from seat_smoke import check_seat
from slua_inventory_smoke import check_inventory

# Keep this explicit so a new advertised window needs a matching browser
# destination and a regression check before it can pass this exercise.
WINDOWS = {
    "inventory": "nativeInventory",
    "settings": "nativePreferences",
    "world_map": "map",
    "minimap": "minimap",
    "search": "search",
    "area_search": "area",
    "people": "people",
    "camera_position": "cameraPosition",
    "owned_land": "ownedLand",
    "region_tracker": "regionTracker",
    "beacons": "beacons",
    "personal_lighting": "lighting",
    "environment": "environment",
    "sound_explorer": "soundExplorer",
    "group_titles": "groupTitles",
    "omnifilter": "omniFilter",
    "asset_blacklist": "assetBlacklist",
    "avatar_render_settings": "avatarRender",
    "bumps": "bumps",
    "stream_title": "streamTitle",
    "stream_title_history": "streamHistory",
    "director": "director",
}


def check_windows(tool, viewer, instance):
    catalogue = tool("viewer_windows")
    assert catalogue["display"] == "browser"
    names = catalogue["windows"]
    assert len(names) == len(WINDOWS) and set(names) == WINDOWS.keys()
    seen = set()
    previous = "stale"
    for name in names:
        result = tool("viewer_window_open", window=name)
        assert result["window"] == name and result["state"] == "queued", name
        assert result["expires_seconds"] == 10, name
        state = status()
        assert state["instance"] == instance
        offer = state["window_offer"]
        assert offer["window"] == WINDOWS[name], name
        key = offer["key"]
        assert key and key not in seen, name
        seen.add(key)
        if name == "settings":
            # A second open must not displace the outstanding offer.
            tool("viewer_window_open", window="inventory", deny=True)
        assert "error" in viewer("viewer", action="window_claim", target=previous), name
        claimed = viewer("viewer", action="window_claim", target=key)
        assert claimed["result"] == offer, name
        assert "window_offer" not in status(), name
        previous = key
    assert "error" in viewer("viewer", action="window_claim", target=previous)
    tool("viewer_window_open", window="viewer_shutdown", deny=True)
    assert "window_offer" not in status()


def smoke(process):
    sequence = 0

    def rpc(method, **params):
        nonlocal sequence
        sequence += 1
        process.stdin.write(
            json.dumps(
                {"jsonrpc": "2.0", "id": sequence, "method": method, "params": params}
            )
            + "\n"
        )
        process.stdin.flush()
        reply = json.loads(process.stdout.readline())
        assert reply["id"] == sequence
        return reply

    def tool(name, /, *, deny=False, **arguments):
        result = rpc("tools/call", name=name, arguments=arguments)["result"]
        if deny:
            assert result.get("isError") is True, name
            return None
        if result.get("isError"):
            raise RuntimeError(
                f"Failed {name} " + result["content"][0]["text"].partition(":")[0][:32]
            )
        return result["structuredContent"]

    state = status()
    instance = state["instance"]

    def viewer(operation, **args):
        assert status()["instance"] == instance
        return json.loads(
            request(
                "control.sock",
                {"op": operation, "args": {"instance": instance, **args}},
            )
        )

    hello = rpc(
        "initialize",
        protocolVersion="2025-06-18",
        clientInfo={"name": "Cypher demo verifier", "version": "1"},
        capabilities={},
    )
    assert hello["result"]["serverInfo"]["name"] == "cypher-mcp"
    names = {item["name"] for item in rpc("tools/list")["result"]["tools"]}
    assert {
        "viewer_status",
        "viewer_preferences_get",
        "viewer_preferences_set",
        "viewer_windows",
        "viewer_window_open",
        "build_object_get",
        "build_object_surface",
        "build_object_link",
        "build_object_unlink",
    } <= names
    assert not any(name.startswith("host_") for name in names)
    for name in [
        "viewer_launch",
        "viewer_dispatch",
        "viewer_select",
        "viewer_shutdown",
    ]:
        assert name not in names
        assert "error" in rpc("tools/call", name=name, arguments={})
    session = tool("viewer_status")
    assert session["session"] == "demo" and session["viewer_session"]
    assert "viewer_routes" in names
    # The demo announces its session before the world finishes loading.
    # Retry only this read and only while still attached to the same login.
    deadline = time.monotonic() + 20
    while True:
        try:
            routes = tool("viewer_routes")
            break
        except RuntimeError as exc:
            if (
                str(exc) != "Failed viewer_routes not_ready"
                or time.monotonic() >= deadline
            ):
                raise
            time.sleep(0.5)
            assert status()["instance"] == instance
            assert tool("viewer_status")["viewer_session"] == session["viewer_session"]
    assert isinstance(routes["routes"], list)
    tool("viewer_routes", name="../", extra=True, deny=True)
    check_windows(tool, viewer, instance)

    initial = tool("viewer_preferences_get")
    assert set(initial) == {"layout", "names", "build", "camera", "graphics", "water"}
    assert all(
        s["values"] and s["values"].keys() == s["defaults"].keys()
        for s in initial.values()
    )
    key = "reset_on_movement"
    before = {key: initial["camera"]["values"][key]}
    after = {key: not before[key]}

    def apply(expected, changes, deny=False):
        return tool(
            "viewer_preferences_set",
            section="camera",
            expected=expected,
            changes=changes,
            deny=deny,
        )

    assert viewer("graphics")["result"]["values"][key] == before[key]
    try:
        assert apply(before, after)["camera"]["values"][key] == after[key]
        assert viewer("graphics")["result"]["values"][key] == after[key]
        apply(before, before, deny=True)
        apply(after, {key: "invalid"}, deny=True)
        apply({"local_assistant": False}, {"local_assistant": True}, deny=True)
        assert (
            tool("viewer_preferences_get", section="camera")["camera"]["values"][key]
            == after[key]
        )
    finally:
        if viewer("graphics")["result"]["values"][key] == after[key]:
            apply(after, before)
    assert viewer("graphics")["result"]["values"][key] == before[key]
    assert tool("viewer_status")["viewer_session"] == session["viewer_session"]
    assert tool("lua_compile", source="local a: number = 1")["compiled"]
    assert not tool("lua_compile", source="local a = )")["compiled"]
    check_face(tool, status, instance, session["viewer_session"])
    check_seat(tool)
    if os.environ.get("AURORA_DEMO_SCRIPTS") == "mcp-lua":
        check_inventory(tool)
    print(
        f"PASS {len(names)} hosted tools, {len(WINDOWS)} mapped and claimed windows, {sum(len(s['values']) for s in initial.values())} settings, demo edit and restore"
    )


if __name__ == "__main__":
    if not __debug__ or not os.environ.get("XDG_RUNTIME_DIR"):
        raise SystemExit("Requires normal Python and an isolated demo.")
    status()
    with subprocess.Popen(
        [str(Path.home() / ".local/bin/cypher-host-mcp"), "desktopdemo"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
    ) as proc:
        timer = Timer(160, proc.kill)
        timer.start()
        try:
            smoke(proc)
        finally:
            proc.stdin.close()
            timer.cancel()
