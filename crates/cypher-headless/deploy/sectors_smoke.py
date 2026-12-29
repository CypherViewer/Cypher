"""Offline Canvas2D checks for Cypher's native world map sector layer.

Run from crates/cypher-headless with --edge. Pass the optional generated
sectors.json to check every official atlas case and native label anchor.
"""

import argparse
import csv
import json
from pathlib import Path

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
CASES = ROOT.parent / "aurora-viewer/src/ui/worldmap/fixtures/atlas-agni-1.0-cases.csv"

# Same nonzero-origin sectors as ui/worldmap/sectors.rs::SMALL. Two extra
# cells exercise a sector with no name suffix and the native NONE sentinel.
SMALL = {
    "bounds": [100, 200, 108, 204],
    "sectors": [
        {
            "code": "W",
            "name": "Westmark",
            "title": "Westmark",
            "area": None,
            "label": [[101.5, 202], [1.5, 1]],
        },
        {
            "code": "E1",
            "name": "Bellisseria — Sunreach",
            "title": "Sunreach",
            "area": "Bellisseria",
            "label": [[104.5, 202], [1.5, 1]],
        },
        {"code": "C", "name": "C", "title": "C", "area": None, "label": None},
    ],
    "borders": [[103, 200, 103, 204]],
    "rows": [[[0, 0], [3, 1], [6, 2], [7, 65535]] for _ in range(4)],
}


def check_agni(page, path):
    atlas = json.loads(path.read_text(encoding="utf-8"))
    assert atlas["bounds"] == [0, 256, 1920, 2049]
    assert len(atlas["sectors"]) == 394 and len(atlas["borders"]) == 5456
    assert all(run[1] != 65535 for row in atlas["rows"] for run in row)
    points = []

    def tip(code, name):
        return "Sector: " + name + (" · " + code if code != name else "")

    with CASES.open(encoding="utf-8-sig", newline="") as f:
        rows = csv.reader(f, delimiter=";")
        next(rows)
        for case, x, y, _, _, state, code, name in rows:
            assert state in ("OK", "HORS_CADRE")
            points.append(
                [
                    float(x) / 256,
                    float(y) / 256,
                    tip(code, name) if state == "OK" else None,
                    case,
                ]
            )
    assert len(points) == 417
    for s in atlas["sectors"]:
        points.append([*s["label"][0], tip(s["code"], s["name"]), s["code"]])
    page.route(
        "https://map.invalid/sectors.json",
        lambda route: route.fulfill(path=path, content_type="application/json"),
    )
    page.evaluate("""()=>{
       window.loaded=false;
       window.agni=createSectorAtlas(()=>{window.loaded=true;});
       agni.paint(ctx,flat(40),600,256,true);
    }""")
    page.wait_for_function("loaded")
    mismatches = page.evaluate(
        "points=>points.filter(([x,y,expected])=>agni.tooltip(x,y)!==expected)", points
    )
    assert not mismatches, [p[3] for p in mismatches[:5]]
    page.evaluate("""()=>{
       const focus=[1005.5,970.5];
       for(const z of [-2,-5,-7,-9]){
          globe.fly(focus,z);
          const view=globe.sync(600,256,focus);
          globe.paint(ctx,[]);
          notes.length=0;
          agni.paint(ctx,view,600,256,true);
          if(z===-5 && !notes.length)throw Error("Missing atlas labels");
       }
       globe.pin(false);
       globe.fly(focus,-5);
       const view=globe.sync(600,256,focus);
       if(view.globe)throw Error("No flat projection");
       globe.paint(ctx,[]);
       agni.paint(ctx,view,600,256,true);
    }""")
    print("PASS 417 native atlas cases, 394 sector anchors, globe and flat projections")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("atlas", nargs="?", type=Path)
    parser.add_argument("--edge", action="store_true")
    args = parser.parse_args()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(
            channel="msedge" if args.edge else None, headless=True
        )
        page = browser.new_page(reduced_motion="reduce")
        page.set_default_timeout(5000)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        requests = []

        def atlas_route(route):
            requests.append(route.request.url)
            route.fulfill(json=SMALL)

        page.route("**/*", lambda r: r.fulfill(status=404))
        page.route(
            "https://map.invalid/",
            lambda r: r.fulfill(
                content_type="text/html",
                body='<canvas width="600" height="256"></canvas>',
            ),
        )
        page.route("https://map.invalid/sectors.json", atlas_route)
        page.goto("https://map.invalid/")
        page.add_style_tag(path=str(ROOT / "admin/style.css"))
        page.add_script_tag(path=str(ROOT / "admin/globe.js"))
        page.add_script_tag(path=str(ROOT / "admin/sectors.js"))
        page.evaluate("""()=>{
          const original=HTMLCanvasElement.prototype.getContext;
          HTMLCanvasElement.prototype.getContext=function(type,...args){
             return type==='2d'?original.call(this,type,...args):null;
          };
          window.canvas=document.querySelector("canvas");
          window.ctx=canvas.getContext("2d");
          window.notes=[];
          const text=ctx.fillText.bind(ctx);
          ctx.fillText=(s,x,y)=>{notes.push([s,x,y,ctx.font]);text(s,x,y)};
          window.redraws=0;
          window.atlas=createSectorAtlas(()=>redraws++);
          window.flat=scale=>({scale,globe:false,project:(x,y)=>[300+(x-103)*scale,128-(y-202)*scale,1]});
          window.draw=(view,names=true)=>{
             notes.length=0;
             ctx.clearRect(0,0,600,256);
             atlas.paint(ctx,view,600,256,names);
          };
          window.alpha=(x,y)=>ctx.getImageData(x,y,1,1).data[3];
          window.globe=createWorldGlobe(canvas,()=>{},()=>{},()=>{},()=>{});
        }""")
        assert not requests and page.evaluate("atlas.tooltip(101,201)===null")
        page.evaluate("draw(flat(40));draw(flat(40))")
        page.wait_for_function("redraws===1")
        assert len(requests) == 1
        page.evaluate("""()=>{
          function check(test,name){if(!test)throw Error(name);}
          check(atlas.tooltip(100,200)==='Sector: Westmark · W','low bound');
          check(atlas.tooltip(102.99,203.99)==='Sector: Westmark · W','west');
          check(atlas.tooltip(103,200.5)==='Sector: Bellisseria — Sunreach · E1','east');
          check(atlas.tooltip(106,202)==='Sector: C','equal name');
          for(const [x,y] of [[99.99,202],[101,199.9],[108,200],[100,204],[107,201],[NaN,202],[101,Infinity]])
            check(atlas.tooltip(x,y)===null,'outside');
          draw(flat(40));
          check(notes.map(row=>row[0]).join()==='Westmark,Westmark,Bellisseria,Bellisseria,Sunreach,Sunreach','two-line title');
          check(notes[2][2]<notes[4][2] && notes[2][1]===notes[3][1]+1 && notes[2][2]===notes[3][2]+1,'area and shadow');
          check(notes[5][3].includes('600 20px'),'largest tier');
          check(alpha(300,90)>0,'hairline');
          draw(flat(96));
          check(notes.length===0 && alpha(300,90)>0,'zoom fade');
          draw(flat(40),false);
          check(atlas.tooltip(100,200)===null && notes.length===0 && alpha(300,90)>0,'hidden location');
          draw(flat(0.35));
          check(notes.length===0 && alpha(300,128)===0,'distant globe');
          const front=flat(40);
          draw({...front,globe:true,project:(x,y)=>[...front.project(x,y).slice(0,2),y<202?1:-1]});
          check(!notes.length && alpha(300,90)===0 && alpha(300,165)>0,'rim occlusion');
          draw({...front,globe:true,cap:[3000,3000]});
          check(!notes.length && alpha(300,165)===0,'far side of spherical cap');
          globe.sync(600,256,[103,202]);
          globe.fly([103,202],-3);
          const view=globe.sync(600,256,[103,202]);
          globe.paint(ctx,[]);
          draw(view);
          check(view.globe && notes.length>0,'native globe on Canvas2D');
        }""")
        assert len(requests) == 1
        # A missing or malformed static file must not generate a retry loop.
        for bad in (None, {"rows": [[]]}):

            def unavailable(route, _request, value=bad):
                requests.append(route.request.url)
                if value is None:
                    route.fulfill(status=404)
                else:
                    route.fulfill(json=value)

            page.route("https://map.invalid/sectors.json", unavailable)
            before = len(requests)
            with page.expect_response("https://map.invalid/sectors.json"):
                page.evaluate(
                    "window.empty=createSectorAtlas(()=>redraws++);empty.paint(ctx,flat(40),600,256,true)"
                )
            page.evaluate("for(let i=0;i<8;i++)empty.paint(ctx,flat(40),600,256,true)")
            assert len(requests) == before + 1 and page.evaluate(
                "empty.tooltip(103,201)===null && redraws===1"
            )
        print(
            "PASS lazy atlas, no WebGL, no atlas, names, borders, tooltip, fading, rim"
        )
        if args.atlas:
            check_agni(page, args.atlas.resolve())
        assert not errors, errors
        browser.close()


if __name__ == "__main__":
    main()
