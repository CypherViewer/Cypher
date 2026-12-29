"""Exercise only the isolated native desktopdemo probe-sphere-ready scenario."""

import json
import time

from desktop_smoke import capture, request, status


def check():
    s = status()
    if not (
        s.get("demo")
        and s.get("desktop")
        and s.get("camera_contacts")
        and s.get("camera_cursor")
    ):
        raise RuntimeError(
            "Requires an isolated native desktop demo with pointer input"
        )
    instance = s["instance"]

    def action(op, **fields):
        return json.loads(
            request(
                "control.sock", {"op": op, "args": {"instance": instance, **fields}}
            )
        )

    def camera(*steps):
        return action("camera", input=list(steps))["result"]

    state = {"action": "state"}
    camera({"action": "reset"})
    time.sleep(0.8)
    assert capture(instance, [960, 540], 0)
    time.sleep(0.3)

    def pointer(verb, **kw):
        return {"action": "pointer_" + verb, "token": 404, **kw}

    def pick(x, y):
        start = pointer("begin", button=2, x=x, y=y)
        event = camera(start, pointer("end", click=True))["pointers"][-1]
        assert "localSelection" not in event
        return event.get("body")

    for x, y in [
        (xx, yy)
        for yy in [0.52, 0.48, 0.56, 0.42, 0.64, 0.68]
        for xx in [0.65, 0.60, 0.70]
    ]:
        body = pick(x, y)
        if body and body[5] and body[7]["selection"]:
            break
    else:
        raise AssertionError("No touchable probe in demo frame")
    assert len(body) == 8 and not body[4]
    assert body[7]["face"] is not None
    target = body[5]
    selection = body[7]["selection"]
    assert target.startswith("surface:") and selection.startswith("selection:")

    def inspect(token):
        return action("viewer", action="inspect_selection", target=token)

    assert "error" in action("seat", target=target)
    assert "error" in action("touch", target=selection)
    assert "error" in inspect(target)
    assert "facts" in inspect(selection)["result"]
    assert action("touch", target=target)["result"] == {"demo": True, "queued": False}
    assert "error" in action("touch", target=target)
    assert "error" in inspect(selection)
    print(
        "PASS exact face, separate inspection, seat and touch grants, single activation"
    )
    camera({"action": "hover", "x": x, "y": y})
    # Idle viewers stop hover picks. Keep requesting frames as a
    # visible viewport does while the asynchronous face pass resolves.
    for _ in range(8):
        assert capture(instance, [960, 540], 0)
        time.sleep(0.12)
        cursor = camera(state)
        if cursor["worldCursor"] in ("touch", "grab"):
            break
    assert cursor["worldCursor"] in ("touch", "grab"), cursor.get("worldCursor")
    assert camera({"action": "hover", "away": True})["worldCursor"] is None
    print("PASS native semantic cursor and hover exit")
    # The successful touch above starts the viewer's 750 ms cooldown.
    time.sleep(0.8)
    start = pointer("begin", button=0, x=x, y=y, hold=True)
    keep = pointer("keep")
    end = pointer("end", click=True)
    assert not camera(start)["holding"]
    move = pointer("move", x=11, y=4, width=960, ctrl=True)
    assert "error" in action("camera", input=[dict(move, at=[0, 1.6])])
    assert not camera(state)["holding"]
    assert camera(keep)["holding"]
    assert camera(dict(move, at=[x + 0.01, y + 0.01]))["holding"]
    assert camera(dict(end, token=405))["holding"]
    release = camera(end)
    event = release["pointers"][-1]
    assert not release["holding"] and not event["click"] and not event["body"]
    assert event["kind"] == "hold"
    print(
        "PASS mouse hold, vertical grab, malformed input, unrelated release and no duplicate click"
    )
    assert not camera(dict(start, hold=False), keep)["holding"]
    camera(pointer("end", click=False))
    time.sleep(0.85)
    assert camera(start, keep)["holding"]
    time.sleep(2.2)
    assert not camera(state)["holding"]
    assert not camera(end)["pointers"]
    print("PASS touch-screen hold stays inert and a vanished mouse expires")
    body = pick(x, y)
    token = body[7]["selection"]
    assert "error" in action(
        "camera", input=[{"action": "zoom_selection", "target": body[5]}]
    )
    assert camera({"action": "orbit", "x": 0.2, "y": 0.1})
    time.sleep(0.2)
    assert camera({"action": "focus_selection", "target": token})
    assert camera({"action": "zoom_selection", "target": token})
    print("PASS precise zoom and focus after camera motion")


if __name__ == "__main__":
    check()
