"""Offline Playwright graphics, inventory, camera and startup checks. Use --edge for Edge."""

import math
import mimetypes
import re
import sys
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT.parents[1] / "assets"
URL = "https://cypher.invalid/"
STATUS = {
    "phase": "in_world",
    "avatar": "Example",
    "region": "Example landscape",
    "position": [128, 128, 30],
    "instance": "sample",
    "desktop": True,
    "camera_input": True,
    "camera_keys": True,
}
STATE = {
    "profiles": [{"name": "example", "saved": True, "desired": True, "status": STATUS}],
    "metrics": {
        "cpu": 5,
        "free": 4096,
        "total": 8192,
        "rx": 0,
        "tx": 0,
        "extra": 1,
        "cores": 4,
        "uptime": 60,
    },
    "events": [],
    "samples": [5] * 45,
    "options": {
        "label": "Test host",
        "retries": 6,
        "cpu": 20,
        "memory": 512,
        "reserve": 1024,
    },
}


def check(page, *, navigation=False):
    tune = {
        "watching": False,
        "status": "off",
        "can_keep": True,
        "target": 15,
        "fps": None,
        "draw_distance": 96,
        "user_draw_distance": 96,
        "max_avatars": 15,
        "user_max_avatars": 15,
    }
    tune_actions = []
    defaults = {
        "build_new_prim_size": [0.5, 0.5, 0.5],
        "build_select_owned_only": False,
        "build_select_movable_only": False,
        "build_grid_resolution": 0.5,
        "autotune_target_fps": 15,
        "autotune_continuous": False,
        "autotune_keep_continuous": True,
        "autotune_strategy": "AvatarsAndScene",
        "autotune_by_distance": False,
        "autotune_impostor_distance": 64,
        "autotune_min_draw_distance": 32,
        "draw_distance": 96,
        "bandwidth_kbps": 1500,
        "download_connections": "Automatic",
        "downloads_at_once": 12,
        "no_neighbour_regions": False,
        "plates_jiggle": False,
        "plates_click_combo": False,
        "reduce_motion": False,
        "max_particles": 4096,
        "lod_factor": 2,
        "max_avatars": 15,
        "max_complexity": 0,
        "shadow_quality": 2,
        "rt_enabled": False,
        "rt_quality": 2,
        "rt_lights": False,
        "rt_indirect": False,
        "rt_gi_probes": False,
        "rt_reflections": False,
        "rt_shadow_lamps": 64,
        "rt_sun_softness": 1,
        "rt_lamp_softness": 1,
        "ssr": False,
        "volumetric_clouds": False,
        "classic_rez_effect": False,
        "lookat_aim": "Direction",
        "lookat_style": "Aurora",
        "beams_style": "Aurora",
        "beams_show": True,
        "colored_sky_ambient": False,
        "synchronize_animations": False,
        "predict_own_motion": False,
        "render_scale_auto": False,
        "render_scale_percent": 100,
        "antialiasing": 5,
        "fsr_quality": 1,
        "fsr_sharpness": 25,
        "parcel_visibility_mode": "Off",
        "parcel_visibility_same_owner": False,
        "parcel_visibility_same_group": False,
        "soft_shadows": False,
        "shadow_softness": 1,
        "camera_preset": "Rear",
        "camera_offset": [-3.0, 0.125, 1.0],
        "camera_focus_offset": [1.0, 0.0, 1.0],
        "camera_fov": math.radians(60),
        "camera_smoothing": 1,
        "camera_zoom_time": 0.4,
        "camera_offset_scale": 1,
        "camera_dynamic_strength": 2,
        "reset_on_movement": True,
        "click_avatar_keeps_camera": False,
        "third_person_follow_joint": None,
        "third_person_follow_intensity": 100,
        "enable_mouselook": True,
        "show_interface_in_mouselook": False,
        "show_mouselook_instructions": True,
        "mouselook_combat": False,
        "mouselook_iff": False,
        "mouselook_iff_range": 380,
        "lookat_show_targets": False,
        "lookat_show_names": 1,
        "lookat_hide_own": True,
        "lookat_lines": False,
        "chat_bubbles": False,
        "chat_bubbles_hide_console": True,
        "typing_bubbles": False,
        "object_chat_bubbles": False,
        "chat_bubble_opacity": 0.5,
        "flash_unread_conversations": True,
        "conversation_unread_mark": "Tick",
        "texture_budget_auto": True,
        "texture_budget_mb": 1024,
        "dof_show_focus_point": False,
        "wheel_exits_mouselook": True,
        "mmo_mouse_buttons": False,
        "double_click": "Nothing",
        "block_click_sit": False,
        "rigged_click_animesh": True,
        "rigged_click_own": False,
        "rigged_click_others": False,
        "ui_scale": 1,
        "chat_mention_autocomplete": True,
        "toast_group_im": False,
        "toast_im": True,
        "im_toast_seconds": 30,
        "chat_beyond_range": 0.8,
        "compact_automated_chat": False,
        "show_balance": False,
        "friends_only": False,
        "object_im_filter_on": False,
        "object_im_filter_scope": "Region",
        "object_im_filter_allow_friends": False,
        "world_look_on": False,
        "env_persist": False,
        "camera_disable_wheel_zoom": False,
        "camera_disable_constraints": False,
        "camera_ignore_sim_constraints": False,
        "hover_tips_enabled": False,
        "hover_tips_avatars": False,
        "hover_tips_land": False,
        "hover_tips_all_objects": False,
        "hover_tips_form": "Card",
        "hover_tips_delay": 0.35,
        "hover_tips_group_titles": True,
        "classic_hover_tips": False,
        "floating_text_fade_range": 4,
        "floating_text_background": "Off",
        "floating_text_background_opacity": 0.5,
        "floating_text_hover_highlight": False,
        "avatar_physics": True,
        "avatar_physics_detail": 1,
        "lod_lighten": True,
        "lod_worn_original": False,
        "lod_worn_distance": 3,
        "ssao": 2,
        "ao_method": 0,
        "screen_indirect_light": False,
        "screen_indirect_intensity": 1,
        "env_manual_transition": 1,
        "night_sky": "Real",
        "night_sky_gain": 1,
        "water_enabled": False,
        "water_quality": 1,
        "water_waves": True,
        "dof_enabled": False,
        "dof_focus": "Camera",
        "motion_blur_enabled": False,
        "motion_blur_strength": 0.5,
        "arrows_strafe": False,
        "automatic_fly": True,
        "automatic_land": True,
        "crouch_toggle": False,
        "quickjump": False,
        "walk_backwards_without_turning": False,
        "fly_after_teleport": False,
        "show_back_slurl": True,
        "group_titles": "All",
        "ground_avatar_feet": False,
        "ground_feet_while_moving": False,
        "ground_feet_max_height": 0.25,
        "ground_feet_max_avatars": 5,
        "ground_sit_height": False,
        "ground_sit_max_height": 0.25,
        "ground_sit_experimental_limbs": False,
        "bento_idle": False,
        "lookat_head_pitch": 90,
        "lookat_head_yaw": 90,
        "lookat_static_eyes": False,
        "show_name_tags": True,
        "show_own_name_tag": True,
        "show_friend_name_tags": True,
        "show_other_name_tags": True,
        "temporary_name_tags": False,
        "name_tag_show_seconds": 10,
        "classic_name_tags": False,
        "plate_click": "Nothing",
        "plate_shift_click": "Nothing",
        "plate_ctrl_click": "Nothing",
        "fps_limit": 60,
        "fps_cap": False,
        "lookat_private": False,
        "lookat_private_local": False,
        "lookat_private_point_at": False,
        "lookat_private_edit_beam": False,
        "lookat_limit_distance": False,
        "lookat_max_distance": 1,
        "language_is_public": False,
    }
    looks = {"layers": [], "settings": {}, "favorites": []}
    catalog = {
        "max": 8,
        "tabs": [
            {
                "name": "Legacy",
                "groups": [{"name": "", "entries": [{"id": "Sepia", "name": "Sepia"}]}],
            },
            {
                "name": "Cypher",
                "groups": [
                    {
                        "name": "Color",
                        "entries": [
                            {
                                "id": "aurora:example",
                                "name": "Test style",
                                "defaults": [1],
                                "controls": [
                                    {
                                        "kind": "percent",
                                        "label": "Contrast",
                                        "min": 0,
                                        "max": 2,
                                    }
                                ],
                            }
                        ],
                    }
                ],
            },
            {
                "name": "LUTs",
                "groups": [
                    {
                        "name": "Test collection",
                        "entries": [{"id": "pack:test/sample", "name": "Sample"}],
                    }
                ],
            },
        ],
    }
    graphics = {
        "world_look": looks,
        "values": {**defaults, "ui_scale": 1.1},
        "defaults": defaults,
        "preset": 2,
        "recommended": 1,
        "gpu": "Test GPU",
        "texture_budget_auto_mb": 2048,
        "download_limited": True,
        "download_max": 24,
        "hover_height": 0.25,
        "dedicated_mb": 4096,
        "can_deluxe": False,
    }
    pose = {
        "offset": [12, -2.5, 7],
        "yaw": 0.31,
        "pitch": -0.4,
        "distance": 35.75,
        "roll": 0.21,
    }
    library = {}
    profile_ops = []
    errors = []
    queries, chat, motion, teleport_prompts = [], [], [], []
    scales = []
    heights = []
    sky = [0]
    trees = [True]
    page.on("pageerror", lambda exc: errors.append(str(exc)))

    # Use the real shell, stream and monitor. No request reaches a server.
    def respond(route):
        req = route.request
        if not req.url.startswith(URL):
            return route.abort()
        path = urlsplit(req.url).path
        if not path.startswith("/api/"):
            name = Path(path).name or "index.html"
            folder = ROOT / "admin"
            if name.startswith("cypher-"):
                folder = ASSETS / "branding"
            elif name in {"stars.bin", "milky_way.bin"}:
                folder = ASSETS / "stars"
            return route.fulfill(
                path=folder / name, content_type=mimetypes.guess_type(name)[0]
            )
        if path == "/api/state":
            return route.fulfill(json=STATE)
        if path == "/api/frame":
            return route.fulfill(status=202)  # No GPU needed to test camera input.
        if path == "/api/action":
            body = req.post_data_json
            if body["op"] == "calculate":
                queries.append(body["query"])
                return route.fulfill(json={"lines": ["Local result"]})
            if body["op"] == "say":
                chat.append(body["message"])
            if body["op"] in {"walk", "jump", "stop"}:
                motion.append(body["op"])
            if body["op"] == "inventory":
                return route.fulfill(
                    json={
                        "trail": [{"name": "My Inventory", "folder": "sample-root"}],
                        "rows": [
                            {
                                "name": "First",
                                "kind": "Texture",
                                "favorite": True,
                                "created_at": 1500000000,
                            },
                            {
                                "name": "Second",
                                "kind": "Object",
                                "favorite": False,
                                "created_at": 1700000000,
                            },
                        ],
                        "count": 2,
                        "offset": 0,
                        "limit": 64,
                        "pending": False,
                        "failed": False,
                    }
                )
            if body["op"] == "scene":
                return route.fulfill(
                    json={"origin": STATUS["position"], "objects": [], "nearby": 0}
                )
            if body["op"] == "viewer":
                if body["action"] == "environment":
                    sky.append(body["target"])
                if body["action"] == "draw_trees":
                    trees.append(body["enabled"])
                if body["action"] in ("show_balance", "quickjump"):
                    graphics["values"][body["action"]] = body["enabled"]
                return route.fulfill(
                    json={
                        "environment": sky[-1],
                        "draw_trees": trees[-1],
                        "balance": 42,
                        "show_balance": graphics["values"]["show_balance"],
                        "quickjump": graphics["values"]["quickjump"],
                    }
                )
            if body["op"] == "graphics":
                if body.get("action") == "autotune":
                    action = body["value"]
                    if action != "state":
                        tune_actions.append(action)
                        if action == "start":
                            assert tune["watching"]
                            tune.update(status="lowering", fps=12.4, max_avatars=9)
                        else:
                            assert action in {"stop", "keep"}
                            tune.update(status="off", fps=None)
                    return route.fulfill(json=tune)
                if body.get("action") == "world_looks":
                    return route.fulfill(json=catalog)
                updates = body.get("changes", {})
                if "world_look_stack" in updates:
                    looks["layers"] = updates.pop("world_look_stack")
                    if looks["layers"]:
                        graphics["values"]["world_look_on"] = True
                if "world_look_favorite" in updates:
                    item = updates.pop("world_look_favorite")
                    looks["favorites"] = [item["id"]] if item["star"] else []
                if "world_look_setting" in updates:
                    item = updates.pop("world_look_setting")
                    looks["settings"][item["id"]] = item.get("values", [1])
                if "ui_scale" in updates:
                    scales.append(updates["ui_scale"])
                    if updates["ui_scale"] == 1.12:
                        return route.fulfill(
                            status=400, json={"error": "Test rejection"}
                        )
                if updates.get("draw_distance") == 98:
                    return route.fulfill(status=400, json={"error": "Test rejection"})
                if body.get("action") == "hover":
                    heights.append(body["value"])
                    graphics["hover_height"] = body["value"]
                if body.get("action") == "profile":
                    request = body["value"]
                    assert set(request) <= {"action", "name", "allow_tracing"}
                    name, action = request["name"], request["action"]
                    profile_ops.append(action)
                    profiles = graphics["profiles"]
                    if action == "delete":
                        del library[name]
                    elif action == "load":
                        distance, rt = library[name]
                        assert not rt or request.get("allow_tracing") is True
                        graphics["values"]["draw_distance"] = distance
                    else:
                        assert (action == "replace") == (name in library)
                        library[name] = (
                            graphics["values"]["draw_distance"],
                            graphics["preset"] == 4,
                        )
                    profiles.update(
                        items=[
                            {"name": key, "rt": rt} for key, (_, rt) in library.items()
                        ],
                        selected=None if action == "delete" else name,
                        modified=False,
                    )
                if "preset" in body:
                    if "profiles" in graphics:
                        graphics["profiles"].update(selected=None, modified=False)
                    graphics["preset"] = body["preset"]
                    graphics["values"]["draw_distance"] = (
                        128 if body["preset"] == 3 else 192
                    )
                if updates:
                    if "draw_distance" in updates and "profiles" in graphics:
                        graphics["profiles"]["modified"] = True
                    graphics["preset"] = None
                    graphics["values"].update(updates)
                    if "camera_preset" not in updates and {
                        "camera_offset",
                        "camera_focus_offset",
                    }.intersection(updates):
                        graphics["values"]["camera_preset"] = "Custom"
                return route.fulfill(json=graphics)
            if body["op"] == "camera":
                return route.fulfill(
                    json={"preset": graphics["values"]["camera_preset"], "pose": pose}
                )
        return route.fulfill(json={})

    def category(name):
        page.click(f"[data-pref-page={name}]")

    def camera_event(action):
        def matches(request):
            if request.url != URL + "api/action":
                return False
            body = request.post_data_json
            return body.get("op") == "camera" and any(
                e["action"] == action for e in body["input"]
            )

        return page.expect_request(matches)

    page.set_default_timeout(10000)
    page.route("**/*", respond)
    page.add_init_script("""
        sessionStorage.cypher='fixture';
        window.pad={id:'Synthetic controller',index:0,connected:true,mapping:"standard",axes:[0,0,0,0],
          buttons:Array.from({length:16},()=>({pressed:false}))};
        Object.defineProperty(navigator,"getGamepads",{value:()=>[pad]});
        // A previous web viewer stored only one movement binding.
        if (!localStorage.getItem('cypher-preferences-v1'))
            localStorage.setItem('cypher-preferences-v1', JSON.stringify({'bind-forward':'KeyQ'}));
    """)

    def decide(name, allow=True):
        question = page.locator("#prefConfirm")
        expect(question).to_be_visible()
        expect(question.get_by_role("button", name="Cancel")).to_be_focused()
        if allow:
            question.get_by_role("button", name=name, exact=True).click()
        else:
            page.keyboard.press("Escape")
        expect(question).to_have_count(0)

    def reset_page():
        page.click("#prefsResetPage")
        decide("Reset")

    def answer(dialog):
        if dialog.message == "Teleport test":
            teleport_prompts.append(dialog.message)
        if dialog.type == "prompt":
            return dialog.accept("Sample")
        dialog.accept()

    page.on("dialog", answer)
    page.goto(URL)
    page.wait_for_selector("#manage")
    page.wait_for_function("cypherHostSetting('reset_on_movement') === true")
    if navigation:
        check_navigation(page)
        assert not errors, errors
        return
    assert not page.locator(
        "[data-pref-page=vr], [title*='VR View'], .icon-tabler-device-vision-pro"
    ).count()
    page.click("#settings")
    category("avatars")
    page.click("#prefTabs button:text-is('Names')")
    display = page.locator("#prefsDisplayNames")
    display.uncheck()
    expect(page.locator("#prefsUsernames")).to_be_disabled()
    expect(page.locator("#prefsLegacyNames")).to_be_disabled()
    category("protections")
    guard = page.locator("#prefsAntiSpam")
    amount = page.locator("#prefsSpamAmount")
    expect(amount).to_be_disabled()
    guard.check()
    amount.press("Home")
    expect(amount).to_have_value("1")
    category("chat")
    page.locator("#prefsColonEmote").check()
    page.locator("#prefsCloseOoc").check()
    page.locator("#prefsChatKeepFocus").uncheck()
    page.click("#prefTabs button:text-is('Instant messages')")
    page.locator("#prefsUnreadTitle").check()
    page.locator("#prefsShowYou").check()
    category("inventory")
    order = page.locator("#prefsInvOrder")
    expect(order).to_have_value("name")
    expect(page.locator("#prefsInvTile")).to_be_disabled()
    page.select_option("#prefsInvView", "gallery")
    expect(page.locator("#prefsInvTile")).to_be_enabled()
    expect(page.locator("#prefsInvGroup")).to_be_disabled()
    page.select_option("#prefsInvTile", "96")
    order.select_option("created_at:desc")
    page.locator("#prefsInvHover").check()
    page.locator("#prefsInvFavorites").uncheck()
    page.fill("#prefQuery", "inventory hover tooltips")
    expect(page.locator("#prefsInvHover")).to_be_visible()
    expect(order).to_be_hidden()
    page.fill("#prefQuery", "")
    category("modified")
    expect(order).to_be_visible()
    category("inventory")
    reset_page()
    expect(order).to_have_value("name")
    expect(page.locator("#prefsInvHover")).not_to_be_checked()
    page.click("#prefUndo")
    expect(order).to_have_value("created_at:desc")
    expect(page.locator("#prefsInvHover")).to_be_checked()
    assert page.evaluate("""() => {
        const globalPrefs=JSON.parse(localStorage.getItem('cypher-preferences-v1'));
        return !Object.keys(globalPrefs).some(k=>k.startsWith('prefsInv'));
    }""")
    category("rendering")
    mode, quality = page.locator("#renderMode"), page.locator("#quality")
    quality.select_option("fullhd")
    expect(page.locator("#recommend")).to_contain_text("1920 × 1080")
    modal = page.locator("#prefPresetDialog")
    field = modal.get_by_role("textbox", name="Preset name")
    page.click("#prefsSave")
    expect(field).to_be_focused()
    field.fill("x" * 65)
    expect(modal.get_by_role("button", name="Save")).to_be_disabled()
    field.fill("  Sample  ")
    field.press("Enter")
    expect(page.locator("#prefsPreset")).to_have_value("Sample")
    page.click("#prefsDelete")
    page.keyboard.press("Escape")
    expect(modal).to_have_count(0)
    mode.select_option("preview")
    expect(quality.locator("[value=fullhd]")).to_be_disabled()
    expect(quality).to_have_value("high")
    quality.select_option("low")
    page.reload()
    page.click("#settings")
    category("avatars")
    page.click("#prefTabs button:text-is('Names')")
    expect(display).not_to_be_checked()
    reset_page()
    expect(page.locator("#prefsLegacyNames")).to_be_enabled()
    category("protections")
    expect(guard).to_be_checked()
    expect(amount).to_have_value("1")
    reset_page()
    expect(guard).not_to_be_checked()
    expect(amount).to_have_value("10")
    page.click("#prefUndo")
    expect(amount).to_have_value("1")
    reset_page()
    category("chat")
    expect(page.locator("#prefsUnreadTitle")).to_be_checked()
    expect(page.locator("#prefsChatKeepFocus")).not_to_be_checked()
    expect(page.locator("#prefsCloseOoc")).to_be_checked()
    reset_page()
    expect(page.locator("#prefsShowYou")).not_to_be_checked()
    expect(page.locator("#prefsChatKeepFocus")).to_be_checked()
    print(
        "PASS names, chat and local flood preferences, dependencies, reload, reset and undo"
    )
    category("layout")
    scale = page.locator("#prefsScale")
    expect(scale).to_have_value("100")
    scale.press("ArrowLeft")
    expect(scale).to_have_value("99")
    category("rendering")
    expect(mode).to_have_value("preview")
    expect(quality).to_have_value("low")
    mode.select_option("native")
    expect(quality).to_have_value("fullhd")
    quality.select_option("medium")
    mode.select_option("preview")
    page.select_option("#prefsPreset", "Sample")
    expect(mode).to_have_value("native")
    expect(quality).to_have_value("fullhd")
    mode.select_option("preview")
    expect(quality).to_have_value("low")
    reset_page()
    expect(mode).to_have_value("native")
    expect(quality).to_have_value("auto")
    page.click("#prefUndo")
    expect(mode).to_have_value("preview")
    expect(quality).to_have_value("low")
    mode.select_option("native")
    expect(quality).to_have_value("fullhd")
    # The first session used a worker without name options. A newer worker
    # must reuse the same controls without overwriting this device’s choices.
    defaults.update(
        use_display_names=True,
        legacy_username_format=True,
        show_usernames=True,
        trim_resident=True,
        display_name_notices=False,
        plates_hover_expand=True,
        relation_names=True,
        tag_friend=[130, 40, 75, 102],
        tag_me=[255, 255, 255, 255],
        tag_match=[10, 11, 12, 255],
        plates_friend_tint=False,
        contact_markers=False,
        contact_marker_anchor="AboveName",
    )
    graphics["values"].update(
        {k: v for k, v in defaults.items() if k not in graphics["values"]}
    )
    page.reload()
    page.click("#settings")
    print("PASS Full HD and preview quality, reload, presets, reset and undo")
    category("layout")
    expect(scale).to_have_value("110")
    assert scales == []
    scale.press("ArrowRight")
    expect(scale).to_be_enabled()
    assert graphics["values"]["ui_scale"] == 1.11
    scale.press("ArrowRight")
    expect(scale).to_have_value("111")
    reset_page()
    expect(scale).to_have_value("100")
    page.click("#prefUndo")
    expect(scale).to_have_value("111")
    assert scales == [1.11, 1.12, 1, 1.11]
    assert (
        page.evaluate("JSON.parse(localStorage['cypher-preferences-v1']).prefsScale")
        == "99"
    )
    reset_page()
    expect(scale).to_have_value("100")
    print("PASS browser and hosted UI scales stay separate, reject, reset and undo")
    category("graphics")
    expect(page.locator("#renderMode")).to_be_hidden()
    expect(page.locator("[data-native-level='4']")).to_be_disabled()
    tracing = page.locator("#native-rt_enabled")
    expect(tracing).to_be_disabled()
    distance = page.locator("#native-draw_distance")
    distance.press("ArrowRight")
    expect(distance).to_be_enabled()
    assert graphics["values"]["draw_distance"] == 97
    distance.press("ArrowRight")
    expect(page.locator("#nativeGraphicsStatus")).to_have_text("Test rejection")
    expect(distance).to_have_value("97")
    graphics["can_deluxe"] = True
    page.click("[data-native-level='3']")
    expect(distance).to_have_value("128")
    page.click("[data-native-level='4']")
    # A host-side change while the modal is open invalidates the decision.
    graphics["values"]["draw_distance"] = 127
    page.evaluate("document.dispatchEvent(new Event('cypher-native-settings-changed'))")
    expect(distance).to_have_value("127")
    decide("Enable")
    expect(distance).to_be_enabled()
    assert graphics["preset"] == 3
    page.click("[data-native-level='4']")
    decide("Enable")
    expect(distance).to_have_value("192")
    page.click("#nativeSave")
    field.fill("Sample")
    field.press("Enter")
    page.click("[data-native-level='3']")
    expect(distance).to_have_value("128")
    # Restoring a named level must use the native preset op, including hidden
    # effects. The mock clears the level for simple field patches.
    profile = page.locator("#nativeProfile")
    profile.select_option("Sample")
    decide("Enable", allow=False)
    expect(profile).to_have_value("")
    assert graphics["preset"] == 3
    profile.select_option("Sample")
    decide("Enable", allow=True)
    expect(distance).to_have_value("192")
    assert graphics["preset"] == 4
    graphics["profiles"] = {"items": [], "modified": False, "selected": None}
    page.click("[data-native-level='3']")
    expect(page.locator("#nativeUpdate")).to_be_visible()
    expect(profile.locator("option[value='local:Sample']")).to_have_count(1)
    page.click("#nativeSave")
    field.fill("Sample")
    field.press("Enter")
    expect(profile).to_have_value("host:Sample")
    page.click("#nativeSave")
    field.press("Enter")
    expect(modal.get_by_role("button", name="Cancel")).to_be_focused()
    page.keyboard.press("Escape")
    expect(modal).to_have_count(0)
    distance.press("ArrowRight")
    expect(profile.locator("option:checked")).to_have_text("Sample (modified)")
    page.click("#nativeUpdate")
    expect(profile.locator("option:checked")).to_have_text("Sample")
    assert library["Sample"][0] == 129
    page.click("[data-native-level='4']")
    decide("Enable")
    expect(distance).to_have_value("192")
    page.click("#nativeSave")
    field.fill("<test>")
    field.press("Enter")
    expect(profile).to_have_value("host:<test>")
    expect(profile.locator("test")).to_have_count(0)
    profile.select_option("host:Sample")
    expect(distance).to_have_value("129")
    profile.select_option("host:<test>")
    decide("Enable", allow=False)
    expect(profile).to_have_value("host:Sample")
    assert profile_ops == ["save", "replace", "save", "load"]
    profile.select_option("host:<test>")
    decide("Enable", allow=True)
    expect(distance).to_have_value("192")
    page.click("#nativeDelete")
    modal.get_by_role("button", name="Delete").click()
    expect(profile.locator("option[value='host:<test>']")).to_have_count(0)
    assert profile_ops[-2:] == ["load", "delete"]
    print(
        "PASS host graphic presets, browser fallback, validation, save, replace, RT consent and delete"
    )
    page.click("[data-native-level='3']")
    expect(distance).to_have_value("128")
    reset_page()
    expect(distance).to_have_value("96")
    page.click("#prefUndo")
    expect(distance).to_have_value("128")
    print("PASS graphics presets, rejected edit rollback, reset and undo")

    def tab(name):
        page.click(f"#prefTabs button:text-is('{name}')")

    tab("Quality")
    budget = page.locator("#native-texture_budget_mb")
    expect(budget).to_be_hidden()
    expect(budget.locator("xpath=..").locator("output")).to_contain_text("2,048 MB")
    page.uncheck("#native-texture_budget_auto")
    expect(budget).to_have_value("1024")
    budget.press("Home")
    expect(budget).to_be_enabled()
    assert graphics["values"]["texture_budget_mb"] == 256
    page.check("#native-texture_budget_auto")
    expect(budget).to_be_hidden()

    expect(page.locator("#native-lod_worn_distance")).to_be_disabled()
    page.check("#native-lod_worn_original")
    expect(page.locator("#native-lod_worn_distance")).to_be_enabled()
    page.uncheck("#native-avatar_physics")
    expect(distance).to_be_enabled()
    expect(page.locator("#native-avatar_physics_detail")).to_be_disabled()
    tab("Light")
    indirect = page.locator("#native-screen_indirect_intensity")
    expect(indirect).to_be_disabled()
    page.select_option("#native-ao_method", "1")
    page.check("#native-screen_indirect_light")
    expect(indirect).to_be_enabled()
    assert graphics["values"]["ao_method"] == 1
    tab("Sky and environment")
    expect(page.locator("#prefsTimeOfDay")).to_be_hidden()
    page.select_option("#native-night_sky", "Legacy")
    expect(distance).to_be_enabled()
    expect(page.locator("#native-night_sky_gain")).to_be_disabled()
    tab("Reflections and water")
    page.check("#native-water_enabled")
    page.select_option("#native-water_quality", "3")
    expect(distance).to_be_enabled()
    assert graphics["values"]["water_quality"] == 3
    tab("Image")
    fsr = page.locator("#native-fsr_quality")
    expect(fsr).to_be_disabled()
    page.select_option("#native-antialiasing", "7")
    fsr.select_option("3")
    expect(fsr).to_be_enabled()
    assert graphics["values"]["fsr_quality"] == 3
    tab("Smoothness")
    render_scale = page.locator("#native-render_scale_percent")
    expect(render_scale).to_be_disabled()
    tab("Image")
    page.select_option("#native-antialiasing", "5")
    tab("Smoothness")
    expect(render_scale).to_be_enabled()
    page.check("#native-render_scale_auto")
    expect(distance).to_be_enabled()
    expect(render_scale).to_be_disabled()
    tab("Parcels")
    page.select_option("#native-parcel_visibility_mode", "Always")
    tab("Ray tracing")
    tracing.click()
    decide("Enable", allow=False)
    expect(tracing).not_to_be_checked()
    assert not graphics["values"]["rt_enabled"]
    tracing.check()
    decide("Enable")
    lamps = page.locator("#native-rt_shadow_lamps")
    expect(lamps).to_be_disabled()
    page.check("#native-rt_lights")
    expect(lamps).to_be_enabled()
    expect(page.locator("#native-rt_reflections")).to_be_disabled()
    assert graphics["values"]["parcel_visibility_mode"] == "Always"
    tab("Image")
    page.check("#native-dof_enabled")
    page.select_option("#native-dof_focus", "Click")
    page.check("#native-dof_show_focus_point")
    page.check("#native-motion_blur_enabled")
    expect(page.locator("#native-motion_blur_strength")).to_be_enabled()
    assert graphics["values"]["dof_focus"] == "Click"
    assert graphics["values"]["dof_show_focus_point"]
    category("appearance")
    tab("Skin")
    opacity = page.locator("#native-chat_bubble_opacity")
    opacity.press("End")
    expect(opacity).to_be_enabled()
    assert graphics["values"]["chat_bubble_opacity"] == 1
    category("layout")
    tab("Hover tips")
    tips = page.locator("#native-hover_tips_enabled")
    avatars = page.locator("#native-hover_tips_avatars")
    form = page.locator("#native-hover_tips_form")
    expect(form).to_be_disabled()
    avatars.check()
    expect(form).to_be_enabled()
    expect(page.locator("#native-hover_tips_land")).to_be_disabled()
    form.select_option("Readout")
    tips.check()
    expect(avatars).to_be_disabled()
    page.select_option("#native-hover_tips_all_objects", "true")
    page.check("#native-hover_tips_land")
    delay = page.locator("#native-hover_tips_delay")
    expect(delay).to_be_enabled()
    delay.press("End")
    expect(tips).to_be_enabled()
    assert graphics["values"]["hover_tips_form"] == "Readout"
    assert graphics["values"]["hover_tips_delay"] == 6
    assert graphics["values"]["hover_tips_all_objects"] is True
    graphics["values"]["hover_tips_enabled"] = False
    page.evaluate("document.dispatchEvent(new Event('cypher-native-settings-changed'))")
    expect(tips).not_to_be_checked()
    expect(avatars).to_be_enabled()
    background = page.locator("#native-floating_text_background")
    expect(background.locator("option[value=Hovered]")).to_be_disabled()
    page.check("#native-floating_text_hover_highlight")
    background.select_option("Hovered")
    expect(page.locator("#native-floating_text_background_opacity")).to_be_enabled()
    reset_page()
    expect(background).to_have_value("Off")
    expect(page.locator("#viewerBalance")).to_be_hidden()
    category("chat")
    tab("Nearby chat")
    expect(page.locator("#native-typing_bubbles")).to_be_disabled()
    page.check("#native-chat_bubbles")
    page.check("#native-typing_bubbles")
    page.uncheck("#native-chat_bubbles_hide_console")
    page.check("#native-object_chat_bubbles")
    page.uncheck("#native-chat_mention_autocomplete")
    page.check("#native-compact_automated_chat")
    tab("Instant messages")
    page.select_option("#native-conversation_unread_mark", "Glow")
    page.uncheck("#native-flash_unread_conversations")
    page.uncheck("#native-toast_im")
    expect(page.locator("#native-toast_im")).to_be_enabled()
    expect(page.locator("#native-im_toast_seconds")).to_be_disabled()
    page.check("#native-toast_group_im")
    expect(page.locator("#native-im_toast_seconds")).to_be_enabled()
    assert (
        graphics["values"]["typing_bubbles"]
        and graphics["values"]["object_chat_bubbles"]
    )
    assert graphics["values"]["conversation_unread_mark"] == "Glow"
    assert not graphics["values"]["flash_unread_conversations"]
    assert graphics["values"]["toast_group_im"]
    assert not graphics["values"]["chat_mention_autocomplete"]
    assert graphics["values"]["compact_automated_chat"]
    reset_page()
    expect(page.locator("#native-toast_im")).to_be_checked()
    category("aurora")
    tab("World and interface")
    style_tags = page.locator("#style-classic_name_tags")
    style_ambient = page.locator("#style-colored_sky_ambient")
    style_tags.select_option("true")
    expect(page.locator("#native-classic_name_tags")).to_be_checked()
    style_ambient.select_option("true")
    expect(page.locator("#native-colored_sky_ambient")).to_be_checked()
    page.select_option("#native-beams_style", "Legacy")
    page.select_option("#native-lookat_style", "Legacy")
    expect(style_tags).to_be_enabled()
    assert graphics["values"]["beams_style"] == "Legacy"
    assert graphics["values"]["lookat_style"] == "Legacy"
    assert not graphics["values"]["lookat_private_edit_beam"]
    assert not graphics["values"]["lookat_show_targets"]
    assert graphics["values"]["beams_show"]
    category("modified")
    for key in ("classic_name_tags", "colored_sky_ambient"):
        expect(page.locator(f"[data-native={key}]:visible")).to_have_count(1)
    category("aurora")
    reset_page()
    expect(page.locator("#native-lookat_style")).to_have_value("Aurora")
    expect(page.locator("#native-beams_style")).to_have_value("Aurora")
    expect(page.locator("#native-classic_name_tags")).not_to_be_checked()
    expect(page.locator("#native-colored_sky_ambient")).not_to_be_checked()
    page.select_option("#native-volumetric_clouds", "true")
    tab("Behavior")
    page.select_option("#native-synchronize_animations", "true")
    expect(page.locator("#native-synchronize_animations")).to_be_enabled()
    assert graphics["values"]["volumetric_clouds"] is True
    assert graphics["values"]["synchronize_animations"] is True
    print(
        "PASS native LOD, physics, light, sky, water, lens, balance, hover text and chat"
    )
    print(
        "PASS FSR, scale, parcel filtering, ray tracing hardware and consent, animation clock"
    )
    # Privacy updates use the same host dispatch, but never become part of
    # graphics presets. Reset and undo target just the selected category.
    category("privacy")
    scope = page.locator("#native-object_im_filter_scope")
    expect(scope).to_be_disabled()
    page.check("#native-object_im_filter_on")
    scope.select_option("Parcel")
    expect(scope).to_be_enabled()
    assert graphics["values"]["object_im_filter_scope"] == "Parcel"
    distance_limit = page.locator("#native-lookat_max_distance")
    expect(distance_limit).to_be_disabled()
    page.check("#native-lookat_limit_distance")
    expect(distance_limit).to_be_enabled()
    distance_limit.press("ArrowRight")
    expect(distance_limit).to_be_enabled()
    assert graphics["values"]["lookat_max_distance"] == 2
    page.check("#native-lookat_private")
    expect(distance_limit).to_be_enabled()
    page.check("#native-language_is_public")
    expect(distance_limit).to_be_enabled()
    saved = page.evaluate(
        """JSON.parse(localStorage['cypher-preferences-v1']).nativeProfiles[0][1]"""
    )
    assert not any(k.startswith("lookat") or k == "language_is_public" for k in saved)
    reset_page()
    expect(page.locator("#native-lookat_private")).not_to_be_checked()
    expect(distance_limit).to_be_disabled()
    assert graphics["values"]["draw_distance"] == 128
    page.click("#prefUndo")
    expect(distance_limit).to_have_value("2")
    assert (
        graphics["values"]["lookat_private"]
        and graphics["values"]["language_is_public"]
    )

    category("avatars")
    page.click("#prefTabs button:text-is('Name tags')")
    seconds = page.locator("#native-name_tag_show_seconds")
    expect(seconds).to_be_disabled()
    page.check("#native-temporary_name_tags")
    expect(seconds).to_be_enabled()
    page.uncheck("#native-show_own_name_tag")
    page.uncheck("#native-plates_hover_expand")
    expect(page.locator("#native-contact_marker_anchor")).to_be_disabled()
    page.check("#native-contact_markers")
    page.select_option("#native-contact_marker_anchor", "Body")
    color = page.locator("#native-tag_friend input[type=color]")
    alpha = page.locator("#native-tag_friend input[type=range]")
    expect(color).to_have_value("#82284b")
    expect(alpha).to_have_value("102")
    expect(color).to_be_enabled()
    color.evaluate(
        "el=>{el.value='#102030';el.dispatchEvent(new Event('change',{bubbles:true}))}"
    )
    expect(color).to_be_enabled()
    assert graphics["values"]["tag_friend"] == [16, 32, 48, 102]
    alpha.press("End")
    expect(color).to_be_enabled()
    assert graphics["values"]["tag_friend"] == [16, 32, 48, 255]
    page.uncheck("#native-relation_names")
    expect(color).to_be_disabled()
    page.check("#native-plates_friend_tint")
    expect(color).to_be_enabled()
    expect(page.locator("#native-tag_match input[type=color]")).to_be_disabled()
    assert graphics["values"]["contact_marker_anchor"] == "Body"
    assert not graphics["values"]["plates_hover_expand"]
    for key, value in [
        ("plate_click", "OfferTeleport"),
        ("plate_click", "Profile"),
        ("plate_shift_click", "InstantMessage"),
        ("plate_ctrl_click", "Menu"),
    ]:
        page.select_option("#native-" + key, value)
        expect(seconds).to_be_enabled()
        assert graphics["values"][key] == value
    page.check("#native-classic_name_tags")
    expect(seconds).to_be_enabled()
    expect(style_tags).to_have_value("true")
    expect(page.locator("#native-plate_ctrl_click")).to_be_disabled()
    expect(page.locator("#native-plates_hover_expand")).to_be_disabled()
    expect(color).to_be_disabled()
    expect(page.locator("#native-tag_match input[type=color]")).to_be_enabled()
    assert not page.evaluate("cypherHostSetting('show_own_name_tag')")
    page.click("#prefTabs button:text-is('Names')")
    expect(display).to_be_visible()
    expect(display).to_be_checked()
    display.uncheck()
    expect(display).to_be_enabled()
    expect(page.locator("#native-display_name_notices")).to_be_disabled()
    expect(page.locator("#prefsUsernames")).to_be_disabled()
    assert not graphics["values"]["use_display_names"]
    display.check()
    page.uncheck("#prefsLegacyNames")
    page.uncheck("#prefsTrimResident")
    page.check("#native-display_name_notices")
    page.select_option("#native-group_titles", "Mine")
    assert graphics["values"]["display_name_notices"]
    assert not graphics["values"]["legacy_username_format"]
    assert page.evaluate(
        "!Object.hasOwn(JSON.parse(localStorage['cypher-preferences-v1']),'prefsLegacyNames')"
    )
    print("PASS hosted names, RGBA opacity, markers, plate hover and teleport option")
    expect(seconds).to_be_enabled()
    page.click("#prefTabs button:text-is('Look-at targets')")
    expect(page.locator("#native-lookat_show_names")).to_be_disabled()
    page.check("#native-lookat_show_targets")
    page.select_option("#native-lookat_show_names", "4")
    page.check("#native-lookat_lines")
    # A host edit briefly disables other inputs. Playwright's press()
    # does not wait for the target to become enabled as check() does.
    yaw = page.locator("#native-lookat_head_yaw")
    expect(yaw).to_be_enabled()
    yaw.press("End")
    expect(seconds).to_be_enabled()
    page.click("#prefTabs button:text-is('Animations')")
    feet = page.locator("#native-ground_feet_max_height")
    expect(feet).to_be_disabled()
    expect(page.locator("#native-ground_feet_max_avatars")).to_be_enabled()
    page.check("#native-ground_avatar_feet")
    expect(feet).to_be_enabled()
    feet.press("End")
    expect(feet).to_be_enabled()
    expect(page.locator("#native-ground_sit_experimental_limbs")).to_be_disabled()
    page.check("#native-ground_sit_height")
    expect(page.locator("#native-ground_sit_experimental_limbs")).to_be_enabled()
    assert graphics["values"]["group_titles"] == "Mine"
    assert "texture_budget_mb" not in saved and "texture_budget_auto" not in saved
    assert graphics["values"]["lookat_show_names"] == 4
    assert graphics["values"]["lookat_head_yaw"] == 120
    assert graphics["values"]["ground_feet_max_height"] == 1
    reset_page()
    expect(page.locator("#native-show_own_name_tag")).to_be_checked()
    expect(page.locator("#native-plate_ctrl_click")).to_have_value("Nothing")
    expect(page.locator("#prefsLegacyNames")).to_be_checked()
    expect(color).to_have_value("#82284b")
    expect(alpha).to_have_value("102")

    category("accessibility")
    expect(page.locator("#prefsCursorSize")).to_be_disabled()
    page.select_option("#prefsCursor", "Ring")
    page.locator("#prefsCursorSize").press("End")
    page.select_option("#prefsTouchCursor", "Click")
    page.select_option("#prefsScroll", "extra")
    check_scroll_controls(page)
    assert page.evaluate("""async () => {
        const sheet = getComputedStyle(document.documentElement);
        for(const key of ["pointer","touch","sit","play","grab"]){
            const css = sheet.getPropertyValue("--world-cursor-" + key);
            const url=css.match(/blob:[^")]+/)?.[0];
            if(!url) return false;
            const image=new Image();
            image.src=url;
            await image.decode();
            if(image.width !== (key==="pointer"?64:32))return false;
        }
        return document.documentElement.classList.contains("extraWideScroll")
    }""")
    reset_page()
    expect(page.locator("#prefsCursorSize")).to_be_disabled()
    print(
        "PASS native pointer and touch cursors, badge images, extra-wide scroll bars and reset"
    )
    category("controls")
    double = page.locator("#prefsGroundDoubleClick")
    hosted_double = page.locator("#native-double_click")
    expect(double).to_have_value("host")
    hosted_double.select_option("Run")
    expect(hosted_double).to_be_enabled()
    double.select_option("sit")
    expect(hosted_double).to_be_hidden()
    assert graphics["values"]["double_click"] == "Run"
    assert (
        page.evaluate(
            "JSON.parse(localStorage['cypher-preferences-v1']).prefsGroundDoubleClick"
        )
        == "sit"
    )
    double.select_option("host")
    expect(hosted_double).to_be_visible()
    expect(hosted_double).to_have_value("Run")
    click_options = (
        "block_click_sit",
        "rigged_click_animesh",
        "rigged_click_own",
        "rigged_click_others",
    )
    for option in click_options:
        control = page.locator("#native-" + option)
        control.set_checked(not defaults[option])
        expect(control).to_be_enabled()
        assert graphics["values"][option] is not defaults[option]
    page.uncheck("#native-show_back_slurl")
    expect(page.locator("#native-show_back_slurl")).to_be_enabled()
    page.check("#native-mmo_mouse_buttons")
    assert not graphics["values"]["show_back_slurl"]
    page.uncheck("#native-automatic_fly")
    page.check("#native-crouch_toggle")
    page.check("#native-arrows_strafe")
    expect(page.locator("#native-arrows_strafe")).to_be_enabled()
    assert page.evaluate(
        "cypherHostSetting('arrows_strafe') && cypherHostSetting('mmo_mouse_buttons')"
    )
    reset_page()
    expect(page.locator("#native-arrows_strafe")).not_to_be_checked()
    assert all(graphics["values"][key] is defaults[key] for key in click_options)
    expect(hosted_double).to_have_value("Nothing")
    assert graphics["values"]["show_back_slurl"]
    print(
        "PASS hosted double-click, local Sit override, block click-to-sit and rigged click options"
    )
    expect(page.locator("#native-automatic_fly")).to_be_checked()
    expect(page.locator("#native-crouch_toggle")).not_to_be_checked()

    category("network")
    downloads = page.locator("#native-downloads_at_once")
    mode = page.locator("#native-download_connections")
    expect(mode.locator("option[value=Adaptive]")).to_be_disabled()
    expect(downloads).to_be_hidden()
    mode.select_option("Custom")
    expect(downloads).to_be_enabled()
    downloads.press("End")
    expect(downloads).to_be_enabled()
    assert graphics["values"]["downloads_at_once"] == 24
    page.check("#native-no_neighbour_regions")
    expect(mode).to_be_enabled()
    assert graphics["values"]["no_neighbour_regions"]
    graphics.update(download_limited=False, download_max=192)
    mode.select_option("Limited")
    expect(downloads).to_be_hidden()
    expect(mode.locator("option[value=Adaptive]")).to_be_enabled()
    reset_page()
    expect(mode).to_have_value("Automatic")
    category("fun")
    page.check("#native-plates_jiggle")
    page.check("#native-plates_click_combo")
    category("accessibility")
    page.check("#native-reduce_motion")
    category("fun")
    expect(page.locator("[data-settings=fun] p")).to_contain_text("Plates stay still")
    reset_page()
    expect(page.locator("#native-plates_click_combo")).not_to_be_checked()
    category("accessibility")
    page.uncheck("#native-reduce_motion")
    expect(page.locator("#native-reduce_motion")).to_be_enabled()
    print(
        "PASS host download limits, region load preference, name plate effects and reduced motion"
    )
    category("build")
    tab("New objects")
    depth = page.locator("#native-build_new_prim_size input").nth(1)
    depth.fill("2.75")
    depth.press("Tab")
    expect(depth).to_be_enabled()
    assert graphics["values"]["build_new_prim_size"] == [0.5, 2.75, 0.5]
    depth.fill("11")
    depth.press("Tab")
    expect(depth).to_have_value("2.75")
    tab("Editing")
    page.check("#native-build_select_owned_only")
    page.check("#native-build_select_movable_only")
    hide_beam = graphics["values"]["lookat_private_edit_beam"]
    page.uncheck("#native-beams_show")
    grid = page.locator("#native-build_grid_resolution")
    expect(grid).to_be_enabled()
    assert not graphics["values"]["beams_show"]
    assert graphics["values"]["lookat_private_edit_beam"] == hide_beam
    grid.fill("0.125")
    grid.press("Tab")
    expect(grid).to_be_enabled()
    assert graphics["values"]["build_grid_resolution"] == 0.125
    angle = page.locator("#prefsBuildRotationStep")
    decimals = page.locator("#prefsBuildDecimalPrecision")
    page.evaluate("""() => {
        window.buildEvents = [];
        document.addEventListener('cypher-build-settings', () =>
            buildEvents.push([cypherBuildSetting('rotation_step'),
                              cypherBuildSetting('decimal_precision')]));
    }""")
    host_before = dict(graphics["values"])
    expect(angle).to_have_value("1")
    expect(decimals).to_have_value("5")
    angle.fill("0.01")
    angle.press("Enter")
    angle.fill("359.99")
    angle.press("Tab")
    for invalid in ("", "0", "360", "12.345"):
        angle.fill(invalid)
        angle.press("Tab")
        expect(angle).to_have_value("359.99")
    angle.fill("15")
    angle.press("Escape")
    expect(angle).to_have_value("359.99")
    angle.fill("22.5")
    angle.press("Enter")
    decimals.press("Home")
    decimals.press("End")
    expect(decimals.locator("xpath=..").locator("output")).to_have_text("7")
    assert page.evaluate("buildEvents") == [
        [0.01, 5],
        [359.99, 5],
        [22.5, 5],
        [22.5, 0],
        [22.5, 7],
    ]
    assert graphics["values"] == host_before
    reset_page()
    expect(grid).to_have_value("0.5")
    expect(angle).to_have_value("1")
    expect(decimals).to_have_value("5")
    assert page.evaluate("buildEvents.at(-1)") == [1, 5]
    assert graphics["values"]["build_new_prim_size"] == [0.5] * 3
    assert not graphics["values"]["build_select_movable_only"]
    assert not graphics["values"]["build_select_owned_only"]
    assert graphics["values"]["beams_show"]
    page.click("#prefUndo")
    expect(grid).to_have_value("0.125")
    expect(angle).to_have_value("22.5")
    expect(decimals).to_have_value("7")
    assert page.evaluate("buildEvents.at(-1)") == [22.5, 7]
    category("modified")
    expect(angle).to_be_visible()
    expect(decimals).to_be_visible()
    category("build")
    reset_page()
    expect(grid).to_have_value("0.5")
    angle.fill("45")
    angle.press("Enter")
    decimals.press("Home")
    print("PASS Build size, filters, grid, local angle and precision, reset and undo")
    category("camera")
    axis = page.locator("#native-camera_offset input").first
    axis.fill("-4.25")
    axis.press("Tab")
    expect(page.locator("#native-camera_preset")).to_have_value("Custom")
    assert graphics["values"]["camera_offset"] == [-4.25, 0.125, 1]
    page.click("#prefTabs button:text-is('Behavior')")
    limits = ("camera_disable_constraints", "camera_ignore_sim_constraints")
    for key in limits:
        control = page.locator("#native-" + key)
        control.check()
        expect(control).to_be_enabled()
        assert graphics["values"][key]
    for key in limits:
        del graphics["values"][key]
    # Restricted sessions omit camera limits. Their reset patch must
    # exclude locked settings even when the host still supplies defaults.
    page.evaluate("document.dispatchEvent(new Event('cypher-native-settings-changed'))")
    for key in limits:
        expect(page.locator("#native-" + key)).to_be_hidden()
    page.check("#prefsWheelOff")
    expect(page.locator("#prefsWheelOff")).to_be_enabled()
    assert graphics["values"]["camera_disable_wheel_zoom"]
    expect(page.locator("#prefsZoomSpeed")).to_be_disabled()
    page.uncheck("#prefsWheelOff")
    page.uncheck("#native-reset_on_movement")
    page.check("#native-click_avatar_keeps_camera")
    follow = page.locator("#native-third_person_follow_intensity")
    expect(follow).to_be_disabled()
    page.select_option("#native-third_person_follow_joint", "Head")
    expect(follow).to_be_enabled()
    assert page.evaluate(
        "!cypherHostSetting('reset_on_movement') && cypherHostSetting('click_avatar_keeps_camera')"
    )
    page.click("#prefTabs button:text-is('Mouselook')")
    shape = page.locator("#prefsCrosshairShape")
    expect(page.locator("#prefsCrosshairGap")).to_be_disabled()
    shape.select_option("cross")
    expect(page.locator("#prefsCrosshairGap")).to_be_enabled()
    expect(page.locator(".crosshairSwatch svg")).to_have_count(2)
    expect(page.locator(".crosshairSwatch svg").first).to_have_css("width", "64px")
    expect(page.locator("#worldCrosshair rect")).to_have_count(8)
    page.check("#prefsCrosshairCenter")
    expect(page.locator("#worldCrosshair circle")).to_have_count(2)
    picture = page.locator(".crosshairSwatch").screenshot()
    shape.select_option("image")
    with page.expect_file_chooser() as chooser:
        page.click("button:text-is('Choose image…')")
    chooser.value.set_files(
        {"name": "synthetic-crosshair.png", "mimeType": "image/png", "buffer": picture}
    )
    expect(page.locator("#worldCrosshair image")).to_have_attribute(
        "href", re.compile("^blob:")
    )
    assert page.evaluate("""() => {
       const saved = localStorage['cypher-preferences-v1'];
       return JSON.parse(saved).prefsCrosshairImage.startsWith('iVBORw0KGgo') && !saved.includes('synthetic-crosshair.png')
    }""")
    markers = page.locator("#native-mouselook_iff_range")
    expect(markers).to_be_disabled()
    page.check("#native-mouselook_combat")
    page.check("#native-mouselook_iff")
    expect(markers).to_be_enabled()
    markers.press("End")
    expect(markers).to_be_enabled()
    assert graphics["values"]["mouselook_iff_range"] == 500
    page.check("#native-show_interface_in_mouselook")
    page.uncheck("#native-show_mouselook_instructions")
    expect(page.locator("#native-show_mouselook_instructions")).to_be_enabled()
    assert graphics["values"]["show_interface_in_mouselook"]
    assert not graphics["values"]["show_mouselook_instructions"]
    page.uncheck("#native-enable_mouselook")
    expect(page.locator("#native-show_interface_in_mouselook")).to_be_disabled()
    expect(page.locator("#native-enable_mouselook")).to_be_enabled()
    expect(page.locator("#native-wheel_exits_mouselook")).to_be_disabled()
    expect(markers).to_be_disabled()
    print(
        "PASS native mouselook aids, look-at markers, chat bubbles and texture memory"
    )
    reset_page()
    expect(page.locator("#native-wheel_exits_mouselook")).to_be_enabled()
    expect(shape).to_have_value("dot")
    assert not page.evaluate(
        "JSON.parse(localStorage['cypher-preferences-v1']).prefsCrosshairImage"
    )
    expect(page.locator("#worldCrosshair rect")).to_have_count(0)
    assert graphics["values"]["third_person_follow_joint"] is None
    assert not set(limits).intersection(graphics["values"])
    print(
        "PASS world styles, shared name tags and ambient color, beam visibility, teleport origin and camera limits"
    )
    assert (
        graphics["values"]["camera_offset"] == defaults["camera_offset"]
        and graphics["values"]["camera_preset"] == "Rear"
    )
    assert graphics["values"]["draw_distance"] == 128
    assert not set(saved).intersection(
        {
            "plate_click",
            "camera_offset_scale",
            "show_own_name_tag",
            "arrows_strafe",
            "reset_on_movement",
        }
    )
    print(
        "PASS host camera, control gestures, avatar tags, plate actions and graphics independence"
    )

    category("confirmations")
    page.evaluate("cypherConfirmTeleport('Teleport test')")
    page.uncheck("#prefsConfirmTeleports")
    page.evaluate("cypherConfirmTeleport('Teleport test')")
    assert teleport_prompts == ["Teleport test"]
    reset_page()
    expect(page.locator("#prefsConfirmTeleports")).to_be_checked()
    category("commands")
    expect(page.locator("#prefsCmdDistance")).to_be_disabled()
    assert page.evaluate("cypherCommand('fps 20')===undefined")
    page.check("#prefsCommands")
    page.fill("#prefsCmdDistance", "fps")
    page.locator("#prefsCmdDistance").press("Tab")
    expect(page.locator("#prefsCmdDistance")).to_have_value("dd")
    page.fill("#prefsCmdDistance", "range")
    page.locator("#prefsCmdDistance").press("Tab")
    category("gamepad")
    expect(page.locator("#prefsPadEnabled")).not_to_be_checked()
    expect(page.locator("#padDeviceStatus")).to_have_text("Synthetic controller")
    expect(page.locator("#padAvatarX")).to_have_value("4")
    expect(page.locator("#padLookX")).to_have_value("1.875")
    page.check("#prefsPadEnabled")
    page.click("#prefTabs button:text-is('Map controls')")
    expect(page.locator("#padAvatarJump")).to_have_value("1")
    page.select_option("#padAvatarJump", "0")
    category("game-controls")
    expect(page.locator("#padAvatarEnabled")).to_be_checked()
    page.click("#prefTabs button:text-is('Device options')")
    page.evaluate("pad.axes[0]=0.125")
    page.click("#padCalibrate")
    expect(page.locator("#padOffset0")).to_have_value("-4096")
    expect(page.locator("#padDead0")).to_have_value("8192")
    page.click("#padRestore")
    expect(page.locator("#padOffset0")).to_have_value("0")
    expect(page.locator("#padDead0")).to_have_value("2048")
    page.evaluate("pad.axes[0]=0")
    print("PASS privacy, teleport prompts, command names and controller calibration")

    category("shortcuts")
    forward = page.locator("#bind-forward-2")
    expect(forward).to_have_text("Q")
    forward.click()
    forward.press("Space")
    expect(page.locator("#prefBindings small:visible")).to_contain_text(
        "already assigned"
    )
    forward.press("j")
    expect(forward).to_have_text("J")
    page.click("#prefTabs button:text-is('Camera')")
    orbit = page.locator("#bind-orbitClockwise-2")
    orbit.click()
    orbit.press("u")
    expect(orbit).to_have_text("U")
    orbit.click(button="right")
    expect(orbit).to_have_text("—")
    orbit.click()
    orbit.press("u")
    page.click("#bind-reset-2")
    page.keyboard.press("b")
    reset_page()
    expect(orbit).to_have_text("—")
    page.click("#prefUndo")
    expect(orbit).to_have_text("U")
    page.click("#prefTabs button:text-is('Communication')")
    page.click("#bind-typeChat-2")
    page.keyboard.press("g")
    # The chat field can share camera chords without replacing them.
    assert page.evaluate("""() => {
        const e = {code:"ArrowUp",altKey:true};
        return cypherChatAction(e)==="chatPreviousConversation" &&
               typeof cypherCameraKey(e)==="number" &&
               cypherChatAction({code:"NumpadEnter",altKey:true})==="chatOoc" &&
               cypherChatAction({code:"Enter",shiftKey:true})==="chatNewLine" &&
               !cypherChatAction({code:"Enter",altKey:true,isComposing:true});
    }""")
    whisper = page.locator("#bind-chatWhisper")
    whisper.click()
    whisper.press("Enter")
    expect(whisper).to_have_attribute("data-listening", "yes")
    whisper.press("Control+f")
    expect(whisper).to_have_attribute("data-listening", "yes")
    whisper.press("Alt+Enter")
    expect(page.locator("#prefTypingBindings small:visible")).to_contain_text(
        "already assigned"
    )
    whisper.press("Control+Enter")
    expect(whisper).to_have_text("CtrlEnter")
    tab("Inventory")
    assert page.evaluate("""() => {
        const e={code:"ArrowUp",altKey:true};
        return cypherInventoryAction(e)==="up" &&
               cypherChatAction(e)==="chatPreviousConversation" &&
               typeof cypherCameraKey(e)==="number" &&
               cypherInventoryAction({code:"Backspace"})==="up" &&
               cypherInventoryAction({code:"F10",shiftKey:true})==="context-menu" &&
               !cypherInventoryAction({code:"KeyC",ctrlKey:true});
    }""")
    reload_folder = page.locator("#bind-inv-refresh-2")
    reload_folder.click()
    reload_folder.press("Control+c")
    expect(reload_folder).to_have_attribute("data-listening", "yes")
    reload_folder.press("ArrowUp")
    expect(reload_folder).to_have_attribute("data-listening", "yes")
    reload_folder.press("Control+g")
    expect(reload_folder).to_have_text("CtrlG")
    category("layout")
    page.click("#prefTabs button:text-is('Startup')")
    for name in ("Map", "Chat", "Performance"):
        checkbox = page.locator("#prefsStartup" + name)
        expect(checkbox).not_to_be_checked()
        checkbox.check()
    page.click("#donePrefs")
    page.reload()
    page.click("#manage")
    assert page.evaluate(
        "[cypherBuildSetting('rotation_step'), cypherBuildSetting('decimal_precision')]"
    ) == [45, 0]
    expect(page.locator("#prefTabs button[aria-pressed=true]")).to_have_text(
        "Performance"
    )
    expect(page.locator("#hostSettings")).to_be_hidden()
    expect(page.locator("#diagnostics")).to_be_visible()
    start = page.locator("[data-tune=start]")
    status = page.locator("#tuneStatus")
    expect(status).to_have_text("Off")
    expect(start).to_be_disabled()
    category("network")
    page.click("[data-pref-jump=system]")
    expect(page.locator("#prefTabs button[aria-pressed=true]")).to_have_text(
        "Installation"
    )
    expect(page.locator("#tunePanel")).to_be_hidden()
    tab("Performance")
    expect(status).to_have_text("Off")
    expect(page.locator("#native-autotune_keep_continuous")).to_be_hidden()
    expect(page.locator("#native-autotune_impostor_distance")).to_be_disabled()
    page.select_option("#native-autotune_strategy", "AvatarsOnly")
    expect(page.locator("#native-autotune_min_draw_distance")).to_be_disabled()
    page.check("#native-autotune_continuous")
    expect(page.locator("#native-autotune_keep_continuous")).to_be_checked()
    page.uncheck("#native-autotune_continuous")
    page.check("#native-autotune_by_distance")
    expect(page.locator("#native-autotune_impostor_distance")).to_be_enabled()
    assert graphics["values"]["autotune_strategy"] == "AvatarsOnly"
    assert graphics["values"]["autotune_by_distance"]
    tune.update(watching=True)
    expect(start).to_be_enabled()
    start.click()
    expect(status).to_have_text("Lowering…")
    expect(page.locator(".tuneMetrics")).to_contain_text("12 FPS")
    tune.update(watching=False)
    expect(page.locator(".tuneNote")).to_contain_text("Tuning pauses")
    page.click("[data-tune=stop]")
    expect(status).to_have_text("Off")
    tune.update(watching=True)
    start.click()
    expect(status).to_have_text("Lowering…")
    tune.update(status="finished", can_keep=False)
    expect(status).to_have_text("Done")
    expect(page.locator("[data-tune=keep]")).to_be_disabled()
    tune.update(can_keep=True)
    page.click("[data-tune=keep]")
    expect(status).to_have_text("Off")
    assert tune_actions == ["start", "stop", "start", "keep"]
    print(
        "PASS Performance tuner client, inactive viewport pause, Stop, Keep and photo-quality guard"
    )
    assert page.evaluate(
        "cypherChatAction({code:'Enter',ctrlKey:true}) === 'chatWhisper'"
    )
    assert page.evaluate(
        "cypherInventoryAction({code:'KeyG',ctrlKey:true}) === 'refresh'"
    )
    print("PASS scoped chat and inventory shortcuts, reserved keys and persistence")
    assert not page.is_visible("#window-chat")
    page.click("#donePrefs")
    for window in ("messages", "minimap"):
        page.click(f"#window-{window} [data-float=close]")
    page.click("[data-tab=folders]")
    first = page.locator("#invList .ctlItem").first
    expect(page.locator("#invList.gallery")).to_be_visible()
    expect(first).to_contain_text("Second")
    expect(first).to_have_attribute("title", re.compile(r"Second.*Object"))
    expect(page.locator("#invFavorite")).to_be_hidden()
    expect(page.locator("#invTileSize")).to_have_value("96")
    page.click("#invView")
    page.click("#invViews [value=list]")
    page.click("#invSort")
    page.click("#invSorts [value=name]")
    expect(first).to_contain_text("First")
    page.click("#invDetail")
    page.keyboard.press("Control+p")
    category("graphics")
    tab("Sky and environment")
    page.select_option("#prefsTimeOfDay", "4")
    expect(page.locator('[data-open="viewer-environment-4"]').first).to_have_attribute(
        "aria-pressed", "true"
    )
    assert sky == [0, 4]
    category("shortcuts")
    tab("Other")
    expect(page.locator("#bind-viewer-draw_trees")).to_have_text("CtrlAltShift3")
    photo = page.locator("#window-photo")
    tree_item = page.locator('#nativeCommands [data-open="viewer-draw_trees"]')

    def shortcut(keys):
        page.focus("#prefTabs button:text-is('Other')")
        page.keyboard.press(keys)

    shortcut("Control+Shift+s")
    expect(photo).to_be_visible()
    page.click("#window-photo [data-float=close]")
    shortcut("Control+Alt+Shift+Digit3")
    expect(tree_item).to_have_attribute("aria-pressed", "false")
    assert trees == [True, False]
    shortcut("Control+Alt+Shift+Digit3")
    expect(tree_item).to_have_attribute("aria-pressed", "true")
    assert trees[-1]
    print("PASS photo floater and native Advanced render shortcuts")
    category("graphics")
    tab("Sky and environment")
    page.focus("#prefTabs button:text-is('Sky and environment')")
    page.keyboard.press("Control+Shift+u")
    expect(page.locator("#prefsTimeOfDay")).to_have_value("1")
    page.select_option("#prefsTimeOfDay", "4")
    page.check("#native-env_persist")
    tab("Image")
    toggle = page.locator("#native-world_look_on")
    page.locator('[data-settings="graphics"]').get_by_role(
        "button", name="Choose…", exact=True
    ).click()
    window = page.locator("#window-worldlook")
    expect(window).to_be_visible()
    choices = page.locator("#worldChoices")
    choices.locator("button[data-look=Sepia]").click()
    expect(toggle).to_be_checked()
    page.locator("#worldTabs").get_by_text("Cypher", exact=True).click()
    choices.locator("button[data-look]").first.click()
    expect(page.locator("#worldCount")).to_have_text("2 of 8")
    page.locator("#worldKnobs [aria-label=Strength]").press("Home")
    expect(page.locator("#worldLayers span").last).to_have_text("0%")
    page.locator("#worldKnobs [aria-label=Contrast]").press("End")
    expect(page.locator("#worldEnabled")).to_be_enabled()
    assert looks["settings"]["aurora:example"] == [2]
    page.locator("#worldLayers button[title='Move up']").last.click()
    expect(
        page.locator("#worldLayers div").first.locator("[aria-pressed=true]")
    ).to_have_text("Test style")
    assert looks["layers"][0]["id"] == "aurora:example"
    page.click("#worldReplace")
    page.fill("#worldFind", "sample")
    choices.locator("button[data-look]").click()
    expect(page.locator("#worldLayers [aria-pressed=true]")).to_have_text("Sample")
    assert len(looks["layers"]) == 2 and looks["layers"][0]["strength"] == 0
    choices.locator("button[aria-pressed=false]").click()
    page.locator("#worldTabs").get_by_text("Favorites", exact=True).click()
    expect(choices.locator("button[data-look]")).to_have_text("Sample")
    page.uncheck("#worldEnabled")
    expect(toggle).not_to_be_checked()
    page.click("#worldClear")
    expect(page.locator("#worldCount")).to_have_text("0 of 8")
    page.click("#window-worldlook [data-float=close]")
    print(
        "PASS World shortcut, native effects, strength, per-filter settings, reorder, replace and stars"
    )
    category("layout")
    tab("Bars and windows")
    page.check("#native-show_balance")
    expect(page.locator("#viewerBalance")).to_contain_text("42")
    page.uncheck("#native-show_balance")
    expect(page.locator("#viewerBalance")).to_be_hidden()
    print("PASS time of day and account balance synchronized with the World menu")
    category("appearance")
    tab("Skin")
    expect(page.locator("#prefsConsoleOpacity")).to_have_value("75")
    expect(page.locator("#prefsMinimapOpacity")).to_have_value("66")
    page.locator("#prefsMinimapOpacity").press("Home")
    page.locator("#prefsConsoleOpacity").press("Home")
    assert page.evaluate("""() => {
        const swatch=document.createElement("div");
        swatch.className="chatGroup";
        document.querySelector("#nearbyConsole").append(swatch);
        const alphaZero=el=>getComputedStyle(el).backgroundColor.endsWith(" / 0)")||getComputedStyle(el).backgroundColor.endsWith(", 0)");
        const clear=alphaZero(swatch)&&alphaZero(document.querySelector("#miniRadar"));
        swatch.remove();
        return clear;
    }""")
    category("accessibility")
    page.check("#prefsOpaque")
    assert page.evaluate("""() => ['console','minimap'].every(
        name=>document.documentElement.style.getPropertyValue('--'+name+'-opacity')==='1')""")
    page.uncheck("#prefsOpaque")
    category("appearance")
    tab("Skin")
    page.locator("#prefsConsoleOpacity").press("End")
    page.locator("#prefsMinimapOpacity").press("End")
    print("PASS native console and Mini-map transparency and Disable glass")
    category("layout")
    tab("Bars and windows")
    page.click("#prefsCustomize")
    expect(page.locator("#window-toolbar")).to_be_visible()
    page.click("#dockLayout")
    expect(page.locator("#prefsBars")).to_be_visible()
    percent = page.locator(".barPercent")
    percent.fill("150")
    percent.press("Enter")
    expect(page.locator("#prefsBars")).to_have_value("150")
    expect(page.locator("#bottomBar")).to_have_css("zoom", "1.5")
    page.uncheck("#prefsPlaceStretch")
    expect(page.locator("#regionLink")).to_have_css("flex-grow", "0")
    page.check("#prefsPlaceStretch")
    percent.fill("100")
    percent.press("Enter")
    # Preferences has focus now. A toggle would raise the toolbar editor.
    page.locator("#window-toolbar [data-float=close]").evaluate(
        "button=>button.click()"
    )
    expect(page.locator("#window-toolbar")).to_be_hidden()
    page.evaluate("cypherOpenTool('quickprefs')")
    quick_window = page.locator("#window-quickprefs")
    expect(quick_window).to_be_visible()
    height = page.locator("#quickHeight")
    expect(height).to_have_value("0.25")
    height.press("ArrowRight")
    assert heights == []
    page.click("#quickHeightApply")
    expect(height).to_have_value("0.26")
    expect(height).to_be_enabled()
    assert heights == [0.26]
    page.locator("#quick-draw_distance").press("ArrowRight")
    expect(distance).to_have_value("129")
    page.locator("#quick-draw_distance").press("ArrowLeft")
    expect(distance).to_have_value("128")
    page.locator("#quick-bandwidth_kbps").press("End")
    expect(page.locator("#native-bandwidth_kbps")).to_have_value("4000")
    original = graphics["values"]["show_own_name_tag"]
    page.select_option("#quickNameTags", "Briefly")
    expect(page.locator("#native-temporary_name_tags")).to_be_checked()
    page.select_option("#quickNameTags", "Off")
    expect(page.locator("#native-show_other_name_tags")).not_to_be_checked()
    assert graphics["values"]["temporary_name_tags"]
    assert graphics["values"]["show_own_name_tag"] == original
    page.select_option("#quickNameTags", "On")
    page.check("#quickTargets")
    expect(page.locator("#native-lookat_show_targets")).to_be_checked()
    page.select_option("#quickTime", "2")
    expect(page.locator("#prefsTimeOfDay")).to_have_value("2")
    page.click("#window-quickprefs [data-float=close]")
    print(
        "PASS native Quick preferences, explicit hover apply, bandwidth, name tag modes and sky synchronization"
    )
    category("inventory")
    expect(order).to_have_value("name")
    expect(page.locator("#prefsInvDetails")).to_be_checked()
    expect(page.locator("#prefsInvView")).to_have_value("list")
    reset_page()
    page.click("#donePrefs")
    expect(page.locator("#invFavorite")).to_be_visible()
    expect(first).not_to_have_attribute("title", re.compile(r".+"))
    page.click("#window-folders [data-float=close]")
    print(
        "PASS inventory preference search, reset, undo, profile-local storage and explorer synchronization"
    )
    quick = page.locator("#quickChat input")

    def submit(text):
        quick.fill(text)
        quick.press("Enter")
        expect(quick).to_have_value("")

    submit("range +32")
    assert graphics["values"]["draw_distance"] == 160
    submit("fps 90")
    assert graphics["values"]["fps_limit"] == 90 and graphics["values"]["fps_cap"]
    submit("fps -15")
    submit("fps 0")
    assert graphics["values"]["fps_limit"] == 75 and not graphics["values"]["fps_cap"]
    submit("calc sin(30)")
    submit("rolld 1 6")
    assert queries == ["calc sin(30)", "rolld 1 6"]
    for text in ["fps 20 here", "/5 fps 30", "dd 128"]:
        submit(text)
    assert chat == ["fps 20 here", "/5 fps 30", "dd 128"]
    print("PASS renamed, relative and local commands, preserved ordinary chat")

    def game_input(op, script):
        with page.expect_request(
            lambda req: req.url == URL + "api/action" and req.post_data_json["op"] == op
        ):
            page.evaluate(script)

    def rest():
        page.evaluate("""async () => {
          pad.axes.fill(0);
          for (const b of pad.buttons) b.pressed=false;
          for (let i=0;i<4;i++) await new Promise(requestAnimationFrame);
        }""")

    with page.expect_request(URL + "api/frame") as first_frame:
        page.click("#enableViewport")
    assert first_frame.value.post_data_json["quality"] == "fullhd"
    canvas = page.locator("#scene canvas")
    canvas.focus()
    rest()
    game_input("walk", "pad.axes[1]=-1")
    game_input("stop", "pad.axes[1]=0")
    game_input("jump", "pad.buttons[0].pressed=true")
    rest()
    with camera_event("orbit"):
        page.evaluate("pad.axes[2]=1")
    rest()
    game_input("walk", "pad.axes[0]=1")
    game_input("stop", "document.querySelector('#quickChat input').focus()")
    motion.clear()
    canvas.focus()
    page.wait_for_timeout(500)
    assert "walk" not in motion
    rest()
    print("PASS focused gamepad movement, jump mapping, orbit, blur and neutral re-arm")
    with camera_event("keys") as orbit:
        canvas.press("u")
    assert any(
        op["action"] == "keys" and op["rates"][0] > 0
        for op in orbit.value.post_data_json["input"]
    )
    with camera_event("reset"):
        canvas.press("b")
    for key, action in (("j", "walk"), ("e", "jump"), ("Space", "stop")):
        with page.expect_request(
            lambda req, expected=action: (
                req.url == URL + "api/action" and req.post_data_json["op"] == expected
            )
        ):
            page.keyboard.down(key)
        page.keyboard.up(key)
    canvas.press("g")
    expect(page.locator("#quickChat input")).to_be_focused()
    page.keyboard.type("jumb")
    expect(page.locator("#quickChat input")).to_have_value("jumb")
    quick = page.locator("#quickChat input")
    # A draft owns the cursor by default. An empty quick bar hands arrows
    # to the viewport, and losing focus immediately releases a held key.
    quick.press("ArrowLeft")
    assert quick.evaluate("el=>el.selectionStart") == 3
    quick.fill("")

    def move_event(action):
        return page.expect_request(
            lambda r: r.url == URL + "api/action" and r.post_data_json["op"] == action
        )

    with move_event("walk"):
        page.keyboard.down("ArrowUp")
    with move_event("stop"):
        canvas.focus()
    page.keyboard.up("ArrowUp")
    canvas.press("Control+p")
    category("controls")
    letters = page.locator("#prefsLetterKeysMove")
    expect(letters).to_be_checked()
    letters.uncheck()
    page.check("#prefsChatArrows")
    page.click("#donePrefs")
    quick.fill("draft test")
    quick.press("Control+ArrowLeft")
    assert quick.evaluate("el=>el.selectionStart") == 6
    with move_event("walk"):
        page.keyboard.down("ArrowUp")
    with move_event("stop"):
        page.keyboard.up("ArrowUp")
    expect(quick).to_have_value("draft test")
    quick.fill("")
    print("PASS quick chat movement, text cursor, Ctrl+arrow and release on blur")
    canvas.press("Shift+KeyJ")
    quick = page.locator("#quickChat input")
    expect(quick).to_be_focused()
    expect(quick).to_have_value("J")
    quick.press("Escape")
    canvas.press("Control+p")
    category("controls")
    letters.check()
    page.click("#donePrefs")
    canvas.focus()
    print(
        "PASS shortcut migration, conflicts, clearing, undo, reload and viewport dispatch"
    )
    with camera_event("keys"):
        canvas.press("Alt+ArrowUp")
    with camera_event("keys") as keyboard_pan:
        canvas.press("Alt+Control+Shift+ArrowRight")
    assert any(
        op["action"] == "keys" and op["rates"][7] > 0
        for op in keyboard_pan.value.post_data_json["input"]
    )
    geometry = canvas.bounding_box()
    with camera_event("mouselook"):
        canvas.press("m")
    expect(page.locator("#leaveMouselook")).to_contain_text("return to world view")
    expect(page.locator("#leaveMouselook")).to_be_visible()
    expect(page.locator("#identity")).to_be_hidden()
    expect(page.locator("#bottomBar")).to_be_hidden()
    assert canvas.bounding_box() == geometry
    crosshair = page.locator("#worldCrosshair")
    expect(crosshair).to_be_visible()
    expect(crosshair.locator("svg")).to_have_css("width", "64px")
    assert crosshair.evaluate("""el=>{
       const box=el.getBoundingClientRect(),scene=document.querySelector('#scene canvas').getBoundingClientRect();
       return Math.abs(box.left+box.width/2-scene.left-scene.width/2)<1 && Math.abs(box.top+box.height/2-scene.top-scene.height/2)<1 && getComputedStyle(el).pointerEvents==="none"
    }""")
    rest()
    with camera_event("look"):
        page.evaluate("pad.axes[3]=1")
    rest()
    with camera_event("reset"):
        canvas.press("Escape")
    expect(crosshair).to_be_hidden()
    expect(page.locator("#identity")).to_be_visible()
    expect(page.locator("#leaveMouselook")).to_be_hidden()
    area = canvas.bounding_box()
    x, y = area["x"] + area["width"] / 2, area["y"] + area["height"] / 2
    page.mouse.move(x, y)
    with camera_event("orbit"):
        page.mouse.down(button="right")
        page.mouse.move(x + 50, y + 12, steps=3)
        page.mouse.up(button="right")
    assert not page.is_visible("#objectMenu")
    for modifiers in [("Alt",), ("Alt", "Control"), ("Alt", "Control", "Shift")]:
        for modifier in modifiers:
            page.keyboard.down(modifier)
        with camera_event("focus"):
            page.mouse.down()
        with camera_event("drag") as delta:
            page.mouse.move(x + 80, y + 32, steps=3)
        with camera_event("end"):
            page.mouse.up()
        move = next(
            op for op in delta.value.post_data_json["input"] if op["action"] == "drag"
        )
        assert move["ctrl"] == ("Control" in modifiers) and move["shift"] == (
            "Shift" in modifiers
        )
        for modifier in reversed(modifiers):
            page.keyboard.up(modifier)
        page.mouse.move(x, y)
    with camera_event("wheel"):
        page.mouse.wheel(0, 120)
    print(
        "PASS desktop camera keys, mouselook, reset, orbit, focus and all three drag modes"
    )
    page.click("#cameraToggle")
    with camera_event("roll") as rotation:
        page.locator("#camRight").press("Enter")
    assert rotation.value.post_data_json["input"][-1]["angle"] > 0
    with camera_event("roll") as leveled:
        page.click("#camLevel")
    assert leveled.value.post_data_json["input"][-1]["angle"] == 0
    page.wait_for_selector("#camShot")
    assert not page.is_visible("#window-messages") and not page.is_visible(
        "#window-minimap"
    )
    print("PASS startup opens Conversations, Mini-map and Performance once")

    with camera_event("preset"):
        page.click("[data-view=Front]")
    assert graphics["values"]["camera_preset"] == "Front"
    with camera_event("pan"):
        page.press("[data-stick=pan] button", "ArrowRight")
    save = page.locator("#camSave")
    dialog = page.locator("#camPresetDialog")
    name = dialog.get_by_role("textbox", name="Name of this camera position")
    with camera_event("state"):
        save.click()
    expect(name).to_be_focused()
    name.fill("  ")
    name.press("Enter")
    expect(name).to_be_focused()
    name.press("Escape")
    expect(save).to_be_focused()
    save.click()
    name.fill("  Sample  ")
    name.press("Enter")
    expect(page.locator("#camShot")).to_have_value("Sample")
    # Dismissing a replacement must preserve the old saved shot.
    original = pose["roll"]
    pose["roll"] = 0.6
    save.click()
    expect(name).to_have_value("Sample")
    name.press("Enter")
    cancel = dialog.get_by_role("button", name="Cancel")
    expect(cancel).to_be_focused()
    cancel.click()
    expect(save).to_be_focused()
    page.click("[data-camera=above]")
    page.select_option("#camShot", "")
    with camera_event("restore") as capture:
        page.select_option("#camShot", "Sample")
    restored = next(
        event
        for event in capture.value.post_data_json["input"]
        if event["action"] == "restore"
    )
    assert {field: restored[field] for field in pose} == {**pose, "roll": original}
    save.click()
    dialog.get_by_role("button", name="Save").click()
    dialog.get_by_role("button", name="Replace").click()
    expect(save).to_be_focused()
    page.click("#camDelete")
    expect(cancel).to_be_focused()
    cancel.press("Escape")
    expect(page.locator("#camShot")).to_have_value("Sample")
    page.click("#camDelete")
    dialog.get_by_role("button", name="Delete").click()
    expect(page.locator("#camShot")).to_have_value("")
    expect(page.locator("#camShot")).to_be_focused()
    print("PASS camera naming, empty name, Escape, overwrite and delete dialogs")
    page.click("#camPosition")
    fov = page.locator("#native-camera_fov")
    fov.press("ArrowRight")
    expect(fov).to_be_enabled()
    assert math.isclose(graphics["values"]["camera_fov"], math.radians(61))
    page.set_viewport_size({"width": 390, "height": 844})
    expect(fov).to_be_visible()
    category("inventory")
    expect(order).to_be_visible()
    assert page.locator("#prefBody").evaluate("el => el.scrollWidth <= el.clientWidth")
    category("camera")
    page.click("#prefTabs button:text-is('Mouselook')")
    page.select_option("#prefsCrosshairShape", "legacy")
    page.locator("#prefsCrosshairSize").press("End")
    assert page.locator("#prefBody").evaluate("el => el.scrollWidth <= el.clientWidth")
    category("shortcuts")
    page.click("#prefTabs button:text-is('Camera')")
    expect(page.locator("#bind-orbitClockwise-2")).to_have_text("U")
    assert page.locator("#prefBody").evaluate("el => el.scrollWidth <= el.clientWidth")
    assert not errors, errors
    print("PASS hosted camera presets, pan, saved position, FOV and phone layout")
    check_window_snap(page)
    assert not errors, errors


def check_navigation(page):
    """Exercise a touch-first phone and an attached keyboard or mouse."""
    frame = page.locator("#window-prefs")
    header = frame.locator(".floaterTitle")
    collapse = header.locator("[data-float=collapse]")
    maximize = header.locator("[data-float=maximize]")
    close = header.locator("[data-float=close]")
    active = page.locator("#prefPages [aria-current=page]")
    current = page.locator("#prefTabs [aria-pressed=true]")
    opener = page.locator("#settings")

    def resize(width, height, scale):
        expect(page.locator("#prefsScale")).to_be_enabled()
        page.set_viewport_size({"width": width, "height": height})
        page.evaluate(
            """n=>{
          const slider=document.querySelector("#prefsScale");
          slider.value=n;
          slider.dispatchEvent(new Event("input",{bubbles:true}));
          slider.dispatchEvent(new Event("change",{bubbles:true}));
        }""",
            scale,
        )
        page.wait_for_function(
            """n => {
          const f=document.querySelector("#window-prefs").getBoundingClientRect();
          return f.x >=0 && f.right <= innerWidth && f.bottom <= innerHeight &&
             Number(getComputedStyle(document.querySelector("#windowBody-prefs")).zoom) === n / 100;
        }""",
            arg=scale,
        )
        expect(page.locator("#prefsScale")).to_be_enabled()

    def inside(button):
        expect(button).to_be_visible()
        page.wait_for_function(
            """b => {
          const r=b.getBoundingClientRect();
          return [r.left+2,r.right-2].every(x=>
            b.contains(document.elementFromPoint(x,r.top+r.height/2)));
        }""",
            arg=button.element_handle(),
            timeout=1500,
        )

    opener.tap()
    expect(frame).to_be_focused()
    for width, height, scale in [(375, 750, 75), (390, 844, 100), (320, 640, 200)]:
        resize(width, height, scale)
        inside(close)
        inside(page.locator("#donePrefs"))
        inside(active)
        assert page.locator("#prefBody").bounding_box()["height"] > 130
        collapse.tap()
        expect(page.locator("#windowBody-prefs")).to_be_hidden()
        inside(collapse)
        collapse.tap()
        expect(page.locator("#windowBody-prefs")).to_be_visible()

    page.locator("[data-pref-page=layout]").tap()
    slider = page.locator("#prefsScale")
    slider.scroll_into_view_if_needed()
    inside(slider)
    slider.press("Home")
    expect(slider).to_have_value("75")
    expect(slider).to_be_enabled()
    slider.press("End")
    expect(slider).to_have_value("200")
    expect(slider).to_be_enabled()
    page.evaluate("desktop.titleButtons({expand:false})")
    collapse.tap()
    expect(collapse).to_be_hidden()
    header.locator("h2").tap()
    expect(page.locator("#windowBody-prefs")).to_be_visible()
    page.evaluate("desktop.titleButtons({resetAll:true})")
    page.locator("#prefQuery").press("ArrowDown")
    expect(active).to_be_focused()

    # Keyboard focus follows the active category and a rebuilt tab strip.
    active.press("Home")
    expect(active).to_be_focused()
    expect(active).to_have_attribute("data-pref-page", "aurora")
    active.press("End")
    expect(active).to_be_focused()
    page.locator("[data-pref-page=graphics]").tap()
    current.press("End")
    expect(current).to_be_focused()
    inside(current)
    current.press("Home")
    expect(current).to_be_focused()
    inside(current)
    page.locator("#prefTabs").hover()
    page.mouse.wheel(0, 140)
    page.wait_for_function("document.getElementById('prefTabs').scrollLeft>10")

    resize(740, 344, 200)
    inside(close)
    page.locator("#donePrefs").scroll_into_view_if_needed()
    inside(page.locator("#donePrefs"))
    inside(close)
    page.locator("#donePrefs").tap()
    expect(frame).to_be_hidden()
    expect(opener).to_be_focused()
    opener.press("Enter")
    resize(1440, 920, 100)
    header.press("Shift+F10")
    menu = page.locator("#titleMenu")
    expect(menu).to_be_visible()
    resize(320, 640, 200)
    inside(menu)
    resize(1440, 920, 100)
    page.keyboard.press("End")
    expect(menu.locator("[data-action=close]")).to_be_focused()
    page.keyboard.press("Escape")
    expect(menu).to_be_hidden()
    expect(header).to_be_focused()
    start = frame.bounding_box()
    header.press("Alt+ArrowRight")
    assert abs(frame.bounding_box()["x"] - start["x"] - 10) < 1
    header.press("Alt+Shift+ArrowLeft")
    saved = frame.bounding_box()
    assert abs(saved["width"] - start["width"] + 10) < 1
    maximize.tap()
    resize(375, 750, 200)
    inside(maximize)
    maximize.tap()
    inside(close)
    resize(1440, 920, 100)
    expect(frame).not_to_have_class(re.compile("maximized"))
    assert frame.bounding_box() == saved
    header.press("Enter")
    expect(page.locator("#windowBody-prefs")).to_be_hidden()
    header.press("Enter")
    expect(page.locator("#windowBody-prefs")).to_be_visible()
    header.press("Escape")
    expect(opener).to_be_focused()
    print(
        "PASS phone UI scales, touch, navigation keys, title menu, restore and focus return"
    )


def check_scroll_controls(page):
    body = page.locator("#prefBody")
    bounds = body.bounding_box()
    x = bounds["x"] + 10
    y = bounds["y"] + 100
    arrows = page.locator("#prefsScrollArrows")
    if arrows.count():
        arrows.check()
        body.evaluate("el=>el.scrollTop=0")
        width = body.evaluate("el=>el.offsetWidth-el.clientWidth")
        if width:
            # offsetWidth and clientWidth round independently with zoom.
            assert abs(width - 24) <= 1
            page.mouse.click(
                bounds["x"] + bounds["width"] - 12, bounds["y"] + bounds["height"] - 12
            )
            page.wait_for_function("prefBody.scrollTop>0")
            assert body.evaluate("el=>el.scrollTop") < 100
    page.check("#prefsAutoScroll")
    body.evaluate("el=>el.scrollTop=0")
    marker = page.locator("#scrollAnchor")
    page.mouse.click(x, y, button="middle")
    expect(marker).to_be_visible()
    page.mouse.move(x, y + 98)
    page.wait_for_function("prefBody.scrollTop>30")
    page.keyboard.press("Escape")
    expect(marker).to_be_hidden()
    expect(page.locator("#prefs")).to_be_visible()
    page.mouse.down(button="middle")
    page.mouse.move(x, y)
    expect(marker).to_be_visible()
    page.mouse.up(button="middle")
    expect(marker).to_be_hidden()
    page.mouse.click(x, y, button="middle")
    expect(marker).to_be_visible()
    page.mouse.wheel(0, 100)
    expect(marker).to_be_hidden()
    print("PASS scrollbar buttons and latched and held middle-click scrolling")


def check_window_snap(page):
    page.set_viewport_size({"width": 1440, "height": 920})
    page.click("#donePrefs")
    page.evaluate("""() => {
      desktop.clear();
      document.dispatchEvent(new Event('cypher-reset-windows'));
      desktop.open('minimap');
      desktop.open('camera');
    }""")
    mini = page.locator("#window-minimap")
    cam = page.locator("#window-camera")
    guide = page.locator(".snapLanding")

    def drag(window, dx, dy, *, alt=False, edge=None, preview=False):
        selector = f"[data-resize={edge}]" if edge else ".floaterTitle"
        handle = window.locator(selector).bounding_box()
        x = handle["x"] + (handle["width"] / 2 if edge else 20)
        y = handle["y"] + handle["height"] / 2
        if alt:
            page.keyboard.down("Alt")
        page.mouse.move(x, y)
        page.mouse.down()
        page.mouse.move(x + dx, y + dy)
        if preview:
            expect(guide).to_be_visible()
            assert guide.bounding_box()["x"] != window.bounding_box()["x"]
        page.mouse.up()
        if alt:
            page.keyboard.up("Alt")
        expect(guide).to_be_hidden()

    def place(window, x, y, **options):
        box = window.bounding_box()
        drag(window, x - box["x"], y - box["y"], **options)

    def gap():
        a, b = mini.bounding_box(), cam.bounding_box()
        return b["x"] - a["x"] - a["width"]

    place(cam, 730, 325)
    place(mini, 138, 180)
    a = mini.bounding_box()
    place(cam, a["x"] + a["width"] + 6, a["y"] + 5)
    assert abs(gap() - 6) < 1
    drag(cam, -1, -1, alt=True, preview=True)
    assert abs(gap()) < 1 and abs(cam.bounding_box()["y"] - a["y"]) < 1
    drag(mini, 50, 30)
    assert abs(gap()) < 1 and abs(cam.bounding_box()["y"] - a["y"] - 30) < 1
    drag(cam, 55, 0, alt=True)
    assert abs(gap() - 55) < 1
    drag(cam, -49, 0, alt=True, edge="w")
    assert abs(gap() - 6) < 1
    drag(cam, -1, 0, edge="w")
    assert abs(gap()) < 1
    drag(cam, 20, 10)
    assert abs(gap()) < 1
    page.evaluate("showPreferences(true,'layout')")
    page.uncheck("#prefsSnapWindows")
    page.click("#donePrefs")
    drag(cam, 6, 0, alt=True)
    assert abs(gap() - 6) < 1
    drag(mini, -20, 0)
    assert abs(gap() - 26) < 1
    print(
        "PASS ordinary drag, Alt guides, grouped movement, detach, edge resize and disable snapping"
    )


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(
            channel="msedge" if "--edge" in sys.argv else None,
            ignore_default_args=["--hide-scrollbars"],
        )
        try:
            desktop = browser.new_page(viewport={"width": 1440, "height": 920})
            check(desktop)
            desktop.close()
            check(
                browser.new_page(
                    viewport={"width": 375, "height": 750}, has_touch=True
                ),
                navigation=True,
            )
        finally:
            browser.close()
