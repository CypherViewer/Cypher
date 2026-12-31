"""Offline daylight, night and missing-sky checks for both map renderers."""

import sys
from pathlib import Path

from playwright.sync_api import sync_playwright

SOURCE = Path(__file__).resolve().parents[1] / "admin" / "globe.js"


def check(browser, software):
    page = browser.new_page(reduced_motion="reduce")
    page.add_script_tag(path=SOURCE)
    samples = page.evaluate(
        """software => {
        window.fetch=async()=>new Response(null,{status:204});
        const context = HTMLCanvasElement.prototype.getContext;
        let gl;
        HTMLCanvasElement.prototype.getContext = function(type,...args) {
            if (type === "webgl2" && software) return null;
            const ctx=context.call(this,type,...args);
            if (type === "webgl2") gl=ctx;
            return ctx;
        };
        const canvas=document.createElement("canvas");
        canvas.width=720; canvas.height=480;
        document.body.append(canvas);
        const ctx=canvas.getContext("2d",{willReadFrequently:true});
        const noop=()=>{}, camera=createWorldGlobe(canvas,noop,noop,noop,noop);
        const position=[1024,1024], sun = [0,0,1], night = [0,0,-1];
        function move(zoom) {
            camera.fly(position,zoom);
            camera.sync(720,480,position);
        }
        move(Math.log2(150*Math.PI/2048/256));
        const image=document.createElement("canvas");
        image.width=image.height=64;
        const tex=image.getContext("2d");
        tex.fillStyle="#d08040"; tex.fillRect(0,0,64,32);
        tex.fillStyle="#40a060"; tex.fillRect(0,32,64,32);
        const tile=[{x:960,y:960,image,size:128,alpha:1}];
        const rgb=(x=0,y=0)=>[...ctx.getImageData(360+x,240+y,1,1).data].slice(0,3);
        const r={};
        camera.paint(ctx,[],null);
        r.plain=rgb();r.limb=rgb(140);
        camera.paint(ctx,[],{position,sun});
        r.day=rgb();
        camera.paint(ctx,tile,{position,sun});
        r.north=rgb(0,-6);r.south=rgb(0,6);
        camera.paint(ctx,tile,{position,sun:night});
        r.dim=rgb(0,-6);
        camera.paint(ctx,[],{position,sun:night});
        r.night=rgb();
        camera.paint(ctx,[],{position,sun:[1,0,0]});
        r.east=rgb(90);r.west=rgb(-90);
        r.sunHalo=rgb(152);r.darkHalo=rgb(-152);
        camera.paint(ctx,[],{position:[2048,1024],sun});
        r.rotated=rgb(90);
        camera.paint(ctx,[],{position,sun:[0.4,0,-Math.sqrt(0.84)],moon:[-0.4,0,-Math.sqrt(0.84)]});
        r.sun=rgb(260);r.moon=rgb(-260);
        move(-4);
        camera.paint(ctx,[],{position,sun:night});
        r.flat=rgb();
        // The edge of a close pinned map is still projected, even after
        // the sun has faded. Stretching a flat 32-region tile overruns it.
        canvas.width=3200;
        camera.fly(position,-4.5);
        const view=camera.sync(3200,480,position);
        camera.paint(ctx,[{image,x:1120,y:1008,size:32,alpha:1}],{position,sun:night});
        const edge=Math.floor(view.project(1152,1024)[0]);
        r.inside=ctx.getImageData(edge-3,220,1,1).data[0];
        r.outside=ctx.getImageData(edge+2,220,1,1).data[0];
        if (gl && gl.getTexParameter(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER)!==gl.LINEAR)
            throw Error("Unexpected texture filtering");
        if (!software && (!gl || !gl.getParameter(gl.CURRENT_PROGRAM) || gl.getError() !== gl.NO_ERROR)) throw Error("WebGL unavailable or failed");
        // Rotating towards the cap brings over 320 tiles into range.
        // Check the whole front, including the narrow sliver at the limb.
        camera.reset();
        camera.fly([1790,1667],-11);
        const turned=camera.sync(1200,760,[1790,1667]);
        const ids=new Set(camera.requests().map(t=>t.id));
        if (ids.size<=320) throw Error("Visible tiles truncated to the cache size");
        for(let y=2;y<760;y+=4)for(let x=2;x<1200;x+=4){
          const p=turned.pick(x,y);
          if(!p||p[0]<0||p[1]<0)continue;
          const id=[8,...p.map(v=>Math.floor(v/128)*128)].join();
          if(!ids.has(id))throw Error("Visible tile omitted at rim");
        }
        return r;
    }""",
        software,
    )
    assert samples["plain"] == samples["day"] == samples["flat"] == [29, 71, 95], (
        samples
    )
    assert samples["limb"][1] < samples["plain"][1]
    assert all(abs(v - want) <= 1 for v, want in zip(samples["night"], [9, 24, 48])), (
        samples
    )
    assert samples["north"][0] > 190 and samples["south"][1] > 145, samples
    assert 54 < samples["dim"][0] < 68, samples
    assert samples["east"] == samples["rotated"]
    assert samples["west"][1] < samples["east"][1] / 2
    assert samples["sunHalo"][2] > samples["darkHalo"][2] + 45, samples
    assert samples["sun"] == [255, 241, 208] and samples["moon"] == [230, 236, 245]
    assert samples["inside"] > 190 and samples["outside"] == 29, samples
    page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(
            channel="msedge" if "--edge" in sys.argv else None,
            args=["--enable-unsafe-swiftshader"],
        )
        for software in (False, True):
            check(browser, software)
        browser.close()
    print(
        "PASS WebGL and canvas globe lighting, horizon, sky bodies, tiles and close-up"
    )
