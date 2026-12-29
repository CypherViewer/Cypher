"""Offline Places and land windows. Run from cypher-headless with --edge."""

import sys

from playwright.sync_api import sync_playwright

with sync_playwright() as pw:
    browser = pw.chromium.launch(
        channel="msedge" if "--edge" in sys.argv else None, headless=True
    )
    page = browser.new_page(viewport={"width": 400, "height": 588})
    page.set_default_timeout(5000)
    errors = []
    dialogs = []
    page.on("pageerror", lambda exc: errors.append(str(exc)))

    def confirm(dialog):
        dialogs.append(dialog.message)
        if len(dialogs) == 1:
            dialog.dismiss()
        else:
            dialog.accept()

    page.on("dialog", confirm)
    page.route("**/*", lambda r: r.abort())
    page.set_content("""<!doctype html><div id="places"></div><div id="placeHistory"></div>
        <div id="aboutLand"></div><div id="regionInfo"></div>""")
    for css in ("style", "floaters", "places"):
        page.add_style_tag(path="admin/" + css + ".css")
    page.add_style_tag(content="body{height:100svh}body>div{min-height:0}")
    page.add_script_tag(path="admin/places.js")
    page.evaluate("""()=>{
      const location={region:"Test region",grid:[101,99],position:[108,12,34],slurl:"http://maps.secondlife.com/secondlife/Test%20region/108/12/34"};
      Object.defineProperty(navigator,"clipboard",{value:{writeText:async s=>window.link=s}});
      document.addEventListener("cypher-inventory-landmark",e=>window.original=e.detail);
      document.addEventListener("cypher-waypoint",e=>window.waypoint=e.detail);
      document.addEventListener("cypher-show-path",()=>window.pathShown=true);
      const region={name:location.region,rating:21,size:[256,256],water:20,billable:1,
         product:"Homestead",allow:{fly:true,scripts:true},location};
      const list=[{name:"Garden",last:1708555840,target:"private-first",region:"Test region",
        note:"Autumn collection",favorite:true,folder:"Landmarks",original:true,rating:13},
        {name:"Workshop",target:"private-second",region:"Test region",note:"<img src=x>"}];
      window.calls=[];window.messages=[];window.here=true;
      const run=async (op,a)=>{
        if(op!=="places") throw Error(op);
        calls.push(a);
        if(a.query==="Paged")return {rows:Array.from({length:Math.min(2,5-a.offset)},(_,i)=>({name:"Stop "+(i+a.offset),location})),count:5,limit:2};
        if(a.query==="wait")return new Promise(resolve=>window.respond=()=>resolve({
          rows:[{name:"Stale result"}],count:1,limit:48}));
        switch(a.action){
          case "map":
            if(window.waitPoint)return new Promise(resolve=>window.deliverPoint=()=>resolve({location}));
            return calls.filter(c=>c.action==="map").length===1?{pending:true}:{location};
          case "set_home":
          case "teleport":return {ticket:"private-ticket",pending:true};
          case "status":return {pending:false,confirmed:window.here};
          case "region":return region;
          case "land":return {name:"Sandbox",region,home:here?"private-home":null,area:512,landing:2,
            claim:1708555840,objects:{capacity:117,used:48,bonus:1,region_used:530,region_capacity:5000},
            allow:{fly:true,access_list:true,group_scripts:true}};
          case "session":return {rows:[{...list[0],location,current:true}],count:1,limit:48,navigation:{back:{target:"private-back",name:"Previous visit"}}};
          case "history":return {rows:[{...list[0],last:1708570800,location},{...list[1],last:1708552800,location}],count:2,limit:48};
          default:{
            const rows=list.filter(row=>(a.action!=="favorites"||row.favorite)&&row.name.includes(a.query));
            return {rows,count:rows.length,limit:48};
          }
        }
      };
      document.addEventListener("cypher-map-position",e=>window.picked=e.detail);
      const ui=createPlaces(run,m=>messages.push(m));
      window.showPlaces=(key,session="demo/1")=>{
        for(const [tool,id] of Object.entries({places:"places",history:"placeHistory",land:"aboutLand",region:"regionInfo"}))
          document.getElementById(id).hidden=!key.includes(tool);
        ui.update(new Set(key),session,{status:{...location,position:[105,8,34]}});
      };
      showPlaces(["places"]);
    }""")
    page.wait_for_selector("#places .plEntry")
    assert page.locator("#places .plEntry").count() == 2
    listing = page.locator("#places .plList")
    page.click("#places .plLocate")
    page.wait_for_selector("#places .plDistance:text-is('5 m away')")
    assert page.evaluate("!window.picked")
    page.click("#places [aria-label='Copy SLURL']")
    page.wait_for_function("window.link?.includes('Test%20region/108/12/34')")
    listing.press("Shift+F10")
    page.click("#places .plPopup button:text-is('Copy position')")
    page.wait_for_function("window.link==='<108, 12, 34>'")
    listing.press("w")
    assert "Workshop" in page.inner_text("#places .plDetail")
    listing.press("Home")
    listing.press("ArrowDown")
    assert "<img src=x>" in page.inner_text("#places .plDetail")
    assert not page.locator("#places img").count()
    page.locator("#places .plList").press("Enter")
    assert len(dialogs) == 1 and not page.evaluate(
        "calls.some(c=>c.action==='teleport')"
    )
    page.locator("#places .plList").press("Control+f")
    assert page.evaluate("document.activeElement.type==='search'")
    page.fill("#places input", "Paged")
    selected = page.locator("#places .plEntry[aria-selected=true] strong")
    page.wait_for_selector("#places .plEntry:has-text('Stop 0')")
    page.press("#places input", "ArrowUp")
    assert selected.inner_text() == "Stop 1"
    for key, expected in [
        ("ArrowDown", 2),
        ("ArrowUp", 1),
        ("PageDown", 3),
        ("Control+End", 4),
        ("PageUp", 2),
        ("Control+Home", 0),
    ]:
        listing.press(key)
        page.wait_for_selector(
            f"#places .plEntry[aria-selected=true] strong:text-is('Stop {expected}')"
        )
    assert not page.evaluate("calls.some(c=>c.action==='teleport')")
    page.fill("#places input", "Garden")
    page.wait_for_function("document.querySelectorAll('#places .plEntry').length===1")
    page.select_option("#places select[aria-label='Sort places']", "date")
    page.wait_for_function("calls.at(-1).category==='date'")
    page.evaluate(
        "document.dispatchEvent(new CustomEvent('cypher-places-tab',{detail:'favorites'}))"
    )
    page.wait_for_selector("#places button[data-page=favorites][aria-pressed=true]")
    page.click("#places button:text-is('Map')")
    page.wait_for_function("window.picked?.region==='Test region'")
    page.locator("#places .plEntry").click(button="right")
    page.click("#places .plPopup button:text-is('Show in Inventory')")
    assert page.evaluate("original.token==='private-first'")
    page.locator("#places .plList").press("Shift+F10")
    page.click("#places .plPopup button:text-is('Copy SLURL')")
    page.wait_for_function(
        "window.link==='http://maps.secondlife.com/secondlife/Test%20region/108/12/34'"
    )
    page.get_by_label("Place actions").click()
    page.click("#places .plPopup button:text-is('Add waypoint')")
    page.wait_for_function("window.pathShown && waypoint.region==='Test region'")
    assert not page.evaluate("'slurl' in waypoint || 'target' in waypoint")
    page.get_by_label("Place actions").click()
    page.keyboard.press("Escape")
    assert page.is_hidden("#places .plPopup")
    page.locator("#places .plEntry").dblclick()
    assert not page.evaluate("messages.includes('Teleport complete.')")
    page.wait_for_function("messages.includes('Teleport complete.')")
    assert page.evaluate("calls.filter(c=>c.action==='teleport')") == [
        {"action": "teleport", "enabled": True, "target": "private-first"}
    ]
    page.fill("#places input", "wait")
    page.wait_for_function("window.respond!==undefined")
    page.evaluate("""()=>{showPlaces(["places"],"demo/2");respond()}""")
    page.wait_for_selector("#places .plEntry")
    assert "Stale result" not in page.inner_text("#places")
    assert page.input_value("#places input") == ""
    page.evaluate("window.waitPoint=true")
    page.locator("#places .plList").press("Control+c")
    page.wait_for_function("typeof deliverPoint==='function'")
    page.evaluate(
        "window.link='';showPlaces(['history']);deliverPoint();window.waitPoint=false"
    )
    page.wait_for_selector("#placeHistory .plDay")
    assert page.evaluate("window.link===''")
    zone = page.locator("#placeHistory").get_by_label("History time zone")
    assert zone.input_value() == "America/Los_Angeles"
    assert page.locator("#placeHistory .plDay").count() == 1
    zone.select_option("UTC")
    assert page.locator("#placeHistory .plDay").count() == 2
    page.locator("#placeHistory .plEntry").first.click(button="right")
    assert not page.locator(
        "#placeHistory .plPopup button:text-is('Show in Inventory')"
    ).count()
    page.keyboard.press("Escape")
    page.click("#placeHistory button:text-is('This session')")
    assert page.is_disabled("#placeHistory .plGo")
    page.locator("#placeHistory .plEntry").dblclick()
    assert page.evaluate("calls.filter(c=>c.action==='teleport').length===1")
    assert page.is_disabled("#placeHistory button[aria-label=Forward]")
    page.locator("#placeHistory .plList").press("Alt+ArrowLeft")
    page.wait_for_function(
        "calls.some(c=>c.action==='teleport'&&c.target==='private-back'&&c.enabled===true)"
    )
    page.wait_for_function("messages.filter(v=>v==='Teleport complete.').length===2")
    page.set_viewport_size({"width": 1000, "height": 720})
    page.evaluate("showPlaces(['land'])")
    page.wait_for_selector("#aboutLand dd")
    assert "512 m²" in page.inner_text("#aboutLand")
    page.click("#aboutLand button:text-is('Objects')")
    assert "48 / 117" in page.inner_text("#aboutLand")
    page.evaluate("document.dispatchEvent(new Event('cypher-set-home'))")
    page.wait_for_function("calls.some(c=>c.action==='set_home')")
    assert "Sandbox" in dialogs[-1]
    page.evaluate("window.here=false")
    page.wait_for_function("messages.some(m=>m.includes('declined'))")
    assert page.is_disabled("#aboutLand button:text-is('Set Home to Here')")
    assert page.evaluate("calls.filter(c=>c.action==='set_home')") == [
        {"action": "set_home", "target": "private-home", "enabled": True}
    ]
    page.evaluate("showPlaces(['land','region'])")
    page.click("#regionInfo button:text-is('Options')")
    assert "Flying" in page.inner_text("#regionInfo")
    for width, height in [(960, 650), (320, 360)]:
        page.set_viewport_size({"width": width, "height": height})
        for key in ("land", "region", "history", "places"):
            page.evaluate("k=>showPlaces([k])", key)
            page.wait_for_selector(".plWindow:visible :is(dd,.plEntry)")
            assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
    assert not page.evaluate("document.body.innerHTML.includes('private-')")
    page.evaluate("showPlaces([], '')")
    assert "Garden" not in page.text_content("body")
    assert not errors, errors
    print(
        "PASS Places, Favorites, Teleport History, Land, Region, Set Home and scoped confirmations"
    )
    browser.close()
