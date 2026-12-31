//! Native root flags, per-link material preset and complete physics updates.
use super::*;
use aurora_net::build::PhysicsParams;

#[derive(Debug, Clone)]
pub(super) struct Change {
    target: Target,
    params: PhysicsParams,
    flags: u32,
    request: Option<u64>,
    next_refresh: Instant,
}
fn root_flags(world: &World, target: &Target) -> Option<u32> {
    world.objects.get(target.root_idx).map(|o| o.update_flags)
}
const ROOT_MASK: u32 = FLAGS_USE_PHYSICS | FLAGS_PHANTOM | FLAGS_TEMPORARY_ON_REZ;

fn params_json(p: PhysicsParams) -> Value {
    json!({"shape":match p.shape_type{0=>"prim",1=>"none",_=>"convex_hull"},"density":p.density,"friction":p.friction,"restitution":p.restitution,"gravity_multiplier":p.gravity_multiplier})
}

fn near(a: PhysicsParams, b: PhysicsParams) -> bool {
    a.shape_type == b.shape_type
        && (a.density - b.density).abs() <= 0.01
        && (a.friction - b.friction).abs() <= 0.001
        && (a.restitution - b.restitution).abs() <= 0.001
        && (a.gravity_multiplier - b.gravity_multiplier).abs() <= 0.001
}

fn current(world: &World, target: &Target) -> bool {
    world
        .objects
        .get(target.idx)
        .is_some_and(|o| o.full_id == target.object && o.key.region == target.handle && o.key.local_id == target.local_id)
        && world
            .objects
            .get(crate::build::root_of(world, target.idx))
            .is_some_and(|root| root.full_id == target.root)
        && world.main_region == Some(target.handle)
}

impl Change {
    pub(super) fn observe(&mut self, objects: &mut Objects, world: &World, now: Instant, reply: &mut Value) -> bool {
        if !current(world, &self.target) || !crate::build::can_modify(world, self.target.idx) || !world.rlva_can_edit(self.target.idx) {
            return false;
        }
        if let Some(request) = self.request {
            if objects.physics_pending(request, now) {
                return false;
            }
            if let Some((_, observed)) = objects.physics_baseline(&self.target, now).filter(|(tag, _)| *tag >= request) {
                reply["observed_physics"] = params_json(observed);
                if near(observed, self.params) && root_flags(world, &self.target).is_some_and(|flags| flags & ROOT_MASK == self.flags) {
                    return true;
                }
            }
            self.request = None;
        }
        if now >= self.next_refresh {
            self.request = objects.request_physics(std::slice::from_ref(&self.target), now);
            self.next_refresh = now + Duration::from_secs(2);
        }
        false
    }
}

pub(super) fn plan(
    building: &Building,
    args: &Value,
    objects: &Objects,
    cx: &Ctx,
    now: Instant,
    at_send: bool,
) -> Result<Planned, ToolError> {
    let world = world(cx)?;
    let args = known(
        args,
        &["object_id", "revision", "physics_revision", "params", "flags", "material_code"],
    )?;
    if ["params", "flags", "material_code"]
        .iter()
        .filter(|key| args.contains_key(**key))
        .count()
        != 1
    {
        return Err(invalid("choose params, flags or material_code"));
    }
    let target = building.editable(objects, cx, args, now, at_send, EditAuthority::Physics)?;
    let object = world.objects.get(target.idx).ok_or_else(|| stale("missing object"))?;
    let flags = root_flags(world, &target).ok_or_else(|| stale("missing root"))? & ROOT_MASK;
    let name = objects.prim_name(&cx.objects, target.object);
    let mut reply = json!({"object_id":target.object,"root_id":target.root});
    let (command, expect) = if let Some(value) = args.get("params") {
        let (tag, baseline) = objects
            .physics_baseline(&target, now)
            .ok_or_else(|| err(ErrorCode::NotReady, "refresh complete per-link physics properties before editing"))?;
        if text(args, "physics_revision")? != format!("phys-{tag}") {
            return Err(stale("physics baseline changed"));
        }
        let patch = known(value, &["shape", "density", "friction", "restitution", "gravity_multiplier"])?;
        if patch.is_empty() {
            return Err(invalid("give a physics parameter to patch"));
        }
        let mut params = baseline;
        if let Some(shape) = patch.get("shape") {
            params.shape_type = match shape.as_str() {
                Some("prim") => 0,
                Some("none") => 1,
                Some("convex_hull") => 2,
                _ => return Err(invalid("unknown physics shape")),
            };
            if target.idx == target.root_idx && params.shape_type == 1 {
                return Err(not_allowed("a root prim cannot use physics shape none"));
            }
            if params.shape_type == 0 && baseline.shape_type != 0 && object.volume.is_mesh() {
                return Err(not_allowed("mesh prim shape requires verified native mesh physics availability"));
            }
        }
        if let Some(value) = number(patch, "density", 1.0, 22587.0)? {
            params.density = value;
        }
        if let Some(value) = number(patch, "friction", 0.0, 255.0)? {
            params.friction = value;
        }
        if let Some(value) = number(patch, "restitution", 0.0, 1.0)? {
            params.restitution = value;
        }
        if let Some(value) = number(patch, "gravity_multiplier", -1.0, 28.0)? {
            params.gravity_multiplier = value;
        }
        if !(1.0..=22587.0).contains(&params.density)
            || !(0.0..=255.0).contains(&params.friction)
            || !(0.0..=1.0).contains(&params.restitution)
            || !(-1.0..=28.0).contains(&params.gravity_multiplier)
        {
            return Err(not_allowed("complete physics values must be within native Build limits"));
        }
        reply["requested_physics"] = params_json(params);
        (
            BuildCmd::SetPhysicsParams {
                handle: target.handle,
                local_id: target.local_id,
                physics: flags & FLAGS_USE_PHYSICS != 0,
                temporary: flags & FLAGS_TEMPORARY_ON_REZ != 0,
                phantom: flags & FLAGS_PHANTOM != 0,
                params,
            },
            Expect::Physics(Change {
                target: target.clone(),
                params,
                flags,
                request: None,
                next_refresh: now + Duration::from_millis(500),
            }),
        )
    } else if let Some(value) = args.get("flags") {
        if target.idx != target.root_idx {
            return Err(not_allowed("physical, phantom and temporary flags belong to the root"));
        }
        let patch = known(value, &["physical", "phantom", "temporary"])?;
        if patch.is_empty() || args.contains_key("physics_revision") {
            return Err(invalid("give root flags only"));
        }
        let mut next = flags;
        for (key, bit) in [
            ("physical", FLAGS_USE_PHYSICS),
            ("phantom", FLAGS_PHANTOM),
            ("temporary", FLAGS_TEMPORARY_ON_REZ),
        ] {
            if patch.contains_key(key) {
                if boolean(patch, key)? {
                    next |= bit;
                } else {
                    next &= !bit;
                }
            }
        }
        if flags & FLAGS_USE_PHYSICS == 0 && next & FLAGS_USE_PHYSICS != 0 {
            reply["side_effect"] = json!("physics_enabled_simulator_motion_may_change");
        }
        reply["requested_flags"] =
            json!({"physical":next&FLAGS_USE_PHYSICS!=0,"phantom":next&FLAGS_PHANTOM!=0,"temporary":next&FLAGS_TEMPORARY_ON_REZ!=0});
        (
            BuildCmd::SetFlags {
                handle: target.handle,
                local_id: target.local_id,
                physics: next & FLAGS_USE_PHYSICS != 0,
                phantom: next & FLAGS_PHANTOM != 0,
                temporary: next & FLAGS_TEMPORARY_ON_REZ != 0,
            },
            Expect::PhysicsFlags {
                flags: next,
                previous_serial: object.full_update_serial,
            },
        )
    } else {
        if args.contains_key("physics_revision") {
            return Err(invalid("give material_code only"));
        }
        let material = args["material_code"]
            .as_u64()
            .filter(|code| *code <= 6)
            .ok_or_else(|| invalid("material_code must be a native preset from 0 to 6"))? as u8;
        if object.prim_material & 0x0f == 7 {
            return Err(not_allowed("legacy fullbright material is read-only"));
        }
        let material = material | (object.prim_material & !0x0f);
        reply["requested_material_code"] = json!(material & 0x0f);
        reply["material_parameters"] = json!("refresh_required");
        (
            BuildCmd::SetMaterial {
                handle: target.handle,
                local_ids: vec![target.local_id],
                material,
            },
            Expect::PhysicsMaterial {
                material,
                previous_serial: object.full_update_serial,
            },
        )
    };
    let summary = aurora_i18n::tr!("fs-mcp-ask-build-physics", object = label(world, &name));
    Ok(build_work(
        Send {
            tool: PHYSICS,
            object: target.object,
            command,
            followups: Vec::new(),
            expect,
        },
        summary.to_string(),
        reply,
    ))
}

pub(super) fn flags_seen(world: &World, idx: usize, expected: u32, previous_serial: u64) -> bool {
    world
        .objects
        .get(idx)
        .is_some_and(|object| object.full_update_serial != previous_serial && object.update_flags & ROOT_MASK == expected)
}
