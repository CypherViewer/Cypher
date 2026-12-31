"""Offline hosted playback test. Exercise the real shell without live writes."""

import base64
import mimetypes
import struct
import sys
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright
from preferences_smoke import ASSETS, ROOT, STATE, URL


def check(page):
    calls, errors = [], []
    page.on("pageerror", lambda exc: errors.append(str(exc)))
    # Exercise Edge's actual Web Audio graph, with an offline-only
    # destination. Inspect synthetic PCM in memory without using devices.
    page.add_init_script("""
      window.mixTest={closed:0,opened:0,frames:[]};
      window.AudioContext=class {
        constructor(){
          mixTest.opened++;
          this.state='running';
          this.currentTime=0;
          this.graph=new OfflineAudioContext(2,6400,32000);
          this.destination=this.graph.destination;
        }
        async resume(){}
        async close(){
          mixTest.closed++;
          this.state='closed';
          if(mixTest.closed===1){
            const rendered=await this.graph.startRendering();
            mixTest.rendered=[0,1].map(ch=>{
              const data=rendered.getChannelData(ch);
              return [data[4479],data[4480],data[5119]];
            });
          }
        }
        createBuffer(channels,n,rate){
          if(channels!==2||rate!==32000)throw Error();
          return this.graph.createBuffer(channels,n,rate);
        }
        createBufferSource(){
          const source=this.graph.createBufferSource();
          const begin=source.start.bind(source);
          source.start=(at)=>{
            begin(at);
            mixTest.frames.push([source.buffer.getChannelData(0)[0],source.buffer.getChannelData(1)[0],at]);
          };
          return source;
        }
      };
    """)
    state = {
        "volume": [0.8, 0.5, 0.5, 0.5],
        "muted": [False] * 4,
        "enabled": [True] * 4,
        "perceptual_volume": False,
        "ui_sounds": True,
        "collision_sounds": True,
        "gesture_sounds": True,
        "media_sounds_ear": "Camera",
        "auto_unmute_ambient": False,
        "auto_unmute_sounds": False,
        "sound_hrtf": False,
        "sound_occlusion": True,
        "sound_reverb": False,
        "doppler": 1,
        "im_mode": "NewSession",
        "group_mode": "Mute",
        "conf_mode": "Mute",
        "cues": [{"key": "InventoryOffer", "on": True, "label": "Inventory offer"}],
    }
    sample = base64.b64encode(struct.pack("<hh", 16384, -8192) * 640).decode()

    def reply(body):
        if body["op"] == "graphics":
            return {
                "values": {"draw_distance": 96},
                "defaults": {"draw_distance": 96},
                "preset": 2,
                "recommended": 1,
            }
        if body["op"] != "audio":
            return {}
        kind = body["action"]
        calls.append(kind)
        if kind == "pull":
            offset = body["offset"]
            return {
                "offset": offset + 1,
                "frames": 640 if offset else 0,
                "pcm": sample if offset else "",
            }
        if kind == "changes":
            for key, value in body["changes"].items():
                if key.startswith("cue."):
                    state["cues"][0]["on"] = value
                elif "." in key:
                    field, index = key.split(".")
                    state[field][int(index)] = value
                else:
                    state[key] = value
        else:
            assert kind == "state"
        return {"available": True, "settings": state}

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
    page.locator("#viewerAudio").click()
    quick = page.locator("#soundTools")
    expect(quick.get_by_role("button", name="Play audio")).to_be_enabled()
    assert "pull" not in calls and page.evaluate("mixTest.opened===0")
    click(quick, "Play audio")
    page.wait_for_function("mixTest.frames.length>0")
    assert page.evaluate("mixTest.frames[0]") == [0.5, -0.25, 0.14]
    click(quick, "Stop audio")
    page.wait_for_function("mixTest.rendered!==undefined")
    assert page.evaluate("mixTest.rendered") == [[0, 0.5, 0.5], [0, -0.25, -0.25]]
    print("PASS offline Web Audio render, exact 140 ms start and 640 stereo frames")
    expect(quick.get_by_role("button", name="Play audio")).to_be_enabled()
    page.wait_for_timeout(130)
    before = calls.count("pull")
    page.wait_for_timeout(240)
    assert before == calls.count("pull")
    assert page.evaluate("mixTest.closed===1")
    for width in [1360, 390]:
        page.set_viewport_size({"width": width, "height": 844})
        assert quick.evaluate("e=>e.scrollWidth<=e.clientWidth+1")
        if "--screens" in sys.argv:
            quick.locator(
                "xpath=ancestor::*[contains(@class,'floater')][last()]"
            ).first.screenshot(
                path=ROOT.parents[1] / ".scratch" / f"social-audio-{width}.png"
            )
    page.set_viewport_size({"width": 1360, "height": 844})
    click(quick, "Sound preferences")
    mixer = page.locator("#prefsSoundMix")
    expect(mixer).to_be_visible()
    mixer.get_by_label("Perceptual volume sliders").click()
    expect(mixer.get_by_label("Perceptual volume sliders")).to_be_checked()
    expect(mixer.get_by_label("Ambient volume")).to_have_value("794")
    mixer.get_by_label("Ambient volume").fill("500")
    mixer.get_by_label("Ambient volume").dispatch_event("change")
    expect(mixer).to_contain_text("13 %")
    assert state["volume"][2] == 0.125
    page.locator("#prefsSoundEffects").get_by_label(
        "Binaural sound for headphones"
    ).click()
    expect(
        page.locator("#prefsSoundEffects").get_by_label("Binaural sound for headphones")
    ).to_be_checked()
    for width in [390, 1360]:
        page.set_viewport_size({"width": width, "height": 844})
        page.locator("#prefBody").evaluate("el=>el.scrollTop=0")
        expect(mixer).to_be_visible()
        assert mixer.evaluate("el=>el.scrollWidth<=el.clientWidth+1")
        assert mixer.locator(".soundChannel").first.evaluate("el=>el.offsetHeight<64")
        if "--screens" in sys.argv:
            page.locator("#prefs").screenshot(
                path=ROOT.parents[1] / ".scratch" / f"social-mixer-{width}.png"
            )
    click(page.locator("#prefTabs"), "Interface sounds")
    cue = page.locator("#prefsSoundUi").get_by_label("Inventory offer")
    cue.click()
    expect(cue).not_to_be_checked()
    click(page.locator("#prefTabs"), "Volumes")
    click(page.locator("#prefsSoundDelivery"), "Play audio")
    expect(
        page.locator("#prefsSoundDelivery").get_by_role("button", name="Stop audio")
    ).to_be_visible()
    mixer.get_by_label("Unmute Main").click()
    expect(
        page.locator("#prefsSoundDelivery").get_by_role("button", name="Play audio")
    ).to_be_disabled()
    assert page.evaluate("mixTest.closed===2")
    mixer.get_by_label("Unmute Main").click()
    click(page.locator("#prefsSoundDelivery"), "Play audio")
    page.wait_for_function("mixTest.opened===3")
    page.evaluate("window.dispatchEvent(new Event('pagehide'))")
    assert page.evaluate("mixTest.closed===3")
    click(page.locator("#prefsSoundDelivery"), "Play audio")
    page.wait_for_function("mixTest.opened===4")
    page.evaluate("soundTools.update(new Set(),'new-avatar',{status:{desktop:true}})")
    assert page.evaluate("mixTest.closed===4")
    assert not errors, errors
    print(
        "PASS opt-in playback, channel mapping, byte order, stop, sliders, mixer settings and background cleanup"
    )


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="msedge" if "--edge" in sys.argv else None)
        try:
            check(browser.new_page(viewport={"width": 1360, "height": 844}))
        finally:
            browser.close()
