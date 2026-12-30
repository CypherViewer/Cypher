"""Check rendering and controls in the dedicated offline desktopdemo instance."""

import argparse
import json
import math
import os
import socket
import statistics
import time
from pathlib import Path

directory = Path(os.environ["XDG_RUNTIME_DIR"]) / "cypher-desktopdemo"


def request(endpoint, payload):
    with socket.socket(socket.AF_UNIX) as connection:
        connection.settimeout(12)
        connection.connect(str(directory / endpoint))
        connection.sendall(json.dumps(payload).encode() + b"\n")
        with connection.makefile("rb") as reply:
            return reply.read(1920 * 1080 * 4 + 2048)


def status():
    raw = request("control.sock", {"op": "status", "args": {}})
    state = json.loads(raw)["result"]
    if not state.get("demo") or not state.get("desktop") or not __debug__:
        raise RuntimeError("Requires an offline desktop demo and Python assertions")
    return state


def capture(instance, size, yaw, display_height=None, fps=0):
    return request(
        "desktop.sock",
        {
            "instance": instance,
            "size": size,
            "displayHeight": display_height or size[1],
            "streamFps": fps,
            "yaw": yaw,
            "pitch": 0.26,
            "distance": 5.5,
        },
    )


def check(*, follow=False, running=False):
    state = status()
    instance = state["instance"]
    assert not capture("00000000-0000-0000-0000-000000000000", [960, 540], 0)
    assert not capture(instance, [99999, 99999], 0)

    def operation(op, **fields):
        return json.loads(
            request(
                "control.sock", {"op": op, "args": {"instance": instance, **fields}}
            )
        )

    def camera(*steps):
        return operation("camera", input=list(steps))["result"]

    if running:
        return verify_running(operation, camera)
    if follow:
        return verify_follow(operation, camera, instance)

    initial = operation("graphics")["result"]["values"]
    assert "error" in operation("graphics", changes={"username": "x"})
    assert "error" in operation("graphics", changes={"draw_distance": 1})
    assert "error" in operation("camera", input=[{"action": "focus", "x": -1, "y": 0}])
    assert "error" in operation("people", instance="other")
    changes = {
        "draw_distance": 72,
        "camera_fov": 1.35,
        "camera_preset": "Shoulder",
        "shadow_quality": 1,
    }
    try:
        changed = operation("graphics", changes=changes)["result"]["values"]
        assert changed["draw_distance"] == 72 and changed["camera_preset"] == "Shoulder"
    finally:
        restored = operation("graphics", changes={k: initial[k] for k in changes})
        assert restored["result"]["values"] == initial
    print("PASS graphics allowlist, field bounds, camera settings and restore")
    directions = []
    for size, yaw in [
        ([960, 540], 0),
        ([960, 540], 1),
        ([640, 640], 1),
        ([1280, 720], 1),
        ([1920, 1080], 1),
        ([1024, 1024], 0),
        ([960, 540], 0),
    ]:
        camera(
            {
                "action": "restore",
                "x": 0,
                "y": 0,
                "pitch": 0.26,
                "yaw": yaw,
                "distance": 5.5,
            }
        )
        time.sleep(0.55)
        deadline = time.monotonic() + 45
        while True:
            data = capture(instance, size, yaw, fps=30 if len(directions) % 2 else 0)
            if data:
                header, separator, pixels = data.partition(b"\n")
                assert separator and len(header) <= 512
                rays = json.loads(header)
                assert len(rays) == 4
                assert all(
                    len(axis) == 3 and all(math.isfinite(x) for x in axis)
                    for axis in rays
                )
                assert len(pixels) == size[0] * size[1] * 4
                contrast = statistics.pstdev(pixels[::256])
                if contrast > 4:
                    directions.append(rays[1])
                    print("PASS", *size, "contrast", round(contrast, 2))
                    break
            if time.monotonic() >= deadline:
                raise RuntimeError("No usable demo frame")
            time.sleep(0.5)
        time.sleep(0.4)
    assert math.dist(directions[0], directions[1]) > 0.05
    assert isinstance(operation("people")["result"]["nearby"], list)
    camera({"action": "focus", "x": 0.5, "y": 0.6}, {"action": "begin"})
    time.sleep(0.4)
    camera(
        {
            "action": "drag",
            "ctrl": True,
            "shift": False,
            "x": 110,
            "y": 32,
            "width": 960,
            "sensitivity": 1,
        },
        {"action": "end"},
    )
    time.sleep(0.35)
    new_view = json.loads(capture(instance, [960, 540], 0).split(b"\n", 1)[0])
    assert math.dist(directions[-1], new_view[1]) > 0.05
    camera({"action": "pan", "x": 0.4, "y": 0.2}, {"action": "wheel", "clicks": -1})
    time.sleep(0.4)
    moved = json.loads(capture(instance, [960, 540], 0).split(b"\n", 1)[0])
    assert math.dist(moved[0], new_view[0]) > 0.05
    if state.get("camera_keys"):
        camera({"action": "roll", "angle": 0.1})
        result = camera({"action": "keys", "rates": [0] * 11 + [1], "dt": 0.1})
        assert result["roll"] > 0.1
        saved = camera({"action": "state"})["pose"]
        assert len(saved["offset"]) == 3
        assert "error" in operation(
            "camera", input=[{**saved, "action": "restore", "offset": [0, 1, 5000]}]
        )
        camera({"action": "reset"})
        time.sleep(0.8)
        camera({"action": "restore", **saved})
        time.sleep(1)
        restored_pose = camera({"action": "state"})["pose"]
        assert math.dist(saved["offset"], restored_pose["offset"]) < 0.15
        assert abs(saved["roll"] - restored_pose["roll"]) < 0.001
        assert abs(saved["distance"] - restored_pose["distance"]) < 0.15
        print("PASS native focus and roll save/restore")
        camera({"action": "roll", "angle": 0})
        assert camera({"action": "mouselook"})["mouselook"]
        camera({"action": "look", "x": 12, "y": -4, "sensitivity": 1})
        assert camera({"action": "mouselook", "active": True})["mouselook"]
        assert not camera(
            {"action": "mouselook", "active": False},
            {"action": "look", "x": 1, "y": 2, "sensitivity": 1},
        )["mouselook"]
        assert not camera({"action": "mouselook", "active": False})["mouselook"]
        print("PASS native roll, camera keys and mouselook")
    camera({"action": "reset"})
    if state.get("camera_gestures"):
        verify_gestures(operation, camera, initial)
        verify_video(camera, instance)
        verify_scale(operation, camera, instance, initial)
        verify_alt(camera)
        verify_surface(operation, camera, instance)
        if "draw_terrain" in operation("viewer", action="state")["result"]:
            verify_layers(operation)
    assert status()["instance"] == instance
    print("PASS people, focus, drag, pan, wheel, reset")
    print(
        "PASS stale session rejection, size bounds, camera, resize and session continuity"
    )


def verify_running(operation, camera):
    import uuid

    def expect(always=False, temporary=False):
        until = time.monotonic() + 4
        while time.monotonic() < until:
            state = camera({"action": "state"})["movement"]
            if state == dict(always=always, temporary=temporary, running=always or temporary):
                return
            time.sleep(0.04)
        raise AssertionError(state)

    def select(x):
        panel = dict(id=str(uuid.uuid4()), generation=0, width=360, height=32)
        for events in [
            [],
            [{"t": "move", "x": x, "y": 16}],
            [dict(t="button", x=x, y=16, button=0, down=True)],
            [dict(t="button", x=x, y=16, button=0, down=False)],
        ]:
            reply = operation("panel", target="move", input=dict(panel, events=events))["result"]
            if panel["generation"] == 0:
                assert reply["packet"]
            panel["generation"] = reply["generation"]

    forward = [1, 0, 0, 0]
    try:
        select(60)
        expect()
        operation("motion", input=forward)
        time.sleep(0.12)
        expect()
        operation("stop")
        # Simulate a delayed stop acknowledgement. Browser edges were 120 ms apart.
        time.sleep(0.35)
        operation("motion", input=forward, tap=["forward", 120])
        expect(temporary=True)
        operation("motion", input=forward)
        time.sleep(0.12)
        expect(temporary=True)
        operation("stop")
        expect()
        select(180)
        expect(always=True)
        operation("motion", input=forward, tap=["forward", 110])
        expect(always=True, temporary=True)
        time.sleep(0.8)
        expect(always=True)
        select(60)
        expect()
        print("PASS native Walk/Run, delayed double tap, renewal, release and expiry")
    finally:
        operation("stop")
        select(60)


def verify_gestures(operation, camera, initial):
    # The target socket is desktopdemo only. Never use keyboard or pointer
    # checks against a real login, and restore the disposable viewer settings.
    assert status()["demo"]

    def sample():
        return camera({"action": "state"})

    def move(levels):
        return operation("motion", input=levels)["result"]

    def setting(**options):
        assert operation("graphics", changes=options)["result"]

    def wait_for(fn):
        until = time.monotonic() + 5
        while time.monotonic() < until:
            result = fn()
            if result:
                return result
            time.sleep(0.1)
        raise TimeoutError("Viewer did not reach the expected camera state.")

    assert "error" in operation("motion", input=[2, 0, 0, 0])
    assert "error" in operation("motion", input=[1, 0, 0, 0], instance="stale")
    assert "error" in operation(
        "camera",
        input=[
            {"action": "pointer_begin", "token": 0, "button": 0, "x": 0.5, "y": 0.4}
        ],
    )
    keys = ["reset_on_movement", "click_avatar_keeps_camera"]
    original = {key: initial[key] for key in keys}
    try:
        setting(reset_on_movement=True, click_avatar_keeps_camera=True)
        camera({"action": "reset"})
        time.sleep(0.8)
        state = sample()
        assert not state["focused"]
        saved = state["pose"]
        away = dict(saved, action="restore", offset=[2, 2, 1])
        camera(away)
        time.sleep(0.4)
        assert sample()["focused"], "Could not set free focus"
        assert move([1, 0, 0, 0])["moving"]
        wait_for(lambda: not sample()["focused"])
        assert not move([0, 0, 0, 0])["moving"]
        print("PASS walking restores follow camera")
        setting(reset_on_movement=False)
        camera(away)
        time.sleep(0.4)
        assert sample()["focused"]
        assert move([1, 0, 0, 0])["moving"]
        time.sleep(0.25)
        assert sample()["focused"]
        move([0, 0, 0, 0])
        print("PASS walking respects disabled camera reset")
        setting(reset_on_movement=True)
        camera({"action": "reset"})
        time.sleep(0.8)
        x, y = wait_for(lambda: sample()["plate"])
        assert 0 < x < 1 and 0 < y < 1
        begin = {"action": "pointer_begin", "token": 11, "button": 0, "x": x, "y": y}
        camera(begin)
        time.sleep(0.25)
        before = sample()["pose"]
        camera(
            {"action": "pointer_keep", "token": 11},
            {"action": "pointer_move", "token": 11, "x": 76, "y": -22, "width": 960},
        )
        time.sleep(0.35)
        after = sample()["pose"]
        assert max(abs(after[k] - before[k]) for k in ("yaw", "pitch")) > 0.025
        assert (
            camera({"action": "pointer_end", "token": 12, "click": True})["pointers"]
            == []
        )
        event = camera({"action": "pointer_end", "token": 11, "click": True})[
            "pointers"
        ][0]
        assert event["kind"] == "plate" and not event["click"], event["kind"]
        print(
            "PASS visible nameplate press, hold, orbit, no click on drag and stale release"
        )
        camera({"action": "reset"})
        time.sleep(0.8)
        x, y = wait_for(lambda: sample()["plate"])
        camera(dict(begin, token=13, x=x, y=y))
        move([1, 0, 0, 0])
        wait_for(lambda: not sample()["focused"])
        move([0, 0, 0, 0])
        camera({"action": "pointer_end", "token": 13, "click": False})
        print("PASS held nameplate switches to steering on movement")
        camera(dict(begin, token=14))
        time.sleep(2.0)
        assert (
            camera({"action": "pointer_end", "token": 14, "click": True})["pointers"]
            == []
        )
        print("PASS missing pointer release expires safely")
    finally:
        move([0, 0, 0, 0])
        setting(**original)
        camera({"action": "reset"})


def verify_layers(operation):
    assert status()["demo"]

    def viewer(action, **args):
        return operation("viewer", action=action, **args)

    initial = viewer("state")["result"]
    layers = [k for k in initial if k.startswith("draw_")]
    assert len(layers) == 11
    try:
        for key in layers:
            changed = viewer(key, enabled=not initial[key])["result"]
            assert changed[key] != initial[key]
            assert viewer(key, enabled=initial[key])["result"][key] == initial[key]
        assert "error" in viewer("ban_lines", target=3)
        assert "error" in viewer("draw_terrain", enabled="false")
        assert "error" in viewer("draw_unlisted", enabled=True)
        viewer("draw_terrain", enabled=False)
        restored = viewer("draw_all")["result"]
        assert all(restored[k] for k in layers)
        print("PASS native rendering type switches, Show All and bounds")
    finally:
        current = viewer("state")["result"]
        for key in layers:
            if current[key] != initial[key]:
                viewer(key, enabled=initial[key])


def verify_video(camera, instance):
    """A moving video feed and a still must agree on the final optical axis."""
    assert status()["demo"]
    camera({"action": "reset"})
    time.sleep(0.7)

    def frame(fps):
        data = capture(instance, [960, 540], 0, 720, fps=fps)
        header, sep, pixels = data.partition(b"\n")
        assert sep and len(pixels) == 960 * 540 * 4
        rays = json.loads(header)
        assert len(rays) == 4 and all(len(axis) == 3 for axis in rays)
        return rays[1]

    start = frame(30)
    for _ in range(4):
        frame(30)
    camera({"action": "begin"})
    camera(
        {
            "action": "drag",
            "ctrl": True,
            "shift": False,
            "x": 160,
            "y": 0,
            "width": 960,
            "sensitivity": 1,
        },
        {"action": "end"},
    )
    time.sleep(0.6)
    for _ in range(5):
        final = frame(30)
    assert math.dist(start, final) > 0.05
    assert math.dist(frame(0), final) < 0.03
    camera({"action": "reset"})
    print("PASS video frame dimensions, camera motion and still rays")


def verify_scale(operation, camera, instance, initial):
    assert status()["demo"]

    def measure(size, display, scale):
        assert operation("graphics", changes={"ui_scale": scale})["result"]
        for _ in range(3):
            assert capture(instance, size, 0, display, fps=30)
            time.sleep(0.16)
        sample = camera({"action": "state"})
        height = sample["plateExtent"][1] * display
        x, y = sample["plate"]
        assert 0 < x < 1 and 0 < y < 1
        press = {"action": "pointer_begin", "token": 44, "x": x, "y": y, "button": 2}
        release = {"action": "pointer_end", "token": 44, "click": True}
        result = camera(press, release)["pointers"][-1]
        assert (
            result["kind"] == "plate" and result["action"] == "Menu" and result["self"]
        )
        return height

    try:
        camera({"action": "reset"})
        time.sleep(0.6)
        a = measure([960, 540], 720, 1)
        b = measure([1280, 720], 720, 1)
        c = measure([1280, 720], 720, 1.25)
        d = measure([640, 640], 480, 0.8)
        low = measure([640, 360], 1080, 1)
        phone = measure([1920, 1080], 320, 1)
        print(
            "Plate heights in display pixels:",
            *[round(x, 1) for x in (a, b, c, d, low, phone)],
        )
        assert abs(low - b) < 3.5 and abs(phone - b) < 2.5
        assert abs(a - b) < 2.5 and 1.16 < c / b < 1.34 and 0.72 < d / b < 0.88
        print(
            "PASS native nameplate scales independently of resolution and remains clickable"
        )
    finally:
        assert operation("graphics", changes={"ui_scale": initial["ui_scale"]})[
            "result"
        ]
        capture(instance, [960, 540], 0)
        camera({"action": "reset"})


def verify_surface(operation, camera, instance):
    state = status()
    assert state["demo"] and state["camera_surface"]
    time.sleep(0.8)
    capture(instance, [960, 540], 0)
    if state.get("camera_hover_leave"):
        x, y = camera({"action": "state"})["plate"]
        camera({"action": "hover", "x": x, "y": y})
        time.sleep(0.24)
        assert camera({"action": "state"})["hoveredPlate"]
        camera({"action": "hover", "away": True})
        time.sleep(0.24)
        assert not camera({"action": "state"})["hoveredPlate"]
        print("PASS hover follows the rendered plate and clears on exit")
    results = []
    # Demo pedestrians wander between samples. A plate or a resident
    # takes priority over the geometry behind it, as in the desktop menu.
    for x, y in (
        (0.34, 0.47),
        (0.6, 0.47),
        (0.75, 0.75),
        (0.25, 0.76),
        (0.28, 0.3),
        (0.7, 0.6),
        (0.28, 0.71),
    ):
        hit = camera(
            {"action": "pointer_begin", "button": 2, "x": x, "y": y, "token": 480},
            {"action": "pointer_end", "token": 480, "click": True},
        )["pointers"][-1]
        assert "localSelection" not in hit
        if hit["kind"] == "plate":
            assert hit["action"] == "Menu" and hit["id"] and not hit.get("body")
            continue
        assert hit["kind"] == "world"
        if hit["point"] is None:
            # Sky and the horizon cannot supply a clickable surface.
            assert not hit.get("body")
            continue
        assert len(hit["point"]) == 3 and all(math.isfinite(x) for x in hit["point"])
        if hit.get("body"):
            results.append(hit["body"])
    print(
        "PASS depth/face picks on demo scene, native object descriptors", len(results)
    )
    if not state.get("camera_contacts"):
        return
    assert results, "No object surface picked in the demo"
    assert all(
        len(d) == 8 and len(d[0]) == len(d[1]) == 3 and d[4] is None for d in results
    )
    for descriptor in results:
        for index, action, other in [(5, "touch", "seat"), (6, "seat", "touch")]:
            handle = descriptor[index]
            if handle:
                assert handle.startswith("surface:")
                assert "error" in operation(other, target=handle)
                assert operation(action, target=handle)["result"] == {
                    "demo": True,
                    "queued": False,
                }
                assert "error" in operation(action, target=handle)
                print(
                    "PASS distinct single-use native", action, "handle on demo target"
                )
                return
    print("No in-range scripted or sittable prim in this demo sample")


def verify_alt(camera):
    assert status()["demo"]

    def settled():
        time.sleep(0.55)
        return camera({"action": "state"})["pose"]

    def drag(dx, dy, ctrl=False, shift=False):
        camera(
            {
                "action": "drag",
                "ctrl": ctrl,
                "shift": shift,
                "x": dx,
                "y": dy,
                "width": 960,
                "sensitivity": 1,
            }
        )
        return settled()

    try:
        camera({"action": "reset"})
        settled()
        camera({"action": "focus", "x": 0.35, "y": 0.74}, {"action": "begin"})
        before = settled()
        assert camera({"action": "state"})["focused"]
        zoom = drag(0, 65)
        orbit = drag(96, -24, True)
        pan = drag(72, 47, True, True)
        assert abs(zoom["distance"] - before["distance"]) > 0.01
        assert abs(orbit["yaw"] - zoom["yaw"]) > 0.04
        assert math.dist(pan["offset"], orbit["offset"]) > 0.04
        print("PASS Alt surface focus, zoom, Ctrl orbit and Ctrl+Shift pan in one drag")
    finally:
        camera({"action": "end"}, {"action": "reset"})


def verify_follow(operation, camera, instance):
    """Drive the real remote pointer against the isolated plaza only."""
    import uuid

    assert status()["demo"]
    camera({"action": "reset"})
    time.sleep(0.6)
    # Resolve the visible name tag from the current frame. The resident can
    # move while the desktop is capturing its first frame.
    travel = None
    for token in range(512, 532):
        capture(instance, [960, 540], 0, 540)
        other = camera({"action": "state"}).get("otherPlate")
        if not other or any(i < 0 or i > 1 for i in other):
            time.sleep(0.12)
            continue
        x, y = other
        hit = camera(
            {"action": "pointer_begin", "button": 2, "token": token, "x": x, "y": y},
            {"action": "pointer_end", "token": token, "click": True},
        )["pointers"][-1]
        if hit.get("travel"):
            assert hit["kind"] == "plate" and not hit["self"]
            travel = hit["travel"]
            break
        time.sleep(0.1)
    assert travel, "No moving demo resident within view"
    assert "site" in hit
    assert hit["site"]
    assert "error" in operation(
        "camera", input=[{"action": "focus_site", "target": str(uuid.uuid4())}]
    )
    camera({"action": "pan", "x": 0.8, "y": -0.2})
    time.sleep(0.25)
    assert camera({"action": "focus_site", "target": hit["site"]})["focused"]
    assert camera({"action": "zoom_site", "target": hit["site"]})["focused"]
    print(
        "PASS original resident focus and zoom after camera movement, unknown handle refused"
    )
    fields = {
        "action": "follow",
        "target": travel["target"],
        "input": {"recovery": travel["recovery"]},
    }
    assert "error" in operation("ground", **fields)
    start = operation("ground", enabled=True, **fields)
    assert start.get("result", {}).get("active"), start.get("error")
    lease = start["result"]["follow"]
    assert lease
    panel = {
        "id": str(uuid.uuid4()),
        "lease": lease,
        "generation": 0,
        "width": 340,
        "height": 280,
        "events": [],
    }

    def tick():
        result = operation("panel", target="follow", input=panel)["result"]
        panel["generation"] = result["generation"]
        return result

    try:
        assert "error" in operation("ground", enabled=True, **fields)
        wrong = str(uuid.uuid4())
        assert not operation("panel", target="follow", input={**panel, "lease": wrong})[
            "result"
        ]["open"]
        result = tick()
        assert result["open"] and result["packet"]
        operation("ground", action="end_follow", target=wrong)
        time.sleep(0.25)
        assert tick()["open"]
    finally:
        assert operation("ground", action="end_follow", target=lease)["result"] == {
            "active": False
        }
        camera({"action": "reset"})
    assert not tick()["open"]
    print(
        "PASS confirmation required, native Follow floater, single-use pick, stale and matching stop"
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--follow",
        action="store_true",
        help="Test an offline resident with AURORA_DEMO_CROWD=1,moving and AURORA_DEMO_POS=132,129",
    )
    parser.add_argument("--running", action="store_true")
    args = parser.parse_args()
    check(follow=args.follow, running=args.running)
