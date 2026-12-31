"""Exercise the bare-ground click adapter without any world or network connection."""

import sys

from playwright.sync_api import sync_playwright

with sync_playwright() as pw:
    browser = pw.chromium.launch(
        channel="msedge" if "--edge" in sys.argv else None, headless=True
    )
    page = browser.new_page()
    errors = []
    prompts = []
    page.on("pageerror", lambda exc: errors.append(str(exc)))
    page.set_default_timeout(4000)

    def confirm(dialog):
        prompts.append(dialog.message)
        if len(prompts) == 1:
            dialog.dismiss()
        else:
            dialog.accept()

    page.on("dialog", confirm)
    page.route("**/*", lambda route: route.abort())
    page.set_content(
        '<!doctype html><div id="groundActions"></div><div id="scene"><canvas tabindex="0" width="1000" height="600"></canvas></div>'
    )
    page.add_script_tag(path="admin/ground.js")
    page.evaluate("""()=>{
      window.calls=[];window.messages=[];
      const command=async (op,args)=>{
        if(op!=="ground")throw Error(op);
        calls.push(args);
        switch(args.action){
          case "walk":case "sit":case "run":return {active:true};
          case "stop":case "end_follow":return {active:false};
          case "follow":return {active:true, follow:"demo-lease"};
          case "go_to_avatar":return {active:true};
          case "destination":
            if(window.hold)return new Promise(resolve=>window.done=()=>resolve({target:"old",region:"Old",position:[0,0,0]}));
            return {target:"receipt-target",region:"Fixture",position:[32,74,17]};
          case "teleport":return {pending:true,ticket:"receipt-key"};
          case "status":return {confirmed:true};
          default:throw Error("Wrong action");
        }
      };
      const g=createGround(command,msg=>messages.push(msg));
      window.session=(n,desktop=true)=>g.update(n,{status:{desktop,region:"Mock"}});
      window.land=(x=0.4)=>cypherGroundClick({x,y:0.8,width:1000});
      window.menu=name=>cypherGroundAction(name,{x:0.4,y:0.8,width:1000});
      session("demo/1");
    }""")
    assert page.evaluate("!land()&&!land()&&!calls.length")
    page.select_option("#prefsGroundClick", "walk")
    assert page.evaluate("land()")
    assert page.evaluate("calls[0]") == {
        "action": "walk",
        "input": {"x": 0.4, "y": 0.8},
    }
    page.locator("canvas").press("Escape")
    assert page.evaluate("calls.at(-1).action==='stop'")
    page.select_option("#prefsGroundDoubleClick", "run")
    page.evaluate("land();land(0.401)")
    page.wait_for_timeout(560)
    assert page.evaluate("calls.map(c=>c.action)") == ["walk", "stop", "run"]
    page.evaluate("land()")
    page.wait_for_function("calls.at(-1).action==='walk'")
    page.select_option("#prefsGroundClick", "none")
    page.evaluate("land();land(0.43)")
    page.wait_for_timeout(530)
    assert page.evaluate("calls.length===4")
    page.evaluate("land();session('demo/2');land()")
    page.wait_for_timeout(540)
    assert page.evaluate("calls.length===4")
    page.evaluate("menu('sit')")
    assert page.evaluate("calls.at(-1).action==='sit'")
    page.select_option("#prefsGroundDoubleClick", "teleport")
    page.evaluate("land();land()")
    page.wait_for_function("calls.at(-1).action==='destination'")
    assert len(prompts) == 1 and "Fixture (32, 74, 17)" in prompts[-1]
    assert not page.evaluate("calls.some(c=>c.action==='teleport')")
    page.evaluate("menu('teleport')")
    assert not page.evaluate("messages.length")
    page.wait_for_function("messages.includes('Teleport complete.')")
    assert page.evaluate("calls.filter(c=>c.action==='teleport')") == [
        {
            "action": "teleport",
            "enabled": True,
            "input": {"x": 0.4, "y": 0.8},
            "target": "receipt-target",
        }
    ]
    assert page.evaluate("calls.at(-1)") == {
        "action": "status",
        "target": "receipt-key",
    }
    page.evaluate("window.hold=true;menu('teleport');session('demo/3');done()")
    assert len(prompts) == 2
    before = page.evaluate("calls.length")
    assert not page.evaluate("land(-0.1)")
    assert not page.evaluate("session('demo/4',false);menu('walk')")
    assert page.evaluate("calls.length") == before
    page.evaluate("""()=>{
       session('demo/5');
       window.state='Run';
       window.cypherHostSetting=k=>k==='double_click'?state:null;
       const d=document.querySelector('#prefsGroundDoubleClick');
       d.add(new Option("Use viewer setting","host"));
       d.value='host';
       land();land();
       window.person={name:"Fixture",travel:{target:"scoped",recovery:true}};
       document.addEventListener("cypher-follow",e=>window.lease=e.detail);
    }""")
    assert page.evaluate("calls.at(-1).action==='run'")
    assert page.evaluate(
        "cypherGroundAction('walk',{x:0.5,y:0.5,site:'picked-terrain'})"
    )
    assert page.evaluate("calls.at(-1).input.site") == "picked-terrain"
    assert not page.evaluate("cypherGroundAction('walk',{x:0.5,y:0.5,site:null})")
    page.evaluate("cypherAvatarTravel('follow',person)")
    assert "Teleport if stuck is on" in prompts[-1]
    assert page.evaluate("calls.at(-1)") == {
        "action": "follow",
        "enabled": True,
        "target": "scoped",
        "input": {"recovery": True},
    }
    assert page.evaluate("lease") == "demo-lease"
    page.evaluate(
        "document.dispatchEvent(new CustomEvent('cypher-follow-close',{detail:'old-lease'}))"
    )
    assert page.evaluate("calls.at(-1).action==='follow'")
    page.evaluate(
        "document.dispatchEvent(new CustomEvent('cypher-follow-close',{detail:lease}))"
    )
    assert page.evaluate("calls.at(-1)") == {
        "action": "end_follow",
        "target": "demo-lease",
    }
    page.evaluate("cypherAvatarTravel('go_to_avatar',person)")
    assert page.evaluate("calls.at(-1).action==='go_to_avatar'")
    page.locator("canvas").press("Escape")
    assert page.evaluate("calls.at(-1).action==='stop'")
    print(
        "PASS native double click, follow with confirmation and exact stop, go to avatar"
    )
    assert not errors, errors
    print(
        "PASS ground defaults, double-click pairing, walk, run, sit, Escape, teleport receipt and session reset"
    )
    browser.close()
