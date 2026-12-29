"""Offline avatar floater test. Exercise the real shell without live writes."""

import mimetypes
import sys
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright
from preferences_smoke import ASSETS, ROOT, STATE, URL


def check(page):
    calls, errors, dialogs = [], [], []
    page.on("pageerror", lambda exc: errors.append(str(exc)))

    def answer(dialog):
        decision = dialogs.pop(0) if dialogs else False
        if isinstance(decision, str):
            dialog.accept(decision)
        elif decision:
            dialog.accept()
        else:
            dialog.dismiss()

    page.on("dialog", answer)
    gesture = {
        "id": "g1",
        "name": "Example wave",
        "active": False,
        "trigger": "/wave",
        "play_key": "version-wave",
        "reveal": True,
        "key": "F2",
        "playing": False,
    }
    greeting = dict(gesture, id="g2", name="Hello", trigger="/hello", key="F1")
    outfit = {"id": "o1", "name": "Summer", "group": False, "depth": 1, "current": True}
    cycle = {"order": "manual", "revision": "clock1", "seconds": 0.0}
    ring = {
        "id": "i1",
        "name": "Ring",
        "kind": "attachments",
        "worn": True,
        "place": "Worn on hand",
        "action": "detach",
        "touch": "root",
    }
    shirt = {
        "id": "i2",
        "name": "Linen",
        "kind": "clothing",
        "worn": True,
        "place": "Shirt",
        "layer": [2, 2],
        "action": "take_off",
    }
    body_item = {
        "id": "i3",
        "name": "Shape",
        "locked": True,
        "kind": "body",
        "worn": True,
        "action": None,
    }
    coat = {
        "id": "i4",
        "name": "Shirt <b>sample</b>",
        "kind": "clothing",
        "worn": False,
        "action": "add",
    }
    badge = {
        "id": "i5",
        "name": "Badge",
        "kind": "attachments",
        "worn": False,
        "action": "attach",
    }
    animations = [
        {
            "id": "m1",
            "name": "Seat",
            "own": False,
            "playing": True,
            "priority": 4,
            "seconds": 0,
        },
        {
            "id": "m2",
            "name": "You",
            "own": True,
            "playing": False,
            "priority": None,
            "seconds": 12,
        },
    ]
    ao = {
        "enabled": True,
        "options": {"id": "setOpt", "sits": False, "smart": True, "mouselook": False},
        "sets": [
            {"id": "a1", "name": "Default set", "selected": True, "default": True},
            {"id": "a2", "name": "Second set", "selected": False},
        ],
        "states": [
            {
                "id": "step",
                "slot": "stateSlot",
                "name": "Standing",
                "active": True,
                "animation": "Relaxed",
                "index": 1,
                "total": 2,
            }
        ],
        "state": "Standing",
    }
    lock = {
        "enabled": False,
        "mode": "bridge",
        "ready": True,
        "bridge": True,
        "status": "Off",
    }

    def reply(body):
        action = body["action"]
        calls.append(action)
        changes = body.get("changes", {})
        if action == "outfit_review":
            assert body["target"] == "o1" and changes["revision"] == "wardrobe"
            assert "confirmed" not in changes
            op = changes["operation"]
            assert op in ("outfit_wear", "outfit_add", "outfit_remove")
            return {
                "name": "Summer",
                "approval": "ok-" + op,
                "revision": "wardrobe",
                "operation": op,
                "rows": [
                    {
                        "name": "Existing <i>shape</i>",
                        "kind": "Shape",
                        "effect": "remove",
                    },
                    {"name": "Replacement shape", "kind": "Shape", "effect": "add"},
                    {"name": "Shirt", "kind": "Shirt", "effect": "keep"},
                    {"name": "Different layer", "kind": "Jacket", "effect": "update"},
                ],
            }
        if action.startswith(("outfit_", "worn_", "layer_")):
            assert changes["revision"] == "wardrobe" and changes["confirmed"]
            if action == "worn_touch":
                assert changes["item"] == "i1" and changes["touch"] == "root"
            elif action == "worn_remove":
                assert changes["item"] == "i1"
                ring.update(worn=False)
            elif action == "layer_in":
                assert changes["item"] == "i2"
                shirt.update(layer=[1, 2])
            elif action == "outfit_save_as":
                assert changes["name"] == "Example"
            else:
                assert body["target"] == "o1"
                if action in ("outfit_wear", "outfit_remove", "outfit_add"):
                    assert changes["approval"] == "ok-" + action
                if action == "outfit_item" and changes["item"] == "i5":
                    assert changes["point"] == "top"
                    badge.update(action="detach", worn=True, kind="hud")
                elif action == "outfit_item":
                    assert changes["item"] == "i4"
                    coat.update(action="take_off", worn=True)
        if action == "gestures":
            rows = [
                entry
                for entry in [gesture, greeting]
                if body.get("query", "").lower() in entry["name"].lower()
                and (entry["active"] or not changes["active"])
            ]
            rows.sort(
                key=lambda row: row[changes["sort"]], reverse=changes["descending"]
            )
            return {"rows": rows, "total": len(rows), "page": 60, "playable": True}
        if action == "gesture_active":
            if changes.get("items"):
                assert sorted(changes["items"]) == ["g1", "g2"] and changes["confirmed"]
                greeting["active"] = body["enabled"]
            else:
                assert body["target"] == "g1"
            gesture["active"] = body["enabled"]
        if action in ("gesture_play", "gesture_stop"):
            if action == "gesture_play":
                assert changes == {"confirmed": True, "revision": "version-wave"}
            gesture["playing"] = action == "gesture_play"
        if action == "temporary_touch":
            assert body["target"] == "temp-1" and changes == {"confirmed": True}
        if action == "appearance":
            return {
                "rows": [
                    {"name": "Clothing", "depth": 0, "group": True, "count": 1},
                    outfit,
                ],
                "total": 2,
                "page": 60,
                "active": "Summer",
                "can_save": True,
                "revision": "wardrobe",
            }
        if action in ("outfit", "worn"):
            if action == "outfit":
                assert body["target"] == "o1"
                if "point_for" in changes:
                    assert (
                        changes["point_for"] == "i5"
                        and changes["revision"] == "wardrobe"
                    )
                    return {
                        "points": [
                            {"id": "p", "name": "Chest (1)", "hud": False},
                            {"id": "top", "name": "Top", "hud": True},
                        ]
                    }
                rows = [coat, shirt, badge]
            else:
                rows = [row for row in [body_item, shirt, ring] if row["worn"]]
            if changes["category"] != "all":
                rows = [row for row in rows if row["kind"] == changes["category"]]
            return {
                "temporary": [
                    {
                        "id": "temp-1",
                        "name": "Temporary <b>badge</b>",
                        "place": "Top",
                        "hud": True,
                        "touch": True,
                    },
                    {
                        "id": "temp-2",
                        "name": "Script overlay",
                        "place": "Lower",
                        "hud": True,
                        "locked": True,
                        "touch": False,
                    },
                ]
                if action == "worn" and changes["category"] in ("all", "hud")
                else [],
                "rows": rows,
                "total": len(rows),
                "page": 60,
                "ready": True,
                "wearable": True,
                "removable": True,
                "can_save": True,
                "active": "Summer",
                "revision": "wardrobe",
            }
        if action == "wearableFavorites":
            rows = [shirt] if body.get("target") == "favorite1" else [shirt, ring]
            return {
                "folders": [{"id": "favorite1", "name": "Clothes"}],
                "rows": rows,
                "page": 60,
                "total": len(rows),
                "sort": changes["sort"] or "custom",
                "revision": "wardrobe",
                "ready": True,
            }
        if action == "favorite_wear":
            assert body["target"] == "favorite1"
            assert changes == {"item": "i2", "confirmed": True, "revision": "wardrobe"}
            shirt.update(worn=False, action="add", layer=None)
        if action == "animationExplorer":
            rows = [
                row for row in animations if not (changes["hide_own"] and row["own"])
            ]
            if changes["sort"] == "name":
                rows.sort(key=lambda row: row["name"], reverse=changes["descending"])
            return {"rows": rows, "page": 60, "total": len(rows)}
        if action == "animation_stop":
            assert changes["confirmed"] and body["target"] == "m1"
            animations[0].update(playing=False, seconds=7)
        if action == "ao_steps":
            assert body["target"] == "stateSlot"
            rows = [
                {
                    "id": key,
                    "name": name,
                    "members": 2 if key == "s1" else 1,
                    "stack": ["Standing base", "Hands relaxed"] if key == "s1" else [],
                    "selected": ao["states"][0]["animation"] == name,
                }
                for key, name in [("s1", "Relaxed"), ("s2", "Shift")]
            ]
            return {
                "rows": rows,
                "page": 60,
                "total": len(rows),
                "active": True,
                "name": "Standing",
                "set": "Default set",
                "cycle": cycle,
            }
        if action == "ao_cycle":
            assert body["target"] == "stateSlot"
            assert changes == {
                "revision": "clock1",
                "confirmed": True,
                "order": "shuffle",
                "seconds": 3.25,
            }
            cycle.update(order="shuffle", revision="clock2", seconds=3.25)
        if action == "ao_choose":
            assert body["target"] == "stateSlot" and changes["step"] == "s1"
            ao["states"][0].update(animation="Relaxed", index=1)
        if action == "ao_option":
            assert body["target"] == "setOpt" and changes["confirmed"]
            ao["options"][changes["option"]] = body["enabled"]
        if action == "ao":
            return ao
        if action == "ao_enabled":
            ao["enabled"] = body["enabled"]
        if action == "ao_set":
            for row in ao["sets"]:
                row["selected"] = body["target"] == row["id"]
        if action == "ao_next":
            ao["states"][0].update(animation="Shift", index=2)
        if action == "movelock":
            return lock
        if action == "lock_enabled":
            assert body["changes"]["confirmed"]
            lock.update(enabled=body["enabled"], status="Enabled")
        if action == "lock_mode":
            assert body["changes"]["confirmed"]
            lock["mode"] = body["target"]
        return {"requested": True}

    def respond(route):
        req = route.request
        if not req.url.startswith(URL):
            return route.abort()
        path = urlsplit(req.url).path
        if path == "/api/state":
            return route.fulfill(json=STATE)
        if path == "/api/action":
            body = req.post_data_json
            return route.fulfill(json=reply(body) if body["op"] == "avatar" else {})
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

    def inspect_panel(panel, name):
        for width in (1360, 390):
            page.set_viewport_size({"width": width, "height": 844})
            expect(panel.locator(".avList")).to_be_visible()
            panel.evaluate(
                "() => new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve())))"
            )
            assert panel.evaluate("""el=>[el,...el.querySelectorAll('.avList,.avCycle,.avDetails,.avActions')].every(
              row=>row.scrollWidth<=row.clientWidth+1)"""), (name, width)
            if "--screens" in sys.argv:
                panel.screenshot(
                    path=ROOT.parents[1] / ".scratch" / f"{name}-{width}.png"
                )
        page.set_viewport_size({"width": 1360, "height": 844})

    page.set_default_timeout(6500)
    page.route("**/*", respond)
    page.add_init_script("sessionStorage.cypher='fixture'")
    page.goto(URL)
    if errors:
        raise AssertionError(errors)
    page.wait_for_selector("#manage")
    page.get_by_role("button", name="Open session").click()
    if errors:
        raise AssertionError(errors)
    gestures = show("gestures")
    page.evaluate("""() => document.addEventListener('cypher-inventory-gesture', e=>{
        window.gestureReveal=e.detail;
        e.stopImmediatePropagation();
    },{capture:true,once:true})""")
    click(gestures, "Show in Inventory")
    assert page.evaluate("window.gestureReveal") == {"token": "g1"}
    click(gestures, "Activate")
    expect(
        gestures.get_by_role("checkbox", name="Activate Example wave")
    ).to_be_checked()
    click(gestures, "Play")
    assert "gesture_play" not in calls
    dialogs.append(True)
    click(gestures, "Play")
    click(gestures, "Stop")
    click(gestures, "Trigger")
    expect(gestures.locator(".avRow").first).to_contain_text("Hello")
    gestures.get_by_text("Example wave", exact=True).click(modifiers=["Control"])
    expect(gestures.get_by_role("button", name="Show in Inventory")).to_be_disabled()
    dialogs.append(True)
    click(gestures, "Activate (2)")
    expect(gestures.get_by_role("checkbox", name="Activate Hello")).to_be_checked()
    search = gestures.get_by_role("searchbox")
    search.fill("missing")
    expect(gestures).to_contain_text("No matches")
    search.clear()
    expect(gestures).to_contain_text("Example wave")
    outfits = show("appearance")
    outfits.get_by_text("Summer", exact=True).last.click()
    expect(outfits).to_contain_text("Shirt <b>sample</b>")
    assert not outfits.locator("b").count()
    click(outfits, "Wear")
    expect(outfits.locator(".avReview")).to_have_count(4)
    expect(outfits).to_contain_text("Existing <i>shape</i>")
    assert not outfits.locator("i").count()
    inspect_panel(outfits, "wear-review")
    click(outfits, "Confirm Wear")
    assert "outfit_wear" not in calls
    click(outfits, "Cancel")
    outfits.get_by_text("Shirt <b>sample</b>", exact=True).click()
    dialogs.append(True)
    click(outfits, "Add item")
    expect(
        outfits.get_by_role("button", name="Take off item", exact=True)
    ).to_be_visible()
    assert "outfit_item" in calls
    outfits.get_by_text("Badge", exact=True).click()
    placement = outfits.get_by_label("Attachment point")
    expect(placement).to_be_enabled()
    expect(placement.locator("optgroup")).to_have_count(2)
    placement.select_option("p")
    click(outfits, "Attach")
    assert calls.count("outfit_item") == 1
    placement.select_option("top")
    dialogs.append(True)
    click(outfits, "Attach")
    expect(outfits.get_by_role("button", name="Detach", exact=True)).to_be_visible()
    assert calls.count("outfit_item") == 2
    click(outfits, "Take Off")
    click(outfits, "Cancel")
    assert "outfit_remove" not in calls
    dialogs.append(True)
    click(outfits, "Add")
    click(outfits, "Confirm Add")
    click(outfits, "Back")
    click(outfits, "Wearing")
    expect(outfits).to_contain_text("Worn on hand")
    assert "outfit_add" in calls
    outfits.get_by_text("Shape", exact=True).click()
    expect(outfits.locator(".avDetails")).to_contain_text("Locked")
    expect(outfits.get_by_role("button", name="Take off item")).to_have_count(0)
    expect(outfits).to_contain_text("Temporary attachments (2)")
    outfits.get_by_text("Script overlay", exact=True).click()
    expect(outfits.locator(".avDetails button")).to_have_count(0)
    outfits.get_by_text("Temporary <b>badge</b>", exact=True).click()
    expect(outfits.locator(".avDetails button")).to_have_count(1)
    expect(outfits.locator(".avTemporary b")).to_have_count(0)
    click(outfits, "Touch")
    assert "temporary_touch" not in calls
    dialogs.append(True)
    click(outfits, "Touch")
    expect(outfits.locator(".avPane")).not_to_have_attribute("inert", "")
    assert calls.count("temporary_touch") == 1
    inspect_panel(outfits, "wear-temporary")
    outfits.get_by_text("Linen", exact=True).click()
    expect(outfits.get_by_role("button", name="Move layer up")).to_be_disabled()
    dialogs.append(True)
    click(outfits, "Move layer down")
    expect(outfits.get_by_role("button", name="Move layer up")).to_be_enabled()
    outfits.get_by_label("Item type").select_option("attachments")
    expect(outfits).not_to_contain_text("Linen")
    outfits.get_by_text("Ring", exact=True).click()
    page.evaluate("""() => document.addEventListener('cypher-inventory-worn', e=>{
        window.reveal=e.detail;
        e.stopImmediatePropagation();
    },{capture:true,once:true})""")
    click(outfits, "Show in Inventory")
    assert page.evaluate("window.reveal") == {"token": "i1", "name": "Ring"}
    click(outfits, "Touch")
    assert "worn_touch" not in calls
    dialogs.append(True)
    click(outfits, "Touch")
    expect(outfits.locator(".avPane")).not_to_have_attribute("inert", "")
    assert "worn_touch" in calls
    click(outfits, "Detach")
    assert "worn_remove" not in calls
    dialogs.append(True)
    click(outfits, "Detach")
    expect(outfits).not_to_contain_text("Ring")
    outfits.get_by_label("Item type").select_option("all")
    expect(outfits).to_contain_text("Linen")
    dialogs.extend(["Example", True])
    click(outfits, "Save As…")
    expect(outfits.locator(".avPane")).not_to_have_attribute("inert", "")
    assert "outfit_save_as" in calls
    animation = show("ao")
    click(animation, "Next")
    expect(animation).to_contain_text("Shift")
    animation.get_by_text("Shift", exact=True).click()
    animation.get_by_text("Relaxed", exact=True).click()
    expect(animation.locator(".avCurrent")).to_contain_text("Relaxed")
    assert "ao_choose" in calls
    expect(animation.locator(".avStack")).to_contain_text("Hands relaxed")
    order = animation.get_by_label("How they take turns")
    seconds = animation.get_by_label("Switch interval in seconds")
    expect(seconds).to_be_disabled()
    order.select_option("shuffle")
    seconds.fill("86401")
    expect(animation.get_by_role("button", name="Save", exact=True)).to_be_disabled()
    seconds.fill("3.25")
    click(animation, "Save")
    assert "ao_cycle" not in calls
    dialogs.append(True)
    click(animation, "Save")
    expect(animation.get_by_role("button", name="Save", exact=True)).to_be_disabled()
    expect(order).to_have_value("shuffle")
    expect(seconds).to_have_value("3.25")
    assert calls.count("ao_cycle") == 1
    inspect_panel(animation, "ao-turns")
    click(animation, "Back")
    animation.get_by_label("Override sits").click()
    expect(animation.get_by_label("Override sits")).not_to_be_checked()
    assert "ao_option" not in calls
    dialogs.append(True)
    animation.get_by_label("Override sits").click()
    expect(animation.get_by_label("Override sits")).to_be_checked()
    click(animation, "Second set")
    expect(animation.get_by_role("button", name="Second set")).to_be_disabled()
    animation.get_by_label("Enable AO").click()
    expect(animation.get_by_label("Enable AO")).not_to_be_checked()
    explorer = show("animationExplorer")
    click(explorer, "Played by")
    click(explorer, "Played by")
    expect(explorer.locator(".avRow").first).to_contain_text("You")
    explorer.get_by_label("No owned animations").click()
    expect(explorer.locator(".avRow")).to_have_count(1)
    explorer.get_by_text("Seat", exact=True).click()
    click(explorer, "Stop")
    assert "animation_stop" not in calls
    dialogs.append(True)
    click(explorer, "Stop")
    expect(explorer).to_contain_text("7 seconds ago")
    expect(explorer.get_by_role("button", name="Stop")).to_be_disabled()
    explorer.get_by_label("No owned animations").click()
    favorites = show("wearableFavorites")
    expect(favorites).to_contain_text("Ring")
    expect(favorites.get_by_label("Sort wearables")).to_have_value("custom")
    favorites.get_by_label("Favorites folder").select_option("favorite1")
    expect(favorites).not_to_contain_text("Ring")
    favorites.get_by_label("Sort wearables").select_option("recent")
    favorites.get_by_text("Linen", exact=True).click()
    dialogs.append(True)
    click(favorites, "Take off item")
    expect(favorites.get_by_role("button", name="Add item")).to_be_visible()
    assert "favorite_wear" in calls
    movement = show("movelock")
    movement.get_by_label("Enable Movelock").click()
    assert "lock_enabled" not in calls
    dialogs.append(True)
    movement.get_by_label("Enable Movelock").click()
    expect(movement).to_contain_text("Enabled")
    dialogs.append(True)
    movement.get_by_label("Native sitting", exact=False).click()
    expect(movement.get_by_label("Native sitting", exact=False)).to_be_checked()
    assert "lock_mode" in calls
    for width in [1360, 390]:
        page.set_viewport_size({"width": width, "height": 844})
        for name in [
            "gestures",
            "appearance",
            "ao",
            "movelock",
            "animationExplorer",
            "wearableFavorites",
        ]:
            pane = show(name)
            expect(pane.locator(".avList")).to_be_visible()
            assert pane.evaluate("el=>el.scrollWidth<=el.clientWidth+1"), name
            if "--screens" in sys.argv:
                pane.locator(
                    "xpath=ancestor::*[contains(@class,'floater')][last()]"
                ).first.screenshot(
                    path=ROOT.parents[1] / ".scratch" / f"avatar-{name}-{width}.png"
                )
    # Sound, notifications and social windows share .avPane. Verify only
    # the avatar mounts, before the shell's next update can reopen them.
    assert page.evaluate("""() => {
      avatarWindows.update(new Set(),'',null);
      return ['gestures','appearance','ao','movelock','animationExplorer','wearableFavorites'].every(
        name=>document.getElementById(name).childElementCount===0
      );
    }""")
    assert not errors, errors
    print(
        "PASS avatar windows, native actions, consent, escaping, desktop/mobile and detachment"
    )


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="msedge" if "--edge" in sys.argv else None)
        try:
            check(browser.new_page(viewport={"width": 1360, "height": 844}))
        finally:
            browser.close()
