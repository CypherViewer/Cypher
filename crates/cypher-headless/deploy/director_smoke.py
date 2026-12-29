"""Synthetic browser-only film and photo regression. No server or real avatar."""

import base64
import struct
import sys
import time

from playwright.sync_api import expect, sync_playwright
from toolbar_smoke import URL, respond


def check(page):
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.set_default_timeout(6000)
    page.add_init_script("""
        sessionStorage.cypher="fixture";
        localStorage.setItem("cypher-motion","reduce");
        localStorage.setItem("cypher-renderMode","native");
    """)
    # Real viewport decoder, canvas capture, browser encoder and video player.
    # Only the returned world frames and the viewer's Director state are synthetic.
    images = page.evaluate("""()=>{
        const c=document.createElement('canvas');c.width=320;c.height=180;
        return ['green','blue','orange'].map(t=>{
            const ctx=c.getContext('2d');ctx.fillStyle=t;ctx.fillRect(0,0,320,180);
            return c.toDataURL("image/jpeg").split(",")[1];
        });
    }""")
    frames = [base64.b64decode(data) for data in images]
    actions = []
    state = {
        "open": False,
        "keys": [],
        "selected": None,
        "time": 0,
        "duration": 0,
        "playing": False,
        "lens": 60,
        "roll": 0,
        "delay": 0,
        "shake": 0,
        "smooth": True,
        "ends": True,
        "focus": 3,
        "loop": False,
    }
    count = 0
    started = 0

    def fixture(route):
        nonlocal count, started
        req = route.request
        if req.url == URL + "api/action" and req.post_data_json.get("op") == "scene":
            return route.fulfill(
                json={"objects": [], "nearby": 0, "origin": [128, 128, 30]}
            )
        if req.url == URL + "api/frame":
            count += 1
            return route.fulfill(body=frames[count % 3], content_type="image/jpeg")
        if req.url == URL + "api/action" and req.post_data_json.get("op") == "director":
            body = req.post_data_json
            action = body["action"]
            actions.append(action)
            if action == "close":
                state.update(open=False, playing=False, taking=False)
            elif action == "open":
                state["open"] = True
            elif action == "add":
                keys = state["keys"]
                keys.append({"time": 3 * len(keys), "rest": False, "ease": "linear"})
                state.update(
                    selected=len(keys) - 1,
                    duration=keys[-1]["time"],
                    time=keys[-1]["time"],
                )
            elif action == "ease":
                state["keys"][body["index"]]["ease"] = body["value"]
            elif action == "play":
                state["playing"] = True
                started = time.monotonic()
            elif (
                action == "state"
                and state["playing"]
                and time.monotonic() - started > 2
            ):
                state.update(playing=False, time=3)
            elif action == "take_path":
                state["taking"] = True
            elif action == "finish_path":
                state["taking"] = False
            elif action == "dof":
                state["aperture"] = 2.8 if body["value"] else None
            elif action == "stop":
                state.update(playing=False, taking=False)
            return route.fulfill(json=state)
        return respond(route)

    page.route("**/*", fixture)
    page.goto(URL)
    page.click("#manage")
    page.click("#enableViewport")
    page.wait_for_selector('[data-camera="capture"]:enabled', state="attached")
    page.click("#takeStill")
    expect(page.locator("#photoSize")).to_have_text("320 × 180 px")
    page.click('[data-aspect="1:1"]')
    page.select_option("#photoGuide", label="Rule of thirds")
    page.select_option("#photoResolution", "custom")
    page.fill("#photoLong", "96")
    expect(page.locator("#photoSize")).to_have_text("96 × 96 px")
    with page.expect_download() as photo:
        page.click("#photoCapture")
    data = photo.value.path().read_bytes()
    assert data.startswith(b"\x89PNG") and struct.unpack(">II", data[16:24]) == (96, 96)
    page.select_option("#photoType", "jpeg")
    page.click("#window-photo [data-float=close]")
    with page.expect_download() as shot:
        page.keyboard.press("Control+Backquote")
    assert shot.value.path().read_bytes().startswith(b"\xff\xd8")
    print("PASS streamed photos, crop, custom dimensions, PNG/JPEG and save shortcut")

    page.click("#tabs [data-tab=director]")
    expect(page.locator("#directorTimeline")).to_be_visible()
    for n in (1, 2):
        page.click("[data-film=add]")
        expect(page.locator("#filmKeys button")).to_have_count(n)
    page.select_option("[data-edit=ease]", "in_out")
    page.click("[data-film=play]")
    expect(page.locator("[data-film=play]")).to_have_text("Stop")
    assert state["keys"][1]["ease"] == "in_out"
    page.keyboard.press("Escape")
    expect(page.locator("[data-film=play]")).to_have_text("Play")
    page.click("[data-film-tab=camera]")
    page.click("[data-film=take_path]")
    expect(page.locator("[data-film=cancel_path]")).to_be_visible()
    page.click("[data-film=take_path]")
    expect(page.locator("[data-film=cancel_path]")).to_be_hidden()
    page.click("[data-film-tab=look]")
    page.check("[data-edit=dof]")
    expect(page.locator("[data-edit=aperture]")).to_be_enabled()
    print(
        "PASS native Director command dispatch, keyframes, easing, Esc, path capture and lens"
    )

    page.click("[data-film-tab=output]")
    page.click("#filmRecord")
    expect(page.locator("#filmReview")).to_be_visible(timeout=10000)
    video = page.locator("#filmReview video")
    page.wait_for_function("document.querySelector('#filmReview video').readyState>=2")
    dimensions = video.evaluate("v=>[v.videoWidth,v.videoHeight]")
    assert dimensions == [320, 180], dimensions
    with page.expect_download() as film:
        page.click("#filmSave")
    assert film.value.path().stat().st_size > 500
    page.click("#filmDiscard")
    expect(video).to_be_hidden()
    page.set_viewport_size({"width": 390, "height": 800})
    assert page.locator("#window-director").evaluate("e=>e.scrollWidth<=e.clientWidth")
    page.click("#window-director [data-float=close]")
    expect(page.locator("#directorTimeline")).to_be_hidden()
    page.wait_for_timeout(200)
    assert "close" in actions
    assert not errors, errors
    print(
        "PASS playable local film, track auto-stop, download, discard and phone layout"
    )


if __name__ == "__main__":
    with sync_playwright() as pw:
        # Headless GPU sessions on Windows may expose captureStream but
        # supply zero frames for all codecs. Software canvas is deterministic.
        browser = pw.chromium.launch(
            channel="msedge" if "--edge" in sys.argv else None, args=["--disable-gpu"]
        )
        try:
            check(browser.new_page(viewport={"width": 1440, "height": 920}))
        finally:
            browser.close()
