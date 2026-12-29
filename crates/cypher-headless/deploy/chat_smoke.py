"""Offline chat, people and floating-window regression checks. Pass --edge for Edge."""

import mimetypes
import sys
from pathlib import Path
from time import time
from urllib.parse import urlsplit
from uuid import UUID

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[1]
URL = "https://cypher.invalid/"
ONE, TWO = str(UUID(int=1)), str(UUID(int=2))
STATUS = {
    "phase": "in_world",
    "instance": "fixture",
    "avatar": "Example",
    "position": [128, 128, 30],
    "region": "Example landscape",
}
STATE = {
    "profiles": [{"name": "example", "saved": True, "desired": True, "status": STATUS}],
    "metrics": {
        "cpu": 5,
        "free": 4096,
        "total": 8192,
        "rx": 0,
        "tx": 0,
        "extra": 1,
        "cores": 4,
        "uptime": 60,
    },
    "events": [],
    "samples": [5] * 45,
}


def check(page):
    errors = []
    page.on("pageerror", lambda exc: errors.append(str(exc)))
    lines, inbox = [], []
    im_options = {"typing": [], "toast": False, "toast_seconds": 6}
    earshot = {"say": 2, "whisper": 0, "shout": 5, "typing": 0}
    room_calls = []
    archive_calls = []

    def instant(peer, text, outgoing=False):
        inbox.append(
            dict(
                id=peer,
                text=text,
                timestamp=time(),
                seq=len(inbox) + 1,
                outgoing=outgoing,
                **{"from": "You" if outgoing else "Peer " + peer[-1]},
            )
        )

    instant(ONE, "First conversation")
    instant(TWO, "Second conversation")

    def respond(route):
        req = route.request
        if not req.url.startswith(URL):
            return route.abort()
        path = urlsplit(req.url).path
        if not path.startswith("/api/"):
            name = Path(path).name or "index.html"
            folder = ROOT / "admin"
            if name.startswith("cypher-"):
                folder = ROOT.parents[1] / "assets/branding"
            elif name in {"stars.bin", "milky_way.bin"}:
                folder = ROOT.parents[1] / "assets/stars"
            return route.fulfill(
                path=folder / name, content_type=mimetypes.guess_type(name)[0]
            )
        if path == "/api/state":
            return route.fulfill(json=STATE)
        if path == "/api/action":
            body = req.post_data_json
            op = body["op"]
            if op == "chat":
                if not lines:
                    lines.extend(
                        {
                            "time": time() - (120 if i else 172800),
                            "text": f"Earlier {i}",
                            "kind": "system",
                        }
                        for i in range(36)
                    )
                    for text in ("Welcome", "/me waves"):
                        lines.append(
                            {
                                "id": ONE,
                                "can_im": True,
                                "name": "Peer 1",
                                "text": text,
                                "kind": "resident",
                                "time": time(),
                            }
                        )
                return route.fulfill(
                    json={
                        "history_available": True,
                        "earshot": earshot or None,
                        "bubble_residents": True,
                        "range_alpha": 0.65,
                        "lines": [
                            dict(r, key=str(r["time"]) + r["text"]) for r in lines
                        ],
                        "messages": [r["text"] for r in lines],
                    }
                )
            if op == "social" and body["action"] == "starters":
                return route.fulfill(
                    json={
                        "friends": [{"name": "Morgan", "id": ONE[:-1] + "3"}],
                        "groups": [{"name": "Starter Club", "id": "f001"}],
                    }
                )
            if op == "social" and body["action"] == "mentions":
                assert body["query"] in ("nearby", "group", "direct")
                return route.fulfill(
                    json={
                        "people": [
                            {"id": ONE, "display": "Peer One", "user": "peer.one"},
                            {"id": TWO, "display": "Peer Two", "user": "peer.two"},
                        ]
                    }
                )
            if op == "notifications" and body.get("action", "").startswith("group_"):
                room_calls.append(body["action"])
                assert body["target"] == "abcde"
                if not im_options["rooms"]:
                    return route.fulfill(
                        status=409, json={"error": "Room unavailable."}
                    )
                room = im_options["rooms"][0]
                if body["action"] == "group_members":
                    names = [
                        {
                            "name": "Peer One",
                            "moderator": True,
                            "id": ONE,
                            "can_im": True,
                        },
                        {"name": "Peer Two", "id": TWO, "can_im": True, "friend": True},
                    ]
                    rows = [
                        r for r in names if body["query"].lower() in r["name"].lower()
                    ]
                    return route.fulfill(
                        json={"rows": rows, "total": len(rows), "offset": 0}
                    )
                if body["action"] == "group_send":
                    room["rows"].append(
                        {
                            "text": body["changes"]["text"],
                            "seq": 9002,
                            "own": True,
                            "timestamp": time(),
                        }
                    )
                return route.fulfill(json={**room, "active": True})
            if op == "social" and body["action"].startswith("group_history"):
                assert body["target"] == "abcde"
                archive_calls.append(body["action"])
                if body["action"] == "group_history":
                    return route.fulfill(
                        json={"ticket": "archive", "pending": True, "progress": 0.5}
                    )
                assert body["changes"]["ticket"] == "archive"
                if body["action"] == "group_history_close":
                    return route.fulfill(json={})
                p = body.get("offset", 2)
                return route.fulfill(
                    json={
                        "ticket": "archive",
                        "page": p,
                        "pages": 3,
                        "rows": [
                            {
                                "from": "Example",
                                "time": 1718192021,
                                "text": "Page " + str(p) + " <b>example</b>",
                            }
                        ],
                    }
                )
            if op == "social" and body["action"].startswith("nearby_history"):
                assert not body["target"]
                if body["action"] == "nearby_history_close":
                    assert body["changes"]["ticket"] == "nearby"
                    return route.fulfill(json={})
                if body["action"] == "nearby_history":
                    return route.fulfill(json={"pending": True, "ticket": "nearby"})
                assert body["changes"]["ticket"] == "nearby"
                return route.fulfill(
                    json={
                        "page": 0,
                        "pages": 1,
                        "ticket": "nearby",
                        "rows": [
                            {
                                "from": "Archive",
                                "time": 1718192011,
                                "text": "Earlier saved line <b>only</b>",
                            }
                        ],
                    }
                )
            if op == "messages":
                return route.fulfill(json={"messages": inbox, **im_options})
            if op == "say":
                lines.append(
                    {
                        "name": "Example",
                        "text": body["message"],
                        "kind": "own",
                        "time": time(),
                    }
                )
            if op == "im":
                instant(body["to"], body["message"], True)
            if op == "people":
                return route.fulfill(
                    json={
                        "position": STATUS["position"],
                        "region": STATUS["region"],
                        "nearby": [
                            {
                                "id": ONE,
                                "name": "Peer 1",
                                "position": [131, 132, 30],
                                "names": {
                                    "display_name": "Peer 1",
                                    "username": "sample",
                                    "legacy_first": "Sample",
                                    "legacy_last": "Resident",
                                    "is_default": False,
                                },
                            },
                            {
                                "name": "Unknown",
                                "position": [150, 150, 0],
                                "altitude_known": False,
                            },
                        ],
                        "friends": [{"id": TWO, "name": "Peer 2", "online": False}],
                    }
                )
        return route.fulfill(json={})

    page.route("**/*", respond)
    page.add_init_script("""Object.defineProperty(navigator,'clipboard',{value:{
        writeText: async value => {window.mockCopy=value}
    }})""")
    page.add_init_script("""window.addEventListener('cypher-resident-profile',e=>{
        window.mockProfile=e.detail;
        e.stopImmediatePropagation();
    },true)""")
    page.add_init_script(
        "sessionStorage.cypher='fixture'; localStorage.setItem('cypher-motion','reduce')"
    )
    page.goto(URL)
    page.click("#manage")
    el = page.locator

    def toggle(*settings):
        page.evaluate(
            """ids=>ids.forEach(id=>document.getElementById("prefs"+id).click())""",
            settings,
        )

    toggle("UnreadTitle")
    expect(page).to_have_title("(2) Cypher Viewer")
    # Only the newest two lines are recent. Consecutive lines share their header.
    expect(el("#nearbyConsole .chatGroup")).to_have_count(1)
    expect(el("#nearbyConsole .emote")).to_have_text("Peer 1 waves")
    expect(el("#imNearby small")).to_have_text("2 in earshot · Peer 1 waves")
    name = el("#nearbyConsole button.chatName")
    name.click()
    assert page.evaluate("window.mockProfile.id") == ONE
    name.click(button="right")
    menu = el(".chatActions:popover-open")
    expect(menu.get_by_role("menuitem", name="IM", exact=True)).to_be_visible()
    menu.get_by_role("menuitem", name="View history").click()
    assert page.evaluate("window.mockProfile.history") is True
    # Duplicate resident lines disappear only while native bubbles can
    # actually be seen. Keep the complete transcript on every device.
    assert page.evaluate("""()=>{
      const old=monitor.mapView, scene=document.getElementById("scene"), was=scene.hidden;
      function check(active,hidden){
        scene.hidden=hidden;
        monitor.mapView=()=>active?{}:null;
        document.dispatchEvent(new Event("visibilitychange"));
        return document.getElementById("nearbyConsole").hidden;
      }
      const result=[check(false,false),check(true,false),check(true,true)];
      monitor.mapView=old;
      scene.hidden=was;
      return result;
    }""") == [False, True, False]
    page.click("#quickChat [data-tab=chat]")
    expect(el("#nearbyConsole")).to_be_hidden()
    expect(el("#chat-entries time").last).to_be_visible()
    compose = el("#chat-compose [name=message]")
    expect(el("#chat-entries .chatDay").last).to_have_text("Today")
    expect(el("#chatIndicators")).to_have_text("2 in earshot")
    earshot["typing"] = 1
    expect(el("#chatIndicators")).to_contain_text("Someone is typing")
    expect(el("#imNearby small")).to_contain_text("Someone is typing")
    earshot["typing"] = 0
    greeting = el("#chat-entries p").filter(has_text="Welcome")
    greeting.click(button="right")
    expect(menu).to_contain_text("Profile")
    if "--screens" in sys.argv:
        menu.screenshot(path=ROOT.parents[1] / ".scratch" / "chat-actions.png")
    menu.get_by_role("menuitem", name="Copy message").click()
    assert page.evaluate("window.mockCopy.endsWith('Peer 1: Welcome')")
    el("#chat-entries p.emote").click(button="right")
    menu.get_by_role("menuitem", name="Quote").click()
    expect(compose).to_have_value("> Peer 1 waves ")
    expect(compose).to_be_focused()
    assert len(lines) == 38
    compose.fill("/42 example")
    greeting.click(button="right")
    expect(menu.get_by_role("menuitem", name="Quote")).to_be_disabled()
    page.keyboard.press("Escape")
    expect(compose).to_have_value("/42 example")
    compose.fill("")
    compose.press("Control+f")
    finder = el("#chatFind")
    expect(finder).to_be_focused()
    finder.fill("EARLIER")
    expect(el("#chatMatches")).to_have_text("36 / 36")
    finder.press("Enter")
    expect(el("#chat-entries .imMatch")).to_have_text("Earlier 34")
    finder.press("Shift+Enter")
    expect(el("#chat-entries .imMatch")).to_have_text("Earlier 35")
    finder.fill("[")
    expect(el("#chatMatches")).to_have_text("No match")
    finder.fill("peer 1")
    expect(el("#chatMatches")).to_have_text("2 / 2")
    expect(el("#chat-entries .chatName mark")).to_have_text("Peer 1")
    finder.press("Escape")
    expect(compose).to_be_focused()
    page.click("#chatFilterToggle")
    source = el("#chat-feed select[aria-label='Chat source']")
    source.select_option("people")
    expect(el("#chat-entries p")).to_have_count(2)
    source.select_option("object")
    expect(el("#chat-entries")).to_contain_text("No match")
    source.select_option("")
    el("#chatFilterText").fill("waves")
    expect(el("#chat-entries p")).to_have_count(1)
    el("#chatFilterText").press("Escape")
    expect(el("#chat-entries p")).to_have_count(38)
    page.click("#chatHistory")
    archive = el("#chat-feed .chatArchive")
    expect(el("#chatIndicators")).to_be_hidden()
    expect(archive).to_contain_text("Earlier saved line <b>only</b>")
    assert not archive.locator("b").count()
    expect(compose).to_be_hidden()
    page.keyboard.press("Control+f")
    expect(archive.get_by_role("searchbox")).to_be_focused()
    page.keyboard.press("Escape")
    expect(compose).to_be_focused()
    expect(el("#chat-entries")).not_to_contain_text("Earlier saved line")
    compose.fill("Test reply")
    compose.press("Enter")
    expect(el("#chat-entries p").last).to_have_text("Test reply")
    compose.fill("Draft in Nearby")
    compose.press("ArrowUp")
    expect(compose).to_have_value("Draft in Nearby")
    compose.press("Control+ArrowUp")
    expect(compose).to_have_value("Test reply")
    quick = el("#quickChat input")
    expect(quick).to_have_value("")
    quick.fill("Draft in bar")
    quick.press("Control+ArrowUp")
    expect(quick).to_have_value("Test reply")
    compose.press("Control+ArrowDown")
    expect(compose).to_have_value("Draft in Nearby")
    quick.press("Control+ArrowDown")
    expect(quick).to_have_value("Draft in bar")
    compose.clear()
    quick.clear()
    # Rolling history should keep the same line under the reader.
    anchor = el("#chat-entries p").filter(has_text="Earlier 12")
    anchor.evaluate("e=>e.scrollIntoView({block:'center'})")
    expect(el("#chat-latest")).to_be_visible()
    y = anchor.bounding_box()["y"]
    del lines[:4]
    lines.append({"time": time(), "text": "Incoming", "kind": "system"})
    expect(el("#chat-latest")).to_have_text("1 new")
    expect(el("#chat-entries p").last).to_have_text("Incoming")
    assert abs(anchor.bounding_box()["y"] - y) < 2
    page.click("#chat-latest")
    expect(el("#chat-latest")).to_be_hidden()
    for far in [False, True]:
        lines.append(
            {
                "time": time(),
                "name": "Object",
                "kind": "object",
                "source": "token",
                "volume": "whisper",
                "beyond": far,
                "text": "Distant" if far else "Near",
            }
        )
    expect(el("#chat-entries .chatDistant p")).to_have_text("Distant")
    expect(el("#chat-entries .chatDistant p")).to_have_css("font-style", "italic")
    expect(el("#chat-entries .chatDistant p")).to_have_css("filter", "opacity(0.65)")
    expect(el("#chat-entries .chatAvatar svg")).to_have_count(2)
    page.click("#chatFilterToggle")
    source.select_option("far")
    expect(el("#chat-entries p")).to_have_count(1)
    source.select_option("object")
    expect(el("#chat-entries p")).to_have_count(2)
    if "--screens" in sys.argv:
        for width in (1440, 390):
            page.set_viewport_size({"width": width, "height": 844})
            window = el("#window-chat")
            assert window.evaluate("e=>e.scrollWidth<=e.clientWidth+1")
            window.screenshot(path=ROOT.parents[1] / ".scratch" / f"nearby-{width}.png")
        page.set_viewport_size({"width": 1440, "height": 920})
    page.click("#chatFilterToggle")

    toggle("ColonEmote", "CloseOoc", "ChatEnterToggles")
    for text, expected in [
        (":waves", "/me waves"),
        (":3", ":3"),
        ("(( brb", "(( brb ))"),
        ("/shout :'s here", "/shout /me's here"),
        ("/-42 (( untouched", "/-42 (( untouched"),
    ]:
        compose.fill(text)
        compose.press("Enter")
        expect(compose).to_have_value("")
        assert lines[-1]["text"] == expected
    compose.press("Enter")
    expect(compose).not_to_be_focused()
    toggle("ChatKeepFocus")
    quick = el("#quickChat input")
    quick.fill("Test focus")
    quick.press("Enter")
    expect(quick).to_have_value("")
    expect(quick).not_to_be_focused()
    page.keyboard.press("Enter")
    expect(compose).to_be_focused()
    expect(el("#enableViewport")).to_be_visible()
    toggle("ChatKeepFocus")
    el("#chatVolume").select_option("whisper")
    expect(el("#chatIndicators")).to_have_text("0 in earshot")
    compose.fill("First")
    compose.press("Shift+Enter")
    compose.press_sequentially("Second")
    expect(compose).to_have_value("First\nSecond")
    compose.press("Enter")
    expect(compose).to_have_value("")
    assert lines[-1]["text"] == "/whisper First\nSecond"
    compose.fill("Back soon")
    compose.press("Alt+Enter")
    expect(compose).to_have_value("")
    assert lines[-1]["text"] == "(( Back soon ))"
    compose.fill("/-42 private")
    compose.press("Alt+Enter")
    expect(compose).to_have_value("/-42 private")
    assert lines[-1]["text"] == "(( Back soon ))"
    el("#chatVolume").select_option("shout")
    expect(el("#chatIndicators")).to_have_text("5 in earshot")
    compose.fill("/whisper /42 test")
    compose.press("Enter")
    expect(compose).to_have_value("")
    assert lines[-1]["text"] == "/shout /42 test"
    el("#chatVolume").select_option("say")
    before = len(lines)
    picker = el(".chatMentions:visible")
    compose.fill("Hello @pe")
    expect(picker.locator("button")).to_have_count(2)
    compose.press("ArrowDown")
    compose.press("Enter")
    expect(compose).to_have_value("Hello @Peer Two ")
    assert len(lines) == before
    compose.fill("Hello @Peer Two, @Peer Twos")
    compose.press("Enter")
    expect(compose).to_have_value("")
    assert (
        lines[-1]["text"] == f"Hello secondlife:///app/agent/{TWO}/mention, @Peer Twos"
    )
    compose.fill("/42 @Peer Two")
    compose.press("Enter")
    expect(compose).to_have_value("")
    assert lines[-1]["text"] == "/42 @Peer Two"
    # A second window can move and resize without replacing chat.
    page.click("#toggleRoster")
    roster = el("#window-roster")
    before = roster.bounding_box()
    for selector, dx, dy in [(".floaterTitle", 90, 36), ("[data-resize=se]", 30, 40)]:
        box = roster.locator(selector).bounding_box()
        x, y = box["x"] + box["width"] / 2, box["y"] + box["height"] / 2
        page.mouse.move(x, y)
        page.mouse.down()
        page.mouse.move(x + dx, y + dy, steps=4)
        page.mouse.up()
    after = roster.bounding_box()
    assert after["x"] == before["x"] + 90 and after["width"] == before["width"] + 30
    page.click("#window-roster [data-float=close]")
    page.click("#toggleRoster")
    assert roster.bounding_box() == after
    page.click("#window-roster [data-float=close]")
    page.click("#window-chat [data-float=collapse]")
    expect(el("#nearbyConsole")).to_be_visible()
    page.click("#window-chat [data-float=close]")

    # Exercise the narrow conversation rail, drafts, recipient routing and unread badge.
    page.set_viewport_size({"width": 390, "height": 840})
    page.click("#imBadge")
    expect(el("#description")).to_have_text("Peer 2")
    message = el("#compose [name=message]")
    el("#entries button.chatName").click()
    assert page.evaluate("window.mockProfile.id") == TWO
    el("#entries button.chatAvatar").click(button="right")
    expect(menu.get_by_role("menuitem", name="IM", exact=True)).to_have_count(0)
    page.keyboard.press("Escape")
    earshot.clear()
    lines.append(
        {"name": "Example", "kind": "object", "text": "Nearby notice", "time": time()}
    )
    expect(el("#imNearby .imUnread")).to_have_text("1")
    expect(el("#imNearby small")).to_have_text("Example: Nearby notice")
    page.click("#imToggle")
    expect(el("#imNearby small")).to_be_visible()
    if "--screens" in sys.argv:
        el("#window-messages").screenshot(
            path=ROOT.parents[1] / ".scratch" / "im-list-mobile.png"
        )
    page.click("#imNearby")
    expect(compose).to_be_focused()
    expect(el("#imNearby .imUnread")).to_be_hidden()
    expect(el("#chatIndicators")).to_be_hidden()
    page.click("#window-chat [data-float=close]")
    page.click("#imBack")
    expect(el("#entries time")).to_have_count(1)
    assert " · " in el("#entries time").get_attribute("title")
    assert el("#entries time").evaluate("e=>e.scrollWidth<=e.clientWidth+1")
    message.fill("Unsent draft")
    el("#entries p").last.click(button="right")
    expect(menu).to_contain_text("Profile")
    menu.get_by_role("menuitem", name="Quote").click()
    expect(message).to_have_value("> Second conversation Unsent draft")
    assert len(inbox) == 2
    message.fill("Unsent draft")
    message.press("Control+f")
    el("#imFind").fill("second")
    expect(el("#imMatches")).to_have_text("1 / 1")
    el("#imFind").press("Alt+ArrowDown")
    expect(message).to_be_focused()
    expect(message).to_have_value("")
    expect(el("#imFind")).to_be_hidden()
    message.press("Alt+ArrowUp")
    expect(message).to_have_value("Unsent draft")
    expect(el("#imFind")).to_have_value("second")
    el("#imFind").press("Escape")
    expect(message).to_be_focused()
    page.click("#imFilterToggle")
    el("#imFilterText").fill("second")
    instant(TWO, "Hidden while filtered")
    expect(el("#imBadge")).to_have_text("1")
    expect(el("#entries p")).to_have_count(1)
    el("#imFilterText").press("Escape")
    expect(el("#entries p")).to_have_count(2)
    expect(el("#imBadge")).to_be_hidden()
    expect(message).to_have_value("Unsent draft")
    message.press("Enter")
    expect(el("#entries p").last).to_have_text("Unsent draft")
    assert inbox[-1]["id"] == TWO
    toggle("ShowYou")
    message.fill(":waves [[ hi")
    message.press("Enter")
    expect(el("#entries p").last).to_have_text("(You) waves [[ hi ]]")
    assert inbox[-1]["text"] == "/me waves [[ hi ]]"
    message.fill("Another draft")
    message.press("Control+ArrowUp")
    expect(message).to_have_value(":waves [[ hi")
    message.press("Control+ArrowDown")
    expect(message).to_have_value("Another draft")
    message.press("Control+Shift+Enter")
    message.press_sequentially("second line")
    message.press("Alt+Enter")
    expect(message).to_have_value("")
    assert inbox[-1]["text"] == "(( Another draft\nsecond line ))"
    message.press("Alt+ArrowDown")
    message.press("Control+ArrowUp")
    expect(message).to_have_value("")
    message.press("Alt+ArrowUp")
    page.click("#window-messages [data-float=collapse]")
    for i in range(45):
        instant(ONE, f"Unread line {i}")
    instant(ONE, "Arrived while minimized")
    expect(el("#imBadge")).to_have_text("46")
    page.click("#imBadge")
    expect(el("#entries p").last).to_have_text("Arrived while minimized")
    expect(el("#entries .imBoundary")).to_be_in_viewport()
    expect(el("#imBadge")).to_have_text("46")
    expect(page).to_have_title("(46) Cypher Viewer")
    toggle("ChatLatest")
    expect(el("#imLatest")).to_be_hidden()
    toggle("ChatLatest")
    page.click("#imLatest")
    expect(page).to_have_title("Cypher Viewer")
    expect(el("#imBadge")).to_be_hidden()
    page.click("#window-messages [data-float=close]")

    page.click("#tabs [data-tab=people]")
    expect(el("#peopleList .peopleValue").first).to_have_text("5.0 m")
    expect(el("#peopleList .pickPerson").last).to_be_disabled()
    first = el("#peopleList .pickPerson").first
    expect(first.locator("strong")).to_have_text("Peer 1")
    expect(first.locator("small")).to_have_text("Sample")
    toggle("TrimResident")
    expect(first.locator("small")).to_have_text("Sample Resident")
    toggle("LegacyNames")
    expect(first.locator("small")).to_have_text("sample")
    toggle("DisplayNames")
    expect(first.locator("strong")).to_have_text("Sample Resident")
    toggle("DisplayNames", "LegacyNames", "TrimResident")
    page.click("[data-people=friends]")
    page.click("#peopleList .pickPerson")
    page.click("#personIM")
    expect(el("#description")).to_have_text("Peer 2")
    # Count new rows once even when the worker repeats its retained snapshot.
    toggle("AntiSpam", "SpamGlobal")
    page.evaluate("""() => {
      for (const id of ["SpamAmount","SpamPeriod","SpamNewlines"]) {
        const input = document.getElementById("prefs"+id);
        input.value = id==="SpamPeriod" ? 60 : id==="SpamNewlines" ? 5 : 2;
        input.dispatchEvent(new Event("change",{bubbles:true}));
      }
    }""")
    instant(TWO, "Allowed 1")
    expect(el("#entries p").last).to_have_text("Allowed 1")
    instant(TWO, "Allowed 2")
    expect(el("#entries p").last).to_have_text("Allowed 2")
    lines.append(
        {
            "kind": "resident",
            "id": TWO,
            "name": "Peer 2",
            "time": time(),
            "text": "Over limit",
        }
    )
    expect(el("#prefsSpamBlocks button")).to_have_count(1, timeout=8000)
    expect(el("#nearbyConsole")).not_to_contain_text("Over limit")
    el("#prefsSpamBlocks button").evaluate("e=>e.click()")
    instant(TWO, "After unblock")
    expect(el("#entries p").last).to_have_text("After unblock")
    instant(TWO, "Too many" + "\n" * 6)
    expect(el("#prefsSpamBlocks button")).to_have_count(1)
    expect(el("#entries")).not_to_contain_text("Too many")
    toggle("SpamReset")
    expect(el("#prefsSpamBlocks button")).to_have_count(0)
    instant(TWO, "After reset")
    expect(el("#entries p").last).to_have_text("After reset")
    toggle("AntiSpam")
    im_options["presence"] = {TWO: {"state": "away", "label": "Away", "nearby": True}}
    active = el(f"#imList button[data-peer='{TWO}']")
    expect(active.locator(".imPicture")).to_have_attribute("data-presence", "away")
    expect(active).to_have_attribute("title", "Peer 2 · Away · Nearby")
    expect(el("#description")).to_have_text("Peer 2 · Away")
    expect(active.locator("small")).to_have_text("Away · After reset")
    expect(el("#chatIndicators")).to_be_hidden()
    if "--screens" in sys.argv:
        el("#window-messages").screenshot(
            path=ROOT.parents[1] / ".scratch" / "im-presence.png"
        )
    im_options["typing"] = [TWO]
    expect(el("#description")).to_contain_text("Typing…")
    im_options["presence"] = {}
    im_options["typing"] = []
    expect(el("#description")).to_have_text("Peer 2")
    expect(active.locator("[data-presence]")).to_have_count(0)
    print("PASS sender profiles and menus, range, typing, nearby unread, IM presence")
    im_options["toast"] = True
    instant(ONE, "A new IM")
    instant(ONE, "<b>Latest message</b>")
    before = len(inbox)
    popup = el("#imToasts")
    expect(popup.locator(".imToast")).to_have_count(1)
    expect(popup).to_contain_text("Peer 1 (2)")
    expect(popup).to_contain_text("<b>Latest message</b>")
    assert not popup.locator("b").count()
    if "--screens" in sys.argv:
        page.screenshot(path=ROOT.parents[1] / ".scratch" / "nearby-reply.png")
    popup.get_by_role("button", name="Reply to Peer 1").click()
    expect(message).to_be_focused()
    expect(el("#description")).to_contain_text("Peer 1")
    expect(popup.locator(".imToast")).to_have_count(0)
    assert len(inbox) == before
    instant(TWO, "Dismiss me")
    popup.get_by_role("button", name="Dismiss message").click()
    expect(popup.locator(".imToast")).to_have_count(0)
    im_options["toast"] = False
    instant(TWO, "No popup")
    expect(el("#imBadge")).to_have_text("2")
    expect(popup.locator(".imToast")).to_have_count(0)
    expect(el("#entries")).not_to_contain_text("Too many")
    message.fill("Testing @one")
    expect(picker.locator("button")).to_have_count(1)
    message.press("Tab")
    expect(message).to_have_value("Testing @Peer One ")
    im_options["group_toast"] = True
    im_options["unread_mark"] = "Glow"
    im_options["sections"] = {
        ONE: {"rank": 2, "name": "Sample <i>set</i>", "color": [45, 180, 232, 255]}
    }
    im_options["groups_first"] = True
    im_options["rooms"] = [
        {
            "id": "abcde",
            "name": "Cycle Club",
            "rows": [
                {
                    "from": "Peer Two",
                    "mentioned": True,
                    "moderator": True,
                    "seq": 9001,
                    "text": "Hello @Example",
                    "timestamp": time(),
                }
            ],
        }
    ]
    expect(popup).to_contain_text("Peer Two: Hello @Example")
    assert not room_calls
    expect(el("#imList .imMention")).to_have_count(1)
    expect(el("#imList")).to_have_attribute("data-mark", "Glow")
    expect(el("#imList .imSection")).to_have_text(
        ["Sample <i>set</i>", "Groups", "IMs"]
    )
    expect(el("#imList .imSection i")).to_have_count(0)
    expect(el("#imList .imSection span")).to_have_count(1)
    if "--screens" in sys.argv:
        el("#imList").screenshot(
            path=ROOT.parents[1] / ".scratch" / "contact-sections.png"
        )
    popup.get_by_role("button", name="Reply to Cycle Club").click()
    expect(el("#description")).to_contain_text("Cycle Club")
    expect(el("#entries p.mentioned")).to_have_text("Hello @Example")
    expect(el("#entries .moderator")).to_have_text("MOD")
    message.fill("Draft stays here")
    im_options["rooms"][0]["muted"] = True
    expect(message).to_be_disabled()
    expect(el("#description")).to_contain_text("Muted")
    expect(el("#imList .imPicture[data-muted]")).to_have_count(1)
    expect(el("#imList [data-peer='group:abcde'] small")).to_have_text(
        "Draft: Draft stays here"
    )
    im_options["rooms"][0]["muted"] = False
    expect(message).to_be_enabled()
    expect(message).to_have_value("Draft stays here")
    expect(el("#imList .imPicture[data-muted]")).to_have_count(0)
    message.fill("")
    el("#entries p.mentioned").click(button="right")
    expect(menu.get_by_role("menuitem", name="Profile")).to_have_count(0)
    menu.get_by_role("menuitem", name="Quote").click()
    expect(message).to_have_value("> Hello @Example ")
    assert "group_send" not in room_calls
    message.fill("")
    members_button = el("#imMain").get_by_role(
        "button", name="Participants", exact=True
    )
    members_button.click()
    members = el("#imMembers")
    expect(members).to_contain_text("Moderators")
    expect(members).to_contain_text("Peer Two")
    if "--screens" in sys.argv:
        page.screenshot(path=ROOT.parents[1] / ".scratch" / "nearby-members.png")
    members.get_by_label("Filter participants").fill("Two")
    expect(members).not_to_contain_text("Peer One")
    members.get_by_role("button", name="Message Peer Two").click()
    expect(el("#description")).to_have_text("Peer Two")
    expect(members).to_be_hidden()
    el("#imList [data-peer='group:abcde']").click()
    expect(el("#description")).to_contain_text("Cycle Club")
    assert "group_start" not in room_calls
    message.fill("Draft before opening archive")
    assert not archive_calls
    el(".imCommands").get_by_role("button", name="History").click()
    saved = el("#imArchive")
    expect(saved).to_contain_text("Page 2 <b>example</b>")
    assert not saved.locator("b").count()
    expect(message).to_be_hidden()
    page.keyboard.press("Control+f")
    query = saved.get_by_role("searchbox")
    expect(query).to_be_focused()
    query.fill("Page 0")
    query.press("Enter")
    expect(saved.locator("mark")).to_have_text("Page 0")
    expect(saved.get_by_label("Page number")).to_have_value("1")
    expect(saved.get_by_role("button", name="Previous", exact=True)).to_be_disabled()
    if "--screens" in sys.argv:
        saved.screenshot(path=ROOT.parents[1] / ".scratch" / "group-history.png")
    query.fill("Page 2")
    query.press("Shift+Enter")
    expect(saved.locator("mark")).to_have_text("Page 2")
    page.keyboard.press("Escape")
    expect(message).to_have_value("Draft before opening archive")
    expect(saved).to_be_hidden()
    assert "group_history_close" in archive_calls and "group_start" not in room_calls
    message.fill("@tw")
    expect(picker.locator("button")).to_have_count(1)
    if "--screens" in sys.argv:
        page.screenshot(path=ROOT.parents[1] / ".scratch" / "nearby-mentions.png")
    picker.locator("button").click()
    expect(message).to_have_value("@Peer Two ")
    assert "group_send" not in room_calls
    message.press("Enter")
    expect(message).to_have_value("")
    assert (
        im_options["rooms"][0]["rows"][-1]["text"].strip()
        == f"secondlife:///app/agent/{TWO}/mention"
    )
    assert room_calls.count("group_send") == 1
    message.press("Control+ArrowUp")
    expect(message).to_have_value("@Peer Two ")
    message.press("Control+ArrowDown")
    expect(message).to_have_value("")
    im_options["rooms"] = []
    im_options["sections"] = {}
    expect(el("#imList")).not_to_contain_text("Cycle Club")
    expect(el("#imList .imSection")).to_have_text(["IMs"])
    assert "group_start" not in room_calls
    page.click("#imNew")
    expect(el("#imList")).to_contain_text("Starter Club")
    page.click("#imList button:has-text('Start private IM')")
    expect(el("#description")).to_have_text("New instant message")
    page.click("#imToggle")
    el("#imFilter").fill("Morg")
    expect(el("#imList")).to_contain_text("Start with")
    expect(el("#imList")).to_contain_text("Find a resident")
    page.click("#imList button:has-text('Morgan')")
    expect(el("#description")).to_have_text("Morgan")
    expect(message).to_have_value("")
    message.fill("Local draft")
    el(".imCommands").get_by_role("button", name="Close chat").click()
    expect(el("#imList")).not_to_contain_text("Morgan")
    page.click("#imNew")
    expect(el("#imList")).to_contain_text("Recently closed")
    el("#imList button:has-text('Morgan')").click()
    expect(message).to_have_value("Local draft")
    el(".imCommands").get_by_role("button", name="Close chat").click()
    instant(ONE[:-1] + "3", "New after closing")
    restored = el(f"#imList [data-peer='{ONE[:-1]}3']")
    expect(restored.locator(".imUnread")).to_have_text("1")
    restored.click()
    expect(el("#entries")).to_contain_text("New after closing")
    expect(message).to_have_value("Local draft")
    # Inspect atomically before the next poll can reattach the fixture.
    assert page.evaluate("""() => {
        nearby.reset();
        conversations.reset();
        const element = s => document.querySelector(s);
        return !element("#imNearby small").textContent &&
            element("#imNearby .imUnread").hidden &&
            !element("#imList").childElementCount &&
            !element("#description").textContent &&
            !element("#compose [name=message]").value;
    }""")
    print(
        "PASS participant roles, member search, direct close, draft restore, new incoming IM"
    )
    assert "group_start" not in room_calls
    print(
        "PASS scoped mentions, channel exclusion, passive group inbox, group send and removal"
    )
    print(
        "PASS typing, channel preservation, unread title, names, anti-spam, unblock and reset"
    )
    assert not errors, errors
    print(
        "PASS: Nearby and IM find, filters, unread, keyboard, history, windows and People"
    )


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="msedge" if "--edge" in sys.argv else None)
        page = browser.new_page(viewport={"width": 1440, "height": 920})
        page.set_default_timeout(14000)
        check(page)
        browser.close()
