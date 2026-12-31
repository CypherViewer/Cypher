"""Offline social floater test. Exercise the real shell without live writes."""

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
    resident = {
        "id": "10101010-2020-3030-4040-505050505050",
        "name": "Resident One",
        "position": [10, 20, 30],
        "online": True,
    }
    person = {
        "own": False,
        "handle": "token",
        "name": "Resident One",
        "username": "resident.one",
        "offer": {"region": "Test location", "limit": 178, "place": "place"},
        "request": True,
        "status": "Online",
        "blocked": False,
        "allow_block": True,
        "friend": {
            "given": {"online": False, "map": False, "modify": False},
            "received": {"online": True, "map": False, "modify": False},
        },
        "nearby": {"loaded": True},
        "detail": {
            "about": "Hello <b>example</b>",
            "born": "May 18",
            "groups": [
                {"name": "Public group", "group": None},
                {"name": "Current group", "group": "g"},
            ],
            "picks": [
                {"name": "Favorite place", "pick": "first"},
                {"name": "Another pick", "pick": "second"},
            ],
        },
    }
    own = {
        "own": True,
        "handle": "mytoken",
        "name": "My profile",
        "status": "Online",
        "detail": {
            "about": "My biography",
            "revision": "bio1",
            "visibility": {"revision": "v1", "search": False, "full": False},
            "groups": [],
            "picks": [{"name": "Example pick", "pick": "self-pick"}],
        },
    }
    own_pick = {
        "name": "Example pick",
        "description": "An example",
        "revision": "pick1",
    }
    group = {
        "name": "Current group",
        "chat": True,
        "can_chat": True,
        "id": "g",
        "active": True,
        "notices": False,
        "visible": True,
        "favorite": False,
        "roles": [
            {"id": "first", "title": "Leader", "selected": True},
            {"id": "other", "title": "Member", "selected": False},
        ],
    }
    groups = {
        "rows": [
            group,
            dict(group, id="h", name="Other group", active=False, can_chat=False),
        ],
        "can_activate": True,
        "title": "Leader",
    }
    blocked = [
        {
            "name": "Object",
            "kind": "By name",
            "id": "row1",
            "text": True,
            "voice": True,
            "sounds": True,
            "particles": True,
        },
        {"name": "Example", "kind": "Resident", "id": "row2", "local": True},
    ]

    contact_sets = [{"id": "all", "name": "In any set", "smart": True}]
    set_options = {"set_section": False, "set_online": True}
    members = []
    alias = ""

    def reply(body):
        nonlocal alias
        if body["op"] == "people":
            return {"nearby": [resident], "friends": [resident], "position": [4, 5, 6]}
        if body["op"] != "social":
            return {}
        action = body["action"]
        calls.append(action)
        changes = body.get("changes", {})
        if action in ("contact_detail", "contact_nickname"):
            assert body["target"] == resident["id"]
            if action == "contact_nickname":
                assert changes["confirmed"] and changes["handle"] == "proof"
                alias = changes["name"]
            return {
                "handle": "proof",
                "resident": person["handle"],
                "friend": person["friend"],
                "zoom": True,
                "nickname": alias,
                "can_name": True,
                "can_add": True,
                "revision": "version",
                "sets": [{"id": "new", "name": "Sample", "member": bool(members)}],
            }
        if action in ("sets", "set_create", "set_member", "set_section", "set_online"):
            current = body.get("target") or "all"
            if action != "sets":
                assert changes["confirmed"] and changes["revision"] == "version"
            if action == "set_create":
                assert changes["name"] == "Sample"
                current = "new"
                contact_sets.append({"id": "new", "name": "Sample"})
            if action in set_options:
                assert current == "new"
                assert body["enabled"] is not set_options[action]
                set_options[action] = body["enabled"]
            if action == "set_member":
                assert current == "new" and changes["resident"] == resident["id"]
                if body["enabled"]:
                    members.append(dict(resident, friend=True, sets=[]))
                else:
                    members.clear()
            return {
                "options": contact_sets,
                "selected": current,
                "revision": "version",
                "status": set_options["set_online"],
                "separate": set_options["set_section"] if current == "new" else None,
                "rows": members,
                "total": len(members),
                "offset": 0,
                "page_size": 300,
            }
        if action in (
            "group_open",
            "group_refresh",
            "group_view",
            "group_notice",
            "group_profile_title",
        ):
            which = body["target"]
            assert which in ["g", "h"]
            online = body["filter"] == "online"
            offset = body.get("offset", 0)
            total = 1 if online else 51
            ids = list(range(total))
            if body["filter"] == "owner":
                ids = [50]
            if body.get("query"):
                ids = [i for i in ids if body["query"].lower() in f"member {i}"]
            if changes.get("reverse"):
                ids.reverse()
            total = len(ids)
            notice = {
                "id": "notice",
                "from": "Resident One",
                "time": 1738001234,
                "subject": "A notice <i>subject</i>",
                "attachment": True,
                "read": False,
            }
            if action == "group_notice":
                assert which == "g" and changes["notice"] == "notice"
            if action == "group_profile_title":
                assert changes["role"] == "prof-role" and changes["confirmed"]
                groups["title"] = "Guide"
            titles = [
                {
                    "title": "Member",
                    "id": "prof-member",
                    "selected": groups["title"] != "Guide",
                },
                {
                    "title": "Guide",
                    "id": "prof-role",
                    "selected": groups["title"] == "Guide",
                },
            ]
            return {
                "id": which,
                "name": "Current group" if which == "g" else "Other group",
                "title": groups["title"],
                "membership": {
                    "name": group["name"],
                    "titles": titles,
                    "can_title": which == "g",
                    "chat": group["chat"],
                    "visible": group["visible"],
                    "notices": group["notices"],
                },
                "can_chat": which == "g" and group["chat"],
                "active": which == "g",
                "roles": [
                    {
                        "name": "Everyone",
                        "title": "Member",
                        "description": "Default role",
                    }
                ],
                "profile": {
                    "charter": "The group charter",
                    "open": True,
                    "moderate": False,
                    "fee": 0,
                },
                "members": 51,
                "online": 1,
                "manage": which == "g",
                "filters": [{"id": "owner", "name": "Owners"}],
                "unread": 1,
                "rows": [
                    {
                        "name": "Member " + str(i),
                        "title": "Member",
                        "status": "Online" if i == 0 else "2026-01-01",
                        "badge": "Owner" if i == 50 else None,
                        "roles": ["Owners", "Everyone"]
                        if which == "g" and i == 50
                        else [],
                        "donation": 128 if which == "g" else None,
                    }
                    for i in ids[offset : offset + 48]
                ],
                "total": total,
                "offset": offset,
                "notices": [notice] if which == "g" else None,
                "notice": dict(
                    notice, body="Read this message", attachment="A document"
                )
                if changes.get("notice")
                else None,
            }
        if action == "recent":
            return {"recent": [dict(resident, region="Test region", when=1738001234)]}
        if action.startswith("history"):
            assert body["target"] == resident["id"]
            if action == "history":
                return {"ticket": "conversation", "pending": True}
            assert changes["ticket"] == "conversation"
            if action == "history_close":
                return {}
            page = body.get("offset", 1)
            return {
                "ticket": "conversation",
                "page": page,
                "pages": 2,
                "rows": [
                    {
                        "time": 1718192021,
                        "own": False,
                        "from": "Resident One",
                        "text": "Page " + str(page) + " <b>hello</b>",
                    }
                ],
            }
        if action in ("offer_tp", "request_tp", "offer_friend", "end_friend"):
            assert (
                body["target"] == resident["id"]
                and changes["confirmed"]
                and changes["handle"] == "token"
            )
            if action == "offer_tp":
                assert changes["text"] == "Meet me!" and changes["place"] == "place"
            if action == "request_tp":
                assert changes["text"] == "" and "place" not in changes
            if action == "offer_friend":
                assert changes["text"] == "Hello"
            if action == "end_friend":
                person["friend"] = None
                person["friend_offer"] = True
            return person
        if action == "group_chat":
            assert body["target"] == "g" and changes["confirmed"]
            group["chat"] = body["enabled"]
            return groups
        if action in ("profile_visibility_review", "profile_visibility_save"):
            settings = own["detail"]["visibility"]
            assert body["target"] == "" and changes["handle"] == "mytoken"
            assert changes["revision"] == settings["revision"]
            field = changes["field"]
            assert (
                field in {"search", "full"}
                and changes["enabled"] is not settings[field]
            )
            if action.endswith("_review"):
                assert not changes.get("confirmed") and not changes.get("review")
                return {"review": "checked-" + field}
            assert changes["confirmed"] and changes["review"] == "checked-" + field
            settings[field] = changes["enabled"]
            settings["revision"] += "+"
            return {"requested": True}
        if action in (
            "profile_about_review",
            "profile_about_save",
            "profile_pick_review",
            "profile_pick_save",
        ):
            assert body["target"] == "" and changes["handle"] == "mytoken"
            pick = action.startswith("profile_pick")
            assert changes["revision"] == ("pick1" if pick else "bio1")
            if pick:
                assert changes["pick"] == "self-pick"
                assert (
                    changes["name"] == "New name"
                    and changes["description"] == "New description"
                )
            token = "review-pick" if pick else "review-about"
            if action.endswith("_review"):
                assert not changes.get("confirmed") and not changes.get("review")
                return {"review": token}
            assert changes["confirmed"] and changes["review"] == token
            if pick:
                assert set(changes) == {
                    "handle",
                    "revision",
                    "pick",
                    "name",
                    "description",
                    "confirmed",
                    "review",
                }
                own_pick.update(
                    name=changes["name"],
                    description=changes["description"],
                    revision="pick2",
                )
                own["detail"]["picks"][0]["name"] = changes["name"]
            else:
                assert set(changes) == {
                    "handle",
                    "revision",
                    "about",
                    "confirmed",
                    "review",
                }
                own["detail"].update(about=changes["about"], revision="bio2")
            return {"requested": True}
        if action == "profile_pick" and not body["target"]:
            assert changes["pick"] == "self-pick" and changes["handle"] == "mytoken"
            return own_pick
        if action in ("profile_pick", "profile_pick_check"):
            assert body["target"] == resident["id"] and changes["handle"] == "token"
            if changes["pick"] == "second":
                return {"name": "Another pick", "description": "No location"}
            assert changes["pick"] == "first"
            if action == "profile_pick":
                return {"pending": True}
            return {
                "name": "Favorite place",
                "description": "Example <i>destination</i>",
                "map": True,
                "location": {
                    "region": "Test location",
                    "grid": [1000, 1001],
                    "position": [33, 88.9, 24],
                },
            }
        if action in ("profile", "profile_refresh", "online", "map", "zoom", "block"):
            if not body["target"]:
                return own
            assert body["target"] == resident["id"]
            if action not in ("profile", "profile_refresh"):
                assert changes["handle"] == "token"
            if action in ("online", "map"):
                assert changes["confirmed"] is True
                person["friend"]["given"][action] = body["enabled"]
                if action == "map":
                    person["friend"]["given"]["online"] = True
            if action == "block":
                assert changes["confirmed"] is True
                person["blocked"] = body["enabled"]
            return person
        if action in (
            "groups",
            "groups_refresh",
            "activate",
            "deactivate",
            "favorite",
            "notices",
            "visible",
            "title",
        ):
            if action in ("notices", "favorite", "visible"):
                assert body["target"] == "g"
                group[action] = body["enabled"]
            if action == "title":
                assert body["target"] == "g" and changes["role"] == "other"
                groups["title"] = "Member"
            return groups
        if action == "unblock":
            assert changes["confirmed"] and body["target"] == "row1"
            blocked.pop(0)
        elif action == "block_name":
            assert changes["confirmed"] and body["target"] == "list"
            blocked.append(
                {"name": changes["name"], "kind": "By name", "id": "new", "text": True}
            )
        else:
            assert action == "blocked"
        rows = [b for b in blocked if body["query"].lower() in b["name"].lower()]
        return {
            "handle": "list",
            "offset": 0,
            "total": len(rows),
            "rows": rows,
            "writable": True,
        }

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
        pane = page.locator("#" + ("residentProfile" if name == "profile" else name))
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
    page.evaluate("openTool('people')")
    people = page.locator("#people")
    assert "sets" not in calls
    people.locator("[data-people=sets]").click()
    expect(people.get_by_role("button", name="Add people")).to_be_disabled()
    expect(people.locator(".contactSetOptions")).to_be_hidden()
    click(people, "New set")
    people.get_by_label("Contact set name").fill("Sample")
    click(people, "Create")
    assert "set_create" not in calls
    dialogs.append(True)
    click(people, "Create")
    expect(people.get_by_label("Contact set", exact=True)).to_have_value("new")
    separate = people.get_by_label("Display contact set members separately")
    online = people.get_by_label("Sort by online status")
    expect(online).to_be_checked()
    separate.click()
    expect(separate).not_to_be_checked()
    assert "set_section" not in calls
    dialogs.append(True)
    separate.click()
    expect(separate).to_be_checked()
    dialogs.append(True)
    online.click()
    expect(online).not_to_be_checked()
    expect(people.locator("#peopleSort")).to_have_value("name")
    assert calls.count("set_section") == calls.count("set_online") == 1
    click(people, "Add people")
    people.get_by_label("Add resident").select_option(resident["id"])
    dialogs.append(True)
    click(people, "Add")
    people.locator(".pickPerson").first.click()
    expect(people.locator("#personDetails")).to_contain_text("Resident One")
    if "--screens" in sys.argv:
        people.screenshot(path=ROOT.parents[1] / ".scratch" / "contact-options.png")
    click(people, "Remove from set")
    assert calls.count("set_member") == 1
    dialogs.append(True)
    click(people, "Remove from set")
    expect(people.locator(".pickPerson")).to_have_count(0)
    assert calls.count("set_member") == 2
    assert "recent" not in calls
    people.locator("[data-people=recent]").click()
    people.locator(".pickPerson").first.click()
    expect(people.locator("#personFacts")).to_contain_text("Last interaction")
    expect(people.locator("#personFacts")).to_contain_text("Test region")
    nickname = people.get_by_label("Private nickname")
    nickname.fill("Pilot")
    online = people.get_by_label("See when I’m online")
    expect(people.get_by_label("Edit my objects")).to_be_disabled()
    expect(people.get_by_label("See when they’re online")).to_be_checked()
    online.click()
    assert "online" not in calls
    dialogs.append(True)
    online.click()
    expect(online).to_be_checked()
    dialogs.append(True)
    online.click()
    expect(online).not_to_be_checked()
    click(people, "Zoom in")
    expect(people.get_by_role("button", name="Zoom in")).to_be_enabled()
    assert "zoom" in calls
    expect(nickname).to_have_value("Pilot")
    nickname.press("Enter")
    assert "contact_nickname" not in calls
    dialogs.append(True)
    nickname.press("Enter")
    expect(people.get_by_label("Remove nickname")).to_be_visible()
    assert alias == "Pilot"
    dialogs.append(True)
    click(people, "Remove nickname")
    expect(nickname).to_have_value("")
    dialogs.append(True)
    people.get_by_label("Add to contact set").select_option("new")
    expect(people.get_by_label("Remove from Sample")).to_be_visible()
    for width in [390, 1360]:
        page.set_viewport_size({"width": width, "height": 844})
        detail = people.locator("#personDetails")
        expect(detail).to_be_visible()
        assert detail.evaluate("el=>el.scrollWidth<=el.clientWidth+1")
        if "--screens" in sys.argv:
            detail.screenshot(
                path=ROOT.parents[1] / ".scratch" / f"social-contact-{width}.png"
            )
    dialogs.append(True)
    click(people, "Remove from Sample")
    expect(people.get_by_label("Add to contact set")).to_be_visible()
    assert not members and not alias
    click(people, "Profile")
    profile = page.locator("#residentProfile")
    expect(profile).to_contain_text("Hello <b>example</b>")
    expect(profile.get_by_role("button", name="Edit About")).to_have_count(0)
    assert not profile.locator("b").count()
    page.evaluate("""() => {
      window.profileEvents = {};
      for (const name of ['cypher-map-position','cypher-profile-teleport','cypher-group-profile'])
        document.addEventListener(name,e=>{
          window.profileEvents[name]=e.detail;
          e.stopImmediatePropagation();
        },{once:true,capture:true});
    }""")
    click(profile, "Groups")
    expect(profile).to_contain_text("Public group")
    expect(profile.get_by_role("button", name="Public group")).to_have_count(0)
    profile.get_by_role("button", name="Current group").click()
    assert page.evaluate("window.profileEvents['cypher-group-profile']") == {"id": "g"}
    assert "profile_pick" not in calls
    click(profile, "Picks")
    expect(profile).to_contain_text("Favorite place")
    expect(profile).to_contain_text("Example <i>destination</i>")
    expect(profile.get_by_role("button", name="Edit pick")).to_have_count(0)
    expect(profile).to_contain_text("Test location (33, 89, 24)")
    assert not profile.locator("i").count()
    assert calls.count("profile_pick") == calls.count("profile_pick_check") == 1
    for width in [390, 1360]:
        page.set_viewport_size({"width": width, "height": 844})
        picks = profile.locator(".socialPick")
        expect(picks).to_be_visible()
        assert picks.evaluate("el=>el.scrollWidth<=el.clientWidth+1")
        if "--screens" in sys.argv:
            profile.screenshot(
                path=ROOT.parents[1] / ".scratch" / f"social-pick-{width}.png"
            )
    click(profile, "Map")
    click(profile, "Teleport")
    for event in ["cypher-map-position", "cypher-profile-teleport"]:
        assert page.evaluate("key=>window.profileEvents[key]", event) == {
            "region": "Test location",
            "grid": [1000, 1001],
            "position": [33, 88.9, 24],
        }
    click(profile, "Another pick")
    expect(profile).to_contain_text("No location")
    expect(profile.get_by_role("button", name="Teleport", exact=True)).to_have_count(0)
    click(profile, "Permissions")
    profile.get_by_label("Find me on the map").click()
    assert "map" not in calls
    dialogs.append(True)
    profile.get_by_label("Find me on the map").click()
    expect(profile.get_by_label("Find me on the map")).to_be_checked()
    expect(profile.get_by_label("See when I’m online")).to_be_checked()
    expect(profile.get_by_label("Edit my objects")).to_be_disabled()
    assert "history" not in calls
    click(profile, "IM")
    feed = page.locator("#feed")
    click(feed, "History")
    archive = feed.locator("#imArchive")
    expect(archive).to_contain_text("Page 1 <b>hello</b>")
    assert not archive.locator("b").count()
    expect(feed.locator("#compose")).to_be_hidden()
    archive.get_by_label("Find on this page").fill("Page 0")
    click(archive, "Previous match")
    expect(archive.locator("mark")).to_have_text("Page 0")
    archive.get_by_label("Page number").fill("2")
    click(archive, "Go")
    expect(archive).to_contain_text("Page 1")
    click(archive, "Back to live chat")
    expect(feed.locator("#compose")).to_be_visible()
    page.evaluate("openTool('profile')")
    click(profile, "History")
    expect(profile).to_contain_text("Page 1 <b>hello</b>")
    assert not profile.locator("b").count()
    click(profile, "Previous")
    expect(profile).to_contain_text("Page 0")
    profile.get_by_label("Find on this page").fill("missing")
    expect(profile).to_contain_text("No matches.")
    click(profile, "About")
    page.evaluate("openTool('people')")
    click(people, "Offer teleport")
    expect(profile.get_by_label("Offer message")).to_have_value(
        "Join me in Test location."
    )
    assert "offer_tp" not in calls
    profile.get_by_label("Offer message").fill("x" * 179)
    expect(profile.get_by_role("button", name="Send offer")).to_be_disabled()
    profile.get_by_label("Offer message").fill("Meet me!")
    click(profile, "Send offer")
    assert "offer_tp" not in calls
    dialogs.append(True)
    click(profile, "Send offer")
    expect(profile.get_by_label("Offer message")).to_have_count(0)
    assert "offer_tp" in calls
    click(profile, "Request teleport")
    expect(profile.get_by_label("Request message")).to_have_value("")
    click(profile, "Send request")
    assert "request_tp" not in calls
    dialogs.append(True)
    click(profile, "Send request")
    expect(profile.get_by_label("Request message")).to_have_count(0)
    assert calls.count("request_tp") == 1
    click(profile, "Remove friend")
    assert "end_friend" not in calls
    dialogs.append(True)
    click(profile, "Remove friend")
    click(profile, "Add friend")
    profile.get_by_label("Offer message").fill("Hello")
    dialogs.append(True)
    click(profile, "Send offer")
    expect(profile.get_by_label("Offer message")).to_have_count(0)
    assert "offer_friend" in calls
    click(profile, "Zoom in")
    page.evaluate(
        """id => document.dispatchEvent(new CustomEvent(
        'cypher-resident-profile', {detail:{id, block:true}}))""",
        resident["id"],
    )
    click(profile, "Confirm block")
    assert "block" not in calls
    click(profile, "Cancel")
    click(profile, "Block")
    assert "block" not in calls
    dialogs.append(True)
    click(profile, "Block")
    expect(profile.get_by_role("button", name="IM", exact=True)).to_be_disabled()
    expect(profile.get_by_role("button", name="Add friend")).to_have_count(0)
    expect(profile.get_by_role("button", name="Offer teleport")).to_have_count(0)
    expect(profile.get_by_role("button", name="Request teleport")).to_have_count(0)
    assert "zoom" in calls
    page.evaluate("openTool('people')")
    click(people, "Groups")
    group_panel = page.locator("#groups")
    group_panel.locator(".avRow").filter(has_text="Other group").click()
    group_button = group_panel.get_by_role("button", name="Group IM")
    expect(group_button).to_be_disabled()
    click(group_panel, "Profile")
    group_profile = page.locator("#groupProfile")
    expect(group_profile).to_contain_text("Other group")
    expect(group_profile.get_by_label("My group title")).to_be_disabled()
    expect(group_profile.get_by_role("button", name="Notices")).to_be_disabled()
    show("groups")
    group_panel.locator(".avRow").filter(has_text="Current group").click()
    expect(group_button).to_be_enabled()
    group_panel.get_by_label("Receive group chat").click()
    assert "group_chat" not in calls
    dialogs.append(True)
    group_panel.get_by_label("Receive group chat").click()
    expect(group_button).to_be_disabled()
    group_panel.get_by_label("Receive notices").click()
    expect(group_panel.get_by_label("Receive notices")).to_be_checked()
    group_panel.get_by_label("Group title").select_option("other")
    click(group_panel, "Activate title")
    expect(group_panel.locator(".avActions")).to_contain_text("Member")
    click(group_panel, "Profile")
    expect(group_profile).to_contain_text("The group charter")
    expect(group_profile.get_by_role("button", name="Group IM")).to_be_disabled()
    titles = group_profile.get_by_label("My group title")
    titles.select_option("prof-role")
    assert "group_profile_title" not in calls
    dialogs.append(True)
    titles.select_option("prof-role")
    expect(titles).to_have_value("prof-role")
    assert calls.count("group_profile_title") == 1 and "activate" not in calls
    group_profile.get_by_label("Receive notices").click()
    expect(group_profile.get_by_label("Receive notices")).not_to_be_checked()
    expect(group_panel.get_by_label("Receive notices")).not_to_be_checked()
    group_profile.get_by_label("Show in my profile").click()
    assert "visible" not in calls
    click(group_profile, "Members")
    expect(group_profile).to_contain_text("48 of 51")
    group_profile.get_by_label("Filter members").fill("member 50")
    expect(group_profile.locator(".avRow")).to_have_count(1)
    expect(group_profile.locator(".avRow")).to_contain_text("Member 50")
    group_profile.get_by_label("Filter members").clear()
    expect(group_profile.locator(".avRow")).to_have_count(48)
    click(group_profile, "Name")
    click(group_profile, "Name")
    expect(group_profile.locator(".avRow").first).to_contain_text("Member 50")
    click(group_profile, "Status")
    expect(group_profile.locator(".avRow").first).to_contain_text("Member 0")
    click(group_profile, "Next")
    expect(group_profile).to_contain_text("Member 50")
    group_profile.get_by_label("Show members").select_option("owner")
    expect(group_profile.locator(".avRow")).to_have_count(1)
    expect(group_profile.locator(".avRow")).to_contain_text("Owner")
    expect(group_profile).to_contain_text("128 m²")
    group_profile.get_by_label("Show members").select_option("online")
    expect(group_profile.locator(".avRow")).to_have_count(1)
    click(group_profile, "Notices (1)")
    assert "group_notice" not in calls
    group_profile.locator(".groupLine").click()
    expect(group_profile).to_contain_text("Read this message")
    assert not group_profile.locator("i").count()
    click(group_profile, "Home")
    page.evaluate("openTool('people')")
    click(people, "Blocked")
    block_panel = page.locator("#blocked")
    block_panel.get_by_role("button", name="Unblock").first.click()
    assert "unblock" not in calls
    dialogs.append(True)
    block_panel.get_by_role("button", name="Unblock").first.click()
    expect(block_panel).not_to_contain_text("Object")
    block_panel.get_by_label("Exact object name").fill("Noisy object")
    dialogs.append(True)
    click(block_panel, "Block by name")
    expect(block_panel).to_contain_text("Noisy object")
    block_panel.get_by_role("searchbox").fill("noisy")
    expect(block_panel).to_contain_text("1–1")
    block_panel.get_by_role("searchbox").clear()
    expect(block_panel).to_contain_text("1–2")
    for width in [1360, 390]:
        page.set_viewport_size({"width": width, "height": 844})
        for name in ["profile", "groups", "blocked", "groupProfile"]:
            pane = show(name)
            expect(pane.locator(".avList")).to_be_visible()
            assert pane.evaluate("el=>el.scrollWidth<=el.clientWidth+1"), name
            if "--screens" in sys.argv:
                pane.locator(
                    "xpath=ancestor::*[contains(@class,'floater')][last()]"
                ).first.screenshot(
                    path=ROOT.parents[1] / ".scratch" / f"social-{name}-{width}.png"
                )
    page.evaluate(
        "document.dispatchEvent(new CustomEvent('cypher-resident-profile',{detail:{}}))"
    )
    expect(profile).to_contain_text("My biography")
    expect(profile).not_to_contain_text("Resident One")
    expect(profile).not_to_contain_text("Born ")
    profile.get_by_label("Show in search").click()
    expect(profile).to_contain_text("Off → On")
    click(profile, "Cancel")
    assert "profile_visibility_save" not in calls
    profile.get_by_label("Show full birth date").click()
    expect(profile).to_contain_text("Residents will see the year")
    click(profile, "Publish changes")
    assert "profile_visibility_save" not in calls
    dialogs.append(True)
    click(profile, "Publish changes")
    expect(profile.get_by_label("Show full birth date")).to_be_checked()
    expect(profile.get_by_label("Show in search")).not_to_be_checked()
    assert calls.count("profile_visibility_save") == 1
    click(profile, "Edit About")
    draft = profile.get_by_label("About text")
    expect(draft).to_have_value("My biography")
    review = profile.get_by_role("button", name="Review changes")
    expect(review).to_be_disabled()
    draft.fill("é" * 2049)
    expect(review).to_be_disabled()
    draft.fill("Proposed <b>text</b>")
    click(profile, "Review changes")
    expect(profile).to_contain_text("Proposed <b>text</b>")
    assert not profile.locator("b").count()
    click(profile, "Publish changes")
    assert "profile_about_save" not in calls
    click(profile, "Back to edit")
    draft.fill("Edited biography")
    click(profile, "Review changes")
    for width in [390, 1360]:
        page.set_viewport_size({"width": width, "height": 844})
        editor = profile.locator(".profileEditor")
        expect(editor).to_contain_text("Edited biography")
        assert editor.evaluate("el=>el.scrollWidth<=el.clientWidth+1")
        if "--screens" in sys.argv:
            profile.screenshot(
                path=ROOT.parents[1] / ".scratch" / f"social-review-{width}.png"
            )
    dialogs.append(True)
    click(profile, "Publish changes")
    expect(profile.get_by_role("button", name="Edit About")).to_be_visible()
    expect(profile).to_contain_text("Edited biography")
    assert calls.count("profile_about_save") == 1
    click(profile, "Picks")
    click(profile, "Edit pick")
    title = profile.get_by_label("Pick name")
    text = profile.get_by_label("Pick description")
    expect(title).to_have_value("Example pick")
    title.fill("New name")
    text.fill("é" * 512)
    expect(review).to_be_disabled()
    text.fill("New description")
    click(profile, "Review changes")
    click(profile, "Cancel")
    assert "profile_pick_save" not in calls
    click(profile, "Edit pick")
    title.fill("New name")
    text.fill("New description")
    click(profile, "Review changes")
    dialogs.append(True)
    click(profile, "Publish changes")
    expect(profile.get_by_role("button", name="Edit pick")).to_be_visible()
    expect(profile).to_contain_text("New description")
    assert calls.count("profile_pick_save") == 1
    click(profile, "Edit pick")
    text.fill("Unsent draft")
    page.evaluate("socialWindows.update(new Set(),'',null)")
    assert calls.count("profile_pick_save") == 1
    assert not page.locator(".socialPane").count()
    # Resolve the original login's request last. Neither a delayed reply
    # nor an old selection may replace a second avatar's profile.
    assert page.evaluate("""async () => {
      const responses=[];
      const test=createSocial(()=>new Promise(resolve=>responses.push(resolve)),()=>{});
      const active=new Set(['profile']);
      test.update(active,'first',{});
      test.update(active,'second',{});
      responses[1]({own:true,handle:'new',name:'New account',detail:{about:'Visible'}});
      await Promise.resolve();
      responses[0]({own:true,handle:'old',name:'Old account',detail:{about:'Private'}});
      await Promise.resolve();
      const value=document.getElementById('residentProfile').textContent;
      test.update(new Set(),'',null);
      return value.includes('Visible') && !value.includes('Private');
    }""")
    assert not errors, errors
    print(
        "PASS social windows, People, consent, identities, escaping, desktop/mobile and detachment"
    )


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="msedge" if "--edge" in sys.argv else None)
        try:
            check(browser.new_page(viewport={"width": 1360, "height": 844}))
        finally:
            browser.close()
