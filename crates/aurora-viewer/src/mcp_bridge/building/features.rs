//! Native extra-parameter edits with effective permission and full-update readback.
use super::*;
use crate::build::edits::{
    CLICK_ACTION_SIT, CLICK_ACTION_TOUCH, FLEX_DEFAULT, LIGHT_DEFAULT, LIGHT_IMAGE_DEFAULT, PROBE_BOX, PROBE_DEFAULT, PROBE_DYNAMIC,
    PROBE_MIRROR, PROBE_UPDATE, probe_update_flags,
};
use crate::world::objects::Object;
use aurora_prim::extra::{self, ExtraParams};
use aurora_prim::params::{LL_PCODE_PATH_FLEXIBLE, LL_PCODE_PATH_LINE};

/// Extra state changed by one of the native compound feature operations.
#[derive(Debug, Clone, Default)]
pub(super) struct CoupledReadback {
    shape: Option<aurora_prim::RawShape>,
    root_flags: Option<(Uuid, u64, u32)>,
    click_action: Option<u8>,
    transparent_faces: Option<usize>,
}
const ROOT_FLAGS: u32 = FLAGS_USE_PHYSICS | FLAGS_PHANTOM | FLAGS_TEMPORARY_ON_REZ;
impl CoupledReadback {
    pub(super) fn seen(&self, world: &World, object: &Object) -> bool {
        self.shape.is_none_or(|shape| object.volume.to_raw() == shape)
            && self.click_action.is_none_or(|action| object.click_action == action)
            && self.transparent_faces.is_none_or(|count| {
                object
                    .te
                    .as_ref()
                    .is_some_and(|te| te.faces.len() >= count && te.faces[..count].iter().all(|face| face.color[3] <= 1.0 / 255.0))
            })
            && self.root_flags.is_none_or(|(root, serial, flags)| {
                world
                    .objects
                    .index_of_uuid(&root)
                    .and_then(|idx| world.objects.get(idx))
                    .is_some_and(|root| root.full_update_serial != serial && root.update_flags & ROOT_FLAGS == flags)
            })
    }
}

pub(super) fn bytes(extra: &ExtraParams, kind: u16) -> Option<Vec<u8>> {
    match kind {
        extra::PARAMS_LIGHT => extra.light.as_ref().map(extra::pack_light),
        extra::PARAMS_FLEXIBLE => extra.flexible.as_ref().map(extra::pack_flexible),
        extra::PARAMS_LIGHT_IMAGE => extra.light_image.as_ref().map(extra::pack_light_image),
        extra::PARAMS_REFLECTION_PROBE => extra.reflection_probe.as_ref().map(extra::pack_reflection_probe),
        extra::PARAMS_EXTENDED_MESH => extra.extended_mesh_flags.filter(|flags| *flags != 0).map(extra::pack_extended_mesh),
        _ => None,
    }
}

pub(super) fn value(o: &Object, path: &str) -> Option<Value> {
    let e = &o.extra;
    Some(match path {
        "feature.light.enabled" => json!(e.light.is_some()),
        "feature.light.color" => json!(e.light?.color),
        "feature.light.intensity" => json!(e.light?.color[3]),
        "feature.light.radius" => json!(e.light?.radius),
        "feature.light.falloff" => json!(e.light?.falloff),
        "feature.flexible.enabled" => json!(o.has_flexible_path() && e.flexible.is_some()),
        "feature.flexible.softness" => json!(e.flexible?.softness),
        "feature.flexible.gravity" => json!(e.flexible?.gravity),
        "feature.flexible.tension" => json!(e.flexible?.tension),
        "feature.flexible.air_friction" => json!(e.flexible?.air_friction),
        "feature.flexible.wind_sensitivity" => json!(e.flexible?.wind_sensitivity),
        "feature.flexible.user_force" => json!(e.flexible?.user_force.to_array()),
        "feature.projector.enabled" => json!(e.light_image.is_some()),
        "feature.projector.parameters" => json!(e.light_image?.params.to_array()),
        "feature.reflection_probe.enabled" => json!(e.reflection_probe.is_some()),
        "feature.reflection_probe.ambiance" => json!(e.reflection_probe?.ambiance),
        "feature.reflection_probe.clip_distance" => json!(e.reflection_probe?.clip_distance),
        "feature.reflection_probe.flags" => json!(e.reflection_probe?.flags),
        "feature.reflection_probe.shape" => json!(if e.reflection_probe?.flags & PROBE_BOX != 0 {
            "box"
        } else {
            "sphere"
        }),
        "feature.reflection_probe.mode" => json!(match e.reflection_probe?.flags & PROBE_UPDATE {
            0 => "static",
            PROBE_DYNAMIC => "dynamic",
            PROBE_MIRROR => "mirror_environment",
            _ => "mirror_everything",
        }),
        "feature.animated_mesh.enabled" => json!(e.extended_mesh_flags.unwrap_or_default() & extra::EXTENDED_MESH_ANIMATED != 0),
        "feature.texture_animation.enabled" => json!(o.tex_anim.is_some_and(|anim| anim.mode & aurora_net::objects::TextureAnim::ON != 0)),
        "feature.texture_animation.mode" => json!(o.tex_anim?.mode),
        "feature.texture_animation.face" => json!(o.tex_anim?.face),
        "feature.texture_animation.grid" => json!([o.tex_anim?.size_x, o.tex_anim?.size_y]),
        "feature.texture_animation.start" => json!(o.tex_anim?.start),
        "feature.texture_animation.length" => json!(o.tex_anim?.length),
        "feature.texture_animation.rate" => json!(o.tex_anim?.rate),
        "feature.particles.present" => json!(o.particles.is_some()),
        "feature.sound.requested" => json!(!o.sound.id.is_nil()),
        "feature.sound.gain" if !o.sound.id.is_nil() => json!(o.sound.gain),
        "feature.sound.flags" if !o.sound.id.is_nil() => json!(o.sound.flags),
        "feature.sound.radius" if !o.sound.id.is_nil() => json!(o.sound.radius),
        "feature.media.present" => json!(!o.media_url.is_empty()),
        path if path.starts_with("feature.particles.") => {
            let particles = aurora_prim::particles::parse(o.particles.as_ref()?)?;
            match path {
                "feature.particles.pattern" => json!(particles.pattern),
                "feature.particles.burst_interval" => json!(particles.burst_rate),
                "feature.particles.burst_count" => json!(particles.burst_part_count),
                "feature.particles.source_lifetime" => json!(particles.max_age),
                "feature.particles.particle_lifetime" => json!(particles.part.max_age),
                "feature.particles.acceleration" => json!(particles.part_accel.to_array()),
                _ => return None,
            }
        }
        _ => return None,
    })
}
fn enabled(args: &Map<String, Value>) -> Result<Option<bool>, ToolError> {
    args.get("enabled")
        .map(|v| v.as_bool().ok_or_else(|| invalid("enabled must be boolean")))
        .transpose()
}
fn patch_number(args: &Map<String, Value>, name: &str, field: &mut f32, min: f32, max: f32) -> Result<(), ToolError> {
    if let Some(value) = number(args, name, min, max)? {
        *field = value;
    }
    Ok(())
}
fn disable(args: &Map<String, Value>) -> Result<bool, ToolError> {
    let off = enabled(args)? == Some(false);
    if off && args.len() != 1 {
        return Err(invalid("disable is a single explicit operation"));
    }
    Ok(off)
}

impl Building {
    pub(super) fn plan_feature(
        &self,
        args: &Value,
        objects: &Objects,
        cx: &Ctx,
        now: Instant,
        at_send: bool,
    ) -> Result<Planned, ToolError> {
        let world = world(cx)?;
        let args = known(args, &["object_id", "revision", "kind", "changes"])?;
        let t = self.editable(objects, cx, args, now, at_send, EditAuthority::Properties)?;
        let props = objects
            .permissions(t.object)
            .ok_or_else(|| stale("read build_object_get with permissions=true first"))?;
        let revision = text(args, "revision")?;
        if !self
            .revisions
            .iter()
            .any(|r| r.id == revision && r.permissions == Some(PermissionStamp::from_props(props)))
        {
            return Err(stale("permission context changed; read with permissions=true again"));
        }
        let o = world.objects.get(t.idx).ok_or_else(|| stale("object left the region"))?;
        if o.pcode != aurora_prim::params::LL_PCODE_VOLUME || o.full_update_serial == 0 {
            return Err(not_allowed("feature edit requires a received volume prim"));
        }
        let kind = text(args, "kind")?;
        let changes = args.get("changes").ok_or_else(|| invalid("changes required"))?;
        if changes.as_object().is_none_or(Map::is_empty) {
            return Err(invalid("nonempty feature patch required"));
        }
        let mut preceding = Vec::new();
        let mut followups = Vec::new();
        let mut coupled = CoupledReadback::default();
        let (param_type, in_use, data) = match kind {
            "light" => {
                let patch = known(changes, &["enabled", "color", "intensity", "radius", "falloff"])?;
                let mut light = o.extra.light.unwrap_or(LIGHT_DEFAULT);
                let off = disable(patch)?;
                if !off && o.extra.light.is_none() && enabled(patch)? != Some(true) {
                    return Err(not_allowed("explicitly enable an absent light"));
                }
                if let Some(rgb) = numbers::<3>(patch, "color", 0.0, 1.0)? {
                    light.color[..3].copy_from_slice(&rgb);
                }
                patch_number(patch, "intensity", &mut light.color[3], 0.0, 1.0)?;
                patch_number(patch, "radius", &mut light.radius, 0.0, 20.0)?;
                patch_number(patch, "falloff", &mut light.falloff, 0.0, 2.0)?;
                (extra::PARAMS_LIGHT, !off, extra::pack_light(&light))
            }
            "flexible" => {
                let patch = known(
                    changes,
                    &[
                        "enabled",
                        "softness",
                        "gravity",
                        "tension",
                        "air_friction",
                        "wind_sensitivity",
                        "user_force",
                    ],
                )?;
                if o.volume.sculpt.is_some() || !matches!(o.volume.path.curve_type, LL_PCODE_PATH_LINE | LL_PCODE_PATH_FLEXIBLE) {
                    return Err(not_allowed("flexibility requires a native line or flexible path"));
                }
                let off = disable(patch)?;
                let was_flexible = o.has_flexible_path();
                if !off && !was_flexible && enabled(patch)? != Some(true) {
                    return Err(not_allowed("explicitly enable flexibility before changing its parameters"));
                }
                if was_flexible == off {
                    let root = world.objects.get(t.root_idx).ok_or_else(|| stale("missing linkset root"))?;
                    if root.full_update_serial == 0 || !crate::build::can_modify(world, t.root_idx) {
                        return Err(not_allowed("flexibility requires confirmed Modify permission on the linkset root"));
                    }
                    if !off && o.click_action == CLICK_ACTION_SIT {
                        preceding.push(BuildCmd::SetClickAction {
                            handle: t.handle,
                            local_ids: vec![t.local_id],
                            action: CLICK_ACTION_TOUCH,
                        });
                        coupled.click_action = Some(CLICK_ACTION_TOUCH);
                    }
                    let mut flags = root.update_flags & ROOT_FLAGS;
                    if off {
                        flags &= !FLAGS_PHANTOM;
                    } else {
                        flags = (flags & !FLAGS_USE_PHYSICS) | FLAGS_PHANTOM;
                    }
                    let flag_update = BuildCmd::SetFlags {
                        handle: t.handle,
                        local_id: root.key.local_id,
                        physics: flags & FLAGS_USE_PHYSICS != 0,
                        temporary: flags & FLAGS_TEMPORARY_ON_REZ != 0,
                        phantom: flags & FLAGS_PHANTOM != 0,
                    };
                    coupled.root_flags = Some((root.full_id, root.full_update_serial, flags));
                    let mut volume = o.volume;
                    volume.path.curve_type = if off { LL_PCODE_PATH_LINE } else { LL_PCODE_PATH_FLEXIBLE };
                    let shape = volume.to_raw();
                    followups.push(BuildCmd::SetShape {
                        handle: t.handle,
                        local_ids: vec![t.local_id],
                        shape,
                    });
                    coupled.shape = Some(shape);
                    // The simulator enforces phantom while the path is still
                    // flexible. Clear it only after the removal and regular
                    // path update have been submitted through the same circuit.
                    if off {
                        followups.push(flag_update);
                    } else {
                        preceding.push(flag_update);
                    }
                }
                let mut f = o.extra.flexible.unwrap_or(FLEX_DEFAULT);
                if let Some(v) = patch.get("softness") {
                    f.softness = v.as_u64().filter(|v| *v <= 3).ok_or_else(|| invalid("softness must be 0 to 3"))? as u8;
                }
                patch_number(patch, "gravity", &mut f.gravity, -10.0, 10.0)?;
                patch_number(patch, "tension", &mut f.tension, 0.0, 10.0)?;
                patch_number(patch, "air_friction", &mut f.air_friction, 0.0, 10.0)?;
                patch_number(patch, "wind_sensitivity", &mut f.wind_sensitivity, 0.0, 10.0)?;
                if let Some(force) = numbers::<3>(patch, "user_force", -10.0, 10.0)? {
                    f.user_force = Vec3::from_array(force);
                }
                (extra::PARAMS_FLEXIBLE, !off, extra::pack_flexible(&f))
            }
            "projector" => {
                let patch = known(changes, &["enabled", "texture_item", "fov", "focus", "ambiance"])?;
                let off = disable(patch)?;
                if !off && o.extra.light.is_none() {
                    return Err(not_allowed("enable native light before a projector"));
                }
                let mut image = o.extra.light_image.unwrap_or(LIGHT_IMAGE_DEFAULT);
                if patch.get("texture_item").is_some() {
                    image.texture = asset_item(cx, world, uuid(patch, "texture_item")?, AT_TEXTURE, "texture")?;
                }
                if !off && image.texture.is_nil() {
                    return Err(invalid("projector needs a full-permission inventory texture"));
                }
                patch_number(patch, "fov", &mut image.params.x, 0.0, 3.0)?;
                patch_number(patch, "focus", &mut image.params.y, -20.0, 20.0)?;
                patch_number(patch, "ambiance", &mut image.params.z, 0.0, 1.0)?;
                (extra::PARAMS_LIGHT_IMAGE, !off, extra::pack_light_image(&image))
            }
            "reflection_probe" => {
                let patch = known(changes, &["enabled", "ambiance", "clip_distance", "dynamic", "shape", "mode"])?;
                let off = disable(patch)?;
                let creating = o.extra.reflection_probe.is_none() && !off;
                if creating && enabled(patch)? != Some(true) {
                    return Err(not_allowed("explicitly enable a reflection probe first"));
                }
                let mut probe = o.extra.reflection_probe.unwrap_or(PROBE_DEFAULT);
                if creating && o.volume.path.curve_type == LL_PCODE_PATH_LINE {
                    probe.flags |= PROBE_BOX;
                }
                let previous_flags = probe.flags;
                if let Some(shape) = patch.get("shape") {
                    let shape = match shape.as_str() {
                        Some("box") => PROBE_BOX,
                        Some("sphere") => 0,
                        _ => return Err(invalid("probe shape is box or sphere")),
                    };
                    probe.flags = (probe.flags & !PROBE_BOX) | shape;
                }
                if patch.contains_key("mode") && patch.contains_key("dynamic") {
                    return Err(invalid("choose mode or dynamic, not both"));
                }
                if let Some(mode) = patch.get("mode") {
                    let update = match mode.as_str() {
                        Some("static") => 0,
                        Some("dynamic") => PROBE_DYNAMIC,
                        Some("mirror_environment") => PROBE_MIRROR,
                        Some("mirror_everything") => PROBE_UPDATE,
                        _ => return Err(invalid("unknown native reflection probe mode")),
                    };
                    probe.flags = probe_update_flags(probe.flags, update);
                }
                if let Some(dynamic) = patch.get("dynamic") {
                    let on = dynamic.as_bool().ok_or_else(|| invalid("dynamic must be boolean"))?;
                    let update = (probe.flags & PROBE_MIRROR) | if on { PROBE_DYNAMIC } else { 0 };
                    probe.flags = probe_update_flags(probe.flags, update);
                }
                if !off && probe.flags & PROBE_MIRROR != 0 {
                    if patch.get("shape").is_some_and(|shape| shape == "sphere") {
                        return Err(not_allowed("mirrors require a box"));
                    }
                    if patch.contains_key("ambiance") || patch.contains_key("clip_distance") {
                        return Err(not_allowed("native mirrors do not permit ambiance or clip distance edits"));
                    }
                }
                patch_number(patch, "ambiance", &mut probe.ambiance, 0.0, 100.0)?;
                patch_number(patch, "clip_distance", &mut probe.clip_distance, 0.0, 1024.0)?;
                if creating {
                    if o.volume.sculpt.is_some() {
                        return Err(not_allowed("native probe conversion requires a parametric volume"));
                    }
                    let root = world.objects.get(t.root_idx).ok_or_else(|| stale("missing linkset root"))?;
                    if root.full_update_serial == 0 || !crate::build::can_modify(world, t.root_idx) {
                        return Err(not_allowed(
                            "reflection probe conversion requires confirmed Modify permission on the linkset root",
                        ));
                    }
                    let flags = (root.update_flags & ROOT_FLAGS) | FLAGS_PHANTOM;
                    followups.push(BuildCmd::SetFlags {
                        handle: t.handle,
                        local_id: root.key.local_id,
                        physics: flags & FLAGS_USE_PHYSICS != 0,
                        temporary: flags & FLAGS_TEMPORARY_ON_REZ != 0,
                        phantom: true,
                    });
                    coupled.root_flags = Some((root.full_id, root.full_update_serial, flags));
                    let shape = crate::build::shapes::shapes()[if probe.flags & PROBE_BOX != 0 { 0 } else { 8 }].raw();
                    followups.push(BuildCmd::SetShape {
                        handle: t.handle,
                        local_ids: vec![t.local_id],
                        shape,
                    });
                    coupled.shape = Some(shape);
                    let count = aurora_prim::volume::num_faces(&shape.to_params());
                    let mut entry =
                        o.te.as_deref()
                            .filter(|te| te.faces.len() >= count)
                            .cloned()
                            .ok_or_else(|| err(ErrorCode::NotReady, "receive the native texture entry before probe conversion"))?;
                    for face in &mut entry.faces[..count] {
                        face.color[3] = 0.0;
                    }
                    followups.push(BuildCmd::SetTextures {
                        handle: t.handle,
                        local_id: t.local_id,
                        media_url: o.media_url.clone(),
                        texture_entry: aurora_prim::te::pack_texture_entry(&entry, count),
                    });
                    coupled.transparent_faces = Some(count);
                } else if !off && previous_flags & PROBE_BOX == 0 && probe.flags & (PROBE_BOX | PROBE_MIRROR) == (PROBE_BOX | PROBE_MIRROR)
                {
                    if o.volume.sculpt.is_some() {
                        return Err(not_allowed("mirror shape conversion requires a parametric volume"));
                    }
                    let shape = crate::build::shapes::shapes()[0].raw();
                    preceding.push(BuildCmd::SetShape {
                        handle: t.handle,
                        local_ids: vec![t.local_id],
                        shape,
                    });
                    coupled.shape = Some(shape);
                }
                (extra::PARAMS_REFLECTION_PROBE, !off, extra::pack_reflection_probe(&probe))
            }
            "animated_mesh" => {
                let patch = known(changes, &["enabled"])?;
                let on = enabled(patch)?.ok_or_else(|| invalid("enabled required"))?;
                if t.idx != t.root_idx || o.parent_id != 0 {
                    return Err(not_allowed("animated mesh is an unattached root setting"));
                }
                let flags = (o.extra.extended_mesh_flags.unwrap_or_default() & !extra::EXTENDED_MESH_ANIMATED)
                    | if on { extra::EXTENDED_MESH_ANIMATED } else { 0 };
                (extra::PARAMS_EXTENDED_MESH, flags != 0, extra::pack_extended_mesh(flags))
            }
            _ => return Err(invalid("unknown native feature")),
        };
        let command = BuildCmd::SetExtraParam {
            handle: t.handle,
            local_id: t.local_id,
            param_type,
            in_use,
            data: data.clone(),
        };
        preceding.push(command);
        preceding.extend(followups);
        if preceding.iter().any(|command| !world.rlva_allows_build(command)) {
            return Err(not_allowed("RLVa refuses feature edit"));
        }
        let mut commands = preceding.into_iter();
        let command = commands.next().ok_or_else(|| invalid("empty feature operation"))?;
        let name = objects.prim_name(&cx.objects, t.object);
        Ok(build_work(
            Send {
                tool: FEATURE,
                object: t.object,
                command,
                followups: commands.collect(),
                expect: Expect::Feature {
                    param_type,
                    expected: in_use.then_some(data),
                    previous_serial: o.full_update_serial,
                    coupled,
                },
            },
            aurora_i18n::tr!("fs-mcp-ask-build-feature", object = label(world, &name), feature = kind).to_string(),
            json!({"object_id":t.object,"feature":kind,"parameter_in_use":in_use,"next":"Reinspect feature values after simulator readback"}),
        ))
    }
}
