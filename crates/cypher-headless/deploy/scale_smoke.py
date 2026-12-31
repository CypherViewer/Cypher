"""Check Layout > UI scale end to end through the offline desktopdemo.

Use --edge -- followed by the command to run this file with --stdio on
the demo host, as for panel_smoke.py. No listener or login is needed.
"""

import base64
import json
import mimetypes
import struct
import subprocess
import sys
import time
import zlib
from pathlib import Path
from urllib.parse import urlsplit


def image(width, height, pixels):
    def chunk(k, data):
        return (
            struct.pack("!I", len(data))
            + k
            + data
            + struct.pack("!I", zlib.crc32(k + data))
        )

    # Like the stream encoder, discard the framebuffer's unused alpha.
    pixels = bytearray(pixels)
    pixels[3::4] = bytes([255]) * (width * height)
    stride = width * 4
    assert len(pixels) == stride * height
    rows = b"".join(
        b"\0" + pixels[i : i + stride] for i in range(0, len(pixels), stride)
    )
    return base64.b64encode(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack("!2I5B", width, height, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(rows, 1))
        + chunk(b"IEND", b"")
    ).decode()


def peer():
    from desktop_smoke import capture, request, status

    state = status()
    if (
        not state.get("demo")
        or not state.get("desktop")
        or not state.get("camera_gestures")
    ):
        raise RuntimeError("Only an offline viewer demo can run this check")
    instance = state["instance"]

    def run(op, **args):
        return json.loads(
            request("control.sock", {"op": op, "args": {"instance": instance, **args}})
        )["result"]

    initial = run("graphics")["values"]["ui_scale"]
    run("camera", input=[{"action": "reset"}])
    try:
        for line in sys.stdin:
            body = json.loads(line)
            op = body["op"]
            if op == "frame":
                display = body["displayHeight"]
                assert type(display) is int and 1 <= display <= 16384
                w, h = (640, 640) if body["square"] else (960, 540)
                for _ in range(3):
                    data = capture(instance, [w, h], 0, display)
                    time.sleep(0.16)
                rays, _, pixels = data.partition(b"\n")
                camera = run("camera", input=[{"action": "state"}])
                result = {
                    "image": image(w, h, pixels),
                    "camera": json.loads(rays),
                    "plate": camera["plate"],
                    "height": camera["plateExtent"][1] * display,
                }
            elif op == "graphics":
                changes = body.get("changes")
                if changes is None:
                    result = run(op)
                elif set(changes) == {"ui_scale"}:
                    result = run(op, changes=changes)
                else:
                    raise ValueError("unexpected setting")
            elif op == "camera":
                steps = body["input"]
                if not all(
                    s["action"] in {"state", "hover", "pointer_end"}
                    or s["action"] == "pointer_begin"
                    and s["button"] == 2
                    for s in steps
                ):
                    raise ValueError("unexpected gesture")
                result = run("camera", input=steps)
            else:
                raise ValueError("unexpected request")
            print(json.dumps(result), flush=True)
    finally:
        run("graphics", changes={"ui_scale": initial})


def check(page, proc):
    from preferences_smoke import ASSETS, ROOT, STATE, STATUS, URL

    STATUS.update(camera_gestures=True, camera_surface=True)
    frames = []
    hits = []
    errors = []
    requested = []
    page.on("pageerror", lambda e: errors.append(str(e)))

    def rpc(body):
        proc.stdin.write(json.dumps(body) + "\n")
        proc.stdin.flush()
        line = proc.stdout.readline()
        if not line:
            raise RuntimeError("Demo peer closed")
        return json.loads(line)

    def respond(route):
        req = route.request
        if not req.url.startswith(URL):
            return route.abort()
        path = urlsplit(req.url).path
        if path == "/api/state":
            return route.fulfill(json=STATE)
        if path == "/api/action":
            body = req.post_data_json
            if body["op"] == "graphics" and not body.get("action"):
                if body.get("changes"):
                    requested.append(body["changes"]["ui_scale"])
                return route.fulfill(json=rpc(body))
            if body["op"] == "scene":
                return route.fulfill(
                    json={"origin": STATUS["position"], "objects": [], "nearby": 0}
                )
            if body["op"] == "camera":
                steps = body["input"]
                if all(
                    s["action"] in {"state", "hover", "pointer_begin", "pointer_end"}
                    for s in steps
                ):
                    result = rpc(body)
                    hits.extend(
                        row.get("kind")
                        for row in result["pointers"]
                        if row.get("click")
                    )
                    return route.fulfill(json=result)
            return route.fulfill(json={})
        if path == "/api/frame":
            if len(frames) >= len(requested):
                return route.fulfill(status=202)
            body = req.post_data_json
            packet = rpc(
                {
                    "op": "frame",
                    "square": body.get("square", False),
                    "displayHeight": body["displayHeight"],
                }
            )
            pixels = base64.b64decode(packet.pop("image"))
            frames.append(packet)
            return route.fulfill(
                body=pixels,
                content_type="image/png",
                headers={"X-Cypher-Camera": json.dumps(packet["camera"])},
            )
        if path.startswith("/api/"):
            return route.fulfill(json={})
        name = Path(path).name or "index.html"
        folder = ROOT / "admin"
        if name.startswith("cypher-"):
            folder = ASSETS / "branding"
        if name in {"stars.bin", "milky_way.bin"}:
            folder = ASSETS / "stars"
        if not (folder / name).is_file():
            return route.fulfill(status=404)
        return route.fulfill(
            path=folder / name, content_type=mimetypes.guess_type(name)[0]
        )

    page.set_default_timeout(16000)
    page.route("**/*", respond)
    page.add_init_script("sessionStorage.cypher='fixture'")
    page.goto(URL)
    page.wait_for_selector("#manage")
    page.wait_for_function("Number.isFinite(cypherHostSetting('ui_scale'))")
    page.get_by_role("button", name="Open session").click()
    page.click("#enableViewport")
    checks = [125, 80, 200, 75, 100, 125, 100]
    for i, percent in enumerate(checks):
        mobile = i >= 5
        if i == 5:
            page.set_viewport_size({"width": 390, "height": 844})
            page.wait_for_timeout(450)
        page.evaluate("showPreferences(true,'layout')")
        slider = page.locator("#prefsScale")
        slider.wait_for(state="visible")
        slider.evaluate(
            """(s,v)=>{s.value=v;s.dispatchEvent(new Event('input',{bubbles:true}));s.dispatchEvent(new Event('change',{bubbles:true}));}""",
            percent,
        )
        page.wait_for_function(
            "v=>Math.round(cypherHostSetting('ui_scale')*100)===v && !document.getElementById('prefsScale').disabled",
            arg=percent,
        )
        page.evaluate("showPreferences(false)")
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline and (
            not frames or len(frames) != len(requested)
        ):
            page.wait_for_timeout(90)
        assert frames and len(frames) == len(requested)
        plate = frames[-1]["plate"]
        actual = frames[-1]["height"]
        page.wait_for_timeout(180)
        c = page.locator("#scene canvas.native")
        x, y = c.evaluate(
            """(c,p)=>{const r=c.getBoundingClientRect(),a=c.width/c.height,h=Math.min(r.height,r.width/a);
            return [r.left+r.width/2+(p[0]-.5)*h*a,r.top+r.height/2+(p[1]-.5)*h]}""",
            plate,
        )
        if "--screens" in sys.argv:
            page.screenshot(
                path=str(
                    ROOT.parents[1]
                    / ".scratch"
                    / (("mobile-" if mobile else "") + f"slider-{percent}.png")
                )
            )
        page.mouse.click(x, y, button="right")
        page.wait_for_selector("#contextProfile:visible")
        assert hits[-1] == "plate"
        page.keyboard.press("Escape")
        page.wait_for_selector("#objectMenu", state="hidden")
        print(
            "PASS phone slider" if mobile else "PASS browser slider",
            percent,
            "height",
            round(actual, 1),
            "nameplate menu",
            flush=True,
        )
    assert not errors, errors
    assert requested == [n / 100 for n in checks] and hits == ["plate"] * len(checks)
    base = frames[4]["height"]
    for n, frame in zip(checks, frames, strict=True):
        assert abs(frame["height"] - base * n / 100) < 2.8, (n, base, frame["height"])


if __name__ == "__main__":
    if "--stdio" in sys.argv:
        peer()
    else:
        from playwright.sync_api import sync_playwright

        with (
            subprocess.Popen(
                sys.argv[sys.argv.index("--") + 1 :],
                text=True,
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                encoding="utf8",
            ) as proc,
            sync_playwright() as pw,
        ):
            browser = pw.chromium.launch(
                channel="msedge" if "--edge" in sys.argv else None
            )
            try:
                check(browser.new_page(viewport={"width": 1440, "height": 900}), proc)
            finally:
                browser.close()
