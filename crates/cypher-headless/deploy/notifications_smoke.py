"""Offline notifications and group IM floater test. Exercise the real shell without live writes."""

import mimetypes
import sys
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright
from preferences_smoke import ASSETS, ROOT, STATE, URL


def check(page):
    calls, errors, dialogs = [], [], []
    page.on("pageerror", lambda exc: errors.append(str(exc)))
    page.on(
        "dialog", lambda d: d.accept() if dialogs and dialogs.pop(0) else d.dismiss()
    )
    cards = [
        {
            "id": "d",
            "kind": "dialog",
            "time": 1722222000,
            "title": "Example object",
            "body": "Choose an option <b>text</b>",
            "buttons": ["A", "B", "More", "More", "Done"],
            "interactive": True,
            "block": True,
        },
        {
            "id": "t",
            "kind": "text",
            "time": 1722222001,
            "title": "Object question",
            "body": "What would you like to write?",
            "limit": 250,
            "interactive": True,
        },
        {
            "id": "p",
            "kind": "permission",
            "time": 1722222002,
            "title": "Avatar permissions",
            "body": "Example requests permission.",
            "permissions": ["Animate your avatar"],
            "grant": True,
            "interactive": True,
        },
        {
            "id": "q",
            "kind": "permission",
            "time": 1722222003,
            "title": "Caution",
            "permissions": ["Take L$ from your account"],
            "grant": False,
            "interactive": True,
        },
        {
            "id": "f",
            "kind": "friend",
            "time": 1722222004,
            "title": "Friendship offer",
            "body": "Example resident",
            "interactive": True,
        },
        {
            "id": "i",
            "kind": "inventory",
            "time": 1722222005,
            "title": "Object offer",
            "body": "Example item",
            "interactive": True,
        },
        {
            "id": "m",
            "kind": "info",
            "time": 1722222006,
            "title": "Notice",
            "body": "A notice",
            "interactive": False,
        },
    ]
    group = {
        "name": "Example group",
        "chat": True,
        "can_chat": True,
        "id": "g",
        "active": True,
        "notices": True,
        "visible": False,
        "favorite": False,
        "roles": [],
    }
    rows = [
        {
            "from": "Participant",
            "text": "A group message",
            "timestamp": 1722222000,
            "own": False,
        }
    ]

    def reply(body):
        if body["op"] == "social":
            return {"rows": [group], "can_activate": True, "title": "Member"}
        if body["op"] == "im":
            raise AssertionError("Resident IM wire path used")
        if body["op"] != "notifications":
            return {}
        action = body["action"]
        calls.append(action)
        changes = body.get("changes", {})
        if action.startswith("group_"):
            assert body["target"] == "g"
            if action in ("group_close", "group_snooze"):
                assert changes["confirmed"]
                if action == "group_snooze":
                    assert changes["minutes"] == 30
                return {"closed": True}
            if action == "group_send":
                assert changes["text"] == "Group reply"
                rows.append(
                    {
                        "from": "Me",
                        "text": changes["text"],
                        "timestamp": 1722222001,
                        "own": True,
                    }
                )
            return {"name": "Example group", "active": True, "rows": rows}
        if action == "history":
            data = [
                {
                    "id": "past",
                    "kind": "history",
                    "time": 1722222001,
                    "title": "Past offer",
                    "body": "Earlier <b>text</b>",
                    "day": "Yesterday",
                    "outcome": "Kept",
                    "read": True,
                }
            ]
            if body["query"].lower() not in "past offer earlier text":
                data = []
            return {
                "rows": data,
                "latest": None,
                "count": sum(not c.get("read") for c in cards),
                "offset": 0,
                "total": len(data),
            }
        if action == "read_all":
            for c in cards:
                c["read"] = True
        elif action not in ("count", "list"):
            card = next(c for c in cards if c["id"] == body["target"])
            if action == "choose":
                assert card["kind"] == "dialog" and changes["index"] == 3
            elif action == "reply":
                assert card["kind"] == "text" and changes["text"] == "first\nsecond"
            elif action == "accept":
                assert changes["confirmed"] and card["id"] != "q"
            elif action == "deny":
                assert card["id"] == "q"
            cards.remove(card)
        result = {"count": sum(not c.get("read") for c in cards), "latest": None}
        if action != "count":
            result.update(rows=cards, offset=0, total=len(cards))
        return result

    def respond(route):
        req = route.request
        if not req.url.startswith(URL):
            return route.abort()
        path = urlsplit(req.url).path
        if path == "/api/state":
            return route.fulfill(json=STATE)
        if path == "/api/action":
            body = req.post_data_json
            return route.fulfill(json=reply(body))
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

    def show(name):
        page.evaluate("key => openTool(key)", name)
        pane = page.locator("#" + name)
        expect(pane.locator(".avPane")).to_be_visible()
        return pane

    def click(panel, name):
        panel.get_by_role("button", name=name, exact=True).click()

    page.set_default_timeout(6500)
    page.route("**/*", respond)
    page.add_init_script("sessionStorage.cypher='fixture'")
    page.goto(URL)
    if errors:
        raise AssertionError(errors)
    page.wait_for_selector("#manage")
    page.get_by_role("button", name="Open session").click()
    expect(page.locator("#viewerBell b")).to_have_text("7")
    page.locator("#viewerBell").click()
    pane = page.locator("#nativeNotifications")
    expect(pane).to_contain_text("Choose an option <b>text</b>")
    assert not pane.locator("b").count()
    expect(pane.locator(".noteButtons").first.locator("button")).to_have_text(
        ["More", "Done"]
    )
    expect(pane.locator(".noteButtons").last.locator("button")).to_have_text(
        ["A", "B", "More"]
    )
    for width in [390, 1360]:
        page.set_viewport_size({"width": width, "height": 844})
        assert pane.evaluate("el=>el.scrollWidth<=el.clientWidth+1")
        if "--screens" in sys.argv:
            pane.locator(
                "xpath=ancestor::*[contains(@class,'floater')][last()]"
            ).first.screenshot(
                path=ROOT.parents[1] / ".scratch" / f"social-notifications-{width}.png"
            )
    pane.get_by_role("button", name="More", exact=True).first.click()
    expect(pane).not_to_contain_text("Choose an option")
    field = pane.get_by_label("Reply")
    field.fill("é" * 180)
    expect(pane.get_by_role("button", name="Send")).to_be_disabled()
    field.fill("first")
    field.press("Enter")
    field.type("second")
    assert "reply" not in calls
    assert "history" not in calls
    click(pane, "History")
    expect(pane).to_contain_text("Earlier <b>text</b>")
    expect(pane).to_contain_text("Yesterday")
    expect(pane.locator(".noteCard button")).to_have_count(0)
    expect(pane.locator(".noteCard b")).to_have_count(0)
    pane.get_by_label("Search history").fill("missing")
    expect(pane).to_contain_text("No matching notifications")
    pane.get_by_label("Search history").fill("offer")
    expect(pane).to_contain_text("Kept")
    pane.get_by_role("button", name="To do").click()
    expect(field).to_have_value("first\nsecond")
    assert "reply" not in calls
    click(pane, "Mark all read")
    expect(pane).to_contain_text("0 unread")
    expect(page.locator("#viewerBell b")).to_be_hidden()
    expect(field).to_have_value("first\nsecond")
    click(pane, "Send")
    expect(pane).not_to_contain_text("Object question")
    click(pane, "Allow access")
    assert "accept" not in calls
    dialogs.append(True)
    click(pane, "Allow access")
    expect(pane).not_to_contain_text("Avatar permissions")
    expect(pane.get_by_role("button", name="Allow access")).to_have_count(0)
    click(pane, "Deny")
    expect(pane).not_to_contain_text("Caution")
    dialogs.append(True)
    click(pane, "Accept friendship")
    expect(pane).not_to_contain_text("Friendship offer")
    dialogs.append(True)
    click(pane, "Keep")
    expect(pane).not_to_contain_text("Object offer")
    groups = show("groups")
    click(groups, "Group IM")
    feed = page.locator("#feed")
    expect(feed).to_contain_text("A group message")
    expect(feed).to_contain_text("Participant")
    feed.get_by_label("Instant message", exact=True).fill("Group reply")
    click(feed, "Send instant message")
    expect(feed.locator("#entries")).to_contain_text("Group reply")
    assert "group_start" in calls and "group_send" in calls
    draft = feed.get_by_label("Instant message", exact=True)
    draft.fill("/42 private")
    draft.press("Enter")
    expect(draft).to_have_value("/42 private")
    draft.fill("Keep my draft")
    draft.press("Control+ArrowUp")
    expect(draft).to_have_value("Group reply")
    draft.press("Control+ArrowDown")
    expect(draft).to_have_value("Keep my draft")
    draft.clear()
    assert calls.count("group_send") == 1
    click(feed, "Close chat")
    assert "group_close" not in calls
    feed.get_by_label("Snooze duration").select_option("30")
    dialogs.append(True)
    click(feed, "Snooze")
    expect(feed.locator("#recipient")).to_be_visible()
    assert "group_snooze" in calls
    groups = show("groups")
    click(groups, "Group IM")
    expect(feed.locator("#entries")).to_contain_text("A group message")
    dialogs.append(True)
    click(feed, "Close chat")
    expect(feed.locator("#recipient")).to_be_visible()
    assert "group_close" in calls
    click(feed, "New instant message")
    expect(feed.locator("#recipient")).to_be_visible()
    assert not errors, errors
    print(
        "PASS dialogs, wire indices, text bytes, permissions, offers, bell and group IM"
    )


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="msedge" if "--edge" in sys.argv else None)
        try:
            check(browser.new_page(viewport={"width": 1360, "height": 844}))
        finally:
            browser.close()
