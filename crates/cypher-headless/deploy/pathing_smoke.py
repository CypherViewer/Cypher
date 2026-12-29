"""Offline route controller checks. Run with Playwright and optionally --edge."""

import sys
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

ADMIN = Path(__file__).resolve().parents[1] / "admin"
FIRST = {"region": "Demo", "grid": [12, 13], "position": [128, 128, 20]}
SECOND = {**FIRST, "position": [130, 130, 29]}
RUNNING = {"active": True, "current": 2, "total": 2, "reason": ""}


def check(page):
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.route(
        "**/*",
        lambda route: route.fulfill(
            content_type="text/html", body='<section id="pathing"></section>'
        ),
    )
    page.goto("https://cypher.invalid/")
    for sheet in ("style.css", "pathing.css"):
        page.add_style_tag(path=ADMIN / sheet)
    page.add_script_tag(path=ADMIN / "pathing.js")
    page.evaluate(
        """first => {
        window.calls = [];
        const ui = createPathing(async (op, data) => {
            calls.push([op, data]);
            if (op === 'map') return {results:[],cells:[{grid:[13,13],name:'East',allowed:true}]};
            if (op === 'stop') return {moving:false};
            if (window.deferStart) return new Promise(resolve => window.finish = resolve);
            return {route:{active:true,current:1,total:data.points.length}};
        }, message => { throw Error(message) });
        const state = {...first,phase:'in_world',instance:'one',route:{active:false}};
        window.show = (patch = {}, tab = 'pathing', name = 'example') =>
            ui.update(tab, name, {status:Object.assign(state,patch)});
        window.add = detail => document.dispatchEvent(new CustomEvent('cypher-waypoint',{detail}));
        show();
        }""",
        FIRST,
    )
    button = page.locator
    start, stop, progress = map(button, ("#pathStart", "#pathStop", "#pathProgress"))
    expect(start).to_be_disabled()
    button("#pathHere").click()
    page.evaluate("point => add(point)", {**SECOND, "label": "Local note"})
    expect(start).to_be_enabled()
    for patch in (
        {"grid": [12, 14]},
        {"flying": True},
        {"travel": "Teleport requested"},
        {"phase": "offline"},
        {"route": None},
    ):
        page.evaluate("patch => show(patch)", patch)
        expect(start).to_be_disabled()
        page.evaluate(
            "show({grid:[12,13],phase:'in_world',flying:false,travel:'',route:{active:false}})"
        )
    start.click()
    page.keyboard.press("Escape")
    expect(button("#pathConfirm")).not_to_be_visible()
    start.click()
    page.evaluate("show({instance:'two'})")
    expect(button("#pathConfirm")).not_to_be_visible()
    assert page.evaluate("calls") == []
    start.click()
    button("#pathAccept").click()
    expect(start).to_be_disabled()
    expect(stop).to_be_enabled()
    expect(button("#pathGo")).to_be_disabled()
    page.evaluate("show({}, '');show()")
    expect(stop).to_be_enabled()
    page.evaluate("route => show({route})", RUNNING)
    expect(progress).to_contain_text("2 of 2")
    assert page.evaluate("calls") == [["route", {"points": [FIRST, SECOND]}]]
    # The current worker's walk can be stopped from a browser with no saved sets.
    page.evaluate("show({}, 'pathing', 'empty')")
    stop.click()
    assert page.evaluate("calls.map(c => c[0])") == ["route", "stop"]
    expect(stop).to_be_disabled()
    page.evaluate("show({route:{active:false}});show()")
    expect(start).to_be_enabled()
    # A response from an old worker must not take over a new session.
    page.evaluate("window.deferStart=true")
    start.click()
    button("#pathAccept").click()
    page.evaluate("show({instance:'three'}); finish({route:{active:true}})")
    expect(start).to_be_enabled()
    expect(stop).to_be_disabled()
    page.evaluate("p => add({...p, region:'Other'})", SECOND)
    expect(start).to_be_disabled()
    expect(progress).to_contain_text("current region")
    page.evaluate("p => {show({},'pathing','long');for(let n=0;n<33;n++)add(p)}", FIRST)
    expect(start).to_be_disabled()
    expect(progress).to_contain_text("32")
    assert page.evaluate("calls.map(c => c[0])") == ["route", "stop", "route"]
    assert page.evaluate("document.querySelector('#pathing').scrollWidth<=innerWidth")
    page.evaluate("window.deferStart=false;show({},'pathing','cross')")
    button("#pathHere").click()
    page.evaluate("add({region:'East',position:[4,122,32]})")
    start.click()
    expect(button("#pathSummary")).to_contain_text("Cross on foot")
    expect(button("#pathSummary")).to_contain_text("East")
    button("#pathAccept").click()
    expect(stop).to_be_enabled()
    assert page.evaluate("calls.at(-1)[1].cross_regions") is True
    assert page.evaluate("calls.at(-1)[1].points[1].grid") == [13, 13]
    page.evaluate("show({route:{active:true,crossing:true,current:2,total:2}})")
    expect(progress).to_contain_text("Crossing region")
    stop.click()
    page.evaluate(
        "show({route:{active:false}},'pathing','gap');add({region:'Far',grid:[14,13],position:[4,122,32]})"
    )
    expect(start).to_be_disabled()
    expect(progress).to_contain_text("adjoining")
    assert not errors, errors


if __name__ == "__main__":
    with sync_playwright() as driver:
        browser = driver.chromium.launch(
            channel="msedge" if "--edge" in sys.argv else None
        )
        check(browser.new_page(viewport={"width": 320, "height": 780}))
        browser.close()
    print(
        "PASS: opt-in walking, route limits, interruption, Stop and session isolation"
    )
