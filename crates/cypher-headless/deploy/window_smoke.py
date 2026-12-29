"""Exercise hosted MCP window presentation in the actual web shell, offline."""

import mimetypes
import sys
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

ADMIN = Path(__file__).resolve().parents[1] / "admin"
ASSETS = ADMIN.parents[2] / "assets"
URL = "https://cypher.invalid/"


def check(page):
    errors, claims, forbidden = [], [], []
    page.on("pageerror", lambda exc: errors.append(str(exc)))
    state = {
        "profiles": [
            {
                "name": name,
                "saved": True,
                "desired": True,
                "status": {
                    "instance": name + "-session",
                    "phase": "in_world",
                    "desktop": True,
                    "avatar": "Demo " + name,
                    "region": "Demo",
                    "position": [128, 128, 30],
                },
            }
            for name in ("main", "other")
        ],
        "metrics": {
            "cpu": 10,
            "free": 4000,
            "total": 8000,
            "rx": 0,
            "tx": 0,
            "extra": 0,
            "cores": 4,
            "uptime": 60,
        },
        "options": {
            "label": "Demo",
            "retries": 2,
            "cpu": 20,
            "memory": 512,
            "reserve": 512,
        },
        "events": [],
        "samples": [0] * 45,
    }
    main, other = [p["status"] for p in state["profiles"]]

    def respond(route):
        req = route.request
        if not req.url.startswith(URL):
            return route.abort()
        path = req.url[len(URL) :] or "index.html"
        if path == "api/state":
            assert req.headers.get("authorization") == "Bearer fixture"
            return route.fulfill(json=state)
        if path == "api/action":
            data = req.post_data_json
            if data.get("op") == "viewer" and data.get("action") == "window_claim":
                assert req.headers.get("authorization") == "Bearer fixture"
                claims.append(route)
                return None
            if data.get("op") in {
                "start",
                "restart",
                "create",
                "enroll",
                "login",
                "logout",
                "forget",
                "remove",
                "route",
                "walk",
                "teleport",
                "say",
                "im",
            }:
                forbidden.append(data)
            return route.fulfill(json={})
        if path.startswith("api/"):
            if path != "api/access":
                forbidden.append(path)
            return route.fulfill(json={})
        root = ASSETS / "branding" if path.startswith("cypher-") else ADMIN
        if path in {"stars.bin", "milky_way.bin"}:
            root = ASSETS / "stars"
        if Path(path).name != path or not (root / path).is_file():
            return route.abort()
        return route.fulfill(
            path=root / path,
            content_type=mimetypes.guess_type(path)[0] or "application/octet-stream",
        )

    page.route("**/*", respond)
    page.add_init_script("sessionStorage.cypher='fixture'")
    page.goto(URL)
    page.click("#manage")
    expect(page.locator("#enableViewport")).to_be_visible()

    def refresh():
        page.wait_for_function("!refreshing && !busy")
        page.evaluate("refresh()")

    def hidden(on):
        page.evaluate(
            """on => Object.defineProperty(document, 'hidden', { configurable: true, value: on })""",
            on,
        )

    offer = {"key": "ticket-1", "window": "nativeInventory"}
    visible = page.locator("#window-nativeInventory")

    def begin():
        count = len(claims)
        offer["key"] = f"request-{count + 1}"
        main["window_offer"] = offer
        refresh()
        page.wait_for_function("claimingWindow !== ''")
        assert len(claims) == count + 1
        route = claims[-1]
        assert route.request.post_data_json == {
            "op": "viewer",
            "action": "window_claim",
            "target": offer["key"],
            "instance": main["instance"],
            "name": "main",
        }
        del main["window_offer"]
        return route

    def finish(claim, reply, status=200):
        claim.fulfill(json=reply, status=status)
        page.wait_for_function("claimingWindow === ''")

    other["window_offer"] = offer
    refresh()
    del other["window_offer"]
    for unsupported in ("login", "restart", "unregistered", "constructor"):
        main["window_offer"] = {**offer, "window": unsupported}
        refresh()
    main["desktop"] = False
    main["window_offer"] = offer
    refresh()
    main["desktop"] = True
    hidden(True)
    main["window_offer"] = offer
    refresh()
    del main["window_offer"]
    hidden(False)
    assert not claims
    expect(visible).to_be_hidden()

    claim = begin()
    main["window_offer"] = offer
    refresh()
    del main["window_offer"]
    assert len(claims) == 1
    finish(claim, offer)
    expect(visible).to_be_visible()
    expect(page.locator("#window-folders")).to_be_hidden()
    page.click("#window-nativeInventory [data-float=close]")
    expect(visible).to_be_hidden()

    for mutation in ({"key": "stale"}, {"window": "nativePreferences"}, None):
        pending = begin()
        if mutation:
            finish(pending, {**offer, **mutation})
        else:
            finish(pending, {"error": "Window request expired"}, 400)
        expect(visible).to_be_hidden()
        expect(page.locator("#window-nativePreferences")).to_be_hidden()

    claim = begin()
    hidden(True)
    finish(claim, offer)
    hidden(False)
    expect(visible).to_be_hidden()

    claim = begin()
    main["instance"] = "new-login"
    refresh()
    finish(claim, offer)
    expect(visible).to_be_hidden()

    offer["window"] = "nativePreferences"
    finish(begin(), offer)
    expect(page.locator("#window-nativePreferences")).to_be_visible()
    expect(page.locator("#prefs")).to_be_hidden()
    # A window opened by the assistant has a route back to Web even when
    # its counterpart has never opened. Raising an existing window must
    # preserve the draft or search, including on a narrow browser.
    page.click("#window-nativePreferences .windowSwitch")
    expect(page.locator("#prefs")).to_be_visible()
    for web, native, field, value in (
        ("prefs", "nativePreferences", "#prefQuery", "camera"),
        ("folders", "nativeInventory", "#invSearch", "Sample item"),
    ):
        if web == "folders":
            page.set_viewport_size({"width": 360, "height": 720})
            page.evaluate("openTool('folders')")
        web_switch = page.locator(f"#window-{web} .windowSwitch")
        native_switch = page.locator(f"#window-{native} .windowSwitch")
        expect(web_switch).to_have_attribute("aria-controls", "window-" + native)
        page.fill(field, value)
        web_switch.click()
        expect(page.locator(f"#window-{native}.front")).to_be_visible()
        expect(native_switch).to_have_attribute("aria-controls", "window-" + web)
        native_switch.click()
        expect(page.locator(f"#window-{web}.front")).to_be_visible()
        expect(page.locator(field)).to_have_value(value)
        page.click(f"#window-{web} [data-float=close]")
        page.click(f"#window-{native} [data-float=close]")
    page.set_viewport_size({"width": 1440, "height": 900})

    main["desktop"] = False
    refresh()
    page.wait_for_function("!current.status.desktop")
    page.evaluate("showPreferences(true)")
    expect(page.locator("#window-prefs")).to_be_visible()
    expect(page.locator("#window-prefs .windowSwitch")).to_be_hidden()
    page.click("#window-prefs [data-float=close]")
    page.evaluate("openTool('folders')")
    expect(page.locator("#window-folders")).to_be_visible()
    expect(page.locator("#window-folders .windowSwitch")).to_be_hidden()
    page.click("#window-folders [data-float=close]")
    main["desktop"] = True
    refresh()
    page.wait_for_function("current.status.desktop")
    print("PASS desktop-only web and native window switches preserve search fields")
    offer["window"] = "nativeInventory"
    claim = begin()
    page.evaluate("selected='other';render(latest)")
    finish(claim, offer)
    expect(visible).to_be_hidden()
    assert not forbidden, forbidden
    assert not errors, errors


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="msedge" if "--edge" in sys.argv else None)
        page = browser.new_page(viewport={"width": 1440, "height": 900})
        page.set_default_timeout(6500)
        check(page)
        browser.close()
    print("PASS: hosted MCP window claims, active login, exact key and hidden tab")
