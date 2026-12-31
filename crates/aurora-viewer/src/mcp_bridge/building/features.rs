//! Native extra-parameter edits with effective permission and full-update readback.
use super::*;
use crate::build::edits::{LIGHT_DEFAULT, LIGHT_IMAGE_DEFAULT};
use crate::world::objects::Object;
use aurora_prim::extra::{self, ExtraParams};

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
        "feature.animated_mesh.enabled" => json!(e.extended_mesh_flags.unwrap_or_default() & extra::EXTENDED_MESH_ANIMATED != 0),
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
        let t = self.editable(objects, cx, args, now, at_send, EditAuthority::Modify)?;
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
                    &["softness", "gravity", "tension", "air_friction", "wind_sensitivity", "user_force"],
                )?;
                let mut f = o
                    .extra
                    .flexible
                    .filter(|_| o.has_flexible_path() && o.volume.sculpt.is_none())
                    .ok_or_else(|| not_allowed("enable flexibility via the native compound shape operation first"))?;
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
                (extra::PARAMS_FLEXIBLE, true, extra::pack_flexible(&f))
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
                let patch = known(changes, &["enabled", "ambiance", "clip_distance", "dynamic"])?;
                let off = disable(patch)?;
                let mut probe = o
                    .extra
                    .reflection_probe
                    .ok_or_else(|| not_allowed("enable a reflection probe with the native shape/phantom operation first"))?;
                if !off && probe.flags & 4 != 0 {
                    return Err(not_allowed("mirror probes use native coupled shape controls"));
                }
                patch_number(patch, "ambiance", &mut probe.ambiance, 0.0, 100.0)?;
                patch_number(patch, "clip_distance", &mut probe.clip_distance, 0.0, 1024.0)?;
                if let Some(v) = patch.get("dynamic") {
                    let on = v.as_bool().ok_or_else(|| invalid("dynamic must be boolean"))?;
                    probe.flags = (probe.flags & !2) | if on { 2 } else { 0 };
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
        if !world.rlva_allows_build(&command) {
            return Err(not_allowed("RLVa refuses feature edit"));
        }
        let name = objects.prim_name(&cx.objects, t.object);
        Ok(build_work(
            Send {
                tool: FEATURE,
                object: t.object,
                command,
                expect: Expect::Feature {
                    param_type,
                    expected: in_use.then_some(data),
                    previous_serial: o.full_update_serial,
                },
            },
            aurora_i18n::tr!("fs-mcp-ask-build-feature", object = label(world, &name), feature = kind).to_string(),
            json!({"object_id":t.object,"feature":kind,"parameter_in_use":in_use,"next":"Reinspect feature values after simulator readback"}),
        ))
    }
}
