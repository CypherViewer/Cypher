"""Synthetic Build picks and confirmation receipts, no connection to a grid."""

import sys
from pathlib import Path

from playwright.sync_api import sync_playwright

with sync_playwright() as pw:
    browser = pw.chromium.launch(
        channel="msedge" if "--edge" in sys.argv else None, headless=True
    )
    page = browser.new_page(viewport={"width": 380, "height": 565})
    page.set_default_timeout(5000)
    errors = []
    dialogs = []
    cancel = {1, 3, 5}
    page.on("pageerror", lambda exc: errors.append(str(exc)))

    def confirm(dialog):
        dialogs.append(dialog.message)
        if len(dialogs) in cancel:
            dialog.dismiss()
        else:
            dialog.accept()

    page.on("dialog", confirm)
    page.route("**/*", lambda r: r.abort())
    page.set_content('<!doctype html><div id="buildTools"></div>')
    for css in ("style", "floaters", "build-tools"):
        page.add_style_tag(path="admin/" + css + ".css")
    page.add_style_tag(content="body{height:100svh}")
    page.add_script_tag(path="admin/build-tools.js")
    page.evaluate("""()=>{
        const base={target:"private-handle",region:"Test region",gridCell:[1000,1000],grid:0.5,min:0.01,max:64};
        const item={name:"Workbench",description:"<img src=x>",owned:true,editable:true,
            parts:1,position:[1.23,2.75,3.384],size:[1.33,0.5,0.625],rotation:[0,90,35.5]};
        Object.defineProperty(navigator,"clipboard",{value:{
            readText:async()=>window.clip,writeText:async v=>{window.clip=v}
        }});
        window.setup=item;
        const faceValues={rgb:[255,128,0],alpha:0.8,fullbright:false,glow:0.4};
        const selectedRoots=new Map();
        const rootSummary=()=>({token:"private-root-"+item.name,name:item.name,parts:item.parts,position:item.position});
        const partReply = n => n ? {...base,target:n===1?"child-handle":"second-child-handle",
            object:{...structuredClone(item),part:n,name:"Child "+n}} : structuredClone({...base,object:item});
        window.openTool=tool=>window.opened=tool;
        document.addEventListener("cypher-waypoint",e=>window.mark=e.detail);
        document.addEventListener("cypher-map-position",e=>window.mapped=e.detail);
        window.calls=[];window.messages=[];
        window.cypherContentPreview=(key,row,reply)=>window.readback={key,row,reply};
        const run=async(op,a)=>{
            if(op!=="build")throw Error(op);
            calls.push(a);
            switch(a.action){
            case "calculate":
                if(a.input.text==="2*(1+3)")return {value:8};
                if(a.input.text==="7*3")return new Promise(resolve=>window.late=()=>resolve({value:21}));
                throw Error("Invalid calculation");
            case "zoom":return {focused:true};
            case "pick":
                if(a.input.x===0)return new Promise(resolve=>window.release=()=>resolve({...base,object:item}));
                return {...base,pending:true};
            case "inspect":return partReply(a.target==="child-handle"?1:a.target==="second-child-handle"?2:0);
            case "clear":return {cleared:true};
            case "area":return {...base,object:structuredClone(item)};
            case "part":return partReply(a.input.part);
            case "face_read":{
                const face=a.input.face;
                if(window.holdFace)await new Promise(done=>window.deliverFace=done);
                return {face,count:4,values:faceValues,pbr:face===1,water:face===2,editable:face===0||face===3,
                  revision:"private-face-"+face};
            }
            case "face_review":{
                if(a.enabled||a.input.revision!=="private-face-"+a.input.face)throw Error("Invalid revision");
                if(window.staleFace)throw Error("Face changed");
                return {review:"private-face-ticket",face:a.input.face,before:faceValues,after:{...faceValues,...a.changes}};
            }
            case "face_apply":
                if(!a.enabled||a.input.review!=="private-face-ticket"||a.changes)throw Error("Invalid face review");
                return {pending:true,ticket:"private-face-receipt"};
            case "link_add":{
                const row=rootSummary(); selectedRoots.set(row.token,row); return row;
            }
            case "link_review":{
                if(window.rejectReview)throw Error("Selection expired");
                const roots=[a.input.root,...a.input.others].map(t=>selectedRoots.get(t));
                return {review:"private-link-confirm",roots,parts:roots.reduce((count,row)=>count+row.parts,0),detached:0};
            }
            case "unlink_review":{
                const detached=a.input.all?item.parts-1:a.input.children.length;
                if(window.holdReview) await new Promise(done=>window.deliverReview=done);
                return {review:"private-unlink-confirm",roots:[rootSummary()],parts:item.parts-detached,detached};
            }
            case "link_apply":
                if(!a.enabled||!["private-link-confirm","private-unlink-confirm"].includes(a.input.review))
                    throw Error("Edit lacked review");
                return {pending:true,ticket:"private-link-receipt"};
            case "contents":
                if(a.input.item){
                    if(!["card","source"].includes(a.input.item)||a.enabled)throw Error("Invalid preview");
                    if(!a.input.ticket)return {pending:true,ticket:"read-"+a.input.item};
                    if(a.input.ticket!=="read-"+a.input.item)throw Error("Invalid receipt");
                    if(window.holdRead)await new Promise(done=>window.deliverRead=done);
                    return {text:"Preview "+a.input.item,truncated:false};
                }
                return {offset:0,total:4,rows:[
                    {type:10,name:"<script>Test",copy:true,modify:false,transfer:false,read:"unavailable"},
                    {type:7,name:"Masked",copy:false,modify:true,transfer:true},
                    {type:7,name:"Sample note",copy:true,modify:true,transfer:true,read:"card"},
                    {type:10,name:"Sample code",copy:true,modify:true,transfer:true,read:"source"}
                ]};
            case "coordinates":return {position:[3.23,2.75,3.384],rotation:[0,0,45],size:item.size};
            case "preview":return {geometry:{...item.geometry,...a.changes,twist:[0,37.8]}};
            case "light":case "material":case "text":case "shape":return {pending:true,ticket:"private-receipt"};
            case "terrain":return {...base,ground:{position:[123,158,25],size:[0.5,0.5,0.5],shapes:["Cube","Pyramid"]}};
            case "apply":case "create":return {pending:true,ticket:"private-receipt"};
            case "status":return {pending:false,confirmed:true};
            default:throw Error("Unexpected command");
            }
        };
        const ui=createBuildTools(run,m=>messages.push(m),{pickBuild(create){window.armed=create;return true}});
        window.showBuild=(open=true,key="demo/1")=>ui.update(new Set(open?["build"]:[]),key,{status:{}});
        window.pickBuild=(create=false,x=0.5)=>document.dispatchEvent(new CustomEvent("cypher-build-pick",{detail:{create,x,y:0.36}}));
        showBuild();
    }""")
    page.click("button:text-is('Edit')")
    assert page.evaluate("armed===false")
    page.evaluate("pickBuild()")
    page.wait_for_selector(".buildVector")
    assert not page.locator("#buildTools img").count()
    apply = page.locator(".buildApply")
    assert apply.is_disabled()
    x = page.get_by_label("Position X", exact=True)
    for key, expected in [
        ("Shift+ArrowUp", "1.2301"),
        ("Control+ArrowDown", "1.2291"),
        ("Alt+ArrowUp", "1.3291"),
    ]:
        x.press(key)
        assert x.input_value() == expected
    x.dispatch_event("wheel", {"deltaY": 100, "cancelable": True})
    assert x.input_value() == "1.3191"
    drag = page.locator(".buildAxis").first.bounding_box()
    assert drag
    left, mid = drag["x"] + 3, drag["y"] + drag["height"] / 2
    page.mouse.move(left, mid)
    page.mouse.down()
    page.mouse.move(left + 40, mid, steps=2)
    page.mouse.up()
    assert x.input_value() == "1.4191"
    x.press("=")
    math = page.get_by_label("Position X expression")
    math.fill("1/0")
    math.press("Enter")
    page.wait_for_selector(".buildExpression small:has-text('Invalid calculation')")
    assert x.input_value() == "1.4191"
    math.fill("2*(1+3)")
    assert page.inner_text(".buildExpression small") == "Position X"
    page.get_by_label("Calculate").click()
    assert x.input_value() == "8"
    assert page.evaluate("calls.at(-1)") == {
        "action": "calculate",
        "target": "private-handle",
        "input": {"text": "2*(1+3)"},
    }
    x.press("*")
    assert math.input_value() == "8*"
    math.fill("7*3")
    math.press("Enter")
    page.click(".buildExpression button:text-is('Cancel')")
    page.evaluate("late()")
    assert x.input_value() == "8"
    page.click("button:text-is('Revert')")
    assert x.input_value() == "1.23" and apply.is_disabled()
    assert page.evaluate("!calls.some(c=>c.enabled)")
    page.get_by_label("Zoom to object").click()
    assert page.evaluate("calls.find(c=>c.action==='zoom')") == {
        "action": "zoom",
        "target": "private-handle",
    }
    page.get_by_label("Show on map").click()
    page.get_by_label("Add waypoint").click()
    assert page.evaluate(
        "opened==='pathing'&&mark.region===mapped.region&&mark.position[0]===1.23"
    )
    page.get_by_label("Copy position", exact=True).click()
    assert page.evaluate("window.clip") == "<1.23000, 2.75000, 3.38400>"
    page.evaluate('window.clip="<19, 23, 24>"')
    page.get_by_label("Paste position from system clipboard").click()
    assert page.get_by_label("Position X", exact=True).input_value() == "19"
    page.get_by_label("Paste stored position").click()
    assert page.get_by_label("Position X", exact=True).input_value() == "1.23"
    assert page.get_by_label("Paste stored rotation").is_disabled()
    page.get_by_label("Uniform").check()
    page.get_by_label("Size X").fill("2.66")
    assert page.get_by_label("Size Y").input_value() == "1"
    assert page.get_by_label("Size Z").input_value() == "1.25"
    page.get_by_label("Size X").fill("100")
    assert apply.is_disabled()
    page.click("button:text-is('Revert')")
    page.click("button:text-is('Snap to grid')")
    assert page.get_by_label("Position Y").input_value() == "3"
    page.get_by_label("Rotation Y").fill("45")
    apply.click()
    assert len(dialogs) == 1 and not page.evaluate("calls.some(c=>c.action==='apply')")
    apply.click()
    assert not page.evaluate("messages.length")
    page.wait_for_function("messages.includes('Transform confirmed.')")
    assert page.evaluate("calls.filter(c=>c.action==='apply')") == [
        {
            "action": "apply",
            "target": "private-handle",
            "enabled": True,
            "changes": {"position": [1, 3, 3.5], "rotation": [0, 45, 35.5]},
        }
    ]
    page.set_viewport_size({"width": 320, "height": 400})
    page.evaluate("setup.parts=3;pickBuild()")
    page.wait_for_selector(".buildVector")
    assert page.get_by_label("Size X").is_disabled()
    assert page.get_by_label("Position X").is_enabled()
    assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
    page.evaluate("setup.editable=false;setup.owned=false;pickBuild()")
    page.wait_for_selector(".buildVector")
    assert page.get_by_label("Position X").is_disabled()
    assert apply.is_hidden()
    page.click("button:text-is('Create')")
    assert page.evaluate("armed===true")
    page.evaluate("pickBuild(true)")
    page.select_option("select", "1")
    apply.click()
    assert not page.evaluate("calls.some(c=>c.action==='create')")
    apply.click()
    page.wait_for_function("messages.includes('Primitive created.')")
    assert page.evaluate("calls.filter(c=>c.action==='create')") == [
        {
            "action": "create",
            "target": "private-handle",
            "enabled": True,
            "changes": {"shape": 1, "size": [0.5, 0.5, 0.5]},
        }
    ]
    page.evaluate("""()=>{
        setup.editable=setup.owned=true; setup.parts=1;
        setup.geometry={name:"Box",type:0,angle:180,cut:[0,1],slice:[0,1],hollow:[0],twist:[0,0],
          hole:[0],skew:[0],top:[0,0],shear:[0,0],radius:[0],turns:[1]};
        pickBuild();
    }""")
    page.click("button:text-is('Shape')")
    page.get_by_label("Path cut begin").fill("0.99")
    assert apply.is_disabled()
    page.get_by_label("Path cut begin").fill("0.05")
    assert page.get_by_label("Hollow shape").is_disabled()
    page.get_by_label("Hollow (%)").fill("25")
    page.get_by_label("Hollow shape").select_option("16")
    page.get_by_label("Bevel X").fill("0.25")
    page.get_by_label("Shear Y").fill("0.55")
    assert apply.is_disabled()
    page.get_by_label("Shear Y").fill("0.1")
    page.get_by_label("Twist (°) end").fill("37")
    assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
    apply.click()
    page.wait_for_function("calls.some(c=>c.action==='preview')")
    assert (
        len(dialogs) == 5
        and "37.8" in dialogs[-1]
        and "Default → Circle" in dialogs[-1]
    )
    assert not page.evaluate("calls.some(c=>c.action==='shape')")
    apply.click()
    page.wait_for_function("messages.includes('Shape confirmed.')")
    assert page.evaluate("calls.filter(c=>c.action==='shape')") == [
        {
            "action": "shape",
            "target": "private-handle",
            "enabled": True,
            "changes": {
                "cut": [0.05, 1],
                "hollow": [25],
                "twist": [0, 37],
                "hole": [16],
                "top": [0.25, 0],
                "shear": [0, 0.1],
            },
        }
    ]
    page.evaluate("pickBuild()")
    page.get_by_label("Position Y").fill("45")
    page.evaluate("setup.changed=true;setup.editable=false;setup.position[1]=11")
    page.wait_for_function(
        "document.querySelector('.buildHint').textContent.includes('Selection changed')"
    )
    assert apply.is_disabled() and page.get_by_label("Position Y").is_disabled()
    assert page.get_by_label("Position Y").input_value() == "45"
    page.evaluate("showBuild(false);showBuild();pickBuild()")
    page.wait_for_selector(".buildVector")
    assert page.evaluate(
        "calls.some(c=>c.action==='clear'&&c.target==='private-handle')"
    )
    assert page.get_by_label("Position Y").input_value() == "11"
    assert not page.locator("button:text-is('Shape')").count()
    page.evaluate("pickBuild(false,0);showBuild(true,'demo/2');release()")
    assert not page.locator(".buildVector").count()
    page.evaluate("setup.editable=true;setup.changed=false;pickBuild()")
    assert page.get_by_label("Paste stored position").is_disabled()
    page.evaluate("""()=>{
        setup.parts=3;setup.general={owner:"Viewer",creator:"Maker",created:1750000000,move:true,copy:true,modify:true,transfer:false,contents:true};
        document.dispatchEvent(new CustomEvent('cypher-build-pick',{detail:{area:'opaque-area',tab:'general'}}));
    }""")
    page.wait_for_selector(".buildGeneral")
    assert "Maker" in page.inner_text(".buildGeneral")
    assert "Transfer" not in page.inner_text(".buildGeneral")
    page.click("button:text-is('Contents')")
    page.wait_for_selector(".buildItem")
    assert not page.locator(".buildItem script").count()
    assert "Script · Copy" in page.locator(".buildItem").first.inner_text()
    assert page.locator(".buildRead").count() == 2
    page.click("button:text-is('Open notecard')")
    page.wait_for_function("window.readback?.reply.text==='Preview card'")
    assert page.evaluate("readback.key==='demo/2'&&readback.row.type===7")
    page.click("button:text-is('View script')")
    page.wait_for_function("readback.reply.text==='Preview source'")
    assert page.evaluate("readback.row.type===10")
    page.evaluate("window.holdRead=true")
    page.click("button:text-is('Open notecard')")
    page.wait_for_function("typeof deliverRead==='function'")
    page.select_option(".buildParts select", "1")
    page.wait_for_function(
        "calls.some(c=>c.action==='contents'&&c.target==='child-handle')"
    )
    page.click("button:text-is('Transform')")
    page.wait_for_selector(".buildVector")
    page.evaluate("deliverRead()")
    assert page.evaluate("readback.reply.text==='Preview source'")
    assert page.get_by_label("Size X").is_enabled()
    page.get_by_label("Size X").fill("1.6")
    apply.click()
    page.wait_for_function("messages.filter(v=>v==='Transform confirmed.').length===2")
    assert "child 1 only" in dialogs[-1]
    assert page.evaluate("calls.filter(c=>c.action==='apply').pop()") == {
        "action": "apply",
        "target": "child-handle",
        "enabled": True,
        "changes": {"size": [1.6, 0.5, 0.625]},
    }
    page.evaluate(
        "document.dispatchEvent(new CustomEvent('cypher-build-pick',{detail:{area:'opaque-area',tab:'general'}}))"
    )
    page.get_by_label("Object name").fill("Test|invalid")
    assert apply.is_disabled()
    page.get_by_label("Object name").fill("Reviewed")
    assert page.get_by_label("Object description").is_disabled()
    apply.click()
    page.wait_for_function("messages.includes('Property confirmed.')")
    assert "root only" in dialogs[-1]
    assert page.evaluate("calls.find(c=>c.action==='text').changes") == {
        "field": "name",
        "before": "Workbench",
        "value": "Reviewed",
    }
    page.evaluate("""()=>{
       setup.parts=1;
       setup.features={canMaterial:true,material:3,materials:["Stone","Metal","Glass","Wood","Flesh","Plastic","Rubber","Legacy"],
          phantom:true,light:{radius:12.5,intensity:0.8,falloff:0.4,projector:false}};
       pickBuild()
    }""")
    page.click("button:text-is('Features')")
    assert page.get_by_label("Phantom").is_checked()
    assert "12.5 m" in page.inner_text(".buildGeneral")
    assert apply.is_disabled()
    material = page.get_by_label("Physics material")
    assert material.input_value() == "3"
    assert not page.locator(
        "select[aria-label='Physics material'] option[value='7']"
    ).count()
    material.select_option("1")
    page.click("button:text-is('Revert')")
    assert material.input_value() == "3" and apply.is_disabled()
    material.select_option("1")
    apply.click()
    page.wait_for_function("messages.includes('Material confirmed.')")
    assert "Wood → Metal" in dialogs[-1]
    assert page.evaluate("calls.filter(c=>c.action==='material')") == [
        {
            "action": "material",
            "target": "private-handle",
            "enabled": True,
            "changes": {"before": 3, "value": 1},
        }
    ]
    page.evaluate(
        "setup.features.canLight=true;setup.features.light.color=[255,128,0];pickBuild()"
    )
    page.click("button:text-is('Features')")
    assert page.get_by_label("Light color").input_value() == "#ff8000"
    page.get_by_label("Radius (m)").fill("20.01")
    assert apply.is_disabled() and material.is_disabled()
    page.get_by_label("Radius (m)").fill("18.5")
    page.get_by_label("Light color").evaluate(
        "(e)=>{e.value='#40ff70';e.dispatchEvent(new Event('input',{bubbles:true}))}"
    )
    assert apply.is_enabled()
    apply.click()
    page.wait_for_function("messages.includes('Light confirmed.')")
    assert "Radius (m)" in dialogs[-1] and "#40ff70" in dialogs[-1]
    assert page.evaluate("calls.find(c=>c.action==='light').changes") == {
        "enabled": True,
        "color": [64, 255, 112],
        "radius": 18.5,
    }
    page.evaluate(
        "setup.features.canMaterial=false;setup.features.canLight=false;setup.features.material=7;pickBuild()"
    )
    page.click("button:text-is('Features')")
    assert material.is_disabled() and apply.is_hidden()
    page.evaluate(
        "setup.frames=true;setup.parts=3;setup.local={position:[-1,0,2],rotation:[12,13,14]};pickBuild()"
    )
    frame = page.get_by_label("Coordinate frame")
    frame.wait_for()
    assert frame.locator("option[value=parent]").count() == 0
    page.select_option(".buildParts select", "1")
    frame.select_option("parent")
    pos = page.get_by_label("Position X", exact=True)
    rot = page.get_by_label("Rotation Z", exact=True)
    assert pos.input_value() == "-1" and rot.input_value() == "14"
    frame.select_option("offset")
    pos.fill("-2")
    page.click("button:text-is('Revert')")
    assert frame.input_value() == "offset" and pos.input_value() == "0"
    frame.select_option("local")
    assert pos.input_value() == rot.input_value() == "0"
    pos.fill("2")
    rot.fill("45")
    apply.click()
    page.wait_for_function("messages.filter(v=>v==='Transform confirmed.').length===3")
    assert (
        "Result in region coordinates" in dialogs[-1]
        and "3.23, 2.75, 3.384" in dialogs[-1]
    )
    preview = page.evaluate("calls.find(c=>c.action==='coordinates')")
    assert preview == {
        "action": "coordinates",
        "target": "child-handle",
        "changes": {"frame": "local", "position": [2, 0, 0], "rotation": [0, 0, 45]},
    }
    assert page.evaluate("calls.filter(c=>c.action==='apply').pop()") == {
        **preview,
        "action": "apply",
        "enabled": True,
    }
    # Native step_link wraps across the root and children. The hosted
    # root is explicitly a whole-linkset transform, with no size edit.
    page.evaluate("""()=>{
        setup.position=[1.2345678,2.3456789,3.456789];
        setup.rotation=[7.5,-7.5,45.5]; setup.size=[0.01,0.5,0.625];
        window.options={decimal_precision:2,rotation_step:15};
        window.cypherBuildSetting=k=>options[k];
        pickBuild();
    }""")
    part = page.get_by_label("Edit linked parts", exact=True)
    previous = page.get_by_label("Previous linked part", exact=True)
    following = page.get_by_label("Next linked part", exact=True)
    part.wait_for()
    assert part.input_value() == "0" and pos.input_value() == "1.23"
    previous.click()
    assert part.input_value() == "2" and page.get_by_label("Size X").is_enabled()
    page.keyboard.press("Control+.")
    assert part.input_value() == "0" and page.get_by_label("Size X").is_disabled()
    assert "whole linkset" in page.inner_text(".buildHint")
    page.click("button:text-is('Features')")
    following.click()
    assert material.is_disabled() and part.input_value() == "1"
    page.click("button:text-is('Transform')")
    frame.select_option("parent")
    part.press("Control+.")
    assert part.input_value() == "2" and frame.input_value() == "parent"
    pos.press("Control+,")
    assert part.input_value() == "1" and frame.input_value() == "parent"
    assert page.evaluate(
        "calls.filter(c=>c.action==='part').slice(-5).map(c=>c.input.part)"
    ) == [2, 0, 1, 2, 1]
    frame.select_option("region")
    for width, height in [(320, 480), (420, 740)]:
        page.set_viewport_size({"width": width, "height": height})
        assert page.evaluate(
            "[...document.querySelectorAll('.buildParts,.buildBody,.buildVector')].every(e=>e.scrollWidth<=e.clientWidth+1)"
        )
        if "--screens" in sys.argv:
            out = Path(__file__).resolve().parents[3] / ".scratch"
            out.mkdir(exist_ok=True)
            page.screenshot(path=str(out / f"build-linked-{width}.png"))
    pos.fill("2")
    cancel.add(len(dialogs) + 1)
    previous.click()
    assert (
        "Discard" in dialogs[-1]
        and part.input_value() == "1"
        and pos.input_value() == "2"
    )
    page.click("button:text-is('Revert')")
    # Vector menus have the same permissions and per-row clips as the
    # touch buttons. Stored clips preserve full precision for the draft.
    position_title = page.locator(".buildVector strong").first
    position_title.click(button="right")
    page.get_by_role("menuitem", name="Copy vector").click()
    assert page.evaluate("window.clip") == "<1.23, 2.35, 3.46>"
    page.evaluate(
        "options.decimal_precision=7;document.dispatchEvent(new Event('cypher-build-settings'))"
    )
    assert pos.input_value() == "1.2345678"
    pos.fill("6")
    position_title.click(button="right")
    page.keyboard.press("ArrowDown")
    page.keyboard.press("Enter")
    assert pos.input_value() == "1.2345678" and apply.is_disabled()
    page.evaluate(
        "options.decimal_precision=0;document.dispatchEvent(new Event('cypher-build-settings'))"
    )
    assert page.get_by_label("Size X").input_value() == "0.01"
    assert pos.input_value() == "1" and apply.is_disabled()
    # All three rounded fields already read 1, 2, 3. A deliberate snap
    # must still be detected against the actual coordinates.
    page.get_by_label("Grid resolution").fill("1")
    page.get_by_role("button", name="Snap to grid").click()
    assert pos.input_value() == "1" and apply.is_enabled()
    page.click("button:text-is('Revert')")
    pos.press("Shift+ArrowUp")
    assert pos.input_value() == "1.2346678"
    step = page.get_by_label("Angle (degrees)", exact=True)
    snap = page.get_by_role("button", name="Snap to angle")
    assert step.input_value() == "15"
    step.fill("360")
    assert snap.is_disabled()
    step.fill("15")
    snap.click()
    assert rot.input_value() == "45"
    assert page.get_by_label("Rotation Y").input_value() == "-15"
    apply.click()
    page.wait_for_function("messages.filter(v=>v==='Transform confirmed.').length===4")
    assert "1.2346678" in dialogs[-1]
    assert page.evaluate("calls.filter(c=>c.action==='apply').pop().changes") == {
        "position": [1.2346678, 2.3456789, 3.456789],
        "rotation": [15, -15, 45],
    }
    page.evaluate("setup.editable=false; setup.changed=true;pickBuild()")
    part.wait_for()
    assert previous.is_disabled() and following.is_disabled() and part.is_disabled()
    assert (
        apply.is_hidden()
        and not page.locator(
            ".buildVectorActions button[aria-label='Copy position']"
        ).count()
    )
    # Never infer a destination root from selection order. Staging, failed
    # reviews, cancellations and profile switches cannot send an edit.
    page.evaluate(
        "setup.links=true;setup.name='Bench';setup.description='';setup.editable=true;setup.changed=false;pickBuild()"
    )
    tabs = page.get_by_role("button", name="Links", exact=True)
    tabs.click()
    add = page.get_by_role("button", name="Add selected", exact=True)
    link = page.get_by_role("button", name="Link", exact=True)
    add.click()
    add.click()
    assert page.locator(".buildLinkRow").count() == 1
    assert page.evaluate("messages.at(-1).includes('already selected')")
    for name in ("Box", "Panel"):
        page.get_by_role("button", name="Pick another").click()
        assert page.evaluate("armed===false")
        page.evaluate("name=>{setup.name=name;setup.parts=1;pickBuild()}", name)
        add.click()
    assert link.is_disabled() and page.locator(".buildLinkRow").count() == 3
    page.get_by_role("radio", name="Use as root · Box").check()
    assert link.is_enabled()
    for width, height in [(320, 480), (425, 700)]:
        page.set_viewport_size({"width": width, "height": height})
        assert page.evaluate(
            "[...document.querySelectorAll('.buildLinkEditor,.buildLinkRow,.buildBody')].every(e=>e.scrollWidth<=e.clientWidth+1)"
        )
        if "--screens" in sys.argv:
            page.screenshot(path=str(out / f"build-link-selection-{width}.png"))
    assert not page.evaluate("document.body.innerHTML.includes('private-')")
    page.evaluate("window.rejectReview=true")
    link.click()
    assert page.evaluate("messages.at(-1)==='Selection expired'")
    page.evaluate("window.rejectReview=false")
    cancel.add(len(dialogs) + 1)
    link.click()
    assert (
        "Root · Box" in dialogs[-1]
        and "5 prims" in dialogs[-1]
        and "private-" not in dialogs[-1]
    )
    assert not page.evaluate("calls.some(c=>c.action==='link_apply')")
    link.click()
    page.wait_for_function("messages.includes('Link confirmed.')")
    assert page.evaluate("calls.find(c=>c.action==='link_review').input") == {
        "root": "private-root-Box",
        "others": ["private-root-Bench", "private-root-Panel"],
    }
    assert page.evaluate("calls.filter(c=>c.action==='link_apply')") == [
        {
            "action": "link_apply",
            "enabled": True,
            "target": "private-handle",
            "input": {"review": "private-link-confirm"},
        }
    ]
    for count, selection in enumerate(
        ({"children": [2]}, {"children": [1, 3]}, {"all": True}), 1
    ):
        page.evaluate("setup.parts=5;pickBuild()")
        tabs.click()
        assert not page.locator(".buildLinkRow").count()
        detach = page.get_by_role("button", name="Unlink selected")
        assert detach.is_disabled()
        if count == 1:
            part.select_option("2")
            assert (
                add.is_disabled()
                and page.get_by_role("checkbox", name="Child 2").is_checked()
            )
        elif count == 2:
            for i in selection["children"]:
                page.get_by_role("checkbox", name=f"Child {i}").check()
        else:
            detach = page.get_by_role("button", name="Unlink all")
        detach.click()
        page.wait_for_function(
            "count=>messages.filter(m=>m==='Unlink confirmed.').length===count",
            arg=count,
        )
        assert (
            page.evaluate("calls.filter(c=>c.action==='unlink_review').at(-1).input")
            == selection
        )
        assert (
            page.evaluate("calls.filter(c=>c.action==='link_apply').length")
            == count + 1
        )
    page.evaluate("pickBuild()")
    tabs.click()
    add.click()
    page.evaluate("window.holdReview=true")
    page.get_by_role("button", name="Unlink all").click()
    page.wait_for_function("typeof deliverReview==='function'")
    before = len(dialogs)
    page.evaluate("showBuild(true,'demo/3');pickBuild()")
    tabs.click()
    page.evaluate("deliverReview()")
    assert (
        len(dialogs) == before
        and page.evaluate("calls.filter(c=>c.action==='link_apply').length") == 4
    )
    assert not page.locator(".buildLinkRow").count()
    page.evaluate("setup.faceCount=4;pickBuild()")
    texture = page.get_by_role("button", name="Texture", exact=True)
    texture.click()
    face = page.get_by_label("Texture face", exact=True)
    tint = page.get_by_label("Tint", exact=True)
    glow = page.get_by_label("Glow", exact=True)
    transparent = page.get_by_label("Transparency (%)")
    fullbright = page.get_by_label("Fullbright")
    assert (
        tint.input_value() == "#ff8000"
        and transparent.input_value() == "20"
        and apply.is_disabled()
    )
    face.press("Control+.")
    assert face.input_value() == "1" and tint.is_disabled() and apply.is_hidden()
    assert "PBR" in page.inner_text(".buildHint")
    page.get_by_label("Next face").click()
    assert fullbright.is_disabled() and "water" in page.inner_text(".buildHint")
    face.select_option("3")
    glow.fill("1.01")
    assert apply.is_disabled()
    page.click("button:text-is('Revert')")
    assert face.input_value() == "3" and glow.input_value() == "0.4"
    part.select_option("1")
    assert face.input_value() == "0" and tint.is_enabled()
    face.select_option("3")
    transparent.fill("30")
    cancel.add(len(dialogs) + 1)
    page.get_by_label("Previous face").click()
    assert face.input_value() == "3" and transparent.input_value() == "30"
    fullbright.check()
    glow.fill("0.7")
    tint.evaluate(
        "(e)=>{e.value='#40ff70';e.dispatchEvent(new Event('input',{bubbles:true}))}"
    )
    assert apply.is_enabled()
    for width, height in [(320, 520), (425, 700)]:
        page.set_viewport_size({"width": width, "height": height})
        assert page.evaluate(
            "[...document.querySelectorAll('.buildFace,.buildBody,.buildGeneral')].every(e=>e.scrollWidth<=e.clientWidth+1)"
        )
        if "--screens" in sys.argv:
            page.screenshot(path=str(out / f"build-surface-{width}.png"))
    page.evaluate("window.staleFace=true")
    apply.click()
    assert page.evaluate("messages.at(-1)==='Face changed'")
    page.evaluate("window.staleFace=false")
    cancel.add(len(dialogs) + 1)
    apply.click()
    assert (
        "face 3" in dialogs[-1]
        and "#40ff70" in dialogs[-1]
        and "Child 1" in dialogs[-1]
        and "30%" in dialogs[-1]
    )
    assert not page.evaluate("calls.some(c=>c.action==='face_apply')")
    apply.click()
    page.wait_for_function("messages.includes('Face confirmed.')")
    assert page.evaluate("calls.find(c=>c.action==='face_review').changes") == {
        "rgb": [64, 255, 112],
        "alpha": 0.7,
        "fullbright": True,
        "glow": 0.7,
    }
    assert page.evaluate("calls.filter(c=>c.action==='face_apply')") == [
        {
            "action": "face_apply",
            "target": "child-handle",
            "enabled": True,
            "input": {"face": 3, "review": "private-face-ticket"},
        }
    ]
    page.evaluate("window.holdFace=true;pickBuild()")
    texture.click()
    page.wait_for_function("typeof deliverFace==='function'")
    page.evaluate("showBuild(true,'demo/4');deliverFace()")
    assert not face.count() and not tint.count()
    page.evaluate("showBuild(false,'demo/4')")
    assert page.evaluate("armed===null")
    assert not page.evaluate("document.body.innerHTML.includes('private-')")
    assert not errors, errors
    print(
        "PASS Build selection, zoom, map, waypoint, link navigation, reviewed multi-root link/unlink, per-face tint and alpha, properties, contents, snapping, precision, vector menus, coordinates, scale, shape, material, point light, create and stale replies"
    )
    browser.close()
