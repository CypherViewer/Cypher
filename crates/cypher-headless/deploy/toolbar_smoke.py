"""Offline Cypher toolbar regression. Run with Python and Playwright (--edge optional)."""

import mimetypes
import re
import sys
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright
from preferences_smoke import ASSETS, ROOT, STATE, URL


def respond(route):
    if not route.request.url.startswith(URL):
        return route.abort()
    path = urlsplit(route.request.url).path
    if path == "/api/state":
        return route.fulfill(json=STATE)
    if path.startswith("/api/"):
        return route.fulfill(json={})
    name = Path(path).name or "index.html"
    folder = ROOT / "admin"
    if name.startswith("cypher-"):
        folder = ASSETS / "branding"
    elif name in {"stars.bin", "milky_way.bin"}:
        folder = ASSETS / "stars"
    route.fulfill(path=folder / name, content_type=mimetypes.guess_type(name)[0])


def check(page):
    errors = []
    page.on("pageerror", lambda exc: errors.append(str(exc)))
    page.route("**/*", respond)
    page.add_init_script(
        "sessionStorage.cypher='fixture';localStorage.setItem('cypher-motion','reduce')"
    )
    page.set_default_timeout(6000)
    page.goto(URL)
    page.click("#manage")
    page.wait_for_selector("#tabs")
    editor = page.locator("#window-toolbar")

    def order():
        return page.locator("#tabs button:not(.unpinned)").evaluate_all(
            "bs=>bs.map(b=>b.dataset.dockAction)"
        )

    def show_editor():
        page.evaluate("cypherOpenTool('toolbar')")
        expect(editor).to_be_visible()

    page.wait_for_selector("#tabs [data-dock-action=move]")
    defaults = order()
    assert len(defaults) == len(set(defaults)) and defaults[-1] == "prefs"
    page.click("#cypherMenu > summary")
    page.hover("#nativeCommands summary:text-is('Me')")
    page.click("#nativeCommands [data-open=toolbar]")
    expect(editor).to_be_visible()
    page.fill("#dockSearch", "Area search")
    tile = page.locator("#dockTiles [data-dock-action=area]")
    expect(tile).to_have_attribute("aria-pressed", "false")
    tile.click()
    tile.click()
    assert order() == defaults + ["area"]
    page.click("#dockPrev")
    assert order()[-2:] == ["area", "prefs"]
    page.keyboard.press("Control+z")
    assert order()[-1] == "area"
    page.keyboard.press("Control+y")
    assert order()[-2] == "area"
    page.select_option("#dockDisplay", "both")
    area = page.locator("#tabs [data-dock-action=area]")
    expect(area.locator("span")).to_be_visible()
    page.click("#dockRemove")
    assert order() == defaults
    page.click("#dockUndo")
    expect(area.locator("span")).to_be_visible()
    assert area.locator("span").evaluate(
        "e=>e.clientHeight >= parseFloat(getComputedStyle(e).lineHeight)-1"
    )
    area.click()
    expect(page.locator("#window-area")).to_be_visible()
    show_editor()
    print(
        "PASS menu discovery, one copy per action, keyboard undo and redo, pin and launch"
    )

    page.fill("#dockSearch", "")
    page.locator("#dockTiles [data-dock-action=map]").drag_to(
        page.locator("#moveToggle"), target_position={"x": 4, "y": 14}
    )
    assert order()[1] == "map", order()
    page.locator("#tabs [data-dock-action=map]").drag_to(page.locator("#dockTiles"))
    assert "map" not in order()
    page.click("#dockUndo")
    assert order()[1] == "map"
    page.check("#dockLock")
    page.evaluate("cypherOpenTool('toolbar',true)")
    expect(editor).to_be_hidden()
    expect(page.locator("#moveToggle")).to_have_attribute("draggable", "false")
    page.click("#moveToggle", button="right")
    expect(page.locator(".dockPopup")).to_be_visible()
    page.keyboard.press("End")
    expect(page.locator(".dockPopup [role=menuitem]").last).to_be_focused()
    page.keyboard.press("ArrowDown")
    expect(page.locator(".dockPopup [role=menuitem]").first).to_be_focused()
    assert page.locator(".dockPopup").get_by_text("Remove button").count() == 0
    page.locator(".dockPopup").get_by_text("Customize interface").click()
    expect(editor).to_be_visible()
    expect(page.locator("#moveToggle")).to_have_attribute("draggable", "true")
    saved = order()
    page.reload()
    page.click("#manage")
    expect(area.locator("span")).to_be_visible()
    assert order() == saved
    show_editor()
    expect(page.locator("#dockLock")).to_be_checked()
    page.uncheck("#dockLock")
    page.click("#dockClear")
    page.keyboard.press("Escape")
    assert order() == saved
    page.click("#dockClear")
    page.click(".dockPrompt .primary")
    assert order() == []
    expect(page.locator("#dockLayout")).to_be_visible()
    page.click("#dockReset")
    page.click(".dockPrompt .primary")
    assert order() == defaults
    print("PASS drag, lock, profile restore, clear cancellation and reset")
    left = page.locator("#dock-left")
    top = page.locator("#dock-top")
    right = page.locator("#dock-right")
    page.locator("#tabs [data-dock-action=map]").drag_to(left)
    expect(left.locator("[data-dock-action=map]")).to_be_visible()
    page.select_option("#dockMoveTo", "right")
    expect(right.locator("[data-dock-action=map]")).to_be_visible()
    page.select_option("#dockIcon", "clock-filled")
    expect(right.locator("[data-dock-action=map] svg")).to_have_class(
        re.compile(".*clock.*")
    )
    page.select_option("#dockMode", "both")
    page.select_option("#dockAlign", "start")
    page.select_option("#dockSize", "auto")
    expect(right.locator("[data-dock-action=map] span")).to_be_visible()
    page.select_option("#dockBar", "top")
    page.fill("#dockSearch", "Quick preferences")
    page.locator("#dockTiles [data-dock-action=quickprefs]").click()
    expect(top.locator("[data-dock-action=quickprefs]")).to_be_visible()
    page.select_option("#dockBar", "bottom")
    page.select_option("#dockButton", "prefs")
    page.select_option("#dockMoveTo", "left")
    expect(left.locator("#settings")).to_be_visible()
    page.uncheck("#dockVisible")
    page.evaluate("cypherOpenTool('toolbar',true)")
    expect(left).to_be_hidden()
    expect(right).to_be_visible()
    page.reload()
    page.click("#manage")
    expect(page.locator("#dock-left #settings")).to_have_count(1)
    expect(left).to_be_hidden()
    expect(right.locator("[data-dock-action=map] span")).to_be_visible()
    top.locator("[data-dock-action=quickprefs]").click()
    expect(page.locator("#window-quickprefs")).to_be_visible()
    page.evaluate("cypherOpenTool('quickprefs',true)")
    show_editor()
    page.select_option("#dockBar", "right")
    page.click("#dockRestoreButton")
    expect(right.locator("[data-dock-action=map] svg")).not_to_have_class(
        re.compile(".*clock.*")
    )
    page.click("#dockReset")
    page.click(".dockPrompt .primary")
    assert order() == defaults
    print(
        "PASS four-edge toolbar placement, independent appearance, visibility, icon override and reset"
    )

    page.select_option("#dockPreset", "photographer")
    expect(left.locator("[data-dock-action=photo]")).to_be_visible()
    expect(top.locator("[data-dock-action=quickprefs]")).to_be_visible()
    expect(page.locator("#dockModified")).to_be_hidden()
    page.select_option("#dockBar", "top")
    page.select_option("#dockAlign", "end")
    expect(page.locator("#dockModified")).to_be_visible()
    page.click("#dockReload")
    expect(top).to_have_attribute("data-align", "start")
    page.check("#dockLock")
    page.click("#dockSaveAs")
    name = page.locator("#prefPresetDialog input")
    name.fill("Test photo")
    name.press("Enter")
    expect(page.locator("#dockPreset")).to_have_value("user:Test photo")
    page.select_option("#dockMode", "both")
    page.click("#dockSave")
    page.select_option("#dockPreset", "old_school")
    expect(page.locator("#dockLock")).to_be_checked()
    expect(page.locator("#tabs")).to_have_attribute("data-sizing", "fill")
    page.reload()
    page.click("#manage")
    show_editor()
    expect(page.locator("#dockPreset")).to_have_value("old_school")
    page.select_option("#dockPreset", "user:Test photo")
    expect(page.locator("#dockMode")).to_have_value("both")
    expect(page.locator("#dockLock")).to_be_checked()
    page.click("#dockDelete")
    page.locator("#prefPresetDialog").get_by_role("button", name="Delete").click()
    expect(page.locator("#dockPreset option[value='user:Test photo']")).to_have_count(0)
    page.uncheck("#dockLock")
    page.click("#dockReset")
    page.click(".dockPrompt .primary")
    assert order() == defaults
    print(
        "PASS bundled layouts, selection identity, saved toolbar layouts, lock and reload"
    )

    page.evaluate("""() => {
      const b=document.querySelector('#nativeCommands [data-open=people]').cloneNode(true);
      b.dataset.open='newcommand';
      b.textContent='New command';
      document.getElementById('nativeCommands').append(b);
    }""")
    page.fill("#dockSearch", "New command")
    expect(page.locator("#dockTiles [data-dock-action=newcommand]")).to_be_visible()
    page.focus("#dockSearch")
    page.keyboard.press("Control+g")
    gestures = page.locator("#window-gestures")
    expect(gestures).to_be_hidden()
    page.focus("#dockMain")
    page.keyboard.press("Control+g")
    expect(gestures).to_be_visible()
    page.keyboard.press("Control+Shift+f")
    expect(page.locator("#window-people")).to_be_visible()
    expect(
        page.locator("#nativeCommands [data-open=gestures] .commandKeys")
    ).to_have_text("Ctrl+G")
    show_editor()
    page.click("#dockMain")
    page.set_viewport_size({"width": 390, "height": 800})
    page.click("#dockAdvanced")
    expect(page.locator("#dockTiles [data-dock-action=pathing]")).to_be_visible()
    assert editor.evaluate("el=>el.scrollWidth<=el.clientWidth")
    assert not errors, errors
    print(
        "PASS dynamic discovery, menu binding labels, text-field isolation, native keyboard actions and phone layout"
    )


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="msedge" if "--edge" in sys.argv else None)
        try:
            check(browser.new_page(viewport={"width": 1440, "height": 920}))
        finally:
            browser.close()
