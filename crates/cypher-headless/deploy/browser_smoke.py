"""Exercise desktop and mobile controls against a synthetic session only."""

import mimetypes
import os
import sys
from pathlib import Path

from playwright.sync_api import sync_playwright

os.chdir(Path(__file__).resolve().parents[1])
url = "https://cypher.invalid/"
with sync_playwright() as pw:
    browser = pw.chromium.launch(
        channel="msedge" if "--edge" in sys.argv else None,
        headless=True,
        args=["--enable-unsafe-swiftshader"],
    )
    page = browser.new_page(viewport={"width": 1600, "height": 900})
    page.set_default_timeout(22000)
    errors = []
    page.on("pageerror", lambda exc: errors.append(str(exc)))
    page.on(
        "response",
        lambda r: print(r.status, r.url.split("/")[-1]) if r.status >= 400 else None,
    )
    state = {
        "profiles": [
            {
                "name": "example" + str(i),
                "saved": True,
                "desired": True,
                "issue": "",
                "retry": 0,
                "status": {
                    "phase": "in_world",
                    "avatar": "Example " + str(i),
                    "position": [128, 128, 30],
                    "instance": "example",
                    "region": "Example landscape " + str(i),
                },
            }
            for i in (1, 2, 3)
        ],
        "metrics": {
            "cpu": 6,
            "free": 12000,
            "total": 16000,
            "rx": 14,
            "tx": 5,
            "extra": 11,
            "cores": 4,
            "uptime": 12000,
        },
        "events": [],
        "samples": [6] * 45,
    }
    renders = []
    scene = {
        "origin": [128, 128, 30],
        "objects": [
            [[128 + x, 128 + y, 30 + h / 2 - 1], [w, d, h], [0, 0, 0, 1], False]
            for x, y, w, d, h in [
                (-6, 4, 4, 4, 5),
                (7, 6, 5, 4, 7),
                (6, -1, 1, 1, 4),
                (-6, -2, 1, 1, 3),
                (0, 9, 6, 2, 2),
            ]
        ]
        + [[[131, 128, 30], [1, 1, 2], [0, 0, 0, 1], True]],
        "nearby": 7,
        "land": {
            "x": 96,
            "y": 96,
            "side": 33,
            "step": 2,
            "cm": [
                int(
                    2895 + max(abs(i % 33 - 16) - 4, 0) * 35 + max(i // 33 - 20, 0) * 45
                )
                for i in range(33 * 33)
            ],
        },
    }
    state["options"] = {
        "label": "Test host",
        "retries": 6,
        "cpu": 20,
        "memory": 512,
        "reserve": 1024,
    }
    scene["objects"].append(
        [
            [128, 128, 30],
            [2, 2, 2],
            [0, 0, 0, 1],
            False,
            [180, 100, 10, 255, 3, 1, 10],
            "fixture",
            "demo-seat",
        ]
    )
    actions = []

    def respond(route):
        path = route.request.url.split("/")[-1] or "index.html"
        if "/api/" in route.request.url:
            data = (
                state
                if path == "state"
                else {"token": "fixture"}
                if path == "pair"
                else {}
            )
            if path == "action" and route.request.post_data_json["op"] not in {
                "scene",
                "chat",
                "graphics",
                "people",
                "messages",
            }:
                actions.append(route.request.post_data_json)
            if path == "settings":
                state["options"] = route.request.post_data_json
            if path == "access":
                data = {"tailscale": True}
            if path == "action" and route.request.post_data_json.get("op") == "scene":
                data = scene
                renders.append(1)
            if path == "action" and route.request.post_data_json.get("op") == "chat":
                data = {
                    "messages": ["hello"],
                    "lines": [
                        {
                            "name": "Example 2",
                            "text": "hello",
                            "kind": "resident",
                            "volume": "normal",
                            "time": 1700000000,
                        }
                    ],
                }
            route.fulfill(json=data)
            return
        root = (
            Path("../../assets/branding")
            if path.startswith("cypher-")
            else Path("../../assets/stars")
            if path in {"stars.bin", "milky_way.bin"}
            else Path("admin")
        )
        route.fulfill(
            path=root / path,
            content_type=mimetypes.guess_type(path)[0] or "application/octet-stream",
            headers={
                "Content-Security-Policy": "default-src 'self'; img-src 'self' blob:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'; object-src 'none'"
            },
        )

    page.route("**/*", respond)
    if "--gl" in sys.argv:
        page.add_init_script("localStorage.setItem('cypher-backend','gl')")
    page.add_init_script("localStorage.setItem('cypher-renderMode','preview')")
    page.goto(url)
    page.click("#gate summary")
    page.fill("[name=code]", "fixture")
    page.click("#pair button")
    page.wait_for_selector("#intro", timeout=4500)
    page.wait_for_timeout(2100)
    page.wait_for_selector("#cards")
    assert not page.is_visible("#panel")
    page.click("#next")
    page.wait_for_timeout(550)
    page.set_viewport_size({"width": 390, "height": 844})
    page.wait_for_timeout(550)
    assert page.evaluate("document.body.scrollWidth <= innerWidth")
    page.click("#manage")
    page.wait_for_selector("#panel")
    assert page.is_visible("#world")
    assert len(renders) == 0
    page.click("#cypherMenu > summary")
    page.click("#nativeCommands summary:text-is('Me')")
    page.screenshot(path="../../.scratch/phone-menu.png")
    page.click("#nativeCommands [data-open=experiences]")
    page.wait_for_selector("#experiences")
    assert not page.is_visible("#movement")
    page.click("[data-window=experiences] [data-float=close]")
    # The legacy renderer remains independently testable, but account viewports now
    # request a native viewer. Exercise its controls directly in this fixture.
    page.evaluate("viewportEnabled = true; render(latest)")
    page.locator("#scene output").filter(has_text="nearby shapes").wait_for()
    print(page.locator("#gpuInfo").text_content())
    page.set_viewport_size({"width": 1440, "height": 920})
    page.wait_for_timeout(1500)
    page.click("#scene canvas", button="right")
    page.wait_for_selector("#contextSit")
    page.once("dialog", lambda d: d.accept())
    page.click("#contextSit")
    page.wait_for_timeout(450)
    assert any(a["op"] == "seat" and a["target"] == "demo-seat" for a in actions)
    actions.clear()
    page.click("#scene canvas")
    page.once("dialog", lambda d: d.accept())
    page.click("#touch", timeout=3000)
    page.click("#scene canvas")
    assert page.locator("#scene canvas").evaluate("c=>document.activeElement===c")
    for code in ("w", "c", "e", "Space"):
        page.keyboard.down(code)
        page.wait_for_timeout(430)
        page.keyboard.up(code)
        page.wait_for_timeout(120)
    start_walk = len(actions)
    page.keyboard.down("w")
    page.wait_for_timeout(110)
    page.keyboard.down("d")
    page.wait_for_timeout(190)
    page.keyboard.up("d")
    page.wait_for_timeout(190)
    page.keyboard.press("Space")
    page.keyboard.up("w")
    page.wait_for_timeout(180)
    walks = [a["degrees"] for a in actions[start_walk:] if a["op"] == "walk"]
    assert walks == [90, 45, 90], walks
    assert actions[-1]["op"] == "stop"
    if not page.is_visible("[data-drive=right]"):
        page.click("#moveToggle")
    page.locator("[data-drive=right]").hover()
    page.mouse.down()
    page.wait_for_timeout(420)
    page.mouse.up()
    page.wait_for_timeout(200)
    assert all(a["instance"] == "example" for a in actions)
    assert any(
        a["op"] == "walk" and a["degrees"] == 90 and a["ms"] == 600 for a in actions
    )
    assert actions[0]["target"] == "fixture" and {a["op"] for a in actions} == {
        "walk",
        "crouch",
        "jump",
        "stop",
        "touch",
    }
    assert actions[-1]["op"] == "stop"
    page.click("[data-window=move] [data-float=close]")
    page.click("#scene canvas")
    page.keyboard.down("w")
    page.wait_for_timeout(120)
    page.click("#settings")
    page.keyboard.up("w")
    page.wait_for_timeout(500)
    assert actions[-1]["op"] == "stop" and page.is_visible("#scene")
    page.click("[data-pref-page=layout]")
    assert page.input_value("#menuStyle") == "list"
    page.select_option("#menuStyle", "pie")
    page.click("[data-pref-page=system]")
    page.fill("#hostSettings [name=label]", "Demo")
    page.click("#hostSettings button")
    page.wait_for_timeout(380)
    assert state["options"]["label"] == "Demo"
    page.set_viewport_size({"width": 390, "height": 844})
    assert page.evaluate("document.body.scrollWidth <= innerWidth")
    page.set_viewport_size({"width": 1440, "height": 920})
    page.click("#donePrefs")
    page.wait_for_selector("#scene")
    page.locator("#scene output").filter(has_text="nearby shapes").wait_for()
    assert not page.is_visible("#drive") and not page.is_visible("#movement")
    page.click("#scene canvas", button="right")
    page.wait_for_selector("#objectMenu.pie #contextMore")
    page.screenshot(path="../../.scratch/pie-check.png")
    page.click("#contextMore")
    assert page.is_visible("#contextWaypoint")
    page.click("#contextBack")
    page.click("#contextClose")
    print("PASS: menu preference, pie submenus and hidden movement trays")
    pickable = scene["objects"].pop()
    page.click("#scene canvas")
    page.wait_for_timeout(1800)
    assert page.is_disabled("#touch")
    if not page.is_visible("[data-camera=above]"):
        page.click("#cameraToggle")
    page.click("[data-camera=above]")
    page.click("[data-camera=near]")
    page.click("[data-camera=reset]")
    page.click("#disableViewport")
    page.click("#sessionMenu summary")
    page.click("#sessionTools [data-tab=pathing]")
    assert not page.locator("#tabs [data-tab=experiences]").count()
    assert page.locator("#nativeCommands [data-open=experiences]").count() == 1
    page.click("#pathHere")
    page.fill("#pathForm [name=region]", "Other region")
    page.fill("#pathForm [name=Z]", "150")
    page.click("#pathAdd")
    assert "2 regions" in page.inner_text("#pathInfo")
    page.click("#pathList [aria-label='Move up']:enabled")
    assert page.locator("#pathList button").first.inner_text().startswith("1. Other")
    page.click("[data-window=pathing] [data-float=close]")
    page.click("#sessionMenu summary")
    page.click("#sessionTools [data-tab=pathing]")
    assert "2 points" in page.inner_text("#pathInfo")
    assert page.locator("#pathView").evaluate(
        "c=>c.width>100 && c.getContext('2d').getImageData(0,0,c.width,c.height).data.some(v=>v>0)"
    )
    assert not page.is_visible("#movement")
    page.wait_for_timeout(3500)
    page.screenshot(path="../../.scratch/pathing.png")
    page.click("#cypherMenu > summary")
    page.click("#nativeCommands summary:text-is('Me')")
    page.screenshot(path="../../.scratch/viewer-menu.png")
    page.keyboard.press("Escape")
    # The glass layout puts Conversations in the chat bar, outside the dock.
    assert page.locator("#quickChat [data-tab=chat]").count() == 1
    assert page.locator("#tabs button").evaluate_all(
        "items=>items.map(b=>b.getAttribute('aria-label').split(' (')[0])"
    ) == [
        "Speak",
        "Movement",
        "Camera",
        "Mouselook",
        "People",
        "Inventory",
        "Gestures",
        "Appearance",
        "Search",
        "Places",
        "Snapshot",
        "Director",
        "World Map",
        "Mini-Map",
        "Performance",
        "Sit on Ground / Stand Up",
        "Movement Lock",
        "Animation Override",
        "Preferences",
    ]
    for width in (390, 1440):
        page.set_viewport_size({"width": width, "height": 900})
        page.click("#moveToggle")
        page.wait_for_selector("#movement")
        page.screenshot(path=f"../../.scratch/movement-{width}.png")
        assert page.locator("#travelControls button").evaluate_all(
            "items=>items.length>0 && items.every(b=>b.clientHeight<60 && b.scrollWidth<=b.clientWidth+2)"
        )
        page.click("#moveToggle")
    print("PASS: context seat, multi-region 3D waypoints and reordering")
    page.click("#sessionMenu summary")
    page.click("#sessionTools [data-tab=account]")
    before = len(renders)
    page.wait_for_timeout(1500)
    assert before == len(renders)
    print("PASS: viewport opt-in, browser draw, camera and stop")
    page.click("#pictures summary")
    page.set_input_files("#portraitFile", "../../assets/branding/cypher-icon.png")
    page.set_input_files("#coverFile", "../../assets/branding/cypher-still.png")
    if not page.is_visible("#back"):
        page.click("#toggleRoster")
    page.click("#back")
    page.wait_for_selector("article.active .badge img")
    assert page.evaluate(
        "document.querySelector('article.active .cover img').naturalWidth>0"
    )
    print("PASS local preview images")
    page.click("#settings")
    page.click("[data-pref-page=accessibility]")
    page.check("#motion")
    page.click("#donePrefs")
    assert not page.is_visible("#prefs")
    assert page.evaluate("document.body.classList.contains('reduced')")
    print(
        "PASS: desktop/mobile account cards, manager navigation, preferences, transition"
    )
    # Native camera input is independent of the video stream. Pause one
    # transaction to make rapid focus changes reproducible on localhost.
    page.close()
    actions.clear()
    scene["objects"].append(pickable)
    page = browser.new_page(viewport={"width": 1440, "height": 900})
    page.on("pageerror", lambda exc: errors.append(str(exc)))
    for profile in state["profiles"]:
        profile["status"].update(
            desktop=True,
            camera_input=True,
            camera_keys=True,
            camera_gestures=True,
            camera_surface=True,
            camera_cursor=True,
            camera_hover_leave=True,
            camera_editor=True,
        )
    state["profiles"][0]["status"]["desktop"] = False
    promotions = []
    ops, delayed = [], []
    active = False
    hold = False
    pick_kind = "object"
    own_pick = True
    viewer = {
        "ban_lines": 1,
        "hover_tips_enabled": True,
        "hover_tips_land": True,
        "hover_tips_all_objects": False,
    }
    for key in (
        "terrain",
        "objects",
        "water",
        "sky",
        "avatars",
        "trees",
        "unloaded",
        "grass",
        "animesh",
        "particles",
        "clouds",
    ):
        viewer["draw_" + key] = True
    presets_seen = []

    def native(route):
        global active
        req = route.request
        if req.url.endswith("/api/frame"):
            return route.fulfill(status=202)
        if req.url.endswith("/api/action") and req.post_data_json["op"] == "enable_full_viewport":
            body = req.post_data_json
            promotions.append(body["name"])
            state["profiles"][0]["status"]["desktop"] = True
            return route.fulfill(json={})
        if req.url.endswith("/api/action") and req.post_data_json["op"] == "viewer":
            body = req.post_data_json
            action = body.get("action")
            if action == "cancel_mcp_activity":
                assert body["name"] == "example1" and body["instance"] == "example"
                state["profiles"][0]["status"]["mcp_activity"] = False
                return route.fulfill(json={"cancelled": True})
            if action == "inspect_selection":
                assert body["target"] == "selection:fixture"
                return route.fulfill(
                    json={
                        "facts": {
                            "name": "Test Box",
                            "description": "<b>Check</b>",
                            "owner": "Fixture",
                            "touch": "Activate",
                        }
                    }
                )
            if action in ("camera_views", "camera_view"):
                if action == "camera_view":
                    presets_seen.append(body["target"])
                return route.fulfill(
                    json={"views": [["shot-1", "Studio view"]], "locked": False}
                )
            if action == "draw_all":
                for key in viewer:
                    if key.startswith("draw_"):
                        viewer[key] = True
            elif action in viewer:
                viewer[action] = body.get("enabled", body.get("target"))
            return route.fulfill(json=viewer)
        if req.url.endswith("/api/action") and req.post_data_json["op"] == "camera":
            pointers = []
            for op in req.post_data_json["input"]:
                if op["action"] == "pointer_begin":
                    pointers.append(
                        {
                            "start": True,
                            "token": op["token"],
                            "walk": pick_kind == "plate",
                        }
                    )
                if op["action"] == "pointer_end":
                    pointers.append(
                        {
                            "token": op["token"],
                            "kind": "world"
                            if pick_kind in ("object", "land", "unloaded")
                            else pick_kind,
                            "site": "fixture:" + pick_kind
                            if pick_kind in ("plate", "land")
                            else None,
                            "point": [128, 128, 23],
                            "blocked": pick_kind not in ("land", "unloaded"),
                            "body": [
                                [128, 128, 23],
                                [1, 2, 3],
                                [0, 0, 0, 1],
                                False,
                                None,
                                "surface:fixture",
                                None,
                                {
                                    "face": 2,
                                    "open": True,
                                    "selection": "selection:fixture",
                                },
                            ]
                            if pick_kind == "object"
                            else None,
                            "click": op["click"],
                            "id": "fixture-resident" if pick_kind == "plate" else None,
                            "action": "Menu" if pick_kind == "plate" else None,
                            "self": own_pick,
                            "posture": "sit" if own_pick else None,
                            "travel": None
                            if own_pick
                            else {"target": "demo-travel", "recovery": False},
                        }
                    )
                ops.append(op)
                if op["action"] == "mouselook":
                    active = op["active"]
            if hold:
                delayed.append(route)
                return
            last = next((o for o in reversed(ops) if o["action"] == "hover"), None)
            cursor = [last["x"], last["y"]] if last and not last.get("away") else None
            return route.fulfill(
                json={
                    "mouselook": active,
                    "pointers": pointers,
                    "cursorAt": cursor,
                    "worldCursor": "touch" if cursor else None,
                }
            )
        return respond(route)

    page.route("**/*", native)
    page.add_init_script("""
        sessionStorage.cypher = 'fixture';
        localStorage.setItem('cypher-preferences-v1', JSON.stringify({
            twoKeySlots: true, 'bind-forward-2': 'Shift+KeyJ'
        }));
    """)
    page.goto(url)
    page.click("#manage")
    page.click("#enableViewport")
    canvas = page.locator("#scene canvas")
    page.wait_for_selector("#mouselookToggle:enabled", state="attached")
    assert promotions == ["example1"]
    assert not page.is_visible("#mcpActivity")
    state["profiles"][0]["status"]["mcp_activity"] = True
    page.wait_for_selector("#mcpActivity", state="visible")
    captures = os.environ.get("CYPHER_ACTIVITY_SMOKE_CAPTURE_DIR")
    if captures:
        Path(captures).mkdir(parents=True, exist_ok=True)
        page.screenshot(path=str(Path(captures) / "hosted-mcp-active.png"))
    page.click("#cancelMcpActivity")
    page.wait_for_selector("#mcpActivity", state="hidden")
    if captures:
        page.screenshot(path=str(Path(captures) / "hosted-mcp-cancelled.png"))
    assert state["profiles"][0]["status"]["mcp_activity"] is False
    # Rendering Types keeps the native flyout open while testing layers.
    page.click("#cypherMenu > summary")
    page.click("#advancedHeading")
    page.locator(".branchLabel", has_text="Rendering Types").hover()
    terrain = page.locator("[data-open=viewer-draw_terrain]")
    page.wait_for_selector("[data-open=viewer-draw_terrain][aria-pressed=true]")
    terrain.click()
    page.wait_for_selector("[data-open=viewer-draw_terrain][aria-pressed=false]")
    page.locator("[data-open=viewer-draw_water]").click()
    page.wait_for_selector("[data-open=viewer-draw_water][aria-pressed=false]")
    assert not viewer["draw_terrain"]
    page.screenshot(path="../../.scratch/render-layers.png")
    page.click("[data-open=viewer-draw_all]")
    page.wait_for_selector("[data-open=viewer-draw_all]:disabled", state="attached")
    assert viewer["draw_terrain"] and viewer["draw_water"]
    print("PASS rendering switches, consecutive changes and Show All")
    page.click("#cameraToggle")
    page.wait_for_selector("#camShot option[data-target]", state="attached")
    page.select_option("#camShot", label="Studio view")
    page.wait_for_timeout(180)
    assert presets_seen == ["shot-1"]
    page.click("#camPosition")
    page.wait_for_selector("#panel-cameraPosition")
    page.click("[data-window=cameraPosition] [data-float=close]")
    page.click("[data-window=camera] [data-float=close]")
    print("PASS native camera library selection and position window")
    canvas.focus()
    page.evaluate("monitor.camera('pose')")
    hold = True
    with page.expect_request(
        lambda r: r.url.endswith("/api/action") and r.post_data_json["op"] == "camera"
    ):
        page.keyboard.down("r")
    page.wait_for_timeout(180)
    page.keyboard.press("Enter")
    page.keyboard.up("r")
    assert page.locator("#quickChat input").evaluate(
        "el => el === document.activeElement"
    )
    hold = False
    assert len(delayed) == 1
    delayed.pop().fulfill(json={"mouselook": False})
    page.evaluate("monitor.camera('pose')")
    assert sum(op["action"] == "keys" for op in ops) == 1

    # Lifting a modifier first must stop a chord without stopping other keys.
    canvas.focus()
    page.keyboard.down("Shift")
    with page.expect_request(
        lambda r: r.url.endswith("/api/action") and r.post_data_json["op"] == "motion"
    ):
        page.keyboard.down("j")
    with page.expect_request(
        lambda r: r.url.endswith("/api/action") and r.post_data_json["op"] == "stop"
    ):
        page.keyboard.up("Shift")
    page.keyboard.up("j")
    page.keyboard.down("r")
    for key in ("Control", "Alt", "Shift", "ArrowRight"):
        page.keyboard.down(key)
    page.wait_for_timeout(150)
    assert any(op["action"] == "keys" and op["rates"][7] for op in ops)
    page.keyboard.up("Shift")
    page.evaluate("monitor.camera('pose')")
    start = len(ops)
    page.wait_for_timeout(120)
    after_shift = [op["rates"] for op in ops[start:] if op["action"] == "keys"]
    assert after_shift and all(rate[10] and not rate[7] for rate in after_shift)
    page.keyboard.up("Alt")
    page.keyboard.up("Control")
    page.evaluate("monitor.camera('pose')")
    start = len(ops)
    page.wait_for_timeout(160)
    page.keyboard.up("ArrowRight")
    page.keyboard.up("r")
    page.evaluate("monitor.camera('pose')")
    remaining = [op["rates"] for op in ops[start:] if op["action"] == "keys"]
    assert remaining and all(rate[10] and not rate[7] for rate in remaining)
    print("PASS: releasing modifiers stops only dependent movement and camera chords")
    page.click("#cameraToggle")
    page.wait_for_selector("#camObjectView")
    page.locator("#window-camera").screenshot(path="../../.scratch/camera-tools.png")
    assert page.locator("#camActions button").evaluate_all(
        "items => items.every(b => b.scrollWidth <= b.clientWidth + 1)"
    )
    canvas.click()
    page.evaluate("monitor.camera('pose')")
    assert not page.is_disabled("#touch")
    page.click("#camObjectView")
    assert page.get_attribute("#camObjectView", "aria-pressed") == "true"
    canvas.click()
    page.evaluate("monitor.camera('pose')")
    assert [
        op["action"] for op in ops if op["action"] in ("focus", "begin", "end")
    ] == ["focus", "begin", "end"]
    assert page.is_disabled("#touch")
    assert not any(a["op"] == "touch" for a in actions)
    page.click("#moveToggle")
    page.click("#window-camera [data-float=close]")
    assert page.get_attribute("#camObjectView", "aria-pressed") == "true"
    page.click("#window-move [data-float=close]")
    assert page.get_attribute("#camObjectView", "aria-pressed") == "false"
    print(
        "PASS: Object view focuses without touching and follows both Controls windows"
    )
    page.click("#cameraToggle")
    # Controlled denial must preserve focused motion without capturing chat.
    canvas.evaluate(
        "el => {el.requestPointerLock = () => Promise.reject(new Error('denied'))}"
    )
    page.click("#camMouselook")
    assert page.get_attribute("#mouselookToggle", "aria-pressed") == "true"
    start = len(ops)
    canvas.evaluate("""el => el.dispatchEvent(new PointerEvent("pointermove",
        {pointerType:"mouse",movementX:12,movementY:3}))""")
    # Leaving Mouselook deliberately cancels queued motion. Observe this
    # gesture before exiting, even when the entry request is still in flight.
    page.evaluate("monitor.camera('pose')")
    assert any(op["action"] == "look" for op in ops[start:])
    page.keyboard.press("Enter")
    page.evaluate("monitor.camera('pose')")
    assert [op["active"] for op in ops if op["action"] == "mouselook"] == [True, False]
    assert page.get_attribute("#mouselookToggle", "aria-pressed") == "false"
    canvas.evaluate("el => {delete el.requestPointerLock}")
    page.click("#camObjectView")
    canvas.focus()
    page.keyboard.press("m")
    # Edge can reject wait_for_function's eval under the real app CSP.
    # Observe the browser event without weakening the policy in this fixture.
    assert canvas.evaluate("""el => {
      const locked = () => document.pointerLockElement === el;
      if (locked()) return true;
      return new Promise(resolve => {
        const done = () => {
          clearTimeout(timer);
          document.removeEventListener("pointerlockchange", done);
          resolve(locked());
        };
        const timer = setTimeout(done, 3000);
        document.addEventListener("pointerlockchange", done);
      });
    }""")
    start = len(ops)
    page.mouse.down()
    page.mouse.up()
    page.evaluate("monitor.camera('pose')")
    assert {"action": "focus", "x": 0.5, "y": 0.5} in ops[start:]
    assert page.is_disabled("#touch")
    assert not any(a["op"] == "touch" for a in actions)
    page.evaluate("document.exitPointerLock()")
    page.wait_for_selector("#mouselookToggle[aria-pressed=false]", state="attached")
    page.evaluate("monitor.camera('pose')")
    assert not active
    print("PASS: delayed camera keys, chat focus, pointer lock, denial and release")
    page.click("#window-camera [data-float=close]")
    canvas.focus()
    old = len(actions)
    # Hold the ordered Stop longer than the viewer's double-tap window.
    stops = []

    def slow_stop(route):
        if route.request.post_data_json["op"] == "stop" and not stops:
            stops.append(route)
        else:
            route.fallback()

    page.route("**/api/action", slow_stop)
    # Dispatch in one task to keep both edges ahead of the first response.
    canvas.evaluate("""el => {
      for (const type of ["keydown", "keyup", "keydown"])
        el.dispatchEvent(new KeyboardEvent(type, {code:"ArrowUp", key:"ArrowUp"}));
    }""")
    page.wait_for_timeout(350)
    assert len(stops) == 1
    assert not any(v["op"] == "motion" for v in actions[old:])
    stops[0].fulfill(json={})
    page.unroute("**/api/action", slow_stop)
    page.wait_for_timeout(550)
    page.keyboard.up("ArrowUp")
    page.wait_for_timeout(200)
    pulses = [v for v in actions[old:] if v["op"] == "motion"]
    assert len(pulses) >= 2, pulses
    assert pulses[0]["tap"][0] == "forward" and 0 <= pulses[0]["tap"][1] < 250, pulses
    assert all("tap" not in pulse for pulse in pulses[1:]), pulses
    assert [v["op"] for v in actions[old:] if v["op"] in ("motion", "stop")][-1] == "stop"
    print("PASS: queued double tap survives a skipped first pulse and is not renewed")
    old = len(actions)
    for code in ["ArrowUp", "a", "PageUp"]:
        page.keyboard.down(code)
        page.wait_for_timeout(90)
    page.wait_for_timeout(380)
    for code in ["PageUp", "a", "ArrowUp"]:
        page.keyboard.up(code)
        page.wait_for_timeout(100)
    moves = [v["input"] for v in actions[old:] if v["op"] == "motion"]
    assert [1, 0, 0, 0] in moves and [1, 0, 0, 1] in moves, moves
    assert moves.count([1, 0, 1, 1]) >= 2, moves
    assert not any(v["op"] == "walk" for v in actions[old:])
    assert any(v["op"] == "stop" for v in actions[old:])
    page.keyboard.down("ArrowUp")
    page.wait_for_timeout(100)
    page.evaluate("document.querySelector('#scene canvas').blur()")
    page.keyboard.up("ArrowUp")
    page.wait_for_timeout(300)
    assert [v["op"] for v in actions if v["op"] in ("motion", "stop")][-1] == "stop"
    print(
        "PASS: native keyboard levels, diagonal, jump, renewal and focus-loss release"
    )
    canvas.focus()
    box = canvas.bounding_box()
    x = box["x"] + box["width"] / 2
    y = box["y"] + box["height"] / 2
    pick_kind = "plate"
    start = len(ops)
    page.mouse.move(x, y)
    page.mouse.down()
    page.wait_for_timeout(550)
    page.mouse.move(x + 65, y - 23, steps=6)
    page.mouse.up()
    page.evaluate("monitor.camera('pose')")
    events = [op for op in ops[start:] if op["action"].startswith("pointer_")]
    assert (
        events[0]["action"] == "pointer_begin" and events[-1]["action"] == "pointer_end"
    )
    assert events[0].get("hold")
    assert any("at" in step for step in events if step["action"] == "pointer_move")
    assert not events[-1]["click"]
    assert {op["token"] for op in events} == {events[0]["token"]}
    assert any(op["action"] == "pointer_keep" for op in events)
    assert abs(sum(op["x"] for op in events if op["action"] == "pointer_move") - 65) < 2
    assert not page.is_visible("#objectMenu")
    page.mouse.click(x, y)
    page.wait_for_selector("#contextProfile:visible")
    assert not page.is_visible("#contextTouch")
    assert not page.is_visible("#contextIM")
    page.keyboard.press("Escape")
    print("PASS: hosted nameplate hold, pointer routing and menu suppression on drag")

    def pie_check(name):
        page.wait_for_selector("#objectMenu.pie:visible")
        centers = page.eval_on_selector_all(
            "#objectMenu button:not([hidden]) span",
            """nodes=>nodes.map(el=>{
          const r=el.getBoundingClientRect(),x=r.left+r.width/2,y=r.top+r.height/2;
          return [el.parentElement.id,document.elementFromPoint(x,y)?.closest("button")?.id || null]
        })""",
        )
        assert all(a == b for a, b in centers), centers
        if "--screens" in sys.argv:
            page.locator("#objectMenu").screenshot(
                path=f"../../.scratch/context-{name}.png"
            )

    page.evaluate("document.getElementById('menuStyle').value='pie'")
    page.mouse.click(x, y, button="right")
    page.wait_for_selector("#contextMySit:visible")
    assert page.is_visible("#contextMyHeight")
    assert not page.is_visible("#contextMyStand")
    pie_check("own")
    page.click("#contextMyGroups")
    page.wait_for_selector("#window-groups:visible")
    page.evaluate("desktop.close('groups',false)")
    own_pick = False
    page.mouse.click(x, y, button="right")
    page.wait_for_selector("#contextAddFriend:visible")
    assert not page.is_visible("#contextMyGear")
    assert page.is_visible("#contextIM") and page.is_visible("#contextBlock")
    pie_check("resident")
    page.click("#contextMore")
    page.wait_for_selector("#contextRequest:visible")
    assert page.is_enabled("#contextFollow") and page.is_enabled("#contextGoTo")
    pie_check("residentMore")
    page.click("#contextBack")
    page.wait_for_selector("#contextBlock:visible")
    page.keyboard.press("Escape")
    page.evaluate("document.getElementById('menuStyle').value='list'")
    page.mouse.click(x, y, button="right")
    page.wait_for_selector("#contextConversation:visible")
    assert page.is_visible("#contextRequest") and page.is_visible("#contextOffer")
    assert page.is_visible("#contextAddFriend") and page.is_visible("#contextBlock")
    page.click("#contextZoom")
    page.wait_for_timeout(300)
    assert any(
        o["action"] == "zoom_site" and o["target"] == "fixture:plate" for o in ops
    )
    pick_kind = "land"
    page.mouse.click(x, y, button="right")
    page.wait_for_selector("#contextWalk:visible")
    assert page.is_enabled("#contextEdit")
    page.click("#contextFocus")
    page.wait_for_timeout(300)
    assert any(
        o["action"] == "focus_site" and o["target"] == "fixture:land" for o in ops
    )
    pick_kind = "unloaded"
    page.mouse.click(x, y, button="right")
    page.wait_for_selector("#contextEdit:visible")
    assert page.is_disabled("#contextEdit") and not page.is_visible("#contextWalk")
    page.keyboard.press("Escape")
    print(
        "PASS avatar and land camera actions retain their original native pick, unloaded land refused"
    )
    own_pick = True
    print(
        "PASS: self and nearby avatar menu slices, navigation, posture and review actions"
    )
    pick_kind = "object"
    page.mouse.click(x, y, button="right")
    page.wait_for_selector("#contextTouch:visible")
    assert not page.is_disabled("#contextTouch") and page.is_disabled("#contextSit")
    assert page.is_visible("#contextOpen")
    assert not next(
        step for step in reversed(ops) if step["action"] == "pointer_begin"
    ).get("hold")
    page.click("#contextInspect")
    page.wait_for_selector("#selectionFacts:visible")
    assert "Face" in page.inner_text("#selectionDetail")
    page.wait_for_timeout(750)
    assert page.is_visible("#selectionFacts")
    assert "Test Box" in page.inner_text("#selectionTitle")
    assert "<b>Check</b>" in page.inner_text("#selectionDetail")
    assert not page.locator("#selectionDetail b").count()
    page.click("#contextZoom")
    page.wait_for_timeout(200)
    assert any(
        o["action"] == "zoom_selection" and o.get("target") == "selection:fixture"
        for o in ops
    )
    print(
        "PASS: menu follows original pick, exact zoom, async escaped details and mouse holds"
    )
    page.keyboard.press("Escape")
    page.wait_for_selector("#objectMenu", state="hidden")
    pick_kind = "world"
    page.mouse.click(x, y, button="right")
    page.wait_for_selector("#contextTouch:visible")
    assert page.is_disabled("#contextTouch") and page.is_disabled("#contextSit")
    assert not page.is_visible("#contextGroundTeleport")
    page.keyboard.press("Escape")
    print(
        "PASS: native surface descriptor survives preview refresh, missing preview roots stay objects"
    )
    canvas.focus()
    page.mouse.move(x - 50, y + 10)
    page.mouse.move(x - 34, y + 24)
    page.wait_for_selector("#scene canvas.canTouch", timeout=3000)
    page.mouse.move(1, 1)
    page.wait_for_timeout(180)
    assert [op for op in ops if op["action"] == "hover"][-1].get("away")
    assert not page.locator("#scene canvas.canTouch").count()
    page.mouse.move(x, y)
    page.keyboard.down("Alt")
    before = len(ops)
    page.mouse.down()
    page.mouse.move(x + 8, y + 27)
    page.wait_for_timeout(80)
    page.keyboard.down("Control")
    page.mouse.move(x + 39, y + 49)
    page.keyboard.down("Shift")
    page.mouse.move(x + 74, y + 65)
    page.mouse.up()
    page.keyboard.up("Shift")
    page.keyboard.up("Control")
    page.keyboard.up("Alt")
    page.evaluate("monitor.camera('pose')")
    page.wait_for_timeout(180)
    sent = ops[before:]
    assert {"focus", "begin", "drag", "end"}.issubset({o["action"] for o in sent}), sent
    assert [(o["ctrl"], o["shift"]) for o in sent if o["action"] == "drag"] == [
        (False, False),
        (True, False),
        (True, True),
    ], sent
    assert page.evaluate("document.pointerLockElement===null")
    assert not page.is_visible("#objectMenu")
    print("PASS: Alt drag, modifier changes, hover exit and pointer release")
    # Real pointer capture and button chords, with the browser's optional
    # relative lock unavailable. Keep a record of the initiating pointer.
    canvas.evaluate("""el=>{
        el.requestPointerLock=()=>Promise.reject(new Error("fixture"));
        el.addEventListener('pointerdown',e=>window.lastPointer=e.pointerId);
    }""")

    def camera_since(begin):
        page.evaluate("monitor.camera('pose')")
        return ops[begin:]

    def captured():
        return canvas.evaluate("el=>el.hasPointerCapture(window.lastPointer)")

    page.mouse.move(x, y)
    page.keyboard.down("Alt")
    start = len(ops)
    page.mouse.down()
    page.mouse.move(x + 10, y + 20)
    assert captured()
    page.keyboard.press("Escape")
    assert not captured()
    page.mouse.move(x + 35, y + 30)
    page.mouse.up()
    page.keyboard.up("Alt")
    sent = [o["action"] for o in camera_since(start)]
    assert sent.count("drag") == 1 and sent.count("end") == 1 and "reset" not in sent, (
        sent
    )

    start = len(ops)
    page.mouse.down(button="middle")
    page.mouse.move(x + 45, y + 55)
    assert captured()
    canvas.evaluate("el=>el.blur()")
    assert not captured()
    page.mouse.move(x + 82, y + 55)
    page.mouse.up(button="middle")
    sent = camera_since(start)
    assert [(o["ctrl"], o["shift"]) for o in sent if o["action"] == "drag"] == [
        (True, True)
    ]
    assert sum(o["action"] == "end" for o in sent) == 1
    canvas.focus()
    assert page.evaluate("monitor.pickBuild(false)")
    page.keyboard.press("Escape")
    assert canvas.get_attribute("data-build-pick") is None
    print(
        "PASS: Alt+Escape and focus loss release captured zoom, middle pan and selection"
    )

    # Chromium reports a non-final mouse release as pointermove. Stop
    # steering immediately even when the walk button remains held.
    pick_kind = "plate"
    for steer, walk in [("left", "right"), ("right", "left")]:
        page.mouse.move(x, y)
        start = len(ops)
        page.mouse.down(button=steer)
        camera_since(start)
        with page.expect_request(
            lambda r: (
                r.url.endswith("/api/action") and r.post_data_json["op"] == "motion"
            ),
            timeout=3000,
        ):
            page.mouse.down(button=walk)
        with page.expect_request(
            lambda r: (
                r.url.endswith("/api/action") and r.post_data_json["op"] == "stop"
            ),
            timeout=3000,
        ):
            page.mouse.up(button=steer)
        assert not captured()
        page.mouse.move(x + 30, y)
        page.mouse.up(button=walk)
        events = [o for o in camera_since(start) if o["action"].startswith("pointer_")]
        assert [o["action"] for o in events if o["action"] != "pointer_keep"] == [
            "pointer_begin",
            "pointer_chord",
            "pointer_end",
        ], events
        assert not events[-1]["click"]
        assert not page.is_visible("#objectMenu")
    print("PASS: steering button released first stops walking in both mouse orders")

    # A held browser reply cannot open a nameplate menu over a new focus.
    page.mouse.down()
    camera_since(len(ops))
    hold = True
    with page.expect_request(
        lambda r: (
            r.url.endswith("/api/action")
            and r.post_data_json["op"] == "camera"
            and any(o["action"] == "pointer_end" for o in r.post_data_json["input"])
        ),
        timeout=3000,
    ):
        page.mouse.up()
    canvas.evaluate("el=>el.blur()")
    hold = False
    end = next(o for o in reversed(ops) if o["action"] == "pointer_end")
    assert end["click"]
    delayed.pop().fulfill(
        json={
            "pointers": [
                {
                    "token": end["token"],
                    "kind": "plate",
                    "click": True,
                    "id": "fixture-resident",
                    "action": "Menu",
                }
            ]
        }
    )
    camera_since(len(ops))
    assert not page.is_visible("#objectMenu")

    panel = page.context.new_cdp_session(page)

    def fingers(event, *offsets):
        panel.send(
            "Input.dispatchTouchEvent",
            {
                "type": event,
                "touchPoints": [
                    {"x": x + dx, "y": y, "id": i + 1} for i, dx in enumerate(offsets)
                ],
            },
        )

    start = len(ops)
    fingers("touchStart", 0)
    page.wait_for_selector("#contextProfile:visible", timeout=3000)
    fingers("touchEnd")
    buttons = [o for o in camera_since(start) if o["action"] == "pointer_begin"]
    assert len(buttons) == 1 and buttons[0]["button"] == 2 and not buttons[0]["hold"], (
        buttons
    )
    page.keyboard.press("Escape")

    start = len(ops)
    fingers("touchStart", -35, 35)
    fingers("touchMove", -50, 70)
    sent = camera_since(start)
    assert {"wheel", "pan"}.issubset({o["action"] for o in sent}), sent
    assert not any(o["action"].startswith("pointer_") for o in sent)
    canvas.evaluate("el=>el.blur()")
    assert not captured()
    start = len(ops)
    fingers("touchMove", -70, 90)
    fingers("touchEnd")
    assert not any(
        o["action"] in ("wheel", "pan", "pointer_begin") for o in camera_since(start)
    )
    assert not page.is_visible("#objectMenu")
    print(
        "PASS: stale clicks suppressed, hold performs native right pick, pinch avoids primary actions"
    )
    pick_kind = "object"
    canvas.focus()
    page.keyboard.press("m")
    camera_since(len(ops))
    assert active
    start = len(ops)
    fingers("touchStart", 0)
    fingers("touchMove", 35)
    fingers("touchEnd")
    sent = camera_since(start)
    assert any(o["action"] == "look" and o["x"] > 0 for o in sent), sent
    assert not any(o["action"] in ("pointer_begin", "pan", "orbit") for o in sent)
    start = len(ops)
    page.mouse.click(x + 64, y + 36)
    fingers("touchStart", -60)
    fingers("touchEnd")
    fingers("touchStart", 70)
    page.wait_for_timeout(650)
    fingers("touchEnd")
    sent = camera_since(start)
    aims = [o for o in sent if o["action"] == "pointer_begin"]
    assert [(o["button"], o["x"], o["y"]) for o in aims] == [
        (0, 0.5, 0.5),
        (0, 0.5, 0.5),
        (2, 0.5, 0.5),
    ], sent
    assert [o["click"] for o in sent if o["action"] == "pointer_end"] == [
        True,
        True,
        False,
    ]
    panel.detach()
    start = len(ops)
    page.keyboard.press("Escape")
    assert any(o["action"] == "reset" for o in camera_since(start))
    assert not active
    print("PASS: Mouselook swipes, centred crosshair, hold zoom and denied mouse lock")

    # A viewport detach cannot discard a release waiting behind a slow
    # host pick, or send a hold/drag after the world window disappears.
    def camera_event(r, action):
        return (
            r.url.endswith("/api/action")
            and r.post_data_json["op"] == "camera"
            and any(o["action"] == action for o in r.post_data_json["input"])
        )

    start = len(ops)
    hold = True
    with page.expect_request(lambda r: camera_event(r, "pointer_begin"), timeout=3000):
        page.mouse.down()
    page.wait_for_timeout(500)
    page.mouse.move(x + 80, y + 60)
    page.evaluate("document.querySelector('#disableViewport').click()")
    assert not captured()
    page.mouse.up()
    hold = False
    with page.expect_response(
        lambda r: camera_event(r.request, "pointer_end"), timeout=3000
    ):
        delayed.pop().fulfill(json={})
    events = [o for o in ops[start:] if o["action"].startswith("pointer_")]
    assert [o["action"] for o in events] == ["pointer_begin", "pointer_end"], events
    assert events[0]["token"] == events[-1]["token"] and not events[-1]["click"]
    print("PASS: viewport detach retains scoped release, never a queued hold or drag")
    assert page.evaluate("""async()=>{
      const encoder=new TextEncoder();
      const metadata=encoder.encode(JSON.stringify([[1,2,3],[2,3,4],[3,4,5],[4,5,6]]));
      const bytes=tag=>new Uint8Array([0,0,0,20,0,metadata.length,tag,...metadata,...new Uint8Array(20)]);
      const answer=[];
      const all=new Uint8Array([...bytes(72),...bytes(74)]);
      function mk(data){return new ReadableStream({start(c){for(const part of data)c.enqueue(part);c.close()}})}
      await readFrames(mk([all.slice(0,1),all.slice(1,4),all.slice(4,21),all.slice(21)]),
        async (data,h264,camera)=>{answer.push([data.length,h264,camera[0][2]]);return true;});
      for(const data of [all.slice(0,3),all.slice(0,29),all.slice(0,-5),bytes(1),new Uint8Array(7).fill(255)]){
        let rejected=false;
        try{await readFrames(mk([data]),()=>true);}catch{rejected=true;}
        if(!rejected)return false;
      }
      return JSON.stringify(answer)===JSON.stringify([[20,true,3],[20,false,3]]);
    }""")
    print(
        "PASS: frame decoder handles fragmented, coalesced, oversized and truncated camera/video packets"
    )
    assert not any(a["op"] == "touch" for a in actions)
    assert not errors, errors
    browser.close()
