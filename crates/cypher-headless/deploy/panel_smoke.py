"""Verify actual viewer tool bodies in Edge against the disposable desktopdemo.

Run --stdio on the Linux host. On the browser machine pass -- followed by
the command to run that peer (normally ssh and the remote Python command).
No control port is published. With no peer, exercise the GPU and CPU painters
against a tiny generated fixture.
"""

import base64
import json
import mimetypes
import struct
import subprocess
import sys
import uuid
import zlib
from pathlib import Path
from urllib.parse import urlsplit


def peer():
    from desktop_smoke import request, status

    state = status()
    if not state.get("demo") or not state.get("desktop"):
        raise RuntimeError("Only the offline viewer is allowed")
    instance = state["instance"]
    allowed = {
        "panel": None,
        "calculate": None,
        "viewer": {"state"},
        "places": {"landmarks", "favorites", "history", "land", "region"},
        "social": {"profile", "groups", "blocked"},
        "avatar": {"gestures", "appearance", "ao", "movelock"},
    }
    for line in sys.stdin:
        body = json.loads(line)
        op = body["op"]
        if op not in allowed or (allowed[op] and body.get("action") not in allowed[op]):
            raise ValueError("Unexpected smoke operation")
        args = {k: body[k] for k in ("query", "input", "target", "action") if k in body}
        args["instance"] = instance
        wire = request("control.sock", {"op": op, "args": args})
        print(json.dumps(json.loads(wire)), flush=True)


def sample():
    packet = bytearray(b"CUI1")
    packet.extend(struct.pack("<7I", 1, 0, 0, 0, 0, 1, 1))
    packet.extend(bytes([255] * 4))
    packet.extend(struct.pack("<III4fII", 0, 1, 0, 0, 0, 100, 120, 4, 6))
    for x, y in [(10, 20), (95, 20), (95, 105), (10, 105)]:
        packet.extend(struct.pack("<4f4B", x, y, 0, 0, 10, 160, 80, 255))
    packet.extend(struct.pack("<6I", 0, 1, 2, 0, 2, 3))
    return base64.b64encode(zlib.compress(packet)).decode()


def inventory_frames(page):
    """Replay only the synthetic frame fixture produced by the Rust test."""
    scratch = Path(__file__).resolve().parents[3] / ".scratch"
    for style in ("aurora", "classic"):
        frames = json.loads((scratch / f"inventory-{style}.json").read_bytes())
        assert len(frames) >= 2
        for software in (False, True):
            urls = page.evaluate(
                """async ([frames, software]) => {
                    const canvas = document.createElement("canvas");
                    canvas.width = 440;
                    canvas.height = 570;
                    const painter = cypherPanelPainter(canvas, software);
                    // The native body is transparent over the shell's panel.
                    const capture = canvas.cloneNode();
                    const ctx = capture.getContext("2d");
                    ctx.fillStyle = getComputedStyle(document.documentElement).getPropertyValue("--panel").trim();
                    const captures = [];
                    try {
                        for (const frame of frames) {
                            if (captures.length === frames.length - 1) {
                                canvas.width = capture.width = 900;
                                canvas.height = capture.height = 600;
                                ctx.fillStyle = getComputedStyle(document.documentElement).getPropertyValue("--panel").trim();
                            }
                            painter.draw(await cypherPanelFrame(frame));
                            ctx.fillRect(0, 0, capture.width, capture.height);
                            ctx.drawImage(canvas, 0, 0);
                            captures.push(capture.toDataURL());
                        }
                    } finally {
                        painter.destroy();
                    }
                    return [captures.at(-2), captures.at(-1)];
                }""",
                [frames, software],
            )
            for layout, url in zip(("single", "dual"), urls):
                data = base64.b64decode(url.split(",", 1)[1], validate=True)
                assert len(data) > 10000, (style, layout, len(data))
                backend = "cpu" if software else "gpu"
                (scratch / f"inventory-{style}-{layout}-{backend}.png").write_bytes(data)
            assert urls[0] != urls[1], "dual-pane click should change the painted UI"
        print("PASS native Inventory packet replay", style, flush=True)


def check(page, proc, names):
    from preferences_smoke import ASSETS, ROOT, STATE, URL

    def rpc(body):
        proc.stdin.write(json.dumps(body) + "\n")
        proc.stdin.flush()
        payload = proc.stdout.readline()
        if not payload:
            raise RuntimeError("Demo peer closed.")
        return json.loads(payload)

    calls, errors, failures, catalog = [], [], [], []
    panels = []
    page.on("pageerror", lambda exc: errors.append(str(exc)))

    def respond(route):
        req = route.request
        if not req.url.startswith(URL):
            return route.abort()
        path = urlsplit(req.url).path
        if path == "/api/state":
            return route.fulfill(json=STATE)
        if path == "/api/action":
            body = req.post_data_json
            if not proc and body["op"] == "items" and body["action"] == "catalog":
                catalog.append(body["input"])
                return route.fulfill(
                    json={"rows": [], "count": 0, "limit": 64, "offset": 0}
                )
            if (
                not proc
                and body["op"] == "panel"
                and body["target"] in {"nativePreferences", "nativeInventory", "cameraControls", "cameraPosition"}
            ):
                data = body["input"]
                panels.append((body["target"], data))
                if data.get("close"):
                    return route.fulfill(json={"open": False, "generation": data["generation"] + 1})
                events = data["events"]
                calls.append((body["target"], events, 0))
                released = any(
                    event.get("t") == "button" and not event["down"] for event in events
                )
                return route.fulfill(
                    json={
                        "generation": data["generation"] + 1,
                        "open": True,
                        "packet": sample() if not data["generation"] else None,
                        "launch": "cameraPosition"
                        if body["target"] == "cameraControls" and any(
                            event.get("t") == "button" and not event["down"] and event["x"] >= 0
                            for event in events
                        )
                        else None,
                        "adjusted": released and body["target"] == "nativePreferences",
                        "fitWidth": 900 if body["target"] == "nativeInventory" and data["generation"] else None,
                        "reveal": "synthetic-handoff"
                        if data.get("reveal") and body["target"] == "nativeInventory"
                        else None,
                    }
                )
            if proc and body["op"] == "panel":
                result = rpc(body)
                if "error" in result:
                    failures.append(result["error"])
                    return route.fulfill(status=400, json=result)
                frame = result["result"]
                calls.append(
                    (
                        body["target"],
                        body["input"]["events"],
                        len(frame.get("packet") or ""),
                    )
                )
                return route.fulfill(json=frame)
            return route.fulfill(json={})
        if path.startswith("/api/"):
            return route.fulfill(json={})
        name = Path(path).name or "index.html"
        folder = ROOT / "admin"
        if name.startswith("cypher-"):
            folder = ASSETS / "branding"
        elif name in {"stars.bin", "milky_way.bin"}:
            folder = ASSETS / "stars"
        if not (folder / name).is_file():
            return route.fulfill(status=404)
        return route.fulfill(
            path=folder / name, content_type=mimetypes.guess_type(name)[0]
        )

    page.set_default_timeout(13000)
    page.route("**/*", respond)
    page.add_init_script("sessionStorage.cypher='fixture'")
    page.goto(URL)
    page.wait_for_selector("#manage")
    page.get_by_role("button", name="Open session").click()
    assert not errors, errors
    if "--inventory-frames" in sys.argv:
        inventory_frames(page)
    for software in [True, False]:
        actual = page.evaluate(
            """async ([packet,soft])=>{
          const canvas=document.createElement('canvas');
          canvas.width=120;canvas.height=128;
          const painter=cypherPanelPainter(canvas,soft);
          painter.draw(await cypherPanelFrame(packet));
          const view=document.createElement('canvas').getContext('2d');
          view.drawImage(canvas,0,0);
          const sample=(x,y)=>Array.from(view.getImageData(x,y,1,1).data);
          const values=[sample(48,53),sample(107,42)];
          painter.destroy();return values;
        }""",
            [sample(), software],
        )
        assert actual == [[10, 160, 80, 255], [0, 0, 0, 0]], actual
    print(
        "PASS panel atlas, clipping, triangles and alpha on both rendering paths",
        flush=True,
    )
    if not proc:
        assert page.evaluate("""() => Object.entries(nativePanelCatalogue).every(
          ([name, panel]) =>
            document.querySelectorAll("#window-" + name + " #panel-" + name).length === 1 &&
            (!panel.menu || document.querySelectorAll(
              '#nativeCommands [data-open="' + name + '"]').length === 1)
        )""")
        # Exercise the real floater registration and input bridge offline. The
        # optional native demo peer below checks the actual egui widgets.
        assert (
            page.locator("#nativeCommands [data-open=nativePreferences]").count() == 1
        )
        page.evaluate("""()=>{
            window.nativeRefresh=0;
            document.addEventListener("cypher-native-settings-changed",()=>window.nativeRefresh++);
            openTool("nativePreferences");
        }""")
        canvas = page.locator("#panel-nativePreferences canvas[data-keyboard]")
        canvas.click(position={"x": 45, "y": 35})
        canvas.press("Tab")
        page.wait_for_function("window.nativeRefresh>0")
        page.wait_for_timeout(300)
        sent = [event for _, events, _ in calls for event in events]
        assert any(event["t"] == "key" and event["down"] for event in sent), sent
        assert not errors, errors
        page.evaluate("desktop.close('nativePreferences')")
        print(
            "PASS Viewer Preferences registration, pointer, keyboard and settings refresh",
            flush=True,
        )
        page.evaluate("openTool('cameraControls')")
        camera = page.locator("#panel-cameraControls canvas[data-keyboard]")
        camera.focus()
        camera.hover(position={"x": 45, "y": 35})
        page.mouse.down()
        page.wait_for_timeout(150)
        camera.evaluate("el => el.blur()")
        page.mouse.up()
        page.wait_for_timeout(300)
        assert any(
            event["t"] == "button" and not event["down"] and event["x"] == -1
            for target, events, _ in calls if target == "cameraControls" for event in events
        )
        camera.click(position={"x": 45, "y": 35})
        page.locator("#panel-cameraPosition canvas[data-keyboard]").wait_for()
        camera.focus()
        page.keyboard.down("ArrowRight")
        page.locator("#panel-cameraPosition canvas").focus()
        page.keyboard.up("ArrowRight")
        for _ in range(60):
            if any(event["t"] == "key" and not event["down"] and event["value"] == "ArrowRight"
                   for name, data in panels if name == "cameraControls" and not data["focused"]
                   for event in data["events"]):
                break
            page.wait_for_timeout(50)
        else:
            raise AssertionError("Focus transfer did not release the held key")
        assert len({data["client"] for _, data in panels}) == 1
        assert len({data["id"] for name, data in panels if name.startswith("camera")}) == 2
        page.evaluate("desktop.close('cameraPosition');desktop.close('cameraControls')")
        for _ in range(60):
            if any(name == "cameraControls" and data.get("close") for name, data in panels):
                break
            page.wait_for_timeout(50)
        else:
            raise AssertionError("Camera close never released the native surface")
        print("PASS shared client, independent surfaces, focus transfer and explicit close", flush=True)
        print("PASS Camera Controls opens Camera Position", flush=True)
        assert page.locator("#nativeCommands [data-open=nativeInventory]").count() == 0
        page.locator("#nativeCommands [data-open=folders]").evaluate("button => button.click()")
        canvas = page.locator("#panel-nativeInventory canvas[data-keyboard]")
        canvas.click(position={"x": 45, "y": 35})
        canvas.press("Control+a")
        for _ in range(50):
            keys = [e for name, events, _ in calls if name == "nativeInventory"
                    for e in events if e["t"] == "key" and e["down"]]
            if keys:
                break
            page.wait_for_timeout(50)
        assert any(k["value"].lower() == "a" and k["m"] & 2 for k in keys), keys
        assert not any(e["t"] == "text" for name, events, _ in calls
                       if name == "nativeInventory" for e in events)
        assert not page.locator("#window-folders").is_visible()
        assert page.locator("#window-nativeInventory").bounding_box()["width"] >= 900
        page.locator("#window-nativeInventory .windowSwitch").click()
        page.locator("#window-folders").wait_for(state="visible")
        for _ in range(20):
            if catalog:
                break
            page.wait_for_timeout(50)
        assert any(
            item.get("reveal") == "synthetic-handoff"
            and item.get("source") == "native"
            and item.get("mode") == "search"
            for item in catalog
        ), catalog
        assert not errors, errors
        page.evaluate("desktop.close('folders');desktop.close('nativeInventory')")
        dock = page.locator("#bottomBar [data-tab=folders]")
        dock.evaluate("button => button.click()")
        canvas.wait_for()
        assert dock.get_attribute("aria-pressed") == "true"
        page.keyboard.press("Control+i")
        page.locator("#window-nativeInventory").wait_for(state="hidden")
        assert not page.locator("#window-folders").is_visible()
        print("PASS native Inventory menu, toolbar, shortcut and opaque handoff", flush=True)
        # Delay the first panel reply across an account switch. A late
        # launch must be ignored, and cleanup routed to its original account.
        result = page.evaluate("""async packet => {
          const requests = [], launches = [];
          let reply;
          const pending = new Promise(resolve => { reply = resolve; });
          const send = async (scope, target, input) => {
            requests.push({ scope, input });
            if (input.close) return;
            if (scope.instance === "a") return pending;
            return { generation: input.generation + 1, packet, open: true };
          };
          const host = createNativePanels(send, name => launches.push(name), () => {});
          const names = new Set(["cameraControls"]);
          const root = document.getElementById("panel-cameraControls");
          document.body.append(root);
          root.style.cssText = "display:block;width:400px;height:400px";
          async function until(test) {
            for (let i = 0; i < 250; i++) {
              if (test()) return;
              await new Promise(resolve => setTimeout(resolve, 20));
            }
            throw Error("Timed out waiting for panel lifecycle");
          }
          host.update(names, { name: "first", instance: "a" });
          await until(() => requests.length);
          host.update(names, { name: "second", instance: "b" });
          await until(() => root.querySelector("canvas[data-keyboard]"));
          reply({ generation: 1, open: true, launch: "cameraPosition", packet });
          await until(() => requests.some(r => r.scope.instance === "a" && r.input.close));
          host.update(new Set(), null);
          return { requests, launches };
        }""", sample())
        assert not result["launches"]
        requests = result["requests"]
        first = requests[0]["input"]
        retired = next(r for r in requests if r["input"].get("close") and r["scope"]["instance"] == "a")
        assert retired["input"]["id"] == first["id"] and retired["input"]["generation"] == 1
        assert all(r["input"]["client"] != first["client"] for r in requests if r["scope"]["instance"] == "b")
        assert not errors, errors
        print("PASS delayed frame retired under original account without a stale launch", flush=True)
        return
    for body in [
        {"op": "calculate", "query": "calc 6*7"},
        {"op": "calculate", "query": "rolld 1d6"},
        {"op": "viewer", "action": "state"},
        *(
            {"op": "places", "action": k}
            for k in ["landmarks", "favorites", "history", "land", "region"]
        ),
        *({"op": "social", "action": k} for k in ["profile", "groups", "blocked"]),
        *(
            {"op": "avatar", "action": k}
            for k in ["gestures", "appearance", "ao", "movelock"]
        ),
    ]:
        response = rpc(body)
        if "error" in response:
            print(
                "UNAVAILABLE in demo",
                body["op"],
                body.get("action"),
                response["error"],
                flush=True,
            )
        else:
            assert isinstance(response["result"], dict)
            if body.get("query") == "calc 6*7":
                assert "42" in str(response["result"]["lines"])
            print("PASS", body["op"], body.get("action", "local"), flush=True)
    base = {
        "op": "panel",
        "target": "beacons",
        "input": {
            "id": str(uuid.uuid4()),
            "generation": 0,
            "width": 330,
            "height": 520,
            "events": [],
        },
    }
    assert "error" in rpc({**base, "target": "login"})
    assert "error" in rpc(
        {**base, "input": {**base["input"], "events": [{"t": "file"}]}}
    )
    assert "error" in rpc({"op": "calculate", "query": "not a command"})
    assert "packet" in rpc(base)["result"]
    assert "error" in rpc(base)
    print("PASS stale/replayed panels and platform input rejected", flush=True)
    for key in names:
        page.evaluate("key=>openTool(key)", key)
        pane = page.locator("#window-" + key)
        pane.wait_for(state="visible")
        try:
            page.wait_for_function(
                """key=>document.querySelector('#panel-'+key+' canvas')?.dataset.keyboard!==undefined""",
                arg=key,
            )
        except Exception:
            print("Panel errors", failures, errors, pane.inner_text()[:150], flush=True)
            raise
        canvas = pane.locator("canvas")
        canvas.hover(position={"x": 32, "y": 26})
        page.wait_for_timeout(500)
        assert any(k == key and ev for k, ev, _ in calls), key
        assert any(k == key and size > 1500 for k, _, size in calls), key
        if key == "move":
            assert not page.locator("#travelControls .takeoff").is_visible()
            canvas.click(position={"x": canvas.bounding_box()["width"] / 2, "y": 16})
            page.wait_for_timeout(700)
            page.evaluate("desktop.close('move')")
            page.evaluate("openTool('move')")
            page.wait_for_selector("#panel-move canvas[data-keyboard]")
            page.wait_for_timeout(500)
        if "--screens" in sys.argv:
            pane.screenshot(
                path=str(ROOT.parents[1] / ".scratch" / ("native-" + key + ".png"))
            )
        if key == "move":
            canvas.click(position={"x": 52, "y": 16})
            page.wait_for_timeout(700)
        page.evaluate("key=>desktop.close(key)", key)
        print(
            "PASS",
            key,
            "largest paint packet",
            max(n for k, _, n in calls if k == key),
            flush=True,
        )
    assert not failures and not errors, (failures, errors)


def main():
    if "--stdio" in sys.argv:
        peer()
        return
    from playwright.sync_api import sync_playwright

    index = sys.argv.index("--") if "--" in sys.argv else len(sys.argv)
    proc = (
        subprocess.Popen(
            sys.argv[index + 1 :],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            encoding="utf-8",
        )
        if index < len(sys.argv)
        else None
    )
    names = [
        "move",
        "nativeInventory",
        "nativePreferences",
        "beacons",
        "environment",
        "weather",
        "lighting",
        "avatarRender",
        "soundExplorer",
        "assetBlacklist",
        "cameraControls",
        "cameraPosition",
        "ownedLand",
        "groupTitles",
        "omniFilter",
        "bumps",
        "streamTitle",
        "streamHistory",
        "hoverHeight",
        "regionTracker",
    ]
    if "--panels" in sys.argv:
        names = sys.argv[sys.argv.index("--panels") + 1].split(",")
    try:
        with sync_playwright() as pw:
            browser = pw.chromium.launch(
                channel="msedge" if "--edge" in sys.argv else None,
                args=["--enable-unsafe-swiftshader"],
            )
            try:
                check(
                    browser.new_page(viewport={"width": 1540, "height": 1000}),
                    proc,
                    names,
                )
            finally:
                browser.close()
    finally:
        if proc:
            proc.stdin.close()
            proc.wait(timeout=10)


if __name__ == "__main__":
    main()
