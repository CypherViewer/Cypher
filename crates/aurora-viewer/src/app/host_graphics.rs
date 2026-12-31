//! Narrow graphics interface for the hosted viewer. Never serialize the
//! user's Settings wholesale: it also contains account and local paths.
use crate::{
    graphics_presets::{Preset, saved},
    settings::{self, Settings, autotune},
    snapshot::{knobs, looks, lut_packs},
};
use serde_json::{Value, json};

type Reply = Result<Value, &'static str>;

#[cfg(all(target_os = "linux", feature = "cypher-host"))]
pub(super) fn panel_group(group: &str, field: &str) -> bool {
    matches!(group, "camera" | "build" | "hover_tips") && !matches!(field, "disable_constraints" | "ignore_sim_constraints")
}

#[cfg(all(target_os = "linux", feature = "cypher-host"))]
pub(super) fn panel_root(field: &str) -> bool {
    !matches!(field, "antialiasing" | "fsr_quality" | "fsr_sharpness")
}

#[cfg(all(target_os = "linux", feature = "cypher-host"))]
pub(super) fn panel_effect(group: &str) -> bool {
    matches!(group, "motion_blur" | "water_effects" | "dof")
}

macro_rules! controls {
    (viewer { $($option:ident : $check:expr),* $(,)? }
     nested { $($id:ident => $group:ident.$field:ident : $bounds:expr),* $(,)? }
     colors { $($color:ident),* $(,)? }
     graphics { $($key:ident : $valid:expr),* $(,)? }
     effects { $($effect:ident => $panel:ident.$param:ident : $allowed:expr),* $(,)? }) => {
        // A hosted Preferences panel borrows the desktop's own controls.
        // Share the graphics registry, but never the full live Settings:
        // a new row may refer to host files or other private state.
        #[cfg(all(target_os = "linux", feature = "cypher-host"))]
        pub(super) fn panel_draft(live:&Settings, draft:&mut Settings) -> &'static [&'static str] {
            $(draft.$key=live.$key;)*
            $(draft.$panel.$param=live.$panel.$param;)*
            $(if panel_group(stringify!($group),stringify!($field)){
                draft.$group.$field=live.$group.$field;
            })*
            draft.camera.fov=live.camera.fov;
            draft.camera.smoothing=live.camera.smoothing;
            const FIELDS: &[&str] = &[
                $(stringify!($key),)*
                $(concat!(stringify!($panel),".",stringify!($param)),)*
                $(concat!(stringify!($group),".",stringify!($field)),)*
                "camera.fov","camera.smoothing",
            ];
            FIELDS
        }

        #[cfg(all(target_os = "linux", feature = "cypher-host"))]
        pub(super) fn panel_diff(live:&Settings,draft:&Settings)->Value {
            let mut patch=serde_json::Map::new();
            $(if panel_root(stringify!($key)) && live.$key!=draft.$key {
                patch.insert(stringify!($key).into(),json!(draft.$key));
            })*
            $(if panel_effect(stringify!($panel)) && live.$panel.$param!=draft.$panel.$param {
                patch.insert(stringify!($effect).into(),json!(draft.$panel.$param));
            })*
            $(if panel_group(stringify!($group),stringify!($field)) && live.$group.$field!=draft.$group.$field {
                patch.insert(stringify!($id).into(),json!(draft.$group.$field));
            })*
            if live.camera.fov!=draft.camera.fov {patch.insert("camera_fov".into(),json!(draft.camera.fov));}
            if live.camera.smoothing!=draft.camera.smoothing {patch.insert("camera_smoothing".into(),json!(draft.camera.smoothing));}
            Value::Object(patch)
        }
        fn values(s:&Settings)->Value {
            let mut out=serde_json::Map::new();
            $(out.insert(stringify!($key).into(),json!(s.$key));)*
            $(out.insert(stringify!($option).into(),json!(s.$option));)*
            $(out.insert(stringify!($id).into(),json!(s.$group.$field));)*
            $(out.insert(stringify!($color).into(),json!(s.colors.$color));)*
            $(out.insert(stringify!($effect).into(),json!(s.$panel.$param));)*
            // A reset must not send camera controls locked by the session.
            // The hosted command dispatcher separately checks live RLVa rules.
            if s.rlva_enabled {
                out.remove("camera_disable_constraints");
                out.remove("camera_ignore_sim_constraints");
            }
            out.insert("build_new_prim_size".into(),json!(s.build.new_prim_size));
            out.insert("camera_preset".into(),json!(s.camera.preset));
            out.insert("camera_offset".into(),json!(s.camera.camera_offset));
            out.insert("camera_focus_offset".into(),json!(s.camera.focus_offset));
            out.insert("camera_fov".into(),json!(s.camera.fov));
            out.insert("camera_smoothing".into(),json!(s.camera.smoothing));
            Value::Object(out)
        }
        fn change(s:&mut Settings, patch:&Value)->Result<(), &'static str> {
            let map=patch.as_object().ok_or("invalid graphics patch")?;
            if map.is_empty(){return Err("empty graphics patch")}
            // Stack edits stay separate from the ordinary settings patch,
            // so an edit can never overwrite a preset or a private LUT.
            if map.len() == 1 && let Some((key,value)) = map.iter().next()
                && matches!(key.as_str(),"world_look_stack"|"world_look_favorite"|"world_look_setting") {
                return edit_world_look(s,key,value);
            }
            // Validate every field before publishing any changes to the renderer.
            let mut next=s.clone();
            let mut graphics_changed=false;
            for (key,value) in map {
                match key.as_str() {
                    $(stringify!($option)=>next.$option=scalar(value,$check)?,)*
                    $(stringify!($id)=>next.$group.$field=scalar(value,$bounds)?,)*
                    $(stringify!($color)=>next.colors.$color=serde_json::from_value::<settings::Rgba>(value.clone()).map_err(|_|"invalid name color")?,)*
                    $(stringify!($key)=>{
                        graphics_changed=true;
                        next.$key=scalar(value,$valid)?;
                    },)*
                    $(stringify!($effect)=>{
                        graphics_changed=true;
                        next.$panel.$param=scalar(value,$allowed)?;
                    },)*
                    "camera_preset" if value.is_string()=>next.camera.preset=serde_json::from_value(value.clone()).map_err(|_|"invalid preset")?,
                    // ui/options/pages/build.rs sets the initial dimensions only.
                    // The chosen site and actual size are checked in hosted_create.
                    "build_new_prim_size"=>{
                        let xyz = serde_json::from_value::<[f32;3]>(value.clone()).map_err(|_|"invalid primitive size")?;
                        if !xyz.iter().all(|v| (0.01..=10.0).contains(v)) {return Err("invalid primitive size")}
                        next.build.new_prim_size=xyz;
                    }
                    "camera_offset"=>next.camera.camera_offset=offset(value)?,
                    "camera_focus_offset"=>next.camera.focus_offset=offset(value)?,
                    "camera_fov"=>next.camera.fov=value.as_f64().map(|v|v as f32).filter(|v|crate::camera::FOV_RANGE.contains(v)).ok_or("invalid fov")?,
                    "camera_smoothing"=>next.camera.smoothing=value.as_f64().map(|v|v as f32).filter(|v|crate::camera::SMOOTHING_RANGE.contains(v)).ok_or("invalid smoothing")?,
                    _=>return Err("unsupported graphics control"),
                }
            }
            s.choose(|live|{
                $(if map.contains_key(stringify!($key)){live.$key=next.$key;})*
                if map.contains_key("shadow_quality"){live.shadows=live.shadow_quality>0;}
                // Like ui/options/pages/graphics.rs, a quality choice also
                // selects its light count. Saved profiles carry their own.
                if map.contains_key("rt_quality") && !map.contains_key("rt_shadow_lamps"){
                    let lamps=Settings::rt_lamp_quality(live.rt_quality).lamps;
                    live.rt_shadow_lamps=u8::try_from(lamps).unwrap_or(settings::RT_SHADOW_LAMPS_MAX).clamp(1,settings::RT_SHADOW_LAMPS_MAX);
                }
                if map.contains_key("antialiasing"){live.dlss=false;}
                if map.contains_key("camera_preset"){live.camera.apply_view(next.camera.preset,&live.camera_views);}
                $(if map.contains_key(stringify!($option)){live.$option=next.$option;})*
                $(if map.contains_key(stringify!($id)){live.$group.$field=next.$group.$field;})*
                $(if map.contains_key(stringify!($color)){live.colors.$color=next.colors.$color;})*
                $(if map.contains_key(stringify!($effect)){live.$panel.$param=next.$panel.$param;})*
                if map.contains_key("build_new_prim_size"){live.build.new_prim_size=next.build.new_prim_size;}
                if map.contains_key("camera_offset"){live.camera.camera_offset=next.camera.camera_offset;}
                if map.contains_key("camera_focus_offset"){live.camera.focus_offset=next.camera.focus_offset;}
                // The desktop marks manually moved offsets Custom. A reset or
                // undo that carries an explicit preset keeps its own identity.
                if !map.contains_key("camera_preset") && (map.contains_key("camera_offset") || map.contains_key("camera_focus_offset")){
                    crate::ui::camera_position::mark_custom(true,&mut live.camera);
                }
                if map.contains_key("camera_fov"){live.camera.fov=next.camera.fov;}
                if map.contains_key("camera_smoothing"){live.camera.smoothing=next.camera.smoothing;}
                // A camera or label change must not detach a saved graphics
                // profile or pause automatic performance tuning.
                if !graphics_changed {return}
                settings::autotune::Hold::chosen(live);
                // Keep the desktop's selected identity while controls are
                // modified so Save can update that same profile.
                if saved::selected(live).is_none() {live.graphics_saved_active=None;}
            });
            Ok(())
        }
    }
}

// No objects (including serde's object form of a unit enum), paths or
// nested settings payloads. The table below names individual fields.
fn scalar<T: serde::de::DeserializeOwned + Copy>(value: &Value, valid: fn(T) -> bool) -> Result<T, &'static str> {
    if value.is_object() || value.is_array() {
        return Err("invalid viewer setting");
    }
    let result = serde_json::from_value(value.clone()).map_err(|_| "invalid viewer setting")?;
    valid(result).then_some(result).ok_or("viewer setting out of range")
}

fn unit(v: f32) -> bool {
    (0.0..=1.0).contains(&v)
}

fn offset(value: &Value) -> Result<[f32; 3], &'static str> {
    let xyz: [f32; 3] = serde_json::from_value(value.clone()).map_err(|_| "invalid camera offset")?;
    if !xyz.iter().all(|v| v.abs() <= crate::ui::camera_position::OFFSET_LIMIT) {
        return Err("camera offset out of range");
    }
    Ok(xyz)
}

fn toggle(_: bool) -> bool {
    true
}

controls! {
    viewer {
        language_is_public:toggle,
        volumetric_clouds:toggle,
        classic_rez_effect:toggle,
        synchronize_animations:toggle,
        predict_own_motion:toggle,
        show_balance:toggle,
        bandwidth_kbps:|v|(50..=aurora_net::throttle::MAX_SETTING_KBPS as u32).contains(&v),
        download_connections:|mode| mode!=settings::DownloadConnections::Adaptive||crate::net_adapters::detected().is_none(),
        downloads_at_once:|v|crate::net_adapters::custom_range(crate::net_adapters::detected()).contains(&v),
        no_neighbour_regions:toggle,
        plates_jiggle:toggle,
        plates_click_combo:toggle,
        reduce_motion:toggle,
        texture_budget_auto:toggle,
        texture_budget_mb:|v| (256..=32768).contains(&v),
        conversation_unread_mark:|_:settings::UnreadMark|true,
        flash_unread_conversations:toggle,
        chat_bubbles:toggle,
        chat_bubbles_hide_console:toggle,
        typing_bubbles:toggle,
        object_chat_bubbles:toggle,
        chat_bubble_opacity:unit,
        chat_mention_autocomplete:toggle,
        toast_im:toggle,
        toast_group_im:toggle,
        im_toast_seconds:|v| (3.0..=60.0).contains(&v),
        compact_automated_chat:toggle,
        env_persist:toggle,
        classic_hover_tips:toggle,
        floating_text_fade_distance:|v| (0.0..=64.0).contains(&v),
        floating_text_fade_range:|v| (0.25..=32.0).contains(&v),
        floating_text_hover_highlight:toggle,
        floating_text_background:|_:settings::FloatingTextBackground|true,
        floating_text_background_opacity:unit,
        ui_scale:|v| (0.75..=2.0).contains(&v),
        mmo_mouse_buttons:toggle,
        world_mouse_walk:toggle,
        double_click:|_:crate::autopilot::DoubleClick|true,
        block_click_sit:toggle,
        rigged_click_animesh:toggle,
        rigged_click_own:toggle,
        rigged_click_others:toggle,
        arrows_strafe:toggle,
        walk_backwards_without_turning:toggle,
        automatic_fly:toggle,
        automatic_land:toggle,
        crouch_toggle:toggle,
        quickjump:toggle,
        fly_after_teleport:toggle,
        show_back_slurl:toggle,
        group_titles:|_:crate::world::names::GroupTitles| true,
        bento_idle:toggle,
        ground_avatar_feet:toggle,
        ground_feet_while_moving:toggle,
        ground_feet_max_height:|v| (0.0..=settings::MAX_GROUND_FEET_HEIGHT).contains(&v),
        ground_feet_max_avatars:|v| v<=settings::MAX_GROUND_FEET_AVATARS,
        ground_sit_height:toggle,
        ground_sit_experimental_limbs:toggle,
        ground_sit_max_height:|v| (0.0..=settings::MAX_GROUND_SIT_HEIGHT).contains(&v),
        use_display_names:toggle,
        show_usernames:toggle,
        legacy_username_format:toggle,
        trim_resident:toggle,
        display_name_notices:toggle,
        contact_markers:toggle,
        contact_marker_anchor:|_:settings::MarkerAnchor|true,
        plates_hover_expand:toggle,
        show_name_tags:toggle,
        show_own_name_tag:toggle,
        show_friend_name_tags:toggle,
        show_other_name_tags:toggle,
        temporary_name_tags:toggle,
        name_tag_show_seconds:|v| (1.0..=60.0).contains(&v),
        name_tag_distance:|v| (0.0..=128.0).contains(&v),
        tag_complexity:toggle,
        tag_complexity_too_complex_only:toggle,
        tag_complexity_own:toggle,
        tag_distance:toggle,
        tag_distance_colors:toggle,
        typing_in_name_tags:toggle,
        classic_name_tags:toggle,
        plates_friends_only_full:toggle,
        plates_friend_tint:toggle,
        plate_click:|_:settings::PlateClick|true,
        plate_shift_click:|_:settings::PlateClick|true,
        plate_ctrl_click:|_:settings::PlateClick|true,
    }
    nested {
        autotune_target_fps => autotune.target_fps:|v| (autotune::TARGET_FPS_MIN..=autotune::TARGET_FPS_MAX).contains(&v),
        autotune_continuous => autotune.continuous:toggle,
        autotune_keep_continuous => autotune.keep_continuous:toggle,
        autotune_strategy => autotune.strategy:|_:autotune::Strategy|true,
        autotune_by_distance => autotune.by_distance:toggle,
        autotune_impostor_distance => autotune.impostor_distance:|v| (autotune::IMPOSTOR_DISTANCE_MIN..=autotune::IMPOSTOR_DISTANCE_MAX).contains(&v),
        autotune_min_draw_distance => autotune.min_draw_distance:|v| (autotune::DD_FLOOR..=autotune::MIN_DD_MAX).contains(&v),
        build_select_owned_only => build.select_owned_only:toggle,
        build_select_movable_only => build.select_movable_only:toggle,
        build_grid_resolution => build.grid_resolution:|v| (0.01..=5.0).contains(&v),
        world_look_on => world_look.on:toggle,
        camera_disable_wheel_zoom => camera.disable_wheel_zoom:toggle,
        camera_disable_constraints => camera.disable_constraints:toggle,
        camera_ignore_sim_constraints => camera.ignore_sim_constraints:toggle,
        lookat_style => lookat.style:|_:crate::world::lookat::Style|true,
        beams_style => beams.style:|_:crate::world::beams::Style|true,
        beams_show => beams.show:toggle,
        hover_tips_enabled => hover_tips.enabled:toggle,
        hover_tips_avatars => hover_tips.avatars:toggle,
        hover_tips_form => hover_tips.form:|_:settings::HoverTipForm|true,
        hover_tips_all_objects => hover_tips.all_objects:toggle,
        hover_tips_land => hover_tips.land:toggle,
        hover_tips_group_titles => hover_tips.group_titles:toggle,
        hover_tips_delay => hover_tips.delay:|v| (0.0..=settings::MAX_HOVER_TIP_DELAY).contains(&v),
        relation_names => colors.relation_names:toggle,
        camera_offset_scale => camera.offset_scale:|v| (0.5..=3.0).contains(&v),
        camera_zoom_time => camera.zoom_time:|v| (0.0..=4.0).contains(&v),
        camera_dynamic_strength => camera.dynamic_strength:|v| (0.0..=30.0).contains(&v),
        reset_on_movement => camera.reset_on_movement:toggle,
        reset_on_teleport => camera.reset_on_teleport:toggle,
        reset_view_turns_avatar => camera.reset_view_turns_avatar:toggle,
        click_avatar_keeps_camera => camera.click_avatar_keeps_camera:toggle,
        frame_while_posing => camera.frame_while_posing:toggle,
        still_while_posing => camera.still_while_posing:toggle,
        track_focus_object => camera.track_focus_object:toggle,
        hover_affects_camera => camera.hover_affects_camera:toggle,
        third_person_follow_joint => camera.third_person_follow_joint:|_:Option<crate::camera::CameraFollowJoint>| true,
        third_person_follow_intensity => camera.third_person_follow_intensity:|v| v<=500,
        enable_mouselook => camera.enable_mouselook:toggle,
        show_avatar_in_mouselook => camera.show_avatar_in_mouselook:toggle,
        mouselook_follow_eyes => camera.mouselook_follow_eyes:toggle,
        mouselook_alt_right_menu => camera.mouselook_alt_right_menu:toggle,
        wheel_exits_mouselook => camera.wheel_exits_mouselook:toggle,
        show_interface_in_mouselook => camera.show_interface_in_mouselook:toggle,
        show_mouselook_instructions => camera.show_mouselook_instructions:toggle,
        lookat_head_pitch => lookat.head_pitch:|v|crate::world::lookat::HEAD_RANGE.contains(&v),
        lookat_head_yaw => lookat.head_yaw:|v|crate::world::lookat::HEAD_RANGE.contains(&v),
        mouselook_combat => camera.mouselook_combat:toggle,
        mouselook_iff => camera.mouselook_iff:toggle,
        mouselook_iff_range => camera.mouselook_iff_range:|v| (0.0..=500.0).contains(&v),
        lookat_show_targets => lookat.show_targets:toggle,
        lookat_show_names => lookat.show_names:|v|v<=4,
        lookat_hide_own => lookat.hide_own:toggle,
        lookat_lines => lookat.lines:toggle,
        lookat_static_eyes => lookat.static_eyes:toggle,
        lookat_aim => lookat.aim:|_:crate::world::lookat::Aim|true,
        parcel_visibility_mode => parcel_visibility.mode:|_:crate::world::parcel_visibility::Mode|true,
        parcel_visibility_same_owner => parcel_visibility.same_owner:toggle,
        parcel_visibility_same_group => parcel_visibility.same_group:toggle,
        lookat_private => lookat.private:toggle,
        lookat_private_local => lookat.private_local:toggle,
        lookat_private_point_at => lookat.private_point_at:toggle,
        lookat_private_edit_beam => lookat.private_edit_beam:toggle,
        lookat_limit_distance => lookat.limit_distance:toggle,
        lookat_max_distance => lookat.max_distance:|v| (1.0..=32.0).contains(&v),
        chat_beyond_range => colors.chat_beyond_range:unit,
        friends_only => autoresponse.friends_only:toggle,
        object_im_filter_on => object_im_filter.on:toggle,
        object_im_filter_scope => object_im_filter.scope:|_:crate::world::object_im_filter::Scope|true,
        object_im_filter_allow_friends => object_im_filter.allow_friends:toggle,
    }
    colors { tag_me, tag_friend, tag_muted, tag_linden, tag_match, tag_mismatch }
    graphics {
        pbr_enabled:toggle,
        draw_distance:|v| (settings::DRAW_DISTANCE_MIN..=settings::DRAW_DISTANCE_MAX).contains(&v),
        draw_distance_stepping:toggle,
        lod_factor:|v| (0.5..=4.0).contains(&v),
        smooth_lod:toggle,
        object_fade:toggle,
        lod_repair:toggle,
        lod_lighten:toggle,
        lod_worn_original:toggle,
        lod_worn_distance:|v|crate::scene::WORN_NEAR_BOUNDS.contains(&v),
        tree_lod_factor:|v| (0.0..=8.0).contains(&v),
        max_particles:|v| v<=8192,
        attached_particles:toggle,
        occlusion_culling:toggle,
        anisotropy:|v| matches!(v,1|2|4|8|16),
        max_texture_resolution:|v| settings::MAX_TEXTURE_RESOLUTIONS.contains(&v),
        adaptive_texture_loading:|v| v<=2,
        prioritize_world_textures:toggle,
        max_avatars:|v| (1..=100).contains(&v),
        max_complexity:|_:u32| true,
        max_attachment_area:|v| (0.0..=10000.0).contains(&v),
        avatar_loading_mode:|v|v<=2,
        loading_avatars:|v|v<=2,
        avatar_cache:toggle,
        complexity_mode:|v|v<=2,
        avatar_physics:toggle,
        avatar_physics_detail:unit,
        local_light_count:|v| v<=crate::scene::lights::MAX_LIGHTS as u32,
        others_attached_lights:toggle,
        shadow_quality:|v| v<=4,
        projector_shadows:toggle,
        projector_shadow_limit:|v| (1..=aurora_render::projector_shadows::MAX_PROJECTOR_SHADOWS as u8).contains(&v),
        contact_shadows:toggle,
        soft_shadows:toggle,
        shadow_softness:|v| (0.0..=settings::SHADOW_SOFTNESS_MAX).contains(&v),
        shadow_intensity:|v| (0.0..=1.0).contains(&v),
        ssao:|v| v<=2,
        ao_method:|v|v<=1,
        gtao_quality:|v|v<=3,
        screen_indirect_light:toggle,
        screen_indirect_intensity:|v| (0.0..=4.0).contains(&v),
        exposure:|v| (0.25..=4.0).contains(&v),
        glow:toggle,
        bloom:toggle,
        bloom_strength:|v| (0.05..=1.0).contains(&v),
        env_manual_transition:|v| (0.0..=60.0).contains(&v),
        night_sky:|_:crate::world::night_sky::NightSky|true,
        night_sky_hour:|_:crate::world::night_sky::StarHour|true,
        night_sky_gain:|v|crate::world::night_sky::GAIN_RANGE.contains(&v),
        night_sky_milky_way:|v|crate::world::night_sky::MILKY_WAY_RANGE.contains(&v),
        colored_sky_ambient:toggle,
        planet_curvature:toggle,
        planet_radius_km:|v|settings::PLANET_RADIUS_KM_RANGE.contains(&v),
        far_terrain:toggle,
        far_terrain_km:|v|settings::FAR_TERRAIN_KM.contains(&v),
        far_objects:toggle,
        sun_rays:toggle,
        sun_rays_strength:|v| settings::SUN_RAYS_STRENGTH.contains(&v),
        water_reflections:|v| v<=4,
        mirrors:|v| v<=4,
        ssr:toggle,
        reflection_probes:|v| v<=3,
        normal_precision:|v|v<=settings::NORMAL_PRECISION_HIGH,
        probe_count:|v| (8..=256).contains(&v),
        probe_range:|v| (settings::PROBE_RANGE_MIN..=settings::DRAW_DISTANCE_MAX).contains(&v),
        probe_refresh:|v| (settings::PROBE_REFRESH_MIN..=settings::PROBE_REFRESH_MAX).contains(&v),
        blend_order:|v|v<=crate::graphics_presets::BLEND_ORDER_STOCHASTIC,
        antialiasing:|v| v<=7,
        specular_aa:toggle,
        hdr_emissive:toggle,
        tonemapper:|v| v<=1,
        tonemap_mix:|v| (0.0..=1.0).contains(&v),
        sharpen:|v| (0.0..=1.0).contains(&v),
        fsr_quality:|v|v<=4,
        fsr_sharpness:|v|v<=100,
        render_scale_auto:toggle,
        render_scale_percent:|v| (50..=100).contains(&v),
        rt_quality:|v|v<=settings::RT_QUALITY_HIGH,
        rt_shadow_lamps:|v| (1..=settings::RT_SHADOW_LAMPS_MAX).contains(&v),
        rt_sun_softness:|v| (0.0..=settings::RT_SOFTNESS_MAX).contains(&v),
        rt_lamp_softness:|v| (0.0..=settings::RT_SOFTNESS_MAX).contains(&v),
        rt_gi_probes:toggle,
        fps_cap:toggle,
        fps_limit:|v| (10..=500).contains(&v),
    }
    effects {
        rt_enabled => ray_tracing.enabled:toggle,
        rt_lights => ray_tracing.lights:toggle,
        rt_indirect => ray_tracing.indirect:toggle,
        rt_reflections => ray_tracing.reflections:toggle,
        water_enabled => water_effects.enabled:toggle,
        water_quality => water_effects.quality:|v|v<=3,
        water_waves => water_effects.waves:toggle,
        water_absorption => water_effects.absorption:toggle,
        water_fresnel => water_effects.fresnel:toggle,
        water_shore_foam => water_effects.shore_foam:toggle,
        water_wet_ground => water_effects.wet_ground:toggle,
        water_contact_foam => water_effects.contact_foam:toggle,
        water_crest_foam => water_effects.crest_foam:toggle,
        water_interactions => water_effects.interactions:toggle,
        water_caustics => water_effects.caustics:toggle,
        water_splashes => water_effects.splashes:toggle,
        water_bubbles => water_effects.bubbles:toggle,
        water_wet_avatars => water_effects.wet_avatars:toggle,
        motion_blur_enabled => motion_blur.enabled:toggle,
        motion_blur_strength => motion_blur.strength:unit,
        dof_enabled => dof.enabled:toggle,
        dof_in_edit => dof.in_edit:toggle,
        dof_show_focus_point => dof.show_focus_point:toggle,
        dof_focus => dof.focus:|_:crate::dof::FocusMode|true,
        dof_f_number => dof.f_number:|v| (1.0..=64.0).contains(&v),
        dof_focal_length => dof.focal_length:|v| (1.0..=1000.0).contains(&v),
        dof_reference_fov => dof.reference_fov:|v| (10.0..=200.0).contains(&v),
        dof_max_coc => dof.max_coc:|v|crate::dof::MAX_COC.contains(&v),
        dof_transition => dof.transition:|v| (0.1..=10.0).contains(&v),
        dof_quality => dof.quality:|v|crate::dof::QUALITY.contains(&v),
    }
}

// Follow ui/options/saved_graphics.rs. Only names and the hardware
// requirement cross the bridge. The viewer captures its own sanitized
// quality fields. A request can never supply a Settings or Saved payload.
fn profiles(s: &Settings) -> Value {
    let items: Vec<_> = s
        .graphics_saved
        .iter()
        .filter(|(name, _)| saved::valid_name(name) && name.trim() == name.as_str())
        .map(|(name, profile)| json!({"name": name, "rt":profile.quality.effects.ray_tracing.enabled}))
        .collect();
    let selected = saved::selected(s).filter(|name| saved::valid_name(name) && name.trim() == *name);
    json!({"items":items,"selected":selected,"modified":saved::modified(s)})
}

fn profile(s: &mut Settings, value: &Value, can_deluxe: bool) -> Result<(), &'static str> {
    let request = value.as_object().ok_or("invalid profile operation")?;
    if request
        .keys()
        .any(|key| !matches!(key.as_str(), "name" | "action" | "allow_tracing"))
    {
        return Err("invalid profile argument");
    }
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .filter(|n| n.trim() == *n && saved::valid_name(n))
        .ok_or("invalid profile name")?;
    let action = value.get("action").and_then(Value::as_str).ok_or("invalid profile action")?;
    let existing = s.graphics_saved.get(name);
    match action {
        "save" if existing.is_some() => return Err("a profile already has that name"),
        "replace" | "load" | "delete" if existing.is_none() => return Err("unknown graphics profile"),
        "save" | "replace" => {
            let snapshot = s.own_profile();
            s.choose(|live| {
                live.graphics_saved.insert(name.to_owned(), snapshot.clone());
                live.graphics_saved_active = Some(name.to_owned());
            });
        }
        "load" => {
            if existing.is_some_and(|p| p.quality.effects.ray_tracing.enabled) {
                if !can_deluxe {
                    return Err("ray tracing unavailable on this host");
                }
                if value.get("allow_tracing").and_then(Value::as_bool) != Some(true) {
                    return Err("confirm ray tracing before loading");
                }
            }
            if !saved::select(s, name) {
                return Err("unknown graphics profile");
            }
        }
        "delete" => {
            s.choose(|live| {
                if live.graphics_saved_active.as_deref() == Some(name) {
                    live.graphics_saved_active = None;
                }
                live.graphics_saved.remove(name);
            });
        }
        _ => return Err("invalid profile action"),
    }
    Ok(())
}

// Only public built-ins cross the wire. User LUT ids contain their local
// filenames. Even clearing the stack is refused when one is present.
fn builtin(id: &str) -> bool {
    if let Some(id) = id.strip_prefix(looks::PACK) {
        return lut_packs::find(id).is_some();
    }
    if let Some(id) = id.strip_prefix(looks::AURORA) {
        return aurora_render::looks::aurora_look(id).is_some();
    }
    aurora_render::looks::legacy_look(id).is_some()
}

fn knob_range(kind: knobs::Kind) -> (&'static str, f32, f32) {
    use knobs::Kind;
    match kind {
        Kind::Range { min, max } => ("percent", min, max),
        Kind::Ratio { min, max } => ("ratio", min, max),
        Kind::Meters { min, max } => ("meters", min, max),
        Kind::Seed => ("seed", 0., 99.),
        Kind::Hue => ("hue", 0., 360.),
        Kind::Color => ("color", 0., 1.),
    }
}

// A catalogue request is separate from frequent preference readbacks. Reuse
// the native localized names, knob ranges and bundled LUT collection.
fn world_catalogue() -> Value {
    fn section(title: &str, entries: Vec<looks::Entry>) -> Value {
        let entries: Vec<_> = entries
            .into_iter()
            .map(|item| {
                let mut row = json!({"id":item.id,"name":item.name.as_ref(),"tip":item.tip});
                if let Some(id) = item.id.strip_prefix(looks::AURORA)
                    && let Some(look) = aurora_render::looks::aurora_look(id)
                {
                    let controls = knobs::knobs(id);
                    row["defaults"] = json!(knobs::defaults(controls, &look.ops));
                    row["controls"] = Value::Array(
                        controls
                            .iter()
                            .map(|control| {
                                let (kind, min, max) = knob_range(control.kind);
                                json!({"kind":kind,"label":aurora_i18n::text(control.label),"min":min,"max":max})
                            })
                            .collect(),
                    );
                }
                row
            })
            .collect();
        json!({"name":title,"entries":entries})
    }
    let tabs = looks::Tab::ALL.map(|tab| {
        let groups = match tab {
            looks::Tab::Legacy => vec![section("", looks::legacy_list())],
            looks::Tab::Aurora => looks::aurora_list()
                .into_iter()
                .map(|(group, entries)| section(looks::section_name(group), entries))
                .collect(),
            looks::Tab::Luts => looks::pack_list()
                .into_iter()
                .map(|(author, entries)| section(author, entries))
                .collect(),
        };
        json!({"name":tab.label(),"groups":groups})
    });
    json!({"tabs":tabs,"max":looks::MAX_LAYERS})
}

fn world_state(s: &Settings) -> Value {
    let world = &s.world_look;
    if !world.looks.iter().all(|l| builtin(&l.id)) {
        return Value::Null;
    }
    let mut settings = serde_json::Map::new();
    for layer in &world.looks {
        if let Some(values) = world.look_settings.get(&layer.id) {
            settings.insert(layer.id.clone(), json!(values));
        }
    }
    let favorites: Vec<_> = s.snapshot.look_favorites.iter().filter(|id| builtin(id)).collect();
    json!({"layers":world.looks,"settings":settings,"favorites":favorites})
}

fn edit_world_look(s: &mut Settings, key: &str, value: &Value) -> Result<(), &'static str> {
    if !s.world_look.looks.iter().all(|l| builtin(&l.id)) {
        return Err("edit this filter stack in the desktop viewer");
    }
    let invalid = "invalid world filter";
    let id = value["id"].as_str().filter(|id| builtin(id));
    match key {
        "world_look_stack" => {
            let layers = value.as_array().filter(|a| a.len() <= looks::MAX_LAYERS).ok_or(invalid)?;
            let layers: Vec<looks::Layer> = layers
                .iter()
                .map(|l| {
                    Ok(looks::Layer {
                        id: l["id"].as_str().filter(|id| builtin(id)).ok_or(invalid)?.to_owned(),
                        strength: scalar(&l["strength"], |n| n <= 100)?,
                        on: scalar(&l["on"], toggle)?,
                    })
                })
                .collect::<Result<_, &'static str>>()?;
            s.choose(|live| {
                let world = &mut live.world_look;
                world.on = crate::ui::world_look::switched_on(&world.looks, &layers, world.on);
                world.looks.clone_from(&layers);
            });
        }
        "world_look_favorite" => {
            let id = id.ok_or(invalid)?;
            let star = value["star"].as_bool().ok_or(invalid)?;
            s.choose(|live| {
                let favorites = &mut live.snapshot.look_favorites;
                if favorites.iter().any(|f| f == id) != star {
                    looks::toggle_favorite(favorites, id);
                }
            });
        }
        "world_look_setting" => {
            // Apply one native knob at a time, never unvalidated operation
            // vectors supplied by the remote device. A null index resets it.
            let id = id.ok_or(invalid)?;
            if !s.world_look.looks.iter().any(|layer| layer.id == id) {
                return Err(invalid);
            }
            let name = id.strip_prefix(looks::AURORA).ok_or(invalid)?;
            let look = aurora_render::looks::aurora_look(name).ok_or(invalid)?;
            let controls = knobs::knobs(name);
            let mut values = knobs::defaults(controls, &look.ops);
            let index = value.get("index").ok_or(invalid)?;
            if !index.is_null() {
                let i = index.as_u64().and_then(|i| usize::try_from(i).ok()).ok_or(invalid)?;
                let control = controls.get(i).ok_or(invalid)?;
                let at = controls[..i].iter().map(knobs::Knob::width).sum::<usize>();
                let raw = value["values"].as_array().filter(|a| a.len() == control.width()).ok_or(invalid)?;
                let (_, min, max) = knob_range(control.kind);
                if let Some(old) = s.world_look.look_settings.get(id).filter(|v| v.len() == values.len()) {
                    values.clone_from(old);
                }
                for (offset, component) in raw.iter().enumerate() {
                    let n = component.as_f64().ok_or(invalid)? as f32;
                    if !(min..=max).contains(&n) || (control.kind == knobs::Kind::Seed && n.fract() != 0.) {
                        return Err(invalid);
                    }
                    values[at + offset] = n;
                }
            }
            s.choose(|live| {
                live.world_look.look_settings.insert(id.to_owned(), values.clone());
            });
        }
        _ => return Err(invalid),
    }
    Ok(())
}

pub(super) fn command(s: &mut Settings, gpu: &aurora_render::GpuInfo, args: &Value, scale_factor: f64) -> Reply {
    let can_deluxe = matches!(
        gpu.ray_tracing,
        aurora_render::RayTracingSupport::Ready | aurora_render::RayTracingSupport::NotOpened
    );
    let mut refresh_scale = true;
    match (args.get("preset"), args.get("changes"), args.get("action")) {
        (None, None, Some(action)) if action.as_str() == Some("world_looks") => return Ok(world_catalogue()),
        // The App validates and commits hover height against the current
        // region's capabilities. Include a normal settings snapshot in reply.
        (None, None, Some(action)) if action.as_str() == Some("hover") => refresh_scale = false,
        (None, None, Some(action)) if action.as_str() == Some("profile") => {
            let value = args.get("value").ok_or("missing graphics profile")?;
            profile(s, value, can_deluxe)?;
            refresh_scale = value.get("action").and_then(Value::as_str) == Some("load");
        }
        (Some(level), None, None) => {
            let preset = level
                .as_u64()
                .and_then(|v| Preset::ALL.get(v as usize))
                .copied()
                .ok_or("unknown graphics preset")?;
            if preset == Preset::Deluxe && !can_deluxe {
                return Err("unsupported graphics preset");
            }
            preset.apply(s);
        }
        (None, Some(patch), None) => {
            if !can_deluxe && patch.as_object().is_some_and(|map| map.keys().any(|key| key.starts_with("rt_"))) {
                return Err("ray tracing unavailable on this host");
            }
            change(s, patch)?;
        }
        (None, None, None) => refresh_scale = false,
        _ => return Err("choose one graphics operation"),
    }
    if refresh_scale {
        super::sync_auto_render_scale(s, scale_factor);
    }
    let recommended = Preset::for_machine(gpu.integrated, gpu.dedicated_mb, gpu.shared_mb);
    let index = |p| Preset::ALL.iter().position(|q| *q == p);
    // Expose only applicable bounds, never the network adapter description.
    let detected = crate::net_adapters::detected();
    let slots = crate::net_adapters::custom_range(detected);
    Ok(json!({"values":values(s),"defaults":values(&Settings::default()),
    "download_max":*slots.end(),"download_limited":detected.is_some(),
    "profiles":profiles(s), "world_look":world_state(s),
    "gpu":gpu.name,"dedicated_mb":gpu.dedicated_mb,"can_deluxe":can_deluxe,
    "texture_budget_auto_mb":settings::auto_texture_budget(gpu.dedicated_mb,gpu.shared_mb,gpu.integrated),
    "recommended":index(recommended),"preset":Preset::matching(s).and_then(index)}))
}

// Keep status polling independent of the large graphics settings response.
// State changes go through the same requests as the native Performance window.
#[cfg(all(target_os = "linux", feature = "cypher-host"))]
impl super::App {
    pub(super) fn hosted_autotune(&mut self, args: &Value, watching: bool) -> Reply {
        use crate::ui::monitor::autotune::Request;
        use autotune::Status;
        if args.get("changes").is_some() || args.get("preset").is_some() || !self.in_world() {
            return Err("Autotune is unavailable.");
        }
        let before = self.autotune_status();
        match args["value"].as_str() {
            Some("state") => {}
            Some("start") if watching && matches!(before, Status::Off | Status::Finished) => self.autotune_request(Request::Start),
            Some("stop") if before != Status::Off => self.autotune_request(Request::Stop),
            Some("keep") if before == Status::Finished && self.settings.photo_held.is_none() => self.autotune_request(Request::Keep),
            _ => return Err("Autotune action unavailable."),
        }
        let v = self.autotune_view();
        let status = match v.status {
            Status::Off => "off",
            Status::Waiting => "waiting",
            Status::Lowering => "lowering",
            Status::OnTarget => "on_target",
            Status::CannotReach => "cannot_reach",
            Status::Finished => "finished",
        };
        Ok(json!({
            "watching":watching, "status": status, "can_keep":v.can_keep,
            "target": autotune::effective_target(&v.config,v.held_to),
            "fps":v.frame_ms.filter(|ms| *ms > 0.0).map(|ms|1000.0/ms),
            "draw_distance":v.live.draw_distance, "user_draw_distance":v.user.draw_distance,
            "max_avatars":v.live.max_avatars, "user_max_avatars":v.user.max_avatars,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hosted_camera_and_beam_options_keep_privacy_controls_separate() {
        let mut s = Settings::default();
        s.lookat.private_edit_beam = true;
        s.lookat.private = true;
        let edits = json!({
            "camera_disable_constraints":true, "camera_ignore_sim_constraints":true,
            "lookat_style":"Legacy", "beams_style":"Legacy", "beams_show":false, "show_back_slurl":false
        });
        change(&mut s, &edits).expect("supported viewer choices");
        let applied = values(&s);
        for (key, value) in edits.as_object().expect("settings object") {
            assert_eq!(&applied[key], value);
        }
        assert!(s.lookat.private && s.lookat.private_edit_beam);
        for invalid in [
            json!({"beams_show":true, "lookat_style":"Unknown"}),
            json!({"beams_style":{"Legacy":null}}),
            json!({"camera_disable_constraints":1}),
            json!({"camera_ignore_sim_constraints":"true"}),
            json!({"show_back_slurl":null}),
        ] {
            assert!(change(&mut s, &invalid).is_err());
            assert!(!s.beams.show);
        }
        s.rlva_enabled = true;
        let locked = values(&s);
        assert!(locked.get("camera_disable_constraints").is_none());
        assert!(locked.get("camera_ignore_sim_constraints").is_none());
    }

    #[test]
    fn hosted_download_controls_respect_the_native_adapter_cap() {
        let mut s = Settings::default();
        let adapter = crate::net_adapters::detected();
        let range = crate::net_adapters::custom_range(adapter);
        change(
            &mut s,
            &json!({"download_connections":"Custom","downloads_at_once":*range.end(),"no_neighbour_regions":true,
          "plates_jiggle":true,"plates_click_combo":true,"reduce_motion":true}),
        )
        .unwrap();
        assert_eq!(s.downloads_at_once, *range.end());
        assert!(s.no_neighbour_regions && s.plates_jiggle && s.plates_click_combo && s.reduce_motion);
        assert_eq!(values(&s)["download_connections"], "Custom");
        assert!(change(&mut s, &json!({"downloads_at_once":*range.end()+1})).is_err());
        assert!(change(&mut s, &json!({"downloads_at_once":1})).is_err());
        assert!(change(&mut s, &json!({"download_connections":"Unsupported"})).is_err());
        assert_eq!(
            change(&mut s, &json!({"download_connections":"Adaptive"})).is_ok(),
            adapter.is_none()
        );
    }

    #[test]
    fn hosted_build_preferences_only_change_supported_defaults() {
        let mut s = Settings::default();
        let material = s.build.new_prim_material;
        let limit = s.build.select_limit();
        change(
            &mut s,
            &json!({"build_new_prim_size":[1.25,0.5,2.0],"build_select_owned_only":true,
        "build_select_movable_only":true,"build_grid_resolution":0.125}),
        )
        .unwrap();
        assert_eq!(values(&s)["build_new_prim_size"], json!([1.25, 0.5, 2.0]));
        assert!(s.build.select_owned_only && s.build.select_movable_only);
        for patch in [
            json!({"build_new_prim_size":[0.0,1,1]}),
            json!({"build_new_prim_size":[0.5,10.1,1]}),
            json!({"build_new_prim_size":[1,1]}),
            json!({"build_grid_resolution":5.1}),
            json!({"build_grid_resolution":0}),
            json!({"build_select_owned_only":false,"build_new_prim_material":2}),
            json!({"build_limit_select_distance":false}),
        ] {
            assert!(change(&mut s, &patch).is_err());
        }
        assert!(s.build.select_owned_only);
        assert_eq!(s.build.new_prim_size, [1.25, 0.5, 2.0]);
        assert_eq!(s.build.grid_resolution, 0.125);
        assert_eq!(s.build.select_limit(), limit);
        assert_eq!(s.build.new_prim_material, material);
    }

    #[test]
    fn hosted_autotune_bounds_and_atomic_settings() {
        let mut s = Settings::default();
        change(
            &mut s,
            &json!({"autotune_target_fps":35, "autotune_continuous":true, "autotune_keep_continuous":false,
            "autotune_strategy":"AvatarsOnly", "autotune_by_distance":true, "autotune_impostor_distance":80,
            "autotune_min_draw_distance":64}),
        )
        .unwrap();
        let config = s.autotune.clone();
        assert!(!config.runs_at_login());
        assert_eq!(config.strategy, autotune::Strategy::AvatarsOnly);
        assert_eq!(values(&s)["autotune_target_fps"], 35);
        for patch in [
            json!({"autotune_target_fps":0}),
            json!({"autotune_target_fps":301}),
            json!({"autotune_continuous":false,"autotune_strategy":"Other"}),
            json!({"autotune_impostor_distance":15}),
            json!({"autotune_min_draw_distance":257}),
        ] {
            assert!(change(&mut s, &patch).is_err());
            assert_eq!(s.autotune, config);
        }
    }

    #[test]
    fn hosted_filters_use_the_native_stack_and_hide_local_luts() {
        let mut s = Settings::default();
        let catalogue = world_catalogue();
        assert_eq!(catalogue["tabs"][0]["name"], looks::Tab::Legacy.label());
        let id = &catalogue["tabs"][1]["groups"][0]["entries"][0]["id"];
        assert!(id.is_string());
        let layer = json!({"id":id,"on":true,"strength":43});
        change(&mut s, &json!({"world_look_stack":[layer]})).expect("choose built-in filter");
        assert!(s.world_look.on);
        change(&mut s, &json!({"world_look_setting":{"id":id,"index":null}})).expect("reset filter");
        change(&mut s, &json!({"world_look_favorite":{"id":id,"star":true}})).expect("star");
        let expected = world_state(&s);
        assert_eq!(expected["favorites"][0], *id);
        assert_eq!(expected["layers"][0], layer);
        for bad in [
            json!({"world_look_stack":vec![layer;looks::MAX_LAYERS+1]}),
            json!({"world_look_stack":[{"id":"Sepia","on":true,"strength":101}]}),
            json!({"world_look_stack":[{"id":"lut:local.cube","on":true,"strength":50}]}),
            json!({"world_look_setting":{"id":id,"index":0,"values":[1e15]}}),
            json!({"world_look_setting":{"id":id,"index":999,"values":[]}}),
            json!({"world_look_favorite":{"id":"lut:local.cube","star":true}}),
        ] {
            assert!(change(&mut s, &bad).is_err());
            assert_eq!(world_state(&s), expected);
        }
        s.snapshot.look_favorites.push("lut:local.cube".into());
        assert_eq!(world_state(&s), expected);
        s.world_look.looks.push(looks::Layer::new("lut:local.cube"));
        assert!(world_state(&s).is_null());
        assert!(change(&mut s, &json!({"world_look_stack":[]})).is_err());
    }

    #[test]
    fn hosted_graphics_profiles_keep_identity_and_exclude_other_settings() {
        let mut s = Settings::default();
        let save = json!({"name":"Sample","action":"save"});
        let load = json!({"name":"Sample","action":"load"});
        let replace = json!({"name":"Sample","action":"replace"});
        let delete = json!({"name":"Sample","action":"delete"});
        let old_distance = s.draw_distance;
        profile(&mut s, &save, true).expect("save");
        for invalid in [
            save.clone(),
            json!({"name":"Other","action":"replace"}),
            json!({"name":"x".repeat(65),"action":"save"}),
            json!({"name":"x\ny","action":"save"}),
            json!({"name":" ","action":"save"}),
            json!({"name":"Other","action":"save","settings":{"draw_distance":1}}),
        ] {
            assert!(profile(&mut s, &invalid, true).is_err())
        }
        let other = 1.25;
        change(&mut s, &json!({"draw_distance":64.0,"ui_scale":other,"camera_preset":"Front"})).expect("modify");
        let info = profiles(&s);
        assert_eq!(info["selected"], "Sample");
        assert_eq!(info["modified"], true);
        assert_eq!(info["items"].as_array().map(Vec::len), Some(1));
        assert!(info["items"][0].get("quality").is_none());
        profile(&mut s, &load, true).expect("restore");
        assert_eq!(s.draw_distance, old_distance);
        assert_eq!(s.ui_scale, other);
        assert_eq!(s.camera.preset, crate::camera::CameraPreset::Front);
        change(&mut s, &json!({"rt_enabled":true})).expect("custom");
        profile(&mut s, &replace, true).expect("replace");
        change(&mut s, &json!({"rt_enabled":false})).expect("disable");
        assert!(profile(&mut s, &load, true).is_err());
        let consent = json!({"name":"Sample","action":"load","allow_tracing":true});
        assert!(profile(&mut s, &consent, false).is_err());
        assert!(!s.ray_tracing.enabled);
        profile(&mut s, &consent, true).expect("confirmed");
        assert!(s.ray_tracing.enabled);
        profile(&mut s, &delete, true).expect("delete");
        assert!(saved::selected(&s).is_none());
        assert!(profile(&mut s, &delete, true).is_err());
    }

    #[test]
    fn viewer_edits_preserve_graphics_and_validate_the_entire_patch() {
        let mut s = Settings {
            graphics_saved_active: Some("custom".into()),
            ..Settings::default()
        };
        let input = json!({
            "use_display_names":false,"show_usernames":false,"legacy_username_format":false,"trim_resident":false,
            "chat_mention_autocomplete":false,"toast_group_im":true,"plates_hover_expand":false,
            "contact_markers":true,"contact_marker_anchor":"Body","display_name_notices":true,
            "relation_names":false,"tag_friend":[1,44,255,102],"tag_match":[15,30,45,255],
            "plate_click":"OfferTeleport", "plate_shift_click":"InstantMessage", "plate_ctrl_click":"Menu",
            "show_own_name_tag":false,"name_tag_show_seconds":7.0,"mmo_mouse_buttons":true,
            "arrows_strafe":true,"click_avatar_keeps_camera":true,"reset_on_movement":false,
            "ui_scale":1.25, "group_titles":"AllExceptMine","ground_avatar_feet":true,"ground_feet_max_height":0.5,
            "ground_feet_max_avatars":8,"ground_sit_max_height":0.25,"automatic_fly":false,
            "lookat_head_pitch":45.0,"lookat_head_yaw":120.0,"lookat_static_eyes":true,
            "third_person_follow_joint":"Head","third_person_follow_intensity":150
        });
        change(&mut s, &input).expect("valid viewer settings");
        change(&mut s, &json!({"camera_offset":[-4.0,0.0,1.0],"camera_focus_offset":[1.0,0.0,2.0]})).expect("custom camera");
        assert_eq!(s.camera.preset, crate::camera::CameraPreset::Custom);
        assert_eq!(s.camera.focus_offset, [1., 0., 2.]);
        let additional = json!({
            "conversation_unread_mark":"Glow","flash_unread_conversations":false,
            "double_click":"Run","block_click_sit":true,"rigged_click_animesh":false,"rigged_click_own":true,"rigged_click_others":true,
            "chat_bubbles":true,"chat_bubbles_hide_console":false,"typing_bubbles":true,
            "chat_bubble_opacity":0.75,"object_chat_bubbles":true,
            "show_interface_in_mouselook":true,"show_mouselook_instructions":false,
            "mouselook_combat":true,"mouselook_iff":true,"mouselook_iff_range":500.0,
            "lookat_show_targets":true,"lookat_show_names":4,"lookat_hide_own":false,"lookat_lines":true,
            "texture_budget_auto":false,"texture_budget_mb":4096,
        });
        change(&mut s, &additional).expect("valid live viewer preferences");
        let expected = values(&s);
        for (key, value) in input
            .as_object()
            .expect("test object")
            .iter()
            .chain(additional.as_object().expect("test object"))
        {
            assert_eq!(&expected[key], value);
        }
        assert_eq!(s.graphics_saved_active.as_deref(), Some("custom"));
        for bad in [
            json!({"name_tag_distance":129, "draw_distance":32}),
            json!({"camera_zoom_time":-1}),
            json!({"ui_scale":0.74}),
            json!({"ui_scale":2.01}),
            json!({"ground_feet_max_avatars":101}),
            json!({"ground_sit_max_height":0.6}),
            json!({"ground_feet_max_height":1.1}),
            json!({"group_titles":{"None":null}}),
            json!({"group_titles":"Friends"}),
            json!({"lookat_head_pitch":121}),
            json!({"lookat_head_yaw":-1}),
            json!({"lookat_static_eyes":1}),
            json!({"lookat_show_names":5}),
            json!({"mouselook_iff_range":501.0}),
            json!({"bandwidth_kbps":49}),
            json!({"bandwidth_kbps":4001}),
            json!({"texture_budget_mb":255}),
            json!({"texture_budget_mb":32769}),
            json!({"conversation_unread_mark":"Custom"}),
            json!({"chat_bubble_opacity":1.01}),
            json!({"camera_offset":[1.0, 2.0, 1.0e9]}),
            json!({"camera_focus_offset":[1.0, 2.0]}),
            json!({"double_click":"Sit"}),
            json!({"plate_click":"Invalid"}),
            json!({"tag_friend":[0,0,0]}),
            json!({"tag_me":[1,2,3,256]}),
            json!({"colors":{"tag_me":[1,2,3,4]}}),
            json!({"contact_marker_anchor":"Feet"}),
            json!({"plate_click":{"Menu":null}}),
            json!({"reset_on_movement":"false"}),
            json!({"third_person_follow_joint":"Invalid"}),
            json!({"third_person_follow_intensity":501}),
            json!({"camera_offset_scale":0.1}),
        ] {
            assert!(change(&mut s, &bad).is_err());
            assert_eq!(values(&s), expected);
        }
        change(&mut s, &json!({"third_person_follow_joint":null})).expect("clear joint");
        assert!(s.camera.third_person_follow_joint.is_none());
        change(&mut s, &json!({"draw_distance":96})).expect("valid graphics change");
        assert!(s.graphics_saved_active.is_none());
    }

    #[test]
    fn scoped_effects_validate_before_changing_the_renderer() {
        let mut s = Settings {
            graphics_saved_active: Some("custom".into()),
            ..Default::default()
        };
        change(
            &mut s,
            &json!({
                "friends_only": true, "object_im_filter_scope":"Parcel",
                "hover_tips_enabled":true,"hover_tips_form":"Readout","hover_tips_delay":0.2,
                "floating_text_background":"Hovered","toast_im":false,"chat_beyond_range":0.5
            }),
        )
        .expect("valid non-render preferences");
        assert_eq!(s.graphics_saved_active.as_deref(), Some("custom"));
        assert!(s.autoresponse.friends_only);
        assert!(s.hover_tips.enabled);
        assert_eq!(values(&s)["hover_tips_form"], "Readout");
        assert_eq!(values(&s)["object_im_filter_scope"], "Parcel");
        let before = values(&s);
        for bad in [
            json!({"chat_beyond_range":1.1}),
            json!({"object_im_filter_scope":"Any"}),
            json!({"im_toast_seconds":61}),
            json!({"hover_tips_delay":6.01,"hover_tips_enabled":false}),
            json!({"hover_tips_form":"Invalid"}),
            json!({"floating_text_fade_range":0.0}),
            json!({"floating_text_background":{"Off":null}}),
            json!({"water_quality":4,"dof_enabled":true}),
            json!({"dof_focus":"Invalid"}),
            json!({"dof_max_coc":65}),
            json!({"motion_blur_strength":1.01}),
            json!({"rt_quality":3}),
            json!({"rt_shadow_lamps":0}),
            json!({"rt_lamp_softness":4.1}),
            json!({"render_scale_percent":49}),
            json!({"fsr_quality":5}),
            json!({"fsr_sharpness":101}),
            json!({"lookat_aim":"Invalid"}),
            json!({"parcel_visibility_mode":"None"}),
            json!({"parcel_visibility":{"parcels":[]}}),
            json!({"probe_refresh":4}),
            json!({"planet_radius_km":10}),
            json!({"far_terrain_km":17}),
            json!({"screen_indirect_intensity":4.1}),
            json!({"projector_shadow_limit":0}),
            json!({"lod_worn_distance":21}),
            json!({"water_effects":{"enabled":true}}),
        ] {
            assert!(change(&mut s, &bad).is_err());
            assert_eq!(values(&s), before);
        }
        let fields = json!({
            "dof_enabled":true, "dof_focus":"Click","dof_f_number":4.0,"dof_show_focus_point":true,
            "water_enabled":true, "water_quality":3, "water_splashes":false,
            "motion_blur_strength":0.5,"ambient_dummy":true
        });
        assert!(change(&mut s, &fields).is_err());
        assert_eq!(values(&s), before);
        let mut valid = fields;
        valid.as_object_mut().expect("test object").remove("ambient_dummy");
        change(&mut s, &valid).expect("renderer effects");
        let after = values(&s);
        for (key, value) in valid.as_object().expect("test object") {
            assert_eq!(&after[key], value);
        }
        assert!(s.graphics_saved_active.is_none());
        for key in [
            "autoresponse",
            "colors",
            "object_im_filter",
            "water_effects",
            "night_sky_latitude",
            "night_sky_longitude",
        ] {
            assert!(after.get(key).is_none());
        }
    }

    #[test]
    fn traced_quality_uses_native_lamp_counts_except_for_explicit_overrides() {
        let mut s = Settings::default();
        change(&mut s, &json!({"rt_enabled":true, "rt_quality":0})).expect("low");
        assert!(s.ray_tracing.enabled);
        assert_eq!(u32::from(s.rt_shadow_lamps), Settings::rt_lamp_quality(0).lamps);
        change(&mut s, &json!({"rt_quality":2, "rt_shadow_lamps":3})).expect("saved profile");
        assert_eq!(s.rt_shadow_lamps, 3);
    }

    #[test]
    fn graphics_access_is_bounded_and_atomic() {
        let mut s = Settings::default();
        let old = values(&s);
        assert!(change(&mut s, &json!({"draw_distance":64,"username":"x"})).is_err());
        assert!(change(&mut s, &json!({"fps_limit":0})).is_err());
        assert_eq!(old, values(&s));
        assert!(old.get("username").is_none());
        change(&mut s, &json!({"draw_distance":96,"shadow_quality":0})).expect("valid graphics");
        assert_eq!(s.draw_distance, 96.);
        assert!(!s.shadows);
        assert!(change(&mut s, &json!({"lookat_private":false,"lookat_max_distance":100})).is_err());
        assert!(change(&mut s, &json!({"lookat_private":"off"})).is_err());
        change(&mut s, &json!({"lookat_private":true,"lookat_max_distance":12})).expect("valid privacy settings");
        assert!(s.lookat.private);
        assert_eq!(values(&s)["lookat_max_distance"], 12.0);
    }
}
