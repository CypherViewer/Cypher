"""Offline, synthetic regression checks for map, directory and navigation.
Run from the cypher-headless crate. Use --edge to choose Microsoft Edge.
"""

import sys
from pathlib import Path

from playwright.sync_api import sync_playwright

with sync_playwright() as pw:
    browser = pw.chromium.launch(
        channel="msedge" if "--edge" in sys.argv else None, headless=True
    )
    page = browser.new_page(viewport={"width": 390, "height": 870})
    page.set_default_timeout(9000)
    errors = []
    page.on("pageerror", lambda exc: errors.append(str(exc)))
    page.route("**/*", lambda r: r.fulfill(status=204))
    page.route(
        "https://controller.invalid/",
        lambda r: r.fulfill(content_type="text/html", body="<!doctype html>"),
    )
    for name in ("stars.bin", "milky_way.bin"):
        page.route(
            "https://controller.invalid/" + name,
            lambda route: route.fulfill(
                path="../../assets/stars/" + route.request.url.rsplit("/", 1)[1]
            ),
        )
    page.goto("https://controller.invalid/")
    page.set_content(
        """<div id="tabs"><button data-tab="pathing">Path</button></div><div id="travelControls"></div><div id="map"></div><div id="miniMap"></div><div id="areaSearch"></div><div id="inventory"></div><div id="searchPanel"></div><div id="experiences"></div>"""
    )
    page.add_style_tag(path="admin/style.css")
    page.add_style_tag(path="admin/controller.css")
    page.add_style_tag(
        content="body>div:not(#tabs,#travelControls){height:600px}body{overflow:auto}body>div#miniMap:not([hidden]){width:216px;height:200px}"
    )
    page.add_script_tag(path="admin/globe.js")
    page.add_script_tag(path="admin/avatar.js")
    page.add_script_tag(path="admin/controller.js")
    page.add_style_tag(path="admin/floaters.css")
    page.add_script_tag(path="admin/floaters.js")
    page.evaluate(
        """html=>{
      const doc=new DOMParser().parseFromString(html,"text/html");
      document.body.append(...doc.querySelectorAll('template[id^=floater-]'));
      for(const id of ["windowLayer","workspace","streamBar","identity","scene","bottomBar"]) {
        const node=document.createElement("section");
        node.id=id;
        node.hidden=id!=="windowLayer";
        document.body.append(node);
      }
      window.desktop=createFloaters(()=>{});
      document.addEventListener("cypher-inventory-state",e=>window.invPrefs=e.detail);
      window.invApply=detail=>document.dispatchEvent(new CustomEvent("cypher-inventory-apply",{detail}));
    }""",
        Path("admin/index.html").read_text(encoding="utf8"),
    )
    page.evaluate("""()=>{
     window.actions=[];
     window.tiles=[];
     const nativeFetch=fetch;
     // All network requests are intercepted. Same spherical demo continents
     // as ui/worldmap/globe.rs make flipped or misregistered UVs visible.
     const mockTile=document.createElement("canvas");
     mockTile.width=mockTile.height=64;
     const tex=mockTile.getContext("2d");
     const continents=[[1000,1000,110],[1090,1150,70],[1240,1040,85],[900,1170,55],[1010,1240,30],[1010,1320,24]];
     window.fetch=async (path,init)=>{
       if(path!=="/api/maptile")return nativeFetch(path,init);
       const tile=JSON.parse(init.body);
       tiles.push(tile);
       const {x,y,level}=tile;
       if(level===1 && window.testCoverage){
         // Only one simulator is known. Its unlisted neighbours must still
         // line up on each side at level 1 and as a level 2 fallback.
         tex.fillStyle=x===1000?"#ca3344":x<1000?"#25d033":"#4444ee";
         tex.fillRect(0,0,64,64);
         return new Response(await new Promise(done=>mockTile.toBlob(done,"image/jpeg")));
       }
       if(level!==8||x<768||x>=1408||y<768||y>=1536)return new Response(null,{status:204});
       const image=tex.createImageData(64,64);
       for(let i=0;i<4096;i++){
         const gx=x+i%64*2+1,gy=y+127-2*Math.floor(i/64);
         const f=continents.reduce((z,[a,b,r])=>z+Math.exp(-((gx-a)**2+(gy-b)**2)/(r*r)),0)+.12*Math.sin(gx*.09)*Math.cos(gy*.07);
         const h=Math.min(1,Math.max(0,(f-.45)*1.6));
         image.data.set(f>.45?[94+82*h,140+20*h,74+36*h,255]:f>.4?[113,158,154,255]:[29,71,95,255],i*4);
       }
       tex.putImageData(image,0,0);
       return new Response(await new Promise(done=>mockTile.toBlob(done,"image/jpeg")));
     };
     window.monitor=Object.assign(()=>{}, {heading:()=>Math.PI/4});
     let data={desktop:true,grid:[1000,1000],phase:'in_world',position:[128,128,30],region:'Demo',can_fly:true};
     window.crossRegion=()=>{
       data={...data,grid:[1001,1000],region:"East",position:[10,128,30]};
       showTool("map","demo/2");
     };
     const r={grid:[1000,1000],name:"Demo",allowed:true,access:13};
     const point={grid:[1000,1000],region:'Demo',description:'Demo parcel',position:[25,35,86]};
     const command=async(op,args)=>{
       actions.push({op,args});
       if(op==="social"){
          if(args.action==="contact_detail")return {zoom:args.target==="a",resident:"fresh-resident"};
          if(args.action==="zoom"&&args.target==="a"&&args.changes?.handle==="fresh-resident")return {ok:true};
          throw Error("Unexpected camera action");
       }
       if(op==='places'){
         if(args.action==="radar")return {region:data.region,grid:data.grid,generation:3,water:20,
           detached:!!window.cameraAway,
           neighbours:args.input?.mini?[{region:"East",grid:[1001,1000]}]:[],
           people:[{id:"b",name:"Resident B",position:[148,110,0],altitude:false},{id:window.trackingGone?"d":"a",name:"Resident A",position:[window.radarX||157,114,30],friend:true,altitude:true},{id:"c",name:"Resident C",position:[88,106,21],altitude:true}],
           parcels:args.input?.parcels?[[0,192],[1927,68],[2097,72]]:null};
         if(args.action==="landmarks")return {rows:[{name:"Favorite landmark",favorite:true,location:point}]};
         if(args.action==="favorites")return {rows:[{name:"Garden",target:"private-garden",favorite:true,original:true,region:"Demo"},
               {name:"Deck",favorite:true,location:point}]};
         if(args.action==="map"&&args.target==="private-garden"){
           if(window.waitGarden) await new Promise(ok=>window.releaseGarden=ok);
           return {location:{...point,slurl:"http://maps.secondlife.com/secondlife/Demo/25/35/86"}};
         }
         if(args.action==="history")return {rows:[{name:"Previous trip",location:point}]};
       }
       if(op==='scene')return {origin:[128,128,30],objects:[
         [[157,114,30],[1,1,2],[],true],[[136,152,47],[1,1,2],[],true],[[88,106,21],[1,1,2],[],true],
         [[105,101,20],[22,13,3],[],false]],land:{side:16,step:16,x:0,y:0,cm:Array(256).fill(2200)}};
       if(op==='map')return {center:data.region==="East"?(args.center||data.grid):r.grid,here:data.grid,
         cells:data.region==="East"?[r,{...r,grid:data.grid,name:data.region}]:[r],
         results:[r],mature:true,adult:false,markers:[{...point,kind:'info',name:'Info'}]};
       if(op==='search'&&args.input?.options)return {moderate:true,adult:false,classifieds:[[75,"Grid category"]]};
       if(op==='search'&&args.refresh)window.lastDirectory=args;
       if(op==='search'&&args.category==='events')return {rows:[
           {name:"Later demo",target:"later",stats:{starts:1708642800,rating:13}},
           {name:"Earlier demo",target:"event",stats:{starts:1708556400,rating:21}}
       ],pending:false};
       if(op==='search'&&args.target==='event')return {location:{...point,event:{starts:1708556400,fee:20,duration:30,category:"Festival"}}};
       if(op==='search'&&args.category==='classifieds')return {rows:[
           {name:"Large",target:"ad1",stats:{price:90,created:1708556400}},
           {name:"Small",target:"ad2",stats:{price:35,created:1708642800}}
       ],pending:false};
       if(op==='search'&&args.target==='ad2')return {location:{...point,classified:{category:"Grid category",rating:13,place:"<img src=x>",created:1708642800}}};
       if(op==='search'&&args.target==='item')return {location:{...point,parcel:{area:512,billable:256,price:1024,rating:13,traffic:130}}};
       if(op==='search'&&args.category==='groups')return {rows:[{name:"Demo group",info:"10 members",target:"group"}],pending:false};
       if(op==='search'&&args.target==='group')return {preview:{description:"Group charter",fee:20,open:true,roles:4}};
       if(op==='search'&&args.category==='land')return {rows:[{name:'North',info:'512 m² · L$900'},{name:'South',info:'2048 m² · L$300'}],pending:false};
       if(op==='search')return args.target?{location:point}:{rows:[{name:'Demo Place',info:'Traffic 20',target:'item'}],pending:false};
       if(op==='items'){
         if(args.action==='catalog'){
           window.catalog=args.input;
           if(args.input.mode==='search'&&args.input.reveal==='place-item'&&args.input.source==='landmark')
             return {rows:[{kind:"Landmark",name:"Visit",viewer:"marker",origin:"travel",locator:"visit-original",properties:{}}],count:1,offset:0,limit:64,exact:true};
           if(args.input.mode==='search'&&args.input.reveal==='gesture-item')
             return {rows:[{kind:"Gesture",name:"Wave",viewer:"gesture",origin:"gestures",locator:"exact-gesture",properties:{}}],count:1,offset:0,limit:64,exact:true};
           const recent=args.input.mode==='recent';
           const row={name:recent?'Wave':'Shirt',viewer:recent?'gesture':'shirt',worn:!recent,
             location:'My Inventory / Wardrobe',parentName:'Wardrobe',kind:recent?'Gesture':'Clothing',origin:'wardrobe',locator:'opaque',properties:{}};
           if(window.delayCatalog)await new Promise(done=>window.unblockCatalog=done);
           return {rows:[row],count:1,offset:0,limit:64,exact:args.input.reveal==="worn-item"};
         }
         const choices={script:['read'],watch:['attach'],card:['read'],shirt:['wear','add'],gesture:['play_gesture','activate'],marker:['map','teleport']};
         if(args.action==='read'&&args.target==='script'){
           if(!args.input)return {pending:true,ticket:"read-once"};
           if(args.input.ticket!=="read-once"||args.enabled)throw Error("Unexpected source access");
           return {text:'// <script>window.injected=true</script>\\n// [test] [test]',truncated:false};
         }
         if(args.action==='inspect')return {actions:choices[args.target]||[],approval:'test-approval',
           points:args.target==='watch'?[{id:'opaque-wrist',name:'Wrist',hud:false},{id:'opaque-top',name:'Top',hud:true}]:[]};
         if(args.action==='read'){
           if(window.deferNote)await new Promise(done=>window.resolveNote=done);
           return {text:'Welcome <img src=x>',truncated:false};
         }
         if(args.action==='map')return {location:point};
         if(args.action==='status')return {confirmed:true,pending:false};
         if(!args.enabled||args.input?.approval!=='test-approval'||!choices[args.target]?.includes(args.action))throw Error('Wrong item approval');
         window.uses.push([args.target,args.action]);
         return args.action==='teleport'?{ticket:'test-ticket',pending:true}:{requested:true};
       }
       if(op==='inventory'){
         if(window.demoItems){
           window.lastBrowse=args;
           if(args.folder==="travel"&&args.query==="Visit")
             return {count:1,offset:0,limit:64,trail:[{name:"My Inventory",folder:"root"},{name:"Landmarks",folder:"travel"}],
               rows:[{kind:"Landmark",name:"Visit",viewer:"marker",locator:"visit-original",properties:{}}]};
           if(args.folder==="gestures" && args.query==="Wave")
             return {count:2,offset:0,limit:64,trail:[{name:"My Inventory",folder:"root"},{name:"Gestures",folder:"gestures"}],
                rows:["other-gesture","exact-gesture"].map(locator=>({name:"Wave",kind:"Gesture",locator,properties:{}}))};
           if(args.folder==="wardrobe" && args.query==="Shirt"){
             const second=args.offset===1;
             return {count:2,offset:args.offset,limit:1,trail:[{name:"My Inventory",folder:"root"},{name:"Wardrobe",folder:"wardrobe"}],
               rows:[{name:"Shirt",kind:"Clothing",locator:second?"opaque":"other",properties:{created_by_you:second,held:{copy:second}}}]};
           }
           const rows=[
             {viewer:"card",kind:"Notecard",name:"Note",properties:{}},
             {viewer:"shirt",kind:"Clothing",name:"Shirt",properties:{}},
             {viewer:"gesture",kind:"Gesture",name:"Wave",properties:{}},
             {viewer:"marker",kind:"Landmark",name:"Visit",properties:{}},
             {viewer:"watch",kind:"Object",name:"Wristwatch",properties:{}},
             {viewer:"script",kind:"Script",name:"Example source",properties:{}},
             {kind:"Script",name:"Protected source",properties:{}},
             {kind:"Object",name:"Other owner",properties:{}}
           ];
           return {rows,count:rows.length,limit:64,offset:0,trail:[{name:"My Inventory",folder:"root"}]};
         }
         if(window.demoMoves){
           const edit=args.changes;
           if(edit?.action==='cut'){
             if(edit.token!=='move-grant')throw Error("Wrong item handle");
             return {clipboard:'move-receipt'};
           }
           if(edit?.action==='status'){
             if(edit.token!=='pending-move')throw Error("Wrong status handle");
             if(window.blockReceipt) await new Promise(resolve=>window.deliverReceipt=resolve);
             if(window.rejectEdit)return {confirmed:false};
             window.itemLocation=window.nextLocation;
             return {confirmed:true};
           }
           if(edit){
             if(edit.action==='paste' && (edit.token!=='move-receipt'||edit.destination!=='destination-grant'))throw Error("Wrong paste handle");
             if(edit.action!=='paste' && edit.token!=='move-grant')throw Error("Wrong move handle");
             window.moveWrites.push(edit.action);
             window.nextLocation=edit.action==='trash'?'trash':'destination';
             return {ticket:'pending-move',pending:true};
           }
           const root={name:"My Inventory",folder:"top"};
           const folders=[{name:"Projects",kind:"Folder",folder:"destination"},{name:"Trash",kind:"Folder",folder:"trash",destination:"trash"}];
           const current=folders.find(f=>f.folder===args.folder);
           const rows=current?[]:[...folders,{name:"Worn",kind:"Object"}];
           if(args.folder===window.itemLocation)rows.push({
             name:"Project note",kind:"Notecard",relocate:"move-grant",
             trash:args.folder!=="trash",restore:args.folder==="trash"?"Projects":null});
           return {rows,count:rows.length,offset:0,limit:64,trail:current?[root,current]:[root],
             create_folder:args.folder==="trash"?null:args.folder==="destination"?"destination-grant":"root-grant"};
         }
         if(args.changes){
           const edit=args.changes;
           if(edit.action!=='status'){
             window.writes.push(edit);
             window.lastEdit=edit;
             return {pending:true,ticket:"receipt"};
           }
           if(edit.token!=='receipt')throw Error('Wrong receipt.');
           if(window.blockReceipt)await new Promise(resolve=>window.deliverReceipt=resolve);
           if(window.rejectEdit)return {pending:false,confirmed:false};
           if(lastEdit.token==='item-edit')window.sampleName=lastEdit.name;
           else if(lastEdit.token==='create-in-root'||lastEdit.token==='folder-edit')window.newFolder=lastEdit.name;
           else throw Error('Wrong edit token.');
           return {pending:false,confirmed:true};
         }
         if(window.busyOffset===args.offset)return {pending:true};
         if(window.pauseInventory)await new Promise(resolve=>window.finishInventory=resolve);
         else await new Promise(resolve=>setTimeout(resolve,120));
         const root={name:'My Inventory',folder:'root'},folder={name:'Objects',kind:'Folder',folder:'fixtures',favorite:true,created_at:null};
         const rows=(args.folder?[
           {name:'<Demo>',kind:'Object',favorite:null,created_at:null,properties:{description:"Synthetic entry",held:{copy:true}}},
           {name:window.sampleName||'Sample',kind:'Texture',locator:'highlight-sample',rename:'item-edit',favorite:false,created_at:1234567890,properties:{
             description:'A <demo> description',sale_type:2,sale_price:45,created_by_you:true,owned_by_you:true,
             permissions:{owner:{modify:true,copy:true,transfer:false},next_owner:{transfer:true}}}},
           {name:'Zebra',kind:'Notecard',favorite:true,created_at:Math.floor(Date.now()/1000),
            properties:{description:'Find second page',sale_type:0,group_owned:true,permissions:{}}}]:
           [...(window.newFolder?[{name:newFolder,kind:"Folder",folder:"extra",rename:"folder-edit"}]:[]),
           folder,{name:"Textures",kind:"Folder",folder:"pics"}]).filter(row=>row.name.toLowerCase().includes(args.query.toLowerCase()));
         return {create_folder:args.folder?null:'create-in-root',trail:args.folder?[root,folder]:[root],rows:rows.slice(args.offset,args.offset+2),count:rows.length,offset:args.offset,limit:2};
       }
       if(op==='experiences')return {rows:[{name:'Demo Experience',description:'Testing',grid:true}],pending:false,total:1};
       if(op==='build' && args.action==="area" && args.input?.zoom===true){window.areaZoom=args.target;return {focused:true};}
       if(op==='area')return {region:'Demo',grid:r.grid,rows:[{name:'Sample Object',target:'private-object',mine:true,price:10,scripted:true,click:1,description:'Seat',distance:10,position:[1,2,3]},{name:'Display',description:'Lamp',distance:4,position:[11,5,6]}],pending:false,total:2,read:2};
       return {};
     };
     window.writes=[];
     const ctl=createController(command,msg=>window.lastNotice=msg);
     let currentKey="demo/1";
     window.showTool=(tab,key=currentKey)=>{
       currentKey=key;
       const open=new Set([tab].flat());
       const mounts={minimap:"miniMap",search:'searchPanel',map:'map',experiences:'experiences',area:'areaSearch',folders:'inventory'};
       const visible=['travelControls','tabs',...[...open].map(name=>mounts[name])];
       document.querySelectorAll('body>div').forEach(d=>{d.hidden=!visible.includes(d.id);});
       ctl.update(open,key,data);
     };
     window.openTool=key=>window.toolOpened=key;
     Object.defineProperty(navigator,"clipboard",{value:{writeText:async v=>{window.copiedLocation=v;}}});
     document.addEventListener('cypher-build-pick',e=>window.areaPick=e.detail);
     document.addEventListener('cypher-show-map',()=>showTool('map'));
     document.addEventListener('cypher-waypoint',e=>window.waypoint=e.detail);
     showTool('search');
    }""")
    page.wait_for_selector("#dirModerate:enabled")
    assert page.is_disabled("#dirAdult") and page.is_checked("#dirGeneral")
    page.check("#dirModerate")
    page.select_option("#dirCategory", "11")
    page.fill("#findDirectory input", "Demo")
    page.click("#findDirectory button")
    page.click("#dirList [role=button]")
    page.wait_for_selector("#dirDetails:has-text('Demo parcel')")
    assert page.locator("#dirDetails dd").all_text_contents() == [
        "General",
        "512 m²",
        "256 m²",
        "L$1024",
        "L$2.00",
        "130",
    ]
    assert page.evaluate(
        "lastDirectory.input.category===11 && lastDirectory.input.moderate && !lastDirectory.input.adult"
    )
    page.click("#dirDetails button:has-text('Add waypoint')")
    assert page.evaluate("waypoint.region") == "Demo"
    page.click("#dirList button")
    page.wait_for_selector("#regionMap")
    page.emulate_media(reduced_motion="reduce")
    page.evaluate("""()=>{
      window.testCoverage=true;
      window.stitched=(d)=>{
        const c=document.querySelector("#regionMap"), ctx=c.getContext("2d");
        const rgb=dx=>ctx.getImageData(c.width/2+dx,c.height/2+30,1,1).data;
        return rgb(-d)[1]>180 && rgb(0)[0]>180 && rgb(d)[2]>180;
      };
    }""")
    page.click("#mapIn")
    page.wait_for_function("stitched(153)")
    # Level 2 is deliberately missing. Zooming back out still shows the
    # level-1 children, in order, at the new scale.
    page.click("#mapOut")
    page.wait_for_function("stitched(90)")
    page.evaluate("window.testCoverage=false")
    page.emulate_media(reduced_motion="no-preference")
    page.click("#mapPath")
    assert page.evaluate("JSON.stringify(waypoint.position)") == "[25,35,86]"
    page.locator("#regionMap").click(button="right", position={"x": 197, "y": 305})
    page.wait_for_selector(".mapContext button:text-is('Track location')")
    page.click(".mapContext button:text-is('Track location')")
    assert page.locator(".mapContext").is_hidden()
    page.locator("#regionMap").click(button="right", position={"x": 197, "y": 305})
    page.click(".mapContext button:text-is('Stop tracking')")
    assert page.locator("#mapGo").is_hidden()
    page.click("#mapLegend summary")
    assert page.evaluate("document.body.scrollWidth<=innerWidth")
    assert page.locator("#mapLegend [name=adult]").is_disabled()
    assert page.locator("#mapLegend [name=mature]").is_enabled()
    page.check("#mapLegend [name=coords]")
    page.check("#mapLegend [name=history]")
    page.check("#mapLegend [name=parcels]")
    page.check("#mapLegend [name=collision]")
    page.evaluate(
        """localStorage.setItem("cypher-locations-demo",JSON.stringify([{name:"My local marker",position:[33,55,66],grid:[1000,1000]}]))"""
    )
    page.click("#mapHere")
    page.click("#savedLocations summary")
    local = page.locator("#savedPlaces button:has-text('My local marker')")
    local.press("Shift+F10")
    assert not page.locator(".mapContext button:text-is('Copy SLURL')").count()
    page.click(".mapContext button:text-is('Copy position')")
    page.wait_for_function("window.copiedLocation==='<33, 55, 66>'")
    page.click("#mapDrawerTabs button[value=favorites]")
    garden = page.locator("#mapEntries button:has-text('Garden')")
    garden.wait_for()
    page.press("#mapFilter", "ArrowDown")
    assert page.evaluate("document.activeElement.innerText.includes('Garden')")
    page.keyboard.press("End")
    assert page.evaluate("document.activeElement.innerText.includes('Deck')")
    page.keyboard.press("Home")
    page.keyboard.press("Shift+F10")
    page.keyboard.press("End")
    assert page.evaluate("document.activeElement.innerText==='Show in Inventory'")
    page.keyboard.press("Escape")
    assert page.evaluate("document.activeElement.innerText.includes('Garden')")
    page.keyboard.press("Control+c")
    page.wait_for_function("window.copiedLocation?.includes('Demo/25/35/86')")
    garden.click(button="right")
    page.click(".mapContext button:text-is('Add waypoint')")
    page.wait_for_function("waypoint.label==='Garden'&&waypoint.position[2]===86")
    assert not page.evaluate("actions.some(a=>a.op==='places'&&a.args.enabled)")
    page.click("#savedLocations summary")
    page.evaluate("window.waitGarden=true")
    garden.press("Control+c")
    page.wait_for_function("typeof releaseGarden==='function'")
    page.locator("#mapEntries button:has-text('Deck')").press("Shift+F10")
    page.click(".mapContext button:text-is('Copy position')")
    page.wait_for_function("window.copiedLocation==='<25, 35, 86>'")
    page.evaluate("releaseGarden();window.releaseGarden=null")
    assert page.evaluate("window.copiedLocation==='<25, 35, 86>'")
    assert "Resolving" not in page.inner_text("#mapMessage")
    garden.press("Control+c")
    page.wait_for_function("typeof releaseGarden==='function'")
    page.click("#mapDrawerTabs button[value=landmarks]")
    page.evaluate("window.copiedLocation='';releaseGarden();window.waitGarden=false")
    page.wait_for_selector("#mapEntries button:has-text('Favorite landmark')")
    assert page.evaluate("window.copiedLocation===''")
    page.wait_for_selector("#mapEntries button:has-text('Favorite landmark')")
    page.click("#mapDrawerTabs button[value=history]")
    page.wait_for_selector("#mapEntries button:has-text('Previous trip')")
    page.click("#mapDrawerTabs button[value=friends]")
    page.click("#mapEntries button:has-text('Resident A')")
    page.wait_for_selector("#regionSelection:has-text('Resident A')")
    assert page.input_value("#mapGo [name=x]") == "157"
    page.evaluate("window.radarX=163")
    page.wait_for_function("document.querySelector('#mapGo [name=x]').value==='163'")
    assert page.evaluate("actions.some(a=>a.op==='places'&&a.args.input?.parcels)")
    page.evaluate("window.trackingGone=true")
    page.wait_for_selector("#mapGo", state="hidden")
    page.evaluate("window.radarX=157;window.trackingGone=false")
    page.fill("#mapSearch input", "Resident")
    page.wait_for_selector("#mapSuggestions button:has-text('Resident A')")
    page.fill("#mapSearch input", "Favorite")
    page.wait_for_selector("#mapSuggestions button:has-text('Previous trip')")
    page.click("#mapSuggestions button:has-text('Favorite landmark')")
    assert page.input_value("#mapGo [name=z]") == "86"
    page.fill("#mapSearch input", "https://maps.secondlife.com/secondlife/Demo/9/20/35")
    page.click("#mapSearch button")
    page.click("#regionResults button")
    page.click("#mapPath")
    assert page.evaluate("JSON.stringify(waypoint.position)") == "[9,20,35]"
    page.evaluate("showTool('area')")
    page.click("#areaColumns [value=name]")
    assert page.locator("#areaList .ctlResult").first.inner_text().startswith("Display")
    page.click("#areaMore")
    page.select_option('#areaKinds [name="mine"]', "yes")
    page.select_option('#areaKinds [name="click"]', "1")
    assert page.locator("#areaList .ctlResult").count() == 1
    page.select_option('#areaKinds [name="sale"]', "no")
    assert page.locator("#areaList .ctlResult").count() == 0
    page.click("#areaClear")
    assert page.locator("#areaList .ctlResult").count() == 2
    page.fill("#areaMaxPrice", "9")
    assert page.locator("#areaList .ctlResult").count() == 0
    page.fill("#areaMaxPrice", "10")
    assert page.locator("#areaList .ctlResult").count() == 1
    page.fill("#areaLow", "4")
    assert page.locator("#areaList .ctlResult").count() == 0
    page.click("#areaClear")
    page.fill("#areaDescription", "Seat")
    assert page.locator("#areaList .ctlResult").count() == 1
    page.click("#areaList .ctlResult", button="right")
    page.click("#areaContext button:text-is('Zoom')")
    assert page.evaluate("areaZoom") == "private-object"
    page.click("#areaList button[aria-label='Object actions']")
    page.click("#areaContext button:text-is('Edit…')")
    assert page.evaluate("areaPick.tab") == "transform"
    page.press("#areaList .ctlResult", "Shift+F10")
    page.wait_for_selector("#areaContext")
    page.keyboard.press("Escape")
    assert page.is_hidden("#areaContext")
    page.click("#areaList button:text-is('Inspect')")
    assert page.evaluate("window.toolOpened") == "build"
    assert page.evaluate("window.areaPick") == {
        "area": "private-object",
        "tab": "general",
    }
    page.click("#areaList button:text-is('Map')")
    page.click("#mapPath")
    assert page.evaluate("JSON.stringify(waypoint.position)") == "[1,2,3]"
    page.evaluate("showTool('experiences')")
    page.wait_for_selector("#expList .ctlResult")
    page.click('#travelControls button:has-text("Stand")')
    assert page.evaluate("actions.some(a=>a.op==='stand')")
    page.evaluate("showTool(['map','minimap'])")
    page.wait_for_selector("#miniRadar[aria-label*='3 nearby']")
    page.hover("#miniMap")
    page.click("#miniIn")
    assert page.input_value("#miniZoom") == ""
    # East-facing streamed camera offset from avatar, with tan(hfov/2)=0.5.
    # Record just the cone sector, excluding full-circle radar marks.
    page.evaluate("""()=>{
      const ctx=document.getElementById("miniRadar").getContext("2d");
      const arc=ctx.arc.bind(ctx);
      ctx.arc=(x,y,r,a,b,...args)=>{
        if (b-a<Math.PI) window.cone=[x,y,r,(a+b)/2,(b-a)/2];
        arc(x,y,r,a,b,...args);
      };
      const world=document.getElementById("regionMap").getContext("2d"), tip=world.moveTo.bind(world);
      world.moveTo=(x,y)=>{
        if(x===9&&y===0){
          const t=world.getTransform();
          window.selfArrow=Math.atan2(t.b,t.a);
        }
        tip(x,y);
      };
      const rays=[[136,132,55],[1,0,0],[0,-0.5,0],[0,0,0.3]];
      monitor.mapView=()=>rays;
      monitor.heading=()=>Math.PI/2;
      showTool(["map","minimap"]);
    }""")
    page.wait_for_function("Math.abs(window.selfArrow)<0.001")
    page.wait_for_function(
        "window.cone?.[0]===114 && cone[1]===97 && cone[2]===60 && "
        "Math.abs(cone[3])<1e-6 && Math.abs(cone[4]-Math.atan(.5))<1e-6"
    )
    page.evaluate("window.cameraAway=true")
    page.wait_for_function("Math.abs(cone[0]-108)<0.01 && Math.abs(cone[1]-100)<0.01")
    page.evaluate("window.cameraAway=false")
    page.wait_for_function("cone[0]===114 && cone[1]===97")
    page.click("#miniNorth")
    assert page.get_attribute("#miniNorth", "aria-pressed") == "false"
    page.wait_for_function(
        "cone[0]===105 && cone[1]===94 && Math.abs(cone[3]+Math.PI/2)<1e-6"
    )
    page.locator("#miniRadar").hover(position={"x": 118, "y": 78})
    page.wait_for_selector("#miniHint:has-text('Resident A')")
    page.locator("#miniRadar").click(button="right", position={"x": 118, "y": 78})
    assert "View profile" in page.inner_text("#miniTarget")
    assert "Track resident" in page.inner_text("#miniTarget")
    radar = page.locator("#miniRadar")
    crew = page.get_by_label("Residents under pointer")
    assert page.locator("#miniContext").evaluate("""e=>{
      const r=e.getBoundingClientRect();
      return r.top>=0 && r.bottom<=innerHeight && r.left>=0 && r.right<=innerWidth &&
        r.height>document.querySelector("#miniRadar").clientHeight;
    }""")
    assert crew.locator("option").all_text_contents() == ["Resident A", "Resident B"]
    crew.select_option(label="Resident B")
    page.click("#miniTarget button:text-is('Zoom in')")
    page.wait_for_function("lastNotice?.includes('outside camera range')")
    assert not page.evaluate("actions.some(a=>a.op==='social'&&a.args.action==='zoom')")
    radar.hover(position={"x": 122, "y": 85})
    page.wait_for_selector("#miniHint:has-text('Altitude unknown')")
    radar.hover(position={"x": 118, "y": 78})
    page.wait_for_selector("#miniHint:has-text('25 m below')")
    radar.click(button="right", position={"x": 118, "y": 78})
    page.click("#miniTarget button:text-is('Zoom in')")
    page.wait_for_function(
        "actions.some(a=>a.op==='social'&&a.args.action==='zoom'&&a.args.target==='a'&&a.args.changes?.handle==='fresh-resident')"
    )
    radar.press("Shift+F10")
    assert page.input_value("#miniOrientation") == "camera"
    page.select_option("#miniOrientation", "north")
    assert page.get_attribute("#miniNorth", "aria-pressed") == "true"
    page.select_option("#miniOrientation", "camera")
    assert page.input_value("#miniClick") == "teleport"
    page.select_option("#miniClick", "map")
    page.check("#miniLock")
    assert page.locator("#miniZoom").is_disabled()
    page.uncheck("#miniLock")
    page.check("#miniSale")
    page.select_option("#miniZoom", "256")
    page.uncheck("#miniCenter")
    page.click("#miniReset")
    assert page.inner_text("#miniScale") == "20 m"
    radar.press("ArrowRight")
    page.wait_for_function("cone[0]===72")
    radar.press("Home")
    page.wait_for_function("cone[0]===104&&cone[1]===92")
    # Pinch around the avatar at the midpoint, and then return to 256 px.
    radar.scroll_into_view_if_needed()
    rect = radar.bounding_box()
    touch = page.context.new_cdp_session(page)

    def pinch(event, radius):
        points = (
            [
                {"x": rect["x"] + 108 + dx, "y": rect["y"] + 100, "id": i + 1}
                for i, dx in enumerate([-radius, radius])
            ]
            if radius
            else []
        )
        touch.send("Input.dispatchTouchEvent", {"type": event, "touchPoints": points})

    pinch("touchStart", 20)
    pinch("touchMove", 40)
    pinch("touchEnd", 0)
    touch.detach()
    # Wait out the post-pinch double-click guard before the intentional
    # map double click below. The pinch itself must not navigate.
    end = page.evaluate("performance.now()")
    page.wait_for_function("Math.abs(cone[2]-160)<1")
    page.wait_for_function("end=>performance.now()>=end+500", arg=end)
    assert not page.evaluate("actions.some(a=>a.op==='teleport')")
    page.click("#miniOptions")
    page.select_option("#miniZoom", "256")
    page.click("#miniReset")
    page.wait_for_function("cone[0]===104&&cone[1]===92")
    radar.hover(position={"x": 108, "y": 100})
    page.mouse.down()
    radar.hover(position={"x": 120, "y": 108})
    page.mouse.up()
    radar.dblclick(position={"x": 120, "y": 88})
    page.wait_for_selector("#mapGo")
    assert page.input_value("#mapGo [name=x]") == "148"
    assert page.input_value("#mapGo [name=y]") == "128"
    assert page.input_value("#mapGo [name=z]") == "23"
    # Closing the floater must stop all frame-based camera sampling.
    assert page.evaluate("""async()=>{
      let calls=0;
      monitor.heading=()=>{calls++;return 0};
      await new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done)));
      return calls===0;
    }""")
    page.evaluate(
        "monitor.heading=()=>null; monitor.mapView=()=>null; showTool(['map','minimap'])"
    )
    page.wait_for_selector("#miniNorth:disabled")
    options = page.locator("#miniOptions")
    popup = page.locator("#miniContext")
    options.press("Enter")
    assert page.evaluate("document.activeElement.id==='miniZoom'")
    page.keyboard.press("Escape")
    assert popup.is_hidden() and page.evaluate(
        "document.activeElement.id==='miniOptions'"
    )
    radar.press("Shift+F10")
    assert popup.is_visible() and page.evaluate(
        "document.activeElement.closest('#miniContext')!==null"
    )
    page.keyboard.press("Escape")
    assert popup.is_hidden() and page.evaluate(
        "document.activeElement.id==='miniRadar'"
    )
    original = page.locator("#miniMap").get_attribute("style") or ""
    # Keep the popup open through reflow, including tablet and high UI scale.
    options.press("Enter")
    for width, height, zoom, edge in [
        (820, 660, 1.25, "right"),
        (290, 250, 2.25, "left"),
        (230, 450, 1.75, "right"),
    ]:
        page.set_viewport_size({"width": width, "height": height})
        page.locator("#miniMap").evaluate(
            """(m,[edge,zoom])=>{
            Object.assign(m.style,{position:'fixed',inset:'auto',bottom:'0',width:'162px',height:'162px',zoom});
            m.style[edge]='0';
        }""",
            [edge, zoom],
        )
        page.wait_for_function("""()=>{
          const m=document.getElementById('miniContext');
          const r=m.getBoundingClientRect();
          return !m.hidden && r.width>0 && r.left>=0 && r.right<=innerWidth && r.top>=0 && r.bottom<=innerHeight && m.scrollWidth<=m.clientWidth+1
        }""")
        page.focus("#miniOpen")
        page.wait_for_function("""()=>{
          const r=document.getElementById('miniOpen').getBoundingClientRect();
          return r.top>=0 && r.bottom<=innerHeight;
        }""")
        page.focus("#miniZoom")
    page.keyboard.press("Escape")
    assert popup.is_hidden() and page.evaluate(
        "document.activeElement.id==='miniOptions'"
    )
    page.locator("#miniMap").evaluate("(m,x)=>m.style.cssText=x", original)
    page.set_viewport_size({"width": 390, "height": 870})
    page.hover("#miniMap")
    page.click("#miniWorld")
    page.wait_for_selector("#mapGo")
    page.evaluate("showTool(['folders','map','area','search','experiences'])")
    page.click("#expTabs [value=owned]")
    page.wait_for_function(
        "actions.some(a=>a.op==='experiences' && a.args.category==='owned')"
    )
    page.wait_for_selector("#areaList .ctlResult")
    page.click("#areaDistances button:enabled")
    assert page.inner_text("#areaRange").startswith("10–32 m")
    # A single action reaches the whole globe. The centre is the northern
    # hemisphere of the synthetic continent. Real tiles never leave the mock.
    page.emulate_media(reduced_motion="reduce")
    page.click("#mapGlobe")
    page.wait_for_selector('#map[data-projection="globe"]')
    page.wait_for_function("tiles.some(t=>t.level===8)")
    page.wait_for_function("""()=>{
      const c=document.getElementById("regionMap"),ctx=c.getContext("2d");
      const pixel=ctx.getImageData(c.width/2+7,c.height/2+7,1,1).data;
      return pixel[0]>65&&pixel[1]>92;
    }""")
    assert page.evaluate(
        "tiles.every(({x,y,level})=>x%2**(level-1)===0&&y%2**(level-1)===0)"
    )
    # Drag on the globe. The point that was under the centre moves with it.
    c = page.locator("#regionMap")
    c.scroll_into_view_if_needed()
    bounds = c.bounding_box()
    x, y = bounds["x"] + 195, bounds["y"] + 300
    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(x + 18, y, steps=3)
    page.mouse.up()
    page.click("#regionMap", position={"x": 195, "y": 300})
    page.wait_for_function("actions.some(a=>a.op==='map' && a.args.center?.[0]<990)")
    assert not page.is_visible("#mapGo")
    page.click("#regionMap", position={"x": 2, "y": 170})
    assert not page.is_visible("#mapGo")
    page.click("#mapHere")
    page.wait_for_selector('#map[data-projection="local"]')
    # Full map follows a resized floater, keeping hit testing in logical coordinates.
    page.set_viewport_size({"width": 1040, "height": 880})
    page.wait_for_function(
        "document.querySelector('#regionMap').width===1040*devicePixelRatio"
    )
    page.click("#mapGlobe")
    page.wait_for_selector('#map[data-projection="globe"]')
    page.wait_for_function(
        "document.getElementById('regionMap').width===1040*devicePixelRatio"
    )
    page.mouse.move(520, 385)
    page.locator("#regionMap").dispatch_event(
        "wheel", {"deltaY": -2100, "clientX": 520, "clientY": 350}
    )
    page.wait_for_selector('#map[data-projection="local"]')
    page.click("#mapHere")
    page.wait_for_selector("#pointDistance:has-text('You are here')")
    assert page.is_disabled("#mapTeleport")
    page.click("#regionMap", position={"x": 520, "y": 300})
    assert (
        page.input_value("#mapGo [name=x]") == "128"
        and page.input_value("#mapGo [name=y]") == "128"
    )
    page.wait_for_selector("#invList button")
    page.evaluate("document.dispatchEvent(new Event('cypher-inventory-read'))")
    assert page.evaluate(
        "invPrefs.profile==='demo' && invPrefs.foldersByName && !invPrefs.hoverTips"
    )
    page.evaluate("invApply({reverse:true,hoverTips:true})")
    page.wait_for_selector("#invList button[title]")
    assert page.locator("#invList .invName").first.inner_text() == "Objects"
    page.click("#invSort")
    page.click("#invFoldersByName")
    page.wait_for_selector("#invList button")
    assert page.locator("#invList .invName").first.inner_text() == "Textures"
    assert page.evaluate("invPrefs.reverse && !invPrefs.foldersByName")
    page.evaluate("invApply({reverse:false,hoverTips:false,foldersByName:true})")
    page.wait_for_selector("#invList button:not([title])")
    # Tabs keep their own path, search and history, never a stale grant.
    page.click("#invList button:has-text('Objects')", button="right")
    page.click("#invActions button:text-is('Open in new tab')")
    tabs = page.locator("#invStrip .invTab")
    assert tabs.count() == 2 and page.is_visible("#invList button:has-text('Objects')")
    rootTab = page.locator("#invStrip button:text-is('My Inventory')")
    objects = page.locator("#invStrip button:text-is('Objects')")
    objects.drag_to(rootTab, target_position={"x": 3, "y": 8})
    assert tabs.first.inner_text().strip() == "Objects"
    assert rootTab.get_attribute("aria-pressed") == "true"
    objects.press("Shift+F10")
    page.click("#invActions button:text-is('Move tab right')")
    assert tabs.first.inner_text().strip() == "My Inventory"
    objects.click()
    page.wait_for_selector("#invList .ctlItem:has-text('Sample')")
    page.fill("#invSearch", "Sample")
    page.wait_for_function("document.querySelectorAll('#invList .ctlItem').length===1")
    page.click("#invList .ctlItem:has-text('Sample')")
    page.click("#invStrip button:text-is('My Inventory')")
    page.wait_for_selector("#invList .ctlItem:has-text('Objects')")
    assert page.input_value("#invSearch") == ""
    page.click("#invStrip button:text-is('Objects')")
    page.wait_for_selector("#invList .ctlItem:has-text('Sample')")
    assert page.input_value("#invSearch") == "Sample"
    assert page.locator("#invList .chosen:has-text('Sample')").count() == 1
    page.click("#invPath button:text-is('Objects')", button="right")
    page.click("#invActions button:text-is('Edit path')")
    assert page.input_value("#invPathEdit") == "~/Objects"
    page.fill("#invPathEdit", "~/Unknown")
    page.press("#invPathEdit", "Enter")
    assert "No matching" in page.inner_text("#invPathOptions")
    page.fill("#invPathEdit", "~/")
    page.press("#invPathEdit", "Enter")
    page.wait_for_selector("#invList .ctlItem:has-text('Objects')")
    page.click("#invBack")
    page.wait_for_selector("#invList .ctlItem:has-text('Sample')")
    page.click("#invStrip button[aria-label='Close tab Objects']")
    assert tabs.count() == 1 and page.is_visible("#invStrip")
    page.wait_for_selector("#invList .ctlItem:has-text('Objects')")
    assert page.is_disabled("#invBack") and page.is_disabled("#invForward")
    page.evaluate("""()=>{
        window.cypherInventoryAction=e=>({F6:"new-tab",F7:"close-tab",F8:"search",F9:"invert-selection"})[e.key]||"";
    }""")
    inv_entry = page.locator("#invList button:has-text('Objects')")
    inv_entry.press("F6")
    page.wait_for_selector("#invStrip")
    inv_entry.press("Control+a")
    assert not page.locator("#invList .chosen").count()
    inv_entry.press("F9")
    assert page.locator("#invList .chosen").count() == 2
    inv_entry.press("F8")
    assert page.evaluate("document.activeElement.id==='invSearch'")
    page.press("#invSearch", "F7")
    assert page.is_visible("#invStrip")
    inv_entry.press("F7")
    assert tabs.count() == 1
    page.click("#invNewTab")
    assert tabs.count() == 2
    page.click("#invStrip .invTab button[aria-pressed=false]", button="right")
    page.click("#invActions button:text-is('Duplicate tab')")
    assert tabs.count() == 3
    page.click("#invStrip .invTab button[aria-pressed=true]", button="right")
    page.click("#invActions button:text-is('Close other tabs')")
    assert tabs.count() == 1
    page.evaluate("delete window.cypherInventoryAction")
    page.wait_for_selector("#invList .ctlItem:has-text('Objects')")
    # Edits consume a grant from the displayed snapshot. Only authoritative
    # readback changes the displayed name. Never replay the write while waiting.
    page.click("#invList button:has-text('Objects')")
    assert not page.is_visible("#invRename")
    page.click("#invCreate")
    page.fill("#invEditName", "bad|name")
    assert page.is_disabled("#invEditSubmit")
    page.keyboard.press("Escape")
    assert page.is_hidden("#invEdit") and page.evaluate("!writes.length")
    page.click("#invCreate")
    page.fill("#invEditName", "Album")
    page.evaluate("window.blockReceipt=true")
    page.keyboard.press("Enter")
    page.wait_for_function("typeof window.deliverReceipt==='function'")
    assert page.is_disabled("#invEditSubmit")
    assert "Album" not in page.inner_text("#invList")
    assert page.evaluate("writes") == [
        {"action": "new_folder", "token": "create-in-root", "name": "Album"}
    ]
    page.evaluate("blockReceipt=false;deliverReceipt()")
    page.wait_for_selector("#invList .ctlItem:has-text('Album')")
    assert page.evaluate("lastNotice==='Created folder Album'")
    page.click("#invList .ctlItem:has-text('Album')", button="right")
    page.click("#invActions button:has-text('Rename')")
    assert page.input_value("#invEditName") == "Album"
    page.fill("#invEditName", "Archive")
    page.click("#invEditSubmit")
    page.wait_for_selector("#invList .ctlItem:has-text('Archive')")
    assert page.evaluate("writes[1].token==='folder-edit'")
    page.evaluate("window.newFolder=null")
    page.click("#invRefresh")
    page.wait_for_selector("#invList .ctlItem:has-text('Textures')")
    page.click("#invList button:has-text('Objects')")
    assert page.is_visible("#invOpen") and page.locator("#invList .chosen").count() == 1
    page.click("#invOpen")
    page.wait_for_selector("#invList .ctlItem:has-text('<Demo>')")
    assert not page.is_visible("#invCreate")
    page.press("#invList .ctlItem:has-text('Sample')", "F2")
    assert page.input_value("#invEditName") == "Sample"
    page.fill("#invEditName", "Sketch")
    page.evaluate("window.rejectEdit=true")
    page.click("#invEditSubmit")
    page.wait_for_function("window.lastNotice.includes('not confirmed')")
    page.wait_for_selector("#invList .ctlItem:has-text('Sample')")
    assert not page.locator("#invList .ctlItem:has-text('Sketch')").count()
    assert page.evaluate("writes.length===3 && writes[2].token==='item-edit'")
    page.evaluate("window.rejectEdit=false")
    page.press("#invList .ctlItem:has-text('Sample')", "F2")
    page.fill("#invEditName", "Sketch")
    page.keyboard.press("Enter")
    page.wait_for_selector("#invList .ctlItem:has-text('Sketch')")
    assert page.evaluate("writes.length===4 && lastNotice==='Renamed to Sketch'")
    page.evaluate("window.sampleName=null")
    page.click("#invRefresh")
    page.wait_for_selector("#invList .ctlItem:has-text('Sample')")
    assert page.locator("#invTree button:has-text('Textures')").count() == 1
    page.click("#invTree .invArrow[aria-expanded=true]:enabled")
    assert not page.locator("#invTree button:has-text('Textures')").count()
    page.click("#invTree .invArrow[aria-expanded=false]:enabled")
    root = page.locator("#invTree button:last-child:has-text('My Inventory')")
    root.press("ArrowRight")
    assert page.evaluate("document.activeElement.innerText==='Objects'")
    page.keyboard.press("ArrowLeft")
    assert page.evaluate("document.activeElement.innerText==='My Inventory'")
    page.keyboard.press("End")
    assert page.evaluate("document.activeElement.innerText==='Textures'")
    page.keyboard.press("Shift+F10")
    page.wait_for_selector("#invActions button:text-is('Open in new tab')")
    page.keyboard.press("Escape")
    page.focus("#invGrip")
    page.keyboard.press("ArrowRight")
    assert page.get_attribute("#invGrip", "aria-valuenow") == "204"
    page.click("#invList .ctlItem:has-text('<Demo>')")
    page.keyboard.press("Shift+ArrowDown")
    assert page.locator("#invList .chosen").count() == 2
    assert "2 selected" in page.inner_text("#invDetails")
    page.keyboard.press("Control+a")
    assert page.locator("#invList .chosen").count() == 2
    page.keyboard.press("Control+Shift+a")
    assert not page.locator("#invList .chosen").count()
    page.click("#invSelect")
    page.click("#invList .ctlItem:has-text('<Demo>')")
    page.click("#invList .ctlItem:has-text('Sample')")
    assert page.locator("#invList .chosen").count() == 2
    page.click("#invCompare")
    page.wait_for_selector("#window-itemProperties")
    assert "Synthetic entry" in page.inner_text("#invProperties")
    assert not page.locator("#invProperties demo").count()
    page.get_by_label("Next item", exact=True).click()
    assert "A <demo> description" in page.inner_text("#invProperties")
    page.get_by_label("Previous item", exact=True).click()
    assert "Synthetic entry" in page.inner_text("#invProperties")
    page.click("#window-itemProperties [data-float=close]")
    page.click("#invInvert")
    assert page.locator("#invCompare").is_disabled()
    page.click("#invAll")
    page.click("#invSelectDone")
    page.click("#invList .ctlItem:has-text('Sample')", button="right")
    page.click("#invActions button:has-text('Details')")
    page.click("#invList .ctlItem:has-text('Sample')")
    assert "Acquired" in page.inner_text("#invDetails")
    sample = page.locator("#invList .ctlItem:has-text('Sample')")
    sample.click(button="right")
    page.click("#invActions button:has-text('Properties')")
    page.wait_for_selector("#window-itemProperties")
    assert "A <demo> description" in page.inner_text("#invProperties")
    assert not page.locator("#invProperties demo").count()
    assert "Copy · L$45" in page.inner_text("#invProperties")
    assert page.is_checked('#invProperties [aria-label="Owner copy"]')
    assert not page.is_checked('#invProperties [aria-label="Owner transfer"]')
    assert page.is_checked('#invProperties [aria-label="Next owner transfer"]')
    assert page.locator("#invProperties input:disabled").count() == 12
    page.click("#window-itemProperties [data-float=close]")
    sample.press("Alt+Enter")
    page.wait_for_selector("#window-itemProperties")
    page.click("#window-itemProperties [data-float=close]")
    page.click("#invFilter")
    page.evaluate("window.sampleName='Moon Coat v1.4'")
    page.select_option("#invField", "both")
    page.fill("#invSearch", "moon + demo")
    page.wait_for_selector("#invList .ctlItem:has-text('Moon Coat')")
    page.wait_for_function("document.querySelectorAll('#invList .ctlItem').length===1")
    page.fill("#invSearch", '"oat"')
    page.wait_for_selector("#invList .ctlEmpty")
    page.fill("#invSearch", '"Coat"')
    page.wait_for_selector("#invList .ctlItem:has-text('Moon Coat')")
    page.select_option("#invMatch", "pattern")
    page.fill("#invSearch", "Moon*?.4")
    page.wait_for_selector("#invList .ctlItem:has-text('Moon Coat')")
    page.fill("#invSearch", "Moon.+")
    page.wait_for_selector("#invList .ctlEmpty")
    page.select_option("#invMatch", "version")
    page.fill("#invSearch", "")
    page.wait_for_selector("#invList .ctlItem:has-text('Moon Coat')")
    assert page.locator("#invList .ctlItem").count() == 1
    page.evaluate("window.sampleName='Moon Coatv2'")
    page.fill("#invSearch", "coat")
    page.wait_for_selector("#invList .ctlEmpty")
    page.evaluate("window.sampleName='Moon Coat v1.4'")
    page.select_option("#invMatch", "number")
    page.wait_for_selector("#invList .ctlItem:has-text('Moon Coat')")
    page.select_option("#invMatch", "similar")
    page.fill("#invSearch", "Moon Coat v2")
    page.wait_for_selector("#invList .ctlItem:has-text('Moon Coat')")
    page.evaluate("window.sampleName=null")
    page.select_option("#invMatch", "contains")
    page.select_option("#invField", "description")
    page.fill("#invSearch", "second page")
    page.wait_for_selector("#invList .ctlItem:has-text('Zebra')")
    assert page.locator("#invList .ctlItem").count() == 1
    page.click("#invClear")
    page.click("#invFilter")
    page.wait_for_selector("#invList .ctlItem:has-text('Sample')")
    assert page.is_visible("#invColumns [value=created_at]")
    assert page.is_visible("#invList .ctlItem:has-text('Sample') small")
    assert page.inner_text("#invList .ctlItem:has-text('<Demo>') time") == ""
    page.focus("#invList .ctlItem:has-text('<Demo>')")
    page.keyboard.press("s")
    assert "Sample" in page.inner_text("#invList .chosen")
    page.focus("#invList .ctlItem:has-text('<Demo>')")
    page.keyboard.press("End")
    assert "Sample" in page.inner_text("#invList .chosen")
    page.click("#invFavorite")
    page.wait_for_selector("#invList .ctlItem:has-text('Zebra')")
    assert page.locator("#invList .ctlItem").count() == 1
    page.evaluate("invApply({showFavorites:false})")
    assert not page.is_visible("#invFavorite")
    page.wait_for_selector("#invList .ctlItem:has-text('Sample')")
    page.evaluate("invApply({showFavorites:true})")
    assert page.get_attribute("#invFavorite", "aria-pressed") == "false"
    page.click("#invSort")
    page.click("#invSorts [value=created_at]")
    page.wait_for_selector("#invList .ctlItem:has-text('Zebra')")
    assert page.locator("#invList .ctlItem").first.inner_text().startswith("Zebra")
    page.click("#invFilter")
    page.select_option("#invAge", "7")
    page.wait_for_function("document.querySelectorAll('#invList .ctlItem').length===1")
    page.click("#invFilter")
    page.click("#invChips button")
    page.wait_for_function("document.querySelectorAll('#invList .ctlItem').length===2")
    page.click("#invSort")
    page.click("#invSorts [value=name]")
    page.wait_for_selector("#invList .ctlItem:has-text('Sample')")
    page.click("#invBack")
    page.wait_for_selector("#invList button")
    assert "Objects" in page.inner_text("#invList .chosen")
    page.click("#invForward")
    page.wait_for_selector("#invList .ctlItem:has-text('<Demo>')")
    page.click("#invView")
    page.click("#invViews [value=gallery]")
    page.wait_for_selector("#invList.gallery")
    page.click("#invPin")
    page.click("#invSort")
    page.click("#invReverse")
    page.wait_for_selector("#invList .ctlItem:has-text('Zebra')")
    assert page.locator("#invList .ctlItem").first.inner_text().startswith("Zebra")
    page.click("#invFilter")
    page.select_option("#invType", "Notecard")
    page.wait_for_selector("#invList .ctlItem:has-text('Zebra')")
    assert page.locator("#invList .ctlItem").count() == 1
    page.click("#invClear")
    page.wait_for_selector("#invList .ctlItem:has-text('Zebra')")
    page.fill("#invSearch", "<Demo>")
    page.wait_for_selector("#invList .ctlItem:has-text('<Demo>')")
    page.click("#invList .ctlItem:has-text('<Demo>')")
    page.wait_for_selector("#invDetails:has-text('<Demo>')")
    assert not page.locator("#invDetails demo").count()
    page.click("#invView")
    page.click("#invViews [value=compact]")
    page.wait_for_selector("#invList.compact")
    page.click("#invParent")
    page.wait_for_selector("#invList button")
    assert page.locator("#invList .invName").first.inner_text() == "Objects"
    page.click("#dirTypes [value=land]")
    page.click("#findDirectory button")
    page.wait_for_selector("#dirList .ctlResult:has-text('North')")
    page.select_option("#dirSort", "price")
    assert page.locator("#dirList .ctlResult").first.inner_text().startswith("South")
    page.fill("#dirMinArea", "1024")
    assert page.locator("#dirList .ctlResult").count() == 1
    page.select_option("#dirLandKind", "3")
    page.click("#findDirectory button")
    assert page.evaluate(
        "lastDirectory.input.kind===3 && lastDirectory.input.minArea===1024 && lastDirectory.input.order==='price'"
    )
    page.click("#dirTypes [value=events]")
    page.select_option("#dirDay", "0")
    page.select_option("#dirCategory", "30")
    page.click("#findDirectory button")
    assert page.evaluate(
        "lastDirectory.input.day===0 && lastDirectory.input.category===30"
    )
    page.select_option("#dirSort", "starts")
    assert "Earlier demo" in page.locator("#dirList .ctlResult").first.inner_text()
    assert "Moderate" in page.locator("#dirList .ctlResult").first.inner_text()
    page.locator("#findDirectory input").press("ArrowDown")
    page.wait_for_selector("#dirDetails:has-text('Festival')")
    assert "Ends " in page.inner_text("#dirDetails") and "L$20" in page.inner_text(
        "#dirDetails"
    )
    page.click("#dirTypes [value=classifieds]")
    assert page.inner_text("#dirCategory option[value='75']") == "Grid category"
    page.fill("#findDirectory input", "example")
    page.click("#findDirectory button")
    page.wait_for_selector("#dirList .ctlResult:has-text('Small')")
    page.select_option("#dirSort", "price")
    assert page.locator("#dirList .ctlResult").first.inner_text().startswith("Small")
    page.locator("#dirList [role=button]").first.click()
    page.wait_for_selector("#dirDetails dd:has-text('Grid category')")
    assert (
        "<img src=x>" in page.inner_text("#dirDetails")
        and not page.locator("#dirDetails img").count()
    )
    page.click("#dirTypes [value=groups]")
    page.select_option("#dirMaturity", "21")
    page.fill("#findDirectory input", "group")
    page.click("#findDirectory button")
    page.click("#dirList [role=button]")
    page.wait_for_selector("#dirDetails:has-text('Group charter')")
    assert "L$20" in page.inner_text("#dirDetails")
    assert not page.locator("#dirDetails button:has-text('Map')").count()
    page.click("#dirTypes [value=people]")
    assert page.is_disabled("#dirNext")
    # A late reply must never repopulate the next avatar's window.
    page.evaluate("window.pauseInventory=true")
    page.click("#invRefresh")
    page.wait_for_function("typeof window.finishInventory==='function'")
    page.evaluate("desktop.open('itemProperties')")
    assert page.is_visible("#window-itemProperties")
    assert "A <demo> description" in page.inner_text("#invProperties")
    page.evaluate("showTool([], 'demo/2');finishInventory()")
    assert page.inner_text("#invList") == "" and page.inner_text("#dirList") == ""
    assert page.text_content("#invProperties") == ""
    assert page.is_hidden("#window-itemProperties")
    assert page.evaluate(
        "!JSON.stringify(localStorage).includes('A <demo> description')"
    )
    page.evaluate("window.pauseInventory=false; showTool('folders','other/1')")
    page.wait_for_selector("#invList.list button")
    assert page.input_value("#invSearch") == ""
    page.evaluate("showTool('folders','demo/2')")
    page.wait_for_selector("#invList.compact button")
    page.set_viewport_size({"width": 320, "height": 650})
    page.click("#invPane")
    page.wait_for_selector("#invTree button:has-text('Objects')")
    page.click("#invTree button:has-text('Objects')")
    page.wait_for_selector("#invList button:has-text('Sample')")
    assert not page.is_visible("#invTree")
    page.click("#invFilter")
    assert page.evaluate("document.body.scrollWidth<=innerWidth")
    page.set_viewport_size({"width": 760, "height": 700})
    page.click("#invView")
    page.click("#invViews [value=list]")
    assert page.is_visible("#invColumns [value=created_at]")
    assert page.is_visible("#invTree")
    assert page.evaluate("document.body.scrollWidth<=innerWidth")
    page.set_viewport_size({"width": 1040, "height": 900})
    assert not page.locator("#invTree h3:has-text('Quick access')").count()
    assert page.evaluate(
        "!JSON.stringify(localStorage).includes('fixtures')&&!JSON.stringify(localStorage).includes('<Demo>')"
    )
    # Another browser may keep replacing the worker's current folder.
    # Fast-forward only inventory retry delays, then prove Refresh recovers.
    page.evaluate("""()=>{
      window.busyOffset=0;
      window.polls=[];
      window.normalWait=window.setTimeout;
      window.setTimeout=(fn,ms,...args)=>{
        if (fn.name==='read' && ms>=600) { polls.push(ms); ms=1; }
        return normalWait(fn,ms,...args);
      };
    }""")
    page.click("#invRefresh")
    page.wait_for_selector("#invState:has-text('Select Refresh')")
    assert page.evaluate("polls.length===8 && polls[0]<polls[7]")
    page.evaluate("window.setTimeout=normalWait;window.busyOffset=2")
    page.click("#invRefresh")
    page.wait_for_selector("#invState:has-text('Select Refresh')")
    assert not page.locator("#invList .ctlItem").count()
    page.evaluate("window.busyOffset=null")
    page.click("#invRefresh")
    page.wait_for_selector("#invList .ctlItem:has-text('Zebra')")
    assert page.locator("#invList .ctlItem").first.inner_text().startswith("Zebra")
    # A response from a departed worker must not touch the new profile.
    page.press("#invList .ctlItem:has-text('Sample')", "F2")
    page.fill("#invEditName", "Pending")
    page.evaluate("window.blockReceipt=true;window.deliverReceipt=null")
    page.keyboard.press("Enter")
    page.wait_for_function("typeof window.deliverReceipt==='function'")
    page.evaluate("showTool('folders','other/2');window.lastNotice='';deliverReceipt()")
    page.wait_for_selector("#invList .ctlItem:has-text('Objects')")
    assert page.evaluate(
        "!window.lastNotice && !JSON.stringify(localStorage).includes('item-edit')"
    )
    assert page.is_hidden("#invEdit")
    # Same-instance crossings use live coordinates. Follow the avatar unless
    # the user explicitly chose a destination, then refresh that destination.
    page.evaluate("showTool('map','demo/2')")
    page.wait_for_selector("#pointDistance:has-text('You are here')")
    page.evaluate("crossRegion()")
    page.wait_for_selector("#regionSelection:has-text('East')")
    assert page.input_value("#mapGo [name=x]") == "10"
    assert page.is_disabled("#mapTeleport")
    page.evaluate("""()=>{
      const wait=window.setTimeout;
      window.setTimeout=(f,ms,...args)=>{
        if (ms===180000) window.renewMap=f;
        return wait(f,ms,...args);
      };
      document.dispatchEvent(new CustomEvent("cypher-map-position",{
        detail:{grid:[1000,1000],region:'Demo',position:[128,128,30]}
      }));
    }""")
    page.wait_for_selector("#pointDistance:has-text('138 m')")
    page.wait_for_function("Boolean(window.renewMap)")
    page.evaluate("actions.length=0;window.renewMap()")
    assert page.evaluate(
        "actions.some(a=>a.op==='map' && a.args.refresh && a.args.center[0]===1000)"
    )
    assert page.is_enabled("#mapTeleport")
    # My Land always rechecks the map while the originating window is open.
    page.evaluate("""()=>{
      window.ownedTrip=(position)=>document.dispatchEvent(new CustomEvent(
        "cypher-owned-teleport",{detail:{grid:[1000,1000],region:"Demo",position}}));
      actions.length=0;ownedTrip([1,2,3]);showTool('ownedLand');ownedTrip([1,NaN,3]);
    }""")
    assert not page.evaluate("actions.some(a=>a.op==='map')")
    page.evaluate("""()=>{
      window.savedConfirm=window.confirm;window.confirm=m=>{window.ownedCheck=m;return false};
      ownedTrip([1,2,3]);
    }""")
    page.wait_for_function("window.ownedCheck?.includes('Demo (1, 2, 3)')")
    assert not page.evaluate("actions.some(a=>a.op==='teleport')")
    page.evaluate("""()=>{
      window.ownedCheck="";
      window.profileTrip=()=>document.dispatchEvent(new CustomEvent(
        "cypher-profile-teleport",{detail:{grid:[1000,1000],region:"Demo",position:[4,5,6]}}));
      window.profileTrip()
    }""")
    assert page.evaluate("ownedCheck") == ""
    page.evaluate("showTool('profile'); profileTrip()")
    page.wait_for_function("window.ownedCheck?.includes('Demo (4, 5, 6)')")
    assert not page.evaluate("actions.some(a=>a.op==='teleport')")
    page.evaluate("window.confirm=window.savedConfirm")
    # Move an entry via an in-memory cut and a one-shot paste. The mock
    # returns server state only after a separate readback receipt.
    page.evaluate("""()=>{
      Object.assign(window,{demoMoves:true,itemLocation:null,moveWrites:[],blockReceipt:true,deliverReceipt:null});
      showTool('folders','arrange/1')
    }""")
    note = page.locator("#invList .ctlItem:has-text('Project note')")
    note.wait_for()
    assert not page.locator("#invList .ctlItem:has-text('Worn')").get_attribute(
        "draggable"
    )
    page.click("#invList .ctlItem:has-text('Projects')", button="middle")
    note.drag_to(page.locator("#invStrip button:text-is('Projects')"))
    page.wait_for_selector("#invEdit")
    assert "Projects" in page.inner_text("#invEditLabel")
    assert page.evaluate("moveWrites") == []
    page.click("#invEditCancel")
    page.click("#invCancelCut")
    page.click("#invStrip button[aria-label='Close tab Projects']")
    note.wait_for()
    note.drag_to(page.locator("#invList .ctlItem:has-text('Trash')"))
    page.wait_for_selector("#invEdit")
    assert "Trash" in page.inner_text("#invEditLabel")
    page.click("#invEditCancel")
    note.drag_to(page.locator("#invList .ctlItem:has-text('Projects')"))
    page.wait_for_selector("#invEdit")
    assert "Projects" in page.inner_text("#invEditLabel")
    assert page.evaluate("moveWrites") == []
    page.click("#invEditCancel")
    page.click("#invCancelCut")
    page.click("#invBack")
    note.wait_for()
    page.click("#invList .ctlItem:has-text('Worn')", button="right")
    assert not page.locator("#invActions button:has-text('Cut')").count()
    assert not page.locator("#invActions button:has-text('Trash')").count()
    page.keyboard.press("Escape")
    note.click()
    note.press("Control+x")
    page.wait_for_selector("#invClipboard")
    assert page.is_disabled("#invPaste")
    page.dblclick("#invList .ctlItem:has-text('Projects')")
    page.wait_for_function("!document.getElementById('invPaste').disabled")
    page.press("#invPaste", "Control+v")
    page.wait_for_selector("#invEdit")
    assert "Projects" in page.inner_text("#invEditLabel")
    page.click("#invEditSubmit")
    page.wait_for_function("typeof window.deliverReceipt==='function'")
    assert page.is_disabled("#invEditSubmit")
    assert not note.count() and page.evaluate("moveWrites") == ["paste"]
    page.evaluate("blockReceipt=false;deliverReceipt()")
    note.wait_for()
    assert page.is_hidden("#invClipboard")
    note.press("Delete")
    page.wait_for_selector("#invEdit")
    assert "Trash" in page.inner_text("#invEditLabel")
    page.keyboard.press("Escape")
    assert page.evaluate("moveWrites") == ["paste"]
    note.click(button="right")
    page.click("#invActions button:has-text('Move to Trash')")
    page.click("#invEditSubmit")
    page.wait_for_selector("#invList .ctlEmpty")
    page.click("#invBack")
    page.dblclick("#invList .ctlItem:has-text('Trash')")
    note.click(button="right")
    assert not page.locator("#invActions button:has-text('Move to Trash')").count()
    page.click("#invActions button:has-text('Restore')")
    assert "Projects" in page.inner_text("#invEditLabel")
    page.click("#invEditSubmit")
    page.wait_for_selector("#invList .ctlEmpty")
    assert page.evaluate("moveWrites") == ["paste", "trash", "restore"]
    page.click("#invParent")
    page.dblclick("#invList .ctlItem:has-text('Projects')")
    note.click()
    note.press("Control+x")
    page.wait_for_selector("#invClipboard")
    page.evaluate("showTool('folders','arrange/2')")
    page.wait_for_selector("#invList .ctlItem:has-text('Projects')")
    assert page.is_hidden("#invClipboard")
    assert page.evaluate("!JSON.stringify(localStorage).includes('move-receipt')")
    print(
        "PASS concurrent floaters, mini-map, 3D globe, inventory, search, map, SLURL, waypoint, experiences, movement"
    )
    # Item operations are supplied by native preflight, never by display masks.
    page.evaluate("""()=>{
       Object.assign(window,{demoItems:true,uses:[],allowItem:false});
       window.confirm=m=>{window.itemReview=m;return window.allowItem};
       showTool('folders','items/1');
    }""")
    page.wait_for_selector("#invList .ctlItem:has-text('Shirt')")
    # Loaded originals are queried in the native viewer. A catalog result must
    # be revisited in its folder before it can be renamed or moved.
    page.click("#invTabs button[value=recent]")
    page.wait_for_function(
        "catalog.mode==='recent' && catalog.reverse && catalog.order==='created_at'"
    )
    page.wait_for_selector("#invList .ctlItem:has-text('Wave')")
    page.click("#invTabs button[value=search]")
    page.fill("#invSearch", "Shi")
    page.wait_for_function("catalog.text==='shi' && catalog.mode==='search'")
    for choice, expected in [
        ("Same type", "catalog.kind==='Clothing' && !catalog.text"),
        (
            "Same folder name",
            "catalog.field==='folder' && catalog.text==='wardrobe' && catalog.match==='exact'",
        ),
        (
            "Similar name",
            "catalog.field==='name' && catalog.match==='similar' && catalog.text==='shirt'",
        ),
    ]:
        page.click("#invList .ctlItem:has-text('Shirt')", button="right")
        page.click("#invActions button:text-is('Find similar…')")
        page.click(f"#invActions button:text-is('{choice}')")
        page.wait_for_function("catalog.mode==='search' && " + expected)
    page.click("#invFilter")
    page.click("#invClear")
    page.click("#invFilter")
    page.click("#invTabs button[value=worn]")
    page.wait_for_selector("#invList .invWorn")
    page.click("#invList .ctlItem", button="right")
    page.wait_for_selector("#invActions button:text-is('Wear')")
    assert page.is_hidden("#invRename") and page.is_hidden("#invCreate")
    page.click("#invActions button:text-is('Show original folder')")
    page.wait_for_function(
        "lastBrowse.folder==='wardrobe' && lastBrowse.query==='Shirt'"
    )
    assert (
        page.locator("#invTabs button[value=folder]").get_attribute("aria-pressed")
        == "true"
    )
    page.wait_for_selector("#invList .ctlItem[aria-selected=true]:has-text('Shirt')")
    assert page.is_disabled("#invNext") and not page.is_disabled("#invPrev")
    assert page.evaluate("document.activeElement.matches('#invList .ctlItem.chosen')")
    page.click("#invFilter")
    page.select_option("#invCreator", "self")
    page.select_option("#invPermission", "no-copy")
    page.wait_for_selector("#invList .ctlEmpty")
    page.select_option("#invPermission", "copy")
    page.wait_for_selector("#invList .ctlItem:has-text('Shirt')")
    assert page.is_disabled("#invNext") and page.is_disabled("#invPrev")
    page.click("#invClear")
    page.click("#invFilter")
    assert not page.evaluate("JSON.stringify(localStorage).includes('Wardrobe')")
    page.evaluate(
        "document.dispatchEvent(new CustomEvent('cypher-inventory-worn',{detail:{name:'Shirt',token:'worn-item'}}))"
    )
    page.wait_for_selector("#invList .chosen:has-text('Shirt')")
    assert page.evaluate("catalog.reveal==='worn-item' && toolOpened==='folders'")
    page.evaluate(
        "document.dispatchEvent(new CustomEvent('cypher-inventory-gesture',{detail:{token:'gesture-item'}}))"
    )
    page.wait_for_selector("#invList .chosen:has-text('Wave')")
    assert page.evaluate("catalog.reveal==='gesture-item' && catalog.mode==='search'")
    assert page.locator("#invList .ctlItem").count() == 2
    assert (
        page.locator("#invList .ctlItem")
        .nth(1)
        .evaluate("el=>el.classList.contains('chosen')")
    )

    page.click("#invRoot")
    page.wait_for_selector("#invList .ctlItem:has-text('Note')")
    page.evaluate(
        "document.dispatchEvent(new CustomEvent('cypher-inventory-landmark',{detail:{token:'place-item'}}))"
    )
    page.wait_for_selector("#invList .chosen:has-text('Visit')")
    assert page.evaluate("catalog.source==='landmark' && catalog.reveal==='place-item'")
    page.click("#invRoot")
    page.wait_for_selector("#invList .ctlItem:has-text('Note')")
    page.evaluate("window.delayCatalog=true")
    page.click("#invTabs button[value=worn]")
    page.wait_for_function("typeof unblockCatalog==='function'")
    page.click("#invTabs button[value=folder]")
    page.evaluate("window.delayCatalog=false;unblockCatalog()")
    page.wait_for_selector("#invList .ctlItem:has-text('Note')")
    assert not page.locator("#invList .invWorn").count()
    page.click("#invRoot")
    print(
        "PASS inventory search scope, Recent, Worn, containing folder and stale results"
    )
    shirt = page.locator("#invList .ctlItem:has-text('Shirt')")
    shirt.click(button="right")
    page.click("#invActions button:text-is('Wear')")
    assert not page.evaluate("uses.length")
    page.evaluate("window.allowItem=true")
    shirt.click(button="right")
    page.click("#invActions button:text-is('Add')")
    assert page.evaluate("uses") == [["shirt", "add"]]
    page.click("#invList .ctlItem:has-text('Other owner')", button="right")
    assert not page.locator("#invActions .invItemMenu").count()
    card = page.locator("#invList .ctlItem:has-text('Note')")
    card.click(button="right")
    page.click("#invActions button:text-is('Open notecard')")
    page.wait_for_selector("#invNote textarea")
    assert page.input_value("#invNote textarea") == "Welcome <img src=x>"
    assert not page.locator("#invNote img").count()
    assert not page.evaluate("JSON.stringify(localStorage).includes('Welcome')")
    page.evaluate("desktop.close('itemNote')")
    page.click("#invList .ctlItem:has-text('Protected source')", button="right")
    assert not page.locator("#invActions .invItemMenu").count()
    page.click("#invList .ctlItem:has-text('Example source')", button="right")
    page.click("#invActions button:text-is('View script')")
    page.wait_for_selector("#invScript textarea")
    assert page.evaluate(
        "!window.injected && document.querySelector('#invScript textarea').readOnly"
    )
    assert not page.locator("#invScript script,#invScript a").count()
    assert "<script>" in page.input_value("#invScript textarea")
    page.press("#invScript textarea", "Control+f")
    page.fill("#invScript [type=search]", "[test]")
    assert "1 / 2" in page.inner_text("#invScript")
    page.press("#invScript [type=search]", "Enter")
    assert "2 / 2" in page.inner_text("#invScript")
    assert not page.evaluate("JSON.stringify(localStorage).includes('window.injected')")
    page.click("#window-itemScript [data-float=close]")
    assert not page.locator("#invScript textarea").count()
    page.evaluate("""()=>{
        showTool(["folders","build"]);
        const item={type:7,name:"Contents sample"};
        cypherContentPreview("items/1",item,{text:"Allowed sample"});
        cypherContentPreview("stale/0",item,{text:"Rejected sample"});
    }""")
    assert page.input_value("#invNote textarea") == "Allowed sample"
    page.evaluate("desktop.close('itemNote');showTool('folders')")
    page.evaluate("window.deferNote=true")
    card.dblclick()
    page.wait_for_function("typeof resolveNote==='function'")
    page.evaluate("showTool('folders','items/2');resolveNote()")
    assert page.is_hidden("#window-itemNote")
    assert page.text_content("#invNote") == ""
    page.click("#invList .ctlItem:has-text('Visit')", button="right")
    page.click("#invActions button:text-is('Teleport')")
    page.wait_for_function("lastNotice==='Teleport complete.'")
    assert page.evaluate("uses") == [["shirt", "add"], ["marker", "teleport"]]
    watch = page.locator("#invList .ctlItem:has-text('Wristwatch')")
    point = page.get_by_label("Attachment point", exact=True)
    page.evaluate("window.allowItem=false")
    watch.click(button="right")
    point.wait_for()
    assert point.input_value() == ""
    assert point.locator("optgroup").count() == 2
    point.select_option("opaque-wrist")
    page.click("#invActions button:text-is('Attach')")
    assert "Wristwatch to Wrist" in page.evaluate("itemReview")
    assert not page.evaluate(
        "actions.some(a=>a.op==='items'&&a.args.action==='attach')"
    )
    page.evaluate("window.allowItem=true")
    watch.click(button="right")
    point.select_option("opaque-top")
    page.click("#invActions button:text-is('Attach')")
    assert "HUD · Top" in page.evaluate("itemReview")
    assert page.evaluate(
        "actions.filter(a=>a.op==='items'&&a.args.action==='attach').map(a=>a.args)"
    ) == [
        {
            "target": "watch",
            "enabled": True,
            "action": "attach",
            "input": {"approval": "test-approval", "point": "opaque-top"},
        }
    ]
    assert not page.evaluate("JSON.stringify(localStorage).includes('opaque-top')")
    print(
        "PASS native item actions, read-only scripts and notecards, consent and landmark receipts"
    )
    assert not errors, errors
    browser.close()
