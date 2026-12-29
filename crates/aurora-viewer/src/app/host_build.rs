//! Browser adapter for Cypher's native Build picker and numeric transform editor.
//! A private tool keeps browser edits separate from desktop multi-selection.
//! Browser tokens name a short-lived snapshot, never a local or asset ID.
mod faces;
mod links;

use super::App;
use crate::build::ui::object::{types, ui_from_volume, volume_from_ui};
use crate::{
    build::{self, BuildTool, EditMode, SelectType},
    ui::context::flags::{OBJECT_GROUP_OWNED, OBJECT_YOU_OWNER},
    world::{World, land::BuildRight, objects::ObjKey},
};
use aurora_net::{
    NetCommand, NetEvent,
    build::{BuildCmd, ObjectProps},
};
use aurora_prim::{
    RawShape, VolumeParams,
    extra::{self, LightParams},
};
use glam::{Quat, Vec3};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use uuid::Uuid;

const STALE: &str = "Selection changed. Select the object again.";
const LOCKED: &str = "This object cannot be edited.";
const LAND: &str = "Select bare terrain on a parcel where you can build.";
const INVALID: &str = "Invalid build values.";
const UNCONFIRMED: &str = "Simulator confirmation unavailable. Check the object before trying again.";
const WAIT: Duration = Duration::from_secs(16);
type ResultOf<T> = Result<T, &'static str>;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    position: Vec3,
    size: Vec3,
    rotation: Quat,
}
impl Pose {
    fn read(world: &World, idx: usize) -> ResultOf<Self> {
        let o = world.objects.get(idx).ok_or(STALE)?;
        if !o.position.is_finite() || !o.rotation.is_normalized() || !o.scale.is_finite() {
            return Err(STALE);
        }
        Ok(Self {
            position: o.position,
            rotation: o.rotation,
            size: o.scale,
        })
    }
    fn matches(self, pos: Vec3, rot: Quat, size: Vec3) -> bool {
        self.position.abs_diff_eq(pos, 0.002)
            && rot.is_normalized()
            && self.rotation.dot(rot).abs() > 0.9999999
            && self.size.abs_diff_eq(size, 0.001)
    }
}

#[derive(Clone)]
struct Child {
    key: ObjKey,
    id: Uuid,
    pose: Pose,
    volume: VolumeParams,
    properties: Option<ObjectProps>,
}

#[derive(Clone)]
struct Selected {
    key: ObjKey,
    id: Uuid,
    pose: Pose,
    volume: VolumeParams,
    material: u8,
    light: Option<LightParams>,
    child: Option<Child>,
    // Reject a newly joined part or passenger before writing the linkset.
    members: Vec<(ObjKey, Uuid)>,
    properties: Option<ObjectProps>,
}

#[derive(Clone, Copy)]
struct Site {
    position: Vec3,
    parcel: i32,
    cursor: (f32, f32),
}
#[derive(Clone)]
enum Focus {
    Object(Box<Selected>),
    Ground(Site),
}

struct Selection {
    agent: Uuid,
    region: u64,
    token: Uuid,
    at: Instant,
    focus: Focus,
    seen: Instant,
    requested: Option<(Instant, u64)>,
    text: Vec<ContentGrant>,
    face: Option<faces::Revision>,
}

// Never accept a raw inventory item ID or use a mutable row index. A new
// selection, fresh page or content generation invalidates all old handles.
struct ContentGrant {
    token: Uuid,
    generation: u64,
    item: Uuid,
    asset: Uuid,
    kind: i32,
    name: String,
}

enum Pending {
    Face {
        key: ObjKey,
        id: Uuid,
        parent: u32,
        count: usize,
        expected: Vec<u8>,
    },
    Links(crate::mcp_bridge::building::Topology),
    Text {
        key: ObjKey,
        id: Uuid,
        description: bool,
        expected: String,
    },
    Light {
        key: ObjKey,
        id: Uuid,
        pose: Pose,
        packed: Option<Vec<u8>>,
    },
    Edit {
        key: ObjKey,
        id: Uuid,
        pose: Pose,
        parent: u32,
        shape: Option<RawShape>,
        material: Option<u8>,
    },
    Create {
        region: u64,
        point: Vec3,
        size: Vec3,
    },
}
struct Receipt {
    agent: Uuid,
    ticket: Uuid,
    at: Instant,
    pending: Pending,
    confirmed: bool,
    readback: bool,
}

#[derive(Default)]
pub(super) struct State {
    selection: Option<Selection>,
    receipt: Option<Receipt>,
    links: links::Pool,
}
impl State {
    // The streamed viewer hides all desktop UI. Draw the normal Cypher
    // selection only while an active browser is inspecting this linkset.
    // Never promote a remote outline to a through-walls highlight.
    pub(super) fn highlights(&self, w: &World, settings: &build::BuildSettings, out: &mut build::ObjectHighlights) {
        let Some(s) = &self.selection else { return };
        let Focus::Object(o) = &s.focus else { return };
        if !settings.show_highlight
            || s.seen.elapsed() > Duration::from_secs(7)
            || self.selection(s.token, w).is_err()
            || out.through_walls
            || w.teleporting
            || w.objects
                .index_of_uuid(&o.id)
                .and_then(|idx| w.objects.get(idx))
                .is_none_or(|r| r.key != o.key || r.parent_id != 0 || r.is_attachment())
            || w.objects.children_of(&o.key).len() != o.members.len()
            || !w
                .objects
                .children_of(&o.key)
                .iter()
                .zip(&o.members)
                .all(|(&idx, member)| w.objects.get(idx).is_some_and(|c| (c.key, c.full_id) == *member))
        {
            return;
        }
        let parts = if let Some(child) = &o.child {
            build::highlighted_of(w, &[child.key], true)
        } else {
            build::highlighted_of(w, &[o.key], false)
        };
        if settings.show_detailed_selection {
            out.wire.extend(parts);
        } else {
            out.contours.extend(parts);
        }
    }

    pub(super) fn observe(&mut self, ev: &NetEvent) {
        self.links.observe(ev);
        match ev {
            NetEvent::LoggedIn(_)
            | NetEvent::LoggedOut
            | NetEvent::Disconnected { .. }
            | NetEvent::LoginCanceled
            | NetEvent::TeleportFinished { .. }
            | NetEvent::TeleportLocal { .. } => {
                *self = Self::default();
                return;
            }
            NetEvent::ObjectProperties(props) => {
                if let Some(Focus::Object(sel)) = self.selection.as_mut().map(|s| &mut s.focus) {
                    let update = |id: Uuid, slot: &mut Option<ObjectProps>| {
                        if let Some(p) = props.iter().find(|p| p.object_id == id) {
                            if p.full {
                                *slot = Some(p.clone());
                            } else if slot.as_ref().is_some_and(|old| old.owner_id != p.owner_id) {
                                *slot = None;
                            }
                        }
                    };
                    update(sel.id, &mut sel.properties);
                    if let Some(c) = sel.child.as_mut() {
                        update(c.id, &mut c.properties);
                    }
                }
            }
            NetEvent::ObjectsKilled { handle, local_ids } => {
                if let Some(Focus::Object(sel)) = self.selection.as_ref().map(|s| &s.focus)
                    && sel.key.region == *handle
                    && local_ids.contains(&sel.key.local_id)
                {
                    self.selection = None
                }
            }
            _ => (),
        }
        // BuildTool predicts local transforms. Only an incoming simulator packet
        // can confirm them. Require a full update: a terse one cannot prove
        // identity after a local ID is reused, and carries no size.
        let Some(receipt) = self.receipt.as_mut().filter(|r| !r.confirmed && r.at.elapsed() < WAIT) else {
            return;
        };
        receipt.confirmed = match (&receipt.pending, ev) {
            (
                Pending::Face {
                    key,
                    id,
                    parent,
                    count,
                    expected,
                },
                NetEvent::ObjectUpdates { handle, objects },
            ) if key.region == *handle => objects.iter().any(|o| {
                o.local_id == key.local_id
                    && o.full_id == *id
                    && o.parent_id == *parent
                    && o.texture_entry
                        .as_deref()
                        .is_some_and(|te| aurora_prim::te::pack_texture_entry(te, *count) == *expected)
            }),
            (
                Pending::Text {
                    id, description, expected, ..
                },
                NetEvent::ObjectProperties(rows),
            ) => rows.iter().any(|p| {
                p.full
                    && p.object_id == *id
                    && p.owner_id == receipt.agent
                    && (if *description { &p.description } else { &p.name }) == expected
            }),
            (
                Pending::Edit {
                    key,
                    id,
                    pose,
                    parent,
                    shape,
                    material,
                },
                NetEvent::ObjectUpdates { handle, objects },
            ) if key.region == *handle => objects.iter().any(|o| {
                o.local_id == key.local_id
                    && o.full_id == *id
                    && o.parent_id == *parent
                    && pose.matches(o.position, o.rotation, o.scale)
                    && shape.is_none_or(|raw| o.volume.sculpt.is_none() && o.volume.to_raw() == raw)
                    && material.is_none_or(|code| o.material == code)
            }),
            (Pending::Light { key, id, pose, packed }, NetEvent::ObjectUpdates { handle, objects }) if key.region == *handle => {
                objects.iter().any(|o| {
                    o.local_id == key.local_id
                        && o.full_id == *id
                        && o.parent_id == 0
                        && pose.matches(o.position, o.rotation, o.scale)
                        && o.extra.light.as_ref().map(extra::pack_light) == *packed
                })
            }
            (Pending::Create { region, point, size }, NetEvent::ObjectUpdates { handle, objects }) if region == handle => {
                objects.iter().any(|o| {
                    o.parent_id == 0
                        && o.pcode == aurora_prim::params::LL_PCODE_VOLUME
                        && !o.full_id.is_nil()
                        && o.update_flags & build::FLAGS_CREATE_SELECTED != 0
                        && o.update_flags & OBJECT_YOU_OWNER != 0
                        && (o.owner_id.is_nil() || o.owner_id == receipt.agent)
                        && o.scale.abs_diff_eq(*size, 0.001)
                        && o.position.truncate().distance(point.truncate()) < 0.08
                        && (o.position.z - point.z).abs() <= size.length() + 0.5
                })
            }
            _ => false,
        };
    }
    fn begin(&mut self, agent: Uuid, pending: Pending) -> Value {
        self.selection = None;
        self.links = links::Pool::default();
        let ticket = Uuid::new_v4();
        self.receipt = Some(Receipt {
            agent,
            ticket,
            at: Instant::now(),
            pending,
            confirmed: false,
            readback: false,
        });
        json!({"pending":true,"ticket":ticket})
    }
    fn selection(&self, target: Uuid, world: &World) -> ResultOf<&Selection> {
        self.selection
            .as_ref()
            .filter(|s| {
                s.agent == world.agent_id
                    && world.main_region == Some(s.region)
                    && s.token == target
                    && s.at.elapsed() < Duration::from_secs(180)
            })
            .ok_or(STALE)
    }
}

// Match the world and local axes of the native manipulators. BuildTool takes
// region coordinates for in-world prims, even for an isolated linked child.
// Use the same calculation for the review and the fresh, guarded commit.
fn region_transform(
    frame: &str,
    current: Pose,
    parent: Option<Pose>,
    position: Option<Vec3>,
    degrees: Option<Vec3>,
) -> ResultOf<(Option<Vec3>, Option<Quat>)> {
    let delta = degrees.map(build::geom::rotation_from_typed_degrees);
    let (origin, axes) = match frame {
        "region" => return Ok((position, delta)),
        "offset" => (current.position, Quat::IDENTITY),
        "local" => (current.position, current.rotation),
        "parent" => {
            let root = parent.ok_or(INVALID)?;
            (root.position, root.rotation)
        }
        _ => return Err(INVALID),
    };
    let rotation = delta.map(|d| {
        let q = if frame == "offset" { d * current.rotation } else { axes * d };
        q.normalize()
    });
    Ok((position.map(|p| origin + axes * p), rotation))
}

fn vector(value: &Value) -> ResultOf<Vec3> {
    let xyz: [f32; 3] = serde_json::from_value(value.clone()).map_err(|_| INVALID)?;
    let v = Vec3::from_array(xyz);
    v.is_finite().then_some(v).ok_or(INVALID)
}
/// Use the same numeric grammar as the native Build rows. The bound
/// limits recursion on nested groups sent by a remote panel.
fn typed_number(input: &Value) -> ResultOf<f64> {
    input
        .as_str()
        .filter(|s| s.len() <= 96)
        .and_then(build::ui::parse_expression)
        .filter(|v| (*v as f32).is_finite())
        .ok_or("Enter a finite number or calculation.")
}

fn screen(input: &Value) -> ResultOf<(f32, f32)> {
    let axis = |v: &Value| v.as_f64().filter(|v| (0.0..=1.0).contains(v)).map(|v| v as f32).ok_or(INVALID);
    Ok((axis(&input["x"])?, axis(&input["y"])?))
}

fn members(world: &World, key: ObjKey) -> ResultOf<Vec<(ObjKey, Uuid)>> {
    world
        .objects
        .children_of(&key)
        .iter()
        .map(|&idx| {
            let child = world.objects.get(idx).ok_or(STALE)?;
            if child.key.region != key.region
                || child.parent_id != key.local_id
                || child.full_id.is_nil()
                || child.pcode != aurora_prim::params::LL_PCODE_VOLUME
                || child.is_attachment()
                || child.is_client_preview()
                || !world.objects.children_of(&child.key).is_empty()
            {
                return Err(LOCKED);
            }
            Ok((child.key, child.full_id))
        })
        .collect()
}

fn material_allowed(o: &Selected, flags: u32) -> bool {
    // The native material combo excludes legacy fullbright. Limit remote
    // edits to stationary single prims, never a linkset or temporary prim.
    o.child.is_none()
        && o.members.is_empty()
        && o.material & 0x0f <= 6
        && flags & (build::edits::FLAGS_TEMPORARY_ON_REZ | build::edits::FLAGS_USE_PHYSICS) == 0
}

fn light_allowed(o: &Selected, prim: &crate::world::objects::Object) -> bool {
    // A plain point light only. Never read or change the projector, an
    // attached light, a probe, or the other parts of a linkset.
    material_allowed(o, prim.update_flags)
        && prim.extra.light == o.light
        && prim.extra.light_image.is_none()
        && prim.extra.reflection_probe.is_none()
}

fn light_color(p: LightParams) -> [u8; 3] {
    std::array::from_fn(|i| (build::ui::linear_to_srgb(p.color[i]).clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn point_light(before: Option<LightParams>, changes: &Value) -> ResultOf<Option<LightParams>> {
    let patch = changes.as_object().ok_or(INVALID)?;
    if patch
        .keys()
        .any(|k| !matches!(k.as_str(), "enabled" | "color" | "intensity" | "radius" | "falloff"))
    {
        return Err(INVALID);
    }
    if !changes["enabled"].as_bool().ok_or(INVALID)? {
        return if before.is_some() && patch.len() == 1 {
            Ok(None)
        } else {
            Err(INVALID)
        };
    }
    let mut p = before.unwrap_or(build::edits::LIGHT_DEFAULT);
    if let Some(color) = patch.get("color") {
        let rgb: [u8; 3] = serde_json::from_value(color.clone()).map_err(|_| INVALID)?;
        for (slot, v) in p.color[..3].iter_mut().zip(rgb) {
            *slot = build::ui::srgb_to_linear(f32::from(v) / 255.0);
        }
    }
    for (name, value, max) in [
        ("intensity", &mut p.color[3], 1.0),
        ("radius", &mut p.radius, 20.0),
        ("falloff", &mut p.falloff, 2.0),
    ] {
        if let Some(v) = patch.get(name) {
            *value = v.as_f64().ok_or(INVALID)? as f32;
        }
        if !(0.0..=max).contains(value) {
            return Err(INVALID);
        }
    }
    if !p.cutoff.is_finite()
        || p.color.iter().any(|c| !(0.0..=1.0).contains(c))
        || before.is_some_and(|old| extra::pack_light(&p) == extra::pack_light(&old))
    {
        return Err(INVALID);
    }
    Ok(Some(p))
}

fn material_code(current: u8, changes: &Value) -> ResultOf<u8> {
    if changes["before"].as_u64() != Some(u64::from(current & 0x0f)) {
        return Err(STALE);
    }
    let code = changes["value"].as_u64().filter(|n| *n <= 6).ok_or(INVALID)? as u8;
    if current & 0x0f > 6 || current & 0x0f == code {
        return Err(INVALID);
    }
    Ok((current & !0x0f) | code)
}

fn size_ok(world: &World, v: Vec3) -> bool {
    v.is_finite() && world.prim_limits().clamp3(v) == v
}

fn modifiable(w: &World, tool: &BuildTool, o: &Selected, idx: usize) -> bool {
    // Stricter than desktop BuildTool::set_transform, even Move needs
    // direct ownership confirmed by properties and modify permission.
    let Some(r) = w.objects.get(idx) else { return false };
    if r.key != o.key || r.full_id != o.id || r.parent_id != 0 || r.is_attachment() || r.is_client_preview() {
        return false;
    }
    o.properties
        .as_ref()
        .is_some_and(|p| p.full && p.object_id == o.id && p.owner_id == w.agent_id)
        && (r.owner_id.is_nil() || r.owner_id == w.agent_id)
        && r.update_flags & OBJECT_YOU_OWNER != 0
        && r.update_flags & OBJECT_GROUP_OWNED == 0
        && r.velocity == Vec3::ZERO
        && r.angular_velocity == Vec3::ZERO
        && !tool.edits_object(w, &o.id)
        && tool.can_modify(w, idx)
        && build::can_transform(w, idx, false, EditMode::Stretch)
}

// Use the same shape table and cut mapping as build/ui/object.rs.
// Only ordinary, losslessly round-trippable primitives can enter the form;
// no sculpt/mesh data, flexible paths or extended shapes cross the bridge.
fn normal_prim(v: &VolumeParams) -> bool {
    if v.sculpt.is_some() {
        return false;
    }
    let ui = ui_from_volume(v);
    ui.ty <= 6 && volume_from_ui(&ui, ui.ty, false).to_raw() == v.to_raw()
}

fn geometry(v: &VolumeParams) -> Value {
    let u = ui_from_volume(v);
    json!({"name":types()[u.ty].0,"type":u.ty,"angle":if u.ty<3 {180} else {360},
        "cut":u.cut,"hollow":[u.hollow],"twist":u.twist,"slice":u.adv_cut,"hole":[u.hole],
        "top":u.top_size,"shear":u.shear,"skew":[u.skew],"taper":u.taper,
        "radius":[u.radius],"turns":[u.revolutions]})
}

fn reshape(volume: &VolumeParams, changes: &Value) -> ResultOf<VolumeParams> {
    if !normal_prim(volume) {
        return Err(LOCKED);
    }
    let mut u = ui_from_volume(volume);
    let angle = if u.ty < 3 { 180.0 } else { 360.0 };
    for (k, v) in changes.as_object().ok_or(INVALID)? {
        if k == "hole" {
            use aurora_prim::params::{LL_PCODE_HOLE_CIRCLE, LL_PCODE_HOLE_SAME, LL_PCODE_HOLE_SQUARE, LL_PCODE_HOLE_TRIANGLE};
            let [code]: [u8; 1] = serde_json::from_value(v.clone()).map_err(|_| INVALID)?;
            if !matches!(
                code,
                LL_PCODE_HOLE_SAME | LL_PCODE_HOLE_CIRCLE | LL_PCODE_HOLE_SQUARE | LL_PCODE_HOLE_TRIANGLE
            ) {
                return Err(INVALID);
            }
            u.hole = code;
            continue;
        }
        // Bounds and shape-specific labels follow build::ui::object's
        // numeric controls. Conversion and quantization still happen there.
        if matches!(k.as_str(), "hollow" | "skew" | "radius" | "turns") {
            let [p]: [f32; 1] = serde_json::from_value(v.clone()).map_err(|_| INVALID)?;
            match k.as_str() {
                "hollow" if (0.0..=95.0).contains(&p) => u.hollow = p,
                "skew" if p.abs() <= 0.95 => u.skew = p,
                "radius" if p.abs() <= 1.0 => u.radius = p,
                "turns" if (1.0..=4.0).contains(&p) => u.revolutions = p,
                _ => return Err(INVALID),
            }
            continue;
        }
        let [a, b]: [f32; 2] = serde_json::from_value(v.clone()).map_err(|_| INVALID)?;
        if !a.is_finite() || !b.is_finite() {
            return Err(INVALID);
        }
        match k.as_str() {
            "twist" if a.abs() <= angle && b.abs() <= angle => u.twist = (a, b),
            "shear" if a.abs() <= 0.5 && b.abs() <= 0.5 => u.shear = [a, b],
            "taper" if u.ty != 0 && a.abs() <= 1.0 && b.abs() <= 1.0 => u.taper = [a, b],
            "top"
                if match u.ty {
                    0..=2 => a.abs() <= 1.0 && b.abs() <= 1.0,
                    3 => (0.0..=1.0).contains(&a) && (0.0..=1.0).contains(&b),
                    4..=6 => (0.05..=1.0).contains(&a) && (0.05..=0.5).contains(&b),
                    _ => false,
                } =>
            {
                u.top_size = [a, b]
            }
            "slice" | "cut" if a >= 0.0 && b <= 1.0 && b - a >= 0.019999 => {
                if k == "cut" {
                    u.cut = (a, b)
                } else {
                    u.adv_cut = (a, b)
                }
            }
            _ => return Err(INVALID),
        }
    }
    if changes.get("hole").is_some() && u.hollow <= 0.0 {
        return Err(INVALID);
    }
    let raw = volume_from_ui(&u, u.ty, false).to_raw();
    if raw == volume.to_raw() {
        return Err("No measurable change.");
    }
    // The simulation stores a packed shape. Preview what that shape
    // actually means, including quantized angles and constrained hollow.
    let mut result = raw.to_params();
    result.constrain();
    if !normal_prim(&result) || result.to_raw() != raw || ui_from_volume(&result).ty != u.ty {
        return Err(INVALID);
    }
    Ok(result)
}

impl App {
    pub(super) fn hosted_build(&mut self, args: &Value) -> ResultOf<Value> {
        let w = &self.world;
        let action = args["action"].as_str().unwrap_or("");
        // Only a specifically launched offline plaza can accept these
        // tagged requests. The marker itself is refused on every live grid.
        let fixture = args["preset"] == "offline-links";
        if fixture != self.demo
            || (action == "demo_link_pick" && !fixture)
            || (fixture
                && (w.agent_id != crate::demo::DEMO_AGENT
                    || w.main_region != Some(crate::demo::HANDLE)
                    || w.login.as_ref().is_some_and(|login| !login.session_id.is_nil())
                    || !std::env::var("CYPHER_DEMO_BUILD_SMOKE").is_ok_and(|v| v == "1")
                    || !matches!(
                        action,
                        "demo_link_pick"
                            | "link_add"
                            | "link_review"
                            | "unlink_review"
                            | "link_apply"
                            | "status"
                            | "inspect"
                            | "clear"
                            | "face_read"
                            | "face_review"
                            | "face_apply"
                    )))
            || self.settings.rlva_enabled
            || w.agent_id.is_nil()
            || !self.in_world()
            || w.teleporting
            || !w.movement_complete
        {
            return Err("Build is unavailable in this session.");
        }
        let token = || args["target"].as_str().and_then(|s| Uuid::parse_str(s).ok()).ok_or(STALE);
        if action == "status" {
            let ticket = token()?;
            let receipt = self
                .host_build
                .receipt
                .as_mut()
                .filter(|r| r.ticket == ticket && r.agent == w.agent_id)
                .ok_or(STALE)?;
            if let Pending::Links(topology) = &receipt.pending
                && receipt.at.elapsed() < WAIT
                && topology.seen(w)
            {
                receipt.confirmed = true;
            }
            // Demo builds consume their local simulator replies directly in
            // App::send. Live edits always need the incoming full update above.
            if fixture
                && let Pending::Face {
                    key,
                    id,
                    parent,
                    count,
                    expected,
                } = &receipt.pending
                && receipt.at.elapsed() < WAIT
                && w.objects.index_of_uuid(id).and_then(|i| w.objects.get(i)).is_some_and(|o| {
                    o.key == *key
                        && o.parent_id == *parent
                        && o.te
                            .as_deref()
                            .is_some_and(|te| aurora_prim::te::pack_texture_entry(te, *count) == *expected)
                })
            {
                receipt.confirmed = true;
            }
            if receipt.confirmed {
                return Ok(json!({"pending":false,"confirmed":true}));
            }
            if receipt.at.elapsed() >= WAIT {
                return Err(UNCONFIRMED);
            }
            if !receipt.readback
                && receipt.at.elapsed() > Duration::from_secs(2)
                && let Pending::Edit { key, id, .. }
                | Pending::Light { key, id, .. }
                | Pending::Text { key, id, .. }
                | Pending::Face { key, id, .. } = &receipt.pending
            {
                let key = *key;
                if w.objects
                    .index_of_uuid(id)
                    .and_then(|idx| w.objects.get(idx))
                    .is_none_or(|o| o.key != key)
                {
                    return Err(STALE);
                }
                receipt.readback = true;
                if let Pending::Text { id, .. } = &receipt.pending {
                    let id = *id;
                    self.hosted_query_prim(key, id);
                } else {
                    self.send(NetCommand::RequestObjects {
                        handle: key.region,
                        local_ids: vec![key.local_id],
                    });
                }
            }
            return Ok(json!({"pending":true}));
        }
        if self
            .host_build
            .receipt
            .as_ref()
            .is_some_and(|r| !r.confirmed && r.at.elapsed() < WAIT)
        {
            return Err("Waiting for the simulator to confirm the previous edit.");
        }
        if action == "demo_link_pick" {
            // demo.rs::alpha_panels in the default plaza. Never accept
            // arbitrary IDs or positions through this offline selector.
            let slot = args["input"]["panel"].as_u64().filter(|slot| *slot < 6).ok_or(INVALID)?;
            let id = Uuid::from_u128(0xA0E0_0000_0000_0000_0000_0000_0000_0000 | u128::from(120 + slot));
            let idx = w.objects.index_of_uuid(&id).ok_or(STALE)?;
            let root = self.hosted_select_root(idx)?;
            return self.begin_build_selection(Focus::Object(Box::new(root)), crate::demo::HANDLE);
        }
        if action == "area" {
            let sel = &args["selection"];
            let region = sel["region"].as_u64().ok_or(STALE)?;
            let id = sel["object"].as_str().and_then(|s| Uuid::parse_str(s).ok()).ok_or(STALE)?;
            let idx = w.objects.index_of_uuid(&id).ok_or(STALE)?;
            let prim = w.objects.get(idx).ok_or(STALE)?;
            if Some(region) != w.main_region
                || prim.key.region != region
                || prim.parent_id != 0
                || !prim.position.is_finite()
                || prim.position.distance(w.agent.position) > 256.0
            {
                return Err(STALE);
            }
            if args["zoom"] == true {
                if prim.is_attachment()
                    || prim.is_client_preview()
                    || prim.pcode != aurora_prim::params::LL_PCODE_VOLUME
                    || !build::selectable(w, idx)
                    || !build::passes_select_filters(w, &self.settings.build, idx)
                {
                    return Err(STALE);
                }
                // Zoom is a camera action. Keep the editor's selection and
                // draft intact. Touch and Sit still require a viewport pick.
                self.area_search_action(crate::ui::area_search::Action::Zoom(id), Instant::now());
                return Ok(json!({"focused":true}));
            }
            let o = self.hosted_select_root(idx)?;
            return self.begin_build_selection(Focus::Object(Box::new(o)), region);
        }
        if matches!(action, "surface" | "open_surface") {
            let region = w.main_region.ok_or(STALE)?;
            let picked = self.take_hosted_selection(&args["target"], action == "open_surface")?;
            if !build::selectable(&self.world, picked) || build::select_type(&self.world, picked) != SelectType::World {
                return Err(LOCKED);
            }
            let idx = build::root_of(&self.world, picked);
            let o = self.hosted_select_root(idx)?;
            return self.begin_build_selection(Focus::Object(Box::new(o)), region);
        }
        if action == "terrain"
            && let Some(key) = args["input"].get("site")
        {
            let region = w.main_region.ok_or(STALE)?;
            let (position, cursor) = self.picked_terrain(key)?;
            let site = Site {
                position,
                cursor,
                parcel: self.hosted_site(position)?,
            };
            return self.begin_build_selection(Focus::Ground(site), region);
        }
        if matches!(action, "pick" | "terrain") {
            return self.hosted_build_pick(screen(&args["input"])?, action == "terrain");
        }
        let selected = self.host_build.selection(token()?, w)?;
        if matches!(action, "face_read" | "face_review" | "face_apply") {
            return self.hosted_face(action, args);
        }
        if matches!(action, "link_add" | "link_review" | "unlink_review" | "link_apply") {
            return self.hosted_links(action, args);
        }
        if action == "clear" {
            self.host_build.selection = None;
            return Ok(json!({"cleared":true}));
        }
        if action == "zoom" {
            let Focus::Object(o) = &selected.focus else { return Err(STALE) };
            let (idx, _, _, _) = self.hosted_part(o)?;
            // Use the same rendered bounds and object-follow target as
            // the native Zoom click action in app/object_actions.rs.
            let (center, extent) = self.scene.click_bounds(&self.world, idx).ok_or(STALE)?;
            let object = crate::camera::pick_focus_object(&self.world, idx, Instant::now());
            let (width, height) = self.gfx.as_ref().ok_or(STALE)?.renderer.size();
            self.camera.zoom_object(
                center,
                extent,
                object,
                width as f32 / height.max(1) as f32,
                &mut self.world.agent,
                &self.settings.camera,
            );
            return Ok(json!({"focused":true}));
        }
        if matches!(action, "part" | "contents") {
            let Focus::Object(o) = &selected.focus else { return Err(STALE) };
            let o = o.clone();
            if action == "contents" {
                return self.hosted_contents(&o, args);
            }
            let n = args["input"]["part"]
                .as_u64()
                .and_then(|i| usize::try_from(i).ok())
                .ok_or(INVALID)?;
            return self.hosted_select_part(*o, n);
        }
        if action == "calculate" {
            return Ok(json!({"value": typed_number(&args["input"]["text"])?}));
        }
        if action == "inspect" {
            let reply = self.hosted_inspect(selected)?;
            if let Some(selected) = self.host_build.selection.as_mut() {
                selected.seen = Instant::now();
            }
            return Ok(reply);
        }
        if action == "preview"
            && let Focus::Object(o) = &selected.focus
        {
            let (_, volume) = self.hosted_geometry(o, &args["changes"])?;
            return Ok(json!({"geometry":geometry(&volume)}));
        }
        if action == "coordinates"
            && let Focus::Object(o) = selected.focus.clone()
        {
            return self.hosted_transform(&o, &args["changes"], true);
        }
        if args["enabled"] != true {
            return Err("Confirm this edit first.");
        }
        let focus = selected.focus.clone();
        match (action, focus) {
            ("text", Focus::Object(o)) => self.hosted_build_text(&o, &args["changes"]),
            ("shape", Focus::Object(o)) => self.hosted_shape(&o, &args["changes"]),
            ("material", Focus::Object(o)) => self.hosted_material(&o, &args["changes"]),
            ("light", Focus::Object(o)) => self.hosted_light(&o, &args["changes"]),
            ("apply", Focus::Object(o)) => self.hosted_transform(&o, &args["changes"], false),
            ("create", Focus::Ground(site)) => self.hosted_create(site, &args["changes"]),
            _ => Err(STALE),
        }
    }

    fn hosted_build_pick(&mut self, uv: (f32, f32), create: bool) -> ResultOf<Value> {
        self.host_build.selection = None;
        let (w, h) = self.gfx.as_ref().ok_or(STALE)?.renderer.size();
        let cursor = (uv.0 * w.saturating_sub(1) as f32, uv.1 * h.saturating_sub(1) as f32);
        if self.scene.hud_edit_pick(&self.world, cursor).is_some() {
            return Err(LOCKED);
        }
        let old = self.cursor_pos;
        self.cursor_pos = cursor;
        let picked = self.click_pick();
        self.cursor_pos = old;
        let picked = picked.ok_or("Select a visible object or terrain.")?;
        let region = self.world.main_region.ok_or(STALE)?;
        let focus = if create {
            let (point, None) = self
                .scene
                .creation_surface(&self.world, picked.ray.ok_or(LAND)?, self.settings.draw_distance, &mut Vec::new())
                .ok_or(LAND)?
            else {
                return Err(LAND);
            };
            // A synchronous host pick has depth but no deferred drawn-face result.
            if picked.tag.is_some() || picked.depth.is_none_or(|p| !p.is_finite() || p.distance(point) > 0.25) {
                return Err(LAND);
            }
            Focus::Ground(Site {
                position: point,
                parcel: self.hosted_site(point)?,
                cursor,
            })
        } else {
            let (hit, target) = self.scene.left_selection_pick(
                &self.world,
                picked.ray,
                picked.depth,
                true,
                self.settings.build.select_probes,
                self.settings.draw_distance,
            );
            let on_face = target.filter(|&idx| self.scene.gpu.get(idx).is_some_and(|g| !g.is_avatar));
            let picked = self
                .designate(crate::scene::drawn::Gesture::Build, &picked, hit, on_face)
                .map(|d| d.idx)
                .or(target)
                .ok_or("No object at this position.")?;
            if !build::selectable(&self.world, picked) || build::select_type(&self.world, picked) != SelectType::World {
                return Err(LOCKED);
            }
            let idx = build::root_of(&self.world, picked);

            Focus::Object(Box::new(self.hosted_select_root(idx)?))
        };
        self.begin_build_selection(focus, region)
    }
    fn hosted_select_root(&mut self, idx: usize) -> ResultOf<Selected> {
        let root = self.world.objects.get(idx).ok_or(STALE)?;
        let o = Selected {
            key: root.key,
            id: root.full_id,
            pose: Pose::read(&self.world, idx)?,
            volume: root.volume,
            material: root.prim_material,
            light: root.extra.light,
            members: members(&self.world, root.key)?,
            properties: None,
            child: None,
        };
        self.hosted_root(&o)?;
        if self.demo {
            // DemoSim replies synchronously, before a pending selection
            // can listen for the normal network ObjectProperties event.
            let mut o = o;
            let request = BuildCmd::Select {
                handle: o.key.region,
                local_ids: vec![o.key.local_id],
            };
            o.properties = self.build_demo.reply(&self.world, &request).into_iter().find_map(|ev| match ev {
                NetEvent::ObjectProperties(rows) => rows.into_iter().find(|p| p.full && p.object_id == o.id),
                _ => None,
            });
            if o.properties.is_none() {
                return Err(STALE);
            }
            return Ok(o);
        }
        self.hosted_query_prim(o.key, o.id);
        Ok(o)
    }
    // Match app/area_search::property_commands. Build's numeric editor
    // requires full ObjectProperties, never the family subset.
    fn hosted_query_prim(&mut self, key: ObjKey, id: Uuid) {
        let local_ids = vec![key.local_id];
        self.send(NetCommand::Build(BuildCmd::Select {
            handle: key.region,
            local_ids: local_ids.clone(),
        }));
        if !self.build.selection.contains(&key) && !self.build.edits_object(&self.world, &id) {
            self.send(NetCommand::Build(BuildCmd::Deselect {
                handle: key.region,
                local_ids,
            }));
        }
    }
    fn hosted_select_part(&mut self, mut root: Selected, n: usize) -> ResultOf<Value> {
        let idx = self.hosted_root(&root)?;
        let region = root.key.region;
        if n == 0 {
            root = self.hosted_select_root(idx)?;
        } else {
            if root.properties.is_none() || Pose::read(&self.world, idx)? != root.pose {
                return Err(STALE);
            }
            let &(key, id) = root.members.get(n - 1).ok_or(STALE)?;
            let child = self.world.objects.index_of(&key).ok_or(STALE)?;
            let r = self.world.objects.get(child).ok_or(STALE)?;
            if !build::selectable(&self.world, child) || !build::passes_select_filters(&self.world, &self.settings.build, child) {
                return Err(LOCKED);
            }
            root.child = Some(Child {
                key,
                id,
                pose: Pose::read(&self.world, child)?,
                volume: r.volume,
                properties: None,
            });
            self.hosted_query_prim(key, id);
        }
        self.begin_build_selection(Focus::Object(Box::new(root)), region)
    }

    fn begin_build_selection(&mut self, focus: Focus, region: u64) -> ResultOf<Value> {
        let token = Uuid::new_v4();
        let selection = Selection {
            agent: self.world.agent_id,
            region,
            token,
            at: Instant::now(),
            focus,
            seen: Instant::now(),
            requested: None,
            text: Vec::new(),
            face: None,
        };
        let response = self.hosted_inspect(&selection)?;
        self.host_build.selection = Some(selection);
        Ok(response)
    }

    fn hosted_root(&self, o: &Selected) -> ResultOf<usize> {
        let w = &self.world;
        let idx = w.objects.index_of(&o.key).ok_or(STALE)?;
        let r = w.objects.get(idx).ok_or(STALE)?;
        if r.full_id != o.id
            || o.id.is_nil()
            || w.main_region != Some(o.key.region)
            || r.parent_id != 0
            || r.is_attachment()
            || r.is_client_preview()
            || r.pcode != aurora_prim::params::LL_PCODE_VOLUME
            || !build::selectable(w, idx)
            || !build::passes_select_filters(w, &self.settings.build, idx)
            || self
                .settings
                .build
                .select_limit()
                .is_some_and(|max| r.position.distance(w.agent.position) > max)
            || o.members != members(w, o.key)?
        {
            return Err(STALE);
        }
        Ok(idx)
    }
    // Child poses in simulator packets are local to their root. The numeric
    // editor takes region coordinates and BuildTool performs the inverse.
    fn hosted_part(&self, o: &Selected) -> ResultOf<(usize, Pose, bool, bool)> {
        let w = &self.world;
        let root = self.hosted_root(o)?;
        let current = Pose::read(w, root)?;
        let changed = current != o.pose
            || w.objects
                .get(root)
                .is_none_or(|r| r.volume != o.volume || r.prim_material != o.material);
        let can = modifiable(w, &self.build, o, root);
        let Some(child) = &o.child else {
            return Ok((root, current, changed, can && !changed));
        };
        let idx = w.objects.index_of(&child.key).ok_or(STALE)?;
        let r = w.objects.get(idx).ok_or(STALE)?;
        if r.full_id != child.id
            || r.parent_id != o.key.local_id
            || !build::selectable(w, idx)
            || !build::passes_select_filters(w, &self.settings.build, idx)
        {
            return Err(STALE);
        }
        let local = Pose::read(w, idx)?;
        let pose = Pose {
            position: current.position + current.rotation * local.position,
            rotation: (current.rotation * local.rotation).normalize(),
            size: local.size,
        };
        if self
            .settings
            .build
            .select_limit()
            .is_some_and(|d| pose.position.distance(w.agent.position) > d)
        {
            return Err(STALE);
        }
        let changed = changed || local != child.pose || r.volume != child.volume;
        let can = can
            && !changed
            && child
                .properties
                .as_ref()
                .is_some_and(|p| p.full && p.object_id == child.id && p.owner_id == w.agent_id)
            && (r.owner_id.is_nil() || r.owner_id == w.agent_id)
            && r.update_flags & OBJECT_GROUP_OWNED == 0
            && r.velocity == Vec3::ZERO
            && r.angular_velocity == Vec3::ZERO
            && !self.build.edits_object(w, &child.id)
            && self.build.can_modify(w, idx)
            && build::can_transform(w, idx, true, EditMode::Stretch);
        Ok((idx, pose, changed, can))
    }
    fn hosted_inspect(&self, s: &Selection) -> ResultOf<Value> {
        let w = &self.world;
        let limits = w.prim_limits();
        let mut reply = json!({"target":s.token,"region":w.region_name(),"gridCell":[s.region>>40,(s.region&0xffff_ffff)>>8],"min":limits.min,"max":limits.max,
          "grid":self.settings.build.grid_resolution,"snap":self.settings.build.snap_mode()==build::SnapMode::Grid});
        match &s.focus {
            Focus::Object(o) => {
                let (idx, pose, changed, editable) = self.hosted_part(o)?;
                let props = match &o.child {
                    Some(c) => c.properties.as_ref(),
                    None => o.properties.as_ref(),
                };
                let Some(p) = props else {
                    if s.at.elapsed() > Duration::from_secs(8) {
                        return Err("No object properties received. Select again.");
                    }
                    return Ok(json!({"pending":true,"target":s.token}));
                };
                let prim = w.objects.get(idx).ok_or(STALE)?;
                let n = o
                    .child
                    .as_ref()
                    .and_then(|c| o.members.iter().position(|pair| pair.0 == c.key))
                    .map_or(0, |i| i + 1);
                let root = w.objects.index_of(&o.key).ok_or(STALE)?;
                let flags = w.objects.get(root).ok_or(STALE)?.update_flags;
                use crate::ui::context::flags as f;
                let owner = |id: Uuid| (!id.is_nil() && w.rlva_can_name(id)).then(|| w.person_name(&id)).flatten();
                let general = json!({"creator":owner(p.creator_id),"owner":owner(p.owner_id),"created":p.creation_date/1_000_000,
                    "group":flags & OBJECT_GROUP_OWNED!=0,"price":(p.sale_type!=0 && p.sale_price>=0).then_some(p.sale_price),
                    "scripted":prim.update_flags&f::SCRIPTED!=0,"touch":prim.update_flags&f::HANDLE_TOUCH!=0,
                    "modify":self.build.can_modify(w,idx),"copy":build::copyable_object(w,idx),"transfer":flags&f::OBJECT_TRANSFER!=0,
                    "move":build::can_transform(w,idx,n>0,EditMode::Move),"contents":editable&&self.build.contents_editable(w,idx)});
                reply["object"] = json!({
                  "name":p.name.chars().take(128).collect::<String>(),"description":p.description.chars().take(255).collect::<String>(),
                  "owned":p.owner_id==w.agent_id,"editable":editable,"parts":o.members.len()+1,"position":pose.position.to_array(),
                  "size":pose.size.to_array(),"rotation":build::geom::euler_degrees_shown(pose.rotation),
                  "changed":changed,"part":n,"general":general
                });
                reply["object"]["frames"] = json!(true);
                reply["object"]["links"] = json!(editable && o.members.len() < folderstorm_mcp_bridge::protocol::building::LINK_MAX);
                if o.child.is_some() {
                    reply["object"]["local"] = json!({
                        "position":prim.position.to_array(),
                        "rotation":build::geom::euler_degrees_shown(prim.rotation)
                    });
                }
                // Same physical presets as build::ui::features. No texture,
                // projector or PBR asset identifiers cross the bridge.
                use build::edits::{FLAGS_PHANTOM, FLAGS_TEMPORARY_ON_REZ, FLAGS_USE_PHYSICS};
                if editable
                    && (flags | prim.update_flags) & FLAGS_USE_PHYSICS == 0
                    && let Some(count) = self.hosted_face_count(idx)
                {
                    reply["object"]["faceCount"] = json!(count);
                }
                let light = prim.extra.light.map(
                    |p| json!({"color":light_color(p),"intensity":p.color[3],"radius":p.radius,"falloff":p.falloff,"projector":prim.extra.light_image.is_some()}),
                );
                let flexible = prim.extra.flexible.map(|p| {
                    json!({"softness":p.softness,"gravity":p.gravity,"tension":p.tension,
                    "wind":p.wind_sensitivity,"drag":p.air_friction})
                });
                reply["object"]["features"] = json!({"material":prim.prim_material & 0x0f,
                    "canMaterial":editable && material_allowed(o,flags),
                    "canLight":editable && light_allowed(o,prim),
                    "physical":flags & FLAGS_USE_PHYSICS!=0,"phantom":flags & FLAGS_PHANTOM!=0,
                    "temporary":flags & FLAGS_TEMPORARY_ON_REZ!=0,"light":light,"flexible":flexible,
                    "materials":[aurora_i18n::tr!("build-ui-features-stone"),aurora_i18n::tr!("build-ui-features-metal"),
                      aurora_i18n::tr!("build-ui-features-glass"),aurora_i18n::tr!("build-ui-features-wood"),aurora_i18n::tr!("extra-chair"),
                      aurora_i18n::tr!("build-ui-features-plastic"),aurora_i18n::tr!("build-ui-features-rubber"),aurora_i18n::tr!("build-ui-features-fullbright-legacy")]});
                if editable && o.members.is_empty() && !prim.has_flexible_path() && normal_prim(&prim.volume) {
                    reply["object"]["geometry"] = geometry(&prim.volume);
                }
            }
            Focus::Ground(site) => {
                reply["ground"] = json!({"position":site.position.to_array(),"size":w.prim_limits().clamp3(Vec3::from_array(self.settings.build.new_prim_size)).to_array(),
                  "shapes":build::shapes::shapes().map(|s|s.name)});
            }
        }
        Ok(reply)
    }

    // Contents listing uses the ordinary task inventory request. Reading a
    // selected document repeats these guards before each poll and uses the
    // matching viewer request, never an arbitrary asset lookup.
    fn hosted_contents(&mut self, o: &Selected, args: &Value) -> ResultOf<Value> {
        use crate::world::inventory::actions::{COPY, MODIFY, TRANSFER, task_agent_mask};
        let (idx, _, _, editable) = self.hosted_part(o)?;
        if !editable || !self.build.contents_editable(&self.world, idx) {
            return Err(LOCKED);
        }
        let p = match &o.child {
            Some(c) => c.properties.as_ref(),
            None => o.properties.as_ref(),
        }
        .ok_or(STALE)?;
        let id = p.object_id;
        let selected = self.host_build.selection.as_mut().ok_or(STALE)?;
        let previous = self.build.contents.objects.get(&id);
        let refresh = args["input"]["refresh"] == true;
        let read = args["input"].get("item");
        if read.is_some() && (refresh || selected.requested.is_none()) {
            return Err(STALE);
        }
        let offset = args["input"]["offset"].as_u64().unwrap_or_default().min(65535) as usize;
        if selected.requested.is_none() || (refresh && selected.requested.is_some_and(|(at, _)| at.elapsed() >= Duration::from_secs(3))) {
            let mut tool = BuildTool::default();
            tool.request_contents(&self.world, idx, true);
            let Some(cmd @ NetCommand::Build(BuildCmd::RequestTaskInventory { .. })) = tool.out.pop() else {
                return Err(LOCKED);
            };
            selected.text.clear();
            selected.requested = Some((Instant::now(), previous.map_or(0, |v| v.generation)));
            self.send(cmd);
            return Ok(json!({"pending":true}));
        }
        let (at, was) = selected.requested.ok_or(STALE)?;
        let Some(inv) = previous.filter(|v| !v.loading && v.generation != was) else {
            return if at.elapsed() < Duration::from_secs(12) {
                Ok(json!({"pending":true}))
            } else {
                Err("Contents unavailable. Refresh to try again.")
            };
        };
        if inv.serial != p.inventory_serial {
            return Err("Contents changed. Select the object again.");
        }
        let owner = self.world.agent_id;
        if let Some(value) = read {
            let token = value.as_str().and_then(|s| Uuid::parse_str(s).ok()).ok_or(STALE)?;
            let grant = selected
                .text
                .iter()
                .find(|g| g.token == token && g.generation == inv.generation)
                .ok_or(STALE)?;
            let mut matches = inv.items.iter().filter(|i| i.item_id == grant.item);
            let current = matches.next().and_then(|it| it.to_inv_item()).ok_or(STALE)?;
            if matches.next().is_some()
                || current.asset_type != grant.kind
                || current.name != grant.name
                || current.asset_id != grant.asset
                || !super::host_items::text_allowed(&current, owner)
            {
                return Err(STALE);
            }
            return self.hosted_text(id, &current, &args["input"]);
        }
        selected.text.clear();
        let rows: Vec<_> = inv
            .items
            .iter()
            .filter(|i| !i.is_folder)
            .skip(offset)
            .take(64)
            .map(|item| {
                let mask = task_agent_mask(item, owner);
                let read = if matches!(item.asset_type, 7 | 10)
                    && let Some(it) = item.to_inv_item()
                    && super::host_items::text_allowed(&it, owner)
                    && self.world.inventory.can_preview(it.asset_type)
                {
                    let token = Uuid::new_v4();
                    selected.text.push(ContentGrant {
                        token,
                        generation: inv.generation,
                        item: it.id,
                        asset: it.asset_id,
                        kind: it.asset_type,
                        name: it.name,
                    });
                    Some(token)
                } else {
                    None
                };
                json!({"name":item.name.chars().take(128).collect::<String>(),"type":item.asset_type,"read":read,
                "copy":mask&COPY!=0,"modify":mask&MODIFY!=0,"transfer":mask&TRANSFER!=0})
            })
            .collect();
        Ok(json!({"rows":rows,"offset":offset,"total":inv.items.iter().filter(|i|!i.is_folder).count()}))
    }

    // Edit one property at a time, as Build's General page does. Both
    // the old and new text must match what was presented for review.
    fn hosted_build_text(&mut self, o: &Selected, changes: &Value) -> ResultOf<Value> {
        let (idx, _, _, editable) = self.hosted_part(o)?;
        if !editable || changes.as_object().is_none_or(|m| m.len() != 3) {
            return Err(LOCKED);
        }
        let description = match changes["field"].as_str() {
            Some("name") => false,
            Some("description") => true,
            _ => return Err(INVALID),
        };
        let p = match &o.child {
            Some(c) => c.properties.as_ref(),
            None => o.properties.as_ref(),
        }
        .ok_or(STALE)?;
        let before = if description { &p.description } else { &p.name };
        let value = changes["value"].as_str().ok_or(INVALID)?;
        if changes["before"].as_str() != Some(before.as_str()) {
            return Err(STALE);
        }
        if value == before || (!description && value.trim().is_empty()) || value.len() > if description { 127 } else { 63 } {
            return Err(INVALID);
        }
        let key = self.world.objects.get(idx).ok_or(STALE)?.key;
        let id = p.object_id;
        let mut tool = BuildTool::default();
        tool.selection.push(key);
        tool.selection_linked = o.child.is_some();
        tool.props.insert(id, p.clone());
        tool.set_name(&self.world, value, description);
        let Some(NetCommand::Build(cmd)) = tool.out.pop() else {
            return Err(INVALID);
        };
        let (handle, local_ids, text) = match &cmd {
            BuildCmd::SetDescription {
                handle,
                local_ids,
                description: d,
            } if description => (*handle, local_ids, d),
            BuildCmd::SetName { handle, local_ids, name } if !description => (*handle, local_ids, name),
            _ => return Err(LOCKED),
        };
        if !tool.out.is_empty()
            || handle != key.region
            || local_ids.as_slice() != [key.local_id]
            || text != value
            || !self.world.rlva_allows_build(&cmd)
        {
            return Err(LOCKED);
        }
        self.send(NetCommand::Build(cmd));
        self.hosted_query_prim(key, id);
        Ok(self.host_build.begin(
            self.world.agent_id,
            Pending::Text {
                key,
                id,
                description,
                expected: value.to_owned(),
            },
        ))
    }

    fn hosted_geometry(&self, o: &Selected, changes: &Value) -> ResultOf<(usize, VolumeParams)> {
        let idx = self.hosted_root(o)?;
        let prim = self.world.objects.get(idx).ok_or(STALE)?;
        if !modifiable(&self.world, &self.build, o, idx) || !o.members.is_empty() || prim.has_flexible_path() {
            return Err(LOCKED);
        }
        if Pose::read(&self.world, idx)? != o.pose || prim.volume != o.volume {
            return Err(STALE);
        }
        Ok((idx, reshape(&o.volume, changes)?))
    }

    fn hosted_light(&mut self, o: &Selected, changes: &Value) -> ResultOf<Value> {
        let (idx, pose, _, editable) = self.hosted_part(o)?;
        let prim = self.world.objects.get(idx).ok_or(STALE)?;
        if !editable || !light_allowed(o, prim) {
            return Err(LOCKED);
        }
        let value = point_light(o.light, changes)?;
        let packed = value.as_ref().map(extra::pack_light);
        let cmd = BuildCmd::SetExtraParam {
            handle: o.key.region,
            local_id: o.key.local_id,
            param_type: extra::PARAMS_LIGHT,
            in_use: value.is_some(),
            data: extra::pack_light(&value.or(o.light).ok_or(INVALID)?),
        };
        if !self.world.rlva_allows_build(&cmd) {
            return Err(LOCKED);
        }
        let mut tool = BuildTool::default();
        tool.selection.push(o.key);
        tool.set_extra(&mut self.world, idx, build::edits::Extra::Light(value));
        let Some(NetCommand::Build(
            cmd @ BuildCmd::SetExtraParam {
                param_type: extra::PARAMS_LIGHT,
                ..
            },
        )) = tool.out.pop()
        else {
            return Err(LOCKED);
        };
        self.send(NetCommand::Build(cmd));
        Ok(self.host_build.begin(
            self.world.agent_id,
            Pending::Light {
                key: o.key,
                id: o.id,
                pose,
                packed,
            },
        ))
    }
    fn hosted_material(&mut self, o: &Selected, changes: &Value) -> ResultOf<Value> {
        let (idx, pose, changed, editable) = self.hosted_part(o)?;
        let prim = self.world.objects.get(idx).ok_or(STALE)?;
        if changed || prim.prim_material != o.material {
            return Err(STALE);
        }
        if !editable || !material_allowed(o, prim.update_flags) {
            return Err(LOCKED);
        }
        let material = material_code(o.material, changes)?;
        let cmd = BuildCmd::SetMaterial {
            handle: o.key.region,
            local_ids: vec![o.key.local_id],
            material,
        };
        if !self.world.rlva_allows_build(&cmd) {
            return Err(LOCKED);
        }
        let mut tool = BuildTool::default();
        tool.selection.push(o.key);
        tool.set_material(&mut self.world, material & 0x0f);
        let Some(NetCommand::Build(cmd @ BuildCmd::SetMaterial { .. })) = tool.out.pop() else {
            return Err(LOCKED);
        };
        self.send(NetCommand::Build(cmd));
        Ok(self.host_build.begin(
            self.world.agent_id,
            Pending::Edit {
                key: o.key,
                id: o.id,
                pose,
                parent: 0,
                shape: None,
                material: Some(material),
            },
        ))
    }
    fn hosted_shape(&mut self, o: &Selected, changes: &Value) -> ResultOf<Value> {
        let (idx, volume) = self.hosted_geometry(o, changes)?;
        let shape = volume.to_raw();
        let cmd = BuildCmd::SetShape {
            handle: o.key.region,
            local_ids: vec![o.key.local_id],
            shape,
        };
        if !self.world.rlva_allows_build(&cmd) {
            return Err(LOCKED);
        }
        let mut tool = BuildTool::default();
        tool.selection.push(o.key);
        tool.set_shape(&mut self.world, idx, volume);
        let Some(NetCommand::Build(cmd @ BuildCmd::SetShape { .. })) = tool.out.pop() else {
            return Err(LOCKED);
        };
        self.send(NetCommand::Build(cmd));
        Ok(self.host_build.begin(
            self.world.agent_id,
            Pending::Edit {
                key: o.key,
                id: o.id,
                pose: o.pose,
                parent: 0,
                shape: Some(shape),
                material: None,
            },
        ))
    }

    fn hosted_transform(&mut self, o: &Selected, changes: &Value, preview: bool) -> ResultOf<Value> {
        let (idx, current, changed, editable) = self.hosted_part(o)?;
        if changed {
            return Err(STALE);
        }
        if !editable {
            return Err(LOCKED);
        }
        let (key, id, parent) = o.child.as_ref().map_or((o.key, o.id, 0), |c| (c.key, c.id, o.key.local_id));
        let fields = changes.as_object().ok_or(INVALID)?;
        if fields.is_empty()
            || fields
                .keys()
                .any(|s| !matches!(s.as_str(), "position" | "size" | "rotation" | "frame"))
        {
            return Err(INVALID);
        }
        let get = |name: &str| fields.get(name).map(vector).transpose();
        let pos = get("position")?;
        let size = get("size")?;
        let degrees = get("rotation")?;
        if size.is_some_and(|s| !size_ok(&self.world, s) || (!o.members.is_empty() && o.child.is_none()))
            || degrees.is_some_and(|r| r.abs().max_element() > 9999.0)
        {
            return Err(INVALID);
        }
        let frame = match fields.get("frame") {
            None => "region",
            Some(v) => v.as_str().ok_or(INVALID)?,
        };
        let (pos, rot) = region_transform(frame, current, o.child.as_ref().map(|_| o.pose), pos, degrees)?;
        if let Some(p) = pos {
            let info = self.world.main().and_then(|r| r.info.as_deref()).ok_or(STALE)?;
            if !p.is_finite()
                || p.min_element() < 0.0
                || p.x >= info.size_x as f32
                || p.y >= info.size_y as f32
                || p.z > self.world.max_object_height()
                || self.settings.build.drag_limit().is_some_and(|d| current.position.distance(p) > d)
            {
                return Err("Position outside the region or drag limit.");
            }
        }
        let predicted = Pose {
            position: pos.unwrap_or(current.position),
            size: size.unwrap_or(current.size),
            rotation: rot.unwrap_or(current.rotation),
        };
        if predicted.matches(current.position, current.rotation, current.size) {
            return Err("No measurable change.");
        }
        if preview {
            return Ok(json!({
                "position":predicted.position.to_array(),
                "rotation":build::geom::euler_degrees_shown(predicted.rotation),
                "size":predicted.size.to_array()
            }));
        }
        let mut settings = self.settings.build.clone();
        settings.edit_linked = o.child.is_some();
        let mut tool = BuildTool::default();
        tool.selection_linked = settings.edit_linked;
        tool.selection.push(key);
        tool.set_transform(&mut self.world, &settings, pos, size, rot, true);
        let Some(NetCommand::Build(cmd @ BuildCmd::Transform { .. })) = tool.out.pop() else {
            return Err(LOCKED);
        };
        if !self.world.rlva_allows_build(&cmd) {
            return Err(LOCKED);
        }
        let pose = Pose::read(&self.world, idx)?;
        self.send(NetCommand::Build(cmd));
        Ok(self.host_build.begin(
            self.world.agent_id,
            Pending::Edit {
                key,
                id,
                parent,
                pose,
                shape: None,
                material: None,
            },
        ))
    }

    fn hosted_site(&self, p: Vec3) -> ResultOf<i32> {
        let w = &self.world;
        let region = w.main_region.ok_or(LAND)?;
        if !p.is_finite()
            || p.x < 0.0
            || p.y < 0.0
            || w.main().and_then(|r| r.heightmap.received_height(p.x as u32, p.y as u32)).is_none()
            || !w.rlva_can_rez(None)
            || !w.rlva_can_place_at(p)
            || self.settings.build.select_limit().is_some_and(|d| p.distance(w.agent.position) > d)
            || w.ground_height(p).is_none_or(|z| !z.is_finite() || (z - p.z).abs() > 0.25)
            || w.build_right_at(region, p, None) != BuildRight::Allowed
        {
            return Err(LAND);
        }
        Ok(w.known_parcel_at(region, p, None).ok_or(LAND)?.local_id)
    }

    fn hosted_create(&mut self, site: Site, changes: &Value) -> ResultOf<Value> {
        if self.hosted_site(site.position)? != site.parcel {
            return Err(STALE);
        }
        let region = self.world.main_region.ok_or(STALE)?;
        let size = vector(&changes["size"])?;
        let shape = changes["shape"]
            .as_u64()
            .filter(|&i| i < build::shapes::shapes().len() as u64)
            .ok_or(INVALID)? as usize;
        if !size_ok(&self.world, size) {
            return Err(INVALID);
        }
        let mut settings = self.settings.build.clone();
        settings.copy_selection = false;
        settings.create_shape = shape;
        settings.new_prim_size = size.to_array();
        settings.create_aligns = false;
        settings.create_centers = false;
        settings.create_rotates = false;
        let mut tool = BuildTool::default();
        tool.open_build(build::Tool::Create);
        tool.cam = self.build.cam;
        tool.mouse_down(
            &mut self.world,
            &mut settings,
            Some(site.position),
            None,
            None,
            site.cursor,
            build::Mods::default(),
        );
        let Some(NetCommand::Build(cmd)) = tool.out.pop() else {
            return Err(LAND);
        };
        let BuildCmd::Add(prim) = &cmd else { return Err(LAND) };
        // Only direct terrain placement. Never replay a ray into a changed
        // scene or accept a target, material or captured shape from the web.
        if prim.handle != region
            || !prim.bypass_raycast
            || !prim.ray_target.is_nil()
            || !prim.ray_start.is_finite()
            || prim.ray_end != site.position
            || prim.scale != size
            || !self.world.rlva_allows_build(&cmd)
        {
            return Err(LAND);
        }
        self.send(NetCommand::Build(cmd));
        Ok(self.host_build.begin(
            self.world.agent_id,
            Pending::Create {
                region,
                point: site.position,
                size,
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hosted_build_frames_use_the_selected_axis_order_and_parent_origin() {
        let spin = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let prim = Pose {
            position: Vec3::splat(20.0),
            rotation: spin,
            size: Vec3::ONE,
        };
        let root = Pose {
            position: Vec3::splat(5.0),
            ..prim
        };
        let turn = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        for (mode, p, q) in [
            ("region", Vec3::X, turn),
            ("offset", prim.position + Vec3::X, turn * spin),
            ("local", prim.position + Vec3::Y, spin * turn),
            ("parent", root.position + Vec3::Y, spin * turn),
        ] {
            let (pos, rot) = region_transform(mode, prim, Some(root), Some(Vec3::X), Some(Vec3::X * 90.0)).unwrap();
            assert!(pos.unwrap().abs_diff_eq(p, 1e-5), "{mode}");
            assert!(rot.unwrap().dot(q).abs() > 0.99999, "{mode}");
            assert_eq!(region_transform(mode, prim, Some(root), None, None), Ok((None, None)));
        }
        assert_eq!(region_transform("parent", prim, None, Some(Vec3::X), None), Err(INVALID));
        assert_eq!(region_transform("unknown", prim, Some(root), None, None), Err(INVALID));
    }

    #[test]
    fn hosted_build_rechecks_ownership_modify_and_live_state() {
        use crate::ui::context::flags::{OBJECT_MODIFY, OBJECT_MOVE};
        let mut world = World::new(std::sync::Arc::new(crate::scene::avatar::AvatarLibrary::load()));
        world.agent_id = crate::demo::DEMO_AGENT;
        for event in crate::demo::events() {
            if matches!(event, NetEvent::ObjectUpdates { .. }) {
                world.apply(event);
            }
        }
        let idx = world.objects.iter().find(|(_, o)| o.key.local_id == 118).expect("demo prim").0;
        let flags = OBJECT_MOVE | OBJECT_YOU_OWNER | OBJECT_MODIFY;
        let agent = world.agent_id;
        let r = world.objects.get_mut(idx).expect("demo prim");
        r.update_flags = flags;
        r.owner_id = agent;
        r.velocity = Vec3::ZERO;
        r.angular_velocity = Vec3::ZERO;
        let key = r.key;
        let id = r.full_id;
        let tool = BuildTool::default();
        let mut o = Selected {
            key,
            id,
            pose: Pose::read(&world, idx).expect("pose"),
            volume: world.objects.get(idx).expect("prim").volume,
            material: world.objects.get(idx).expect("prim").prim_material,
            light: world.objects.get(idx).expect("prim").extra.light,
            child: None,
            members: vec![],
            properties: None,
        };
        assert!(!modifiable(&world, &tool, &o, idx));
        let mut props = ObjectProps {
            object_id: id,
            owner_id: agent,
            ..Default::default()
        };
        o.properties = Some(props.clone());
        assert!(!modifiable(&world, &tool, &o, idx));
        props.full = true;
        o.properties = Some(props.clone());
        assert!(modifiable(&world, &tool, &o, idx));
        let mut lamp = o.clone();
        lamp.material = 0;
        assert!(material_allowed(&lamp, 0));
        assert!(!material_allowed(&lamp, build::edits::FLAGS_TEMPORARY_ON_REZ));
        assert!(!material_allowed(&lamp, build::edits::FLAGS_USE_PHYSICS));
        lamp.members.push((key, Uuid::new_v4()));
        assert!(!material_allowed(&lamp, 0));
        lamp.members.clear();
        lamp.material = 7;
        assert!(!material_allowed(&lamp, 0));
        for denied in [
            flags & !OBJECT_MODIFY,
            flags & !OBJECT_MOVE,
            flags & !OBJECT_YOU_OWNER,
            flags | OBJECT_GROUP_OWNED,
        ] {
            world.objects.get_mut(idx).expect("demo prim").update_flags = denied;
            assert!(!modifiable(&world, &tool, &o, idx));
        }
        world.objects.get_mut(idx).expect("demo prim").update_flags = flags;
        props.owner_id = Uuid::from_u128(9);
        o.properties = Some(props);
        assert!(!modifiable(&world, &tool, &o, idx));
    }

    #[test]
    fn shape_editor_rejects_unsafe_fields_and_round_trips_packed_geometry() {
        let original = build::shapes::shapes()[0].raw().to_params();
        assert!(normal_prim(&original));
        let changed = reshape(&original, &json!({"cut":[0.15,0.9],"hollow":[25],"twist":[0,36],"slice":[0,0.75]})).expect("shape");
        assert_eq!(changed.to_raw().to_params().to_raw(), changed.to_raw());
        let ui = ui_from_volume(&changed);
        assert!((ui.cut.0 - 0.15).abs() < 0.0001 && (ui.hollow - 25.0).abs() < 0.01);
        let bevel = reshape(&original, &json!({"top":[0.25,0.5],"shear":[0.1,0.0]})).expect("bevel");
        assert!((ui_from_volume(&bevel).top_size[0] - 0.25).abs() < 0.001);
        for invalid in [
            json!({"hole":[16]}),
            json!({"hole":[17],"hollow":[10]}),
            json!({"turns":[4.1]}),
            json!({"shear":[0.7,0.0]}),
            json!({"top":[0,1.1]}),
            json!({"skew":[1]}),
            json!({"type":[1]}),
            json!({"hollow":[96]}),
            json!({"cut":[0,0.005]}),
            json!({"slice":[1,0]}),
            json!({"twist":[0,361]}),
            json!({"size":[1,2,3]}),
        ] {
            assert!(reshape(&original, &invalid).is_err());
        }
    }
    #[test]
    fn object_text_is_confirmed_only_by_matching_full_properties() {
        let mut state = State::default();
        let owner = Uuid::new_v4();
        let id = Uuid::new_v4();
        let key = ObjKey { region: 1, local_id: 9 };
        state.begin(
            owner,
            Pending::Text {
                key,
                id,
                description: false,
                expected: "Reviewed".to_owned(),
            },
        );
        let mut row = ObjectProps {
            object_id: id,
            owner_id: owner,
            name: "Reviewed".to_owned(),
            ..Default::default()
        };
        state.observe(&NetEvent::ObjectProperties(vec![row.clone()]));
        assert!(!state.receipt.as_ref().expect("receipt").confirmed);
        row.full = true;
        row.owner_id = Uuid::new_v4();
        state.observe(&NetEvent::ObjectProperties(vec![row.clone()]));
        assert!(!state.receipt.as_ref().expect("receipt").confirmed);
        row.owner_id = owner;
        state.observe(&NetEvent::ObjectProperties(vec![row]));
        assert!(state.receipt.as_ref().expect("receipt").confirmed);
    }
    #[test]
    fn point_light_changes_preserve_unspecified_channels_and_never_accept_projectors() {
        let p = point_light(None, &json!({"enabled":true,"color":[200,10,100],"radius":12.0}))
            .expect("lamp")
            .expect("on");
        assert_eq!(p.radius, 12.0);
        assert_eq!(light_color(p), [200, 10, 100]);
        let changed = point_light(Some(p), &json!({"enabled":true,"intensity":0.5}))
            .expect("dim")
            .expect("on");
        assert_eq!(changed.color[..3], p.color[..3]);
        assert_eq!(point_light(Some(p), &json!({"enabled":false})), Ok(None));
        for invalid in [
            json!({"enabled":true,"texture":123}),
            json!({"enabled":true,"radius":21}),
            json!({"enabled":true,"falloff":3}),
            json!({"enabled":true,"color":[0,0,256]}),
        ] {
            assert!(point_light(None, &invalid).is_err());
        }
    }
    #[test]
    fn physical_material_edit_preserves_upper_bits_and_rejects_legacy_or_stale_presets() {
        let edit = json!({"before":3,"value":1});
        assert_eq!(material_code(0x83, &edit), Ok(0x81));
        assert!(material_code(0x84, &edit).is_err());
        assert!(material_code(7, &json!({"before":7,"value":3})).is_err());
        for value in [3, 7, 15, 256, -1] {
            assert!(material_code(3, &json!({"before":3,"value":value})).is_err());
        }
    }
    #[test]
    fn build_inputs_are_bounded() {
        assert_eq!(typed_number(&json!("2*(1.5+0.5)")), Ok(4.0));
        assert_eq!(typed_number(&json!("=min(7, 5)")), Ok(5.0));
        for invalid in [
            json!("1/0"),
            json!("NaN"),
            json!("1e65"),
            json!("bad()"),
            json!([2]),
            json!("(".repeat(97)),
        ] {
            assert!(typed_number(&invalid).is_err());
        }
        assert!(screen(&json!({"x":1.1,"y":0.3})).is_err());
        assert!(screen(&json!({"x":null,"y":0.0})).is_err());
        assert!(vector(&json!([0.0, 0.0])).is_err());
        assert!(vector(&json!([0.0, "1", 2.0])).is_err());
        assert!(vector(&json!([0.0, 1.0, 1e60])).is_err());
    }
    #[test]
    fn transform_receipt_accounts_for_angle_and_scale() {
        let pose = Pose {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            size: Vec3::ONE,
        };
        assert!(pose.matches(Vec3::ZERO, -Quat::IDENTITY, Vec3::ONE));
        assert!(!pose.matches(Vec3::ZERO, Quat::IDENTITY, Vec3::splat(0.8)));
        assert!(!pose.matches(Vec3::ZERO, Quat::from_rotation_y(0.01), Vec3::ONE));
        assert!(!pose.matches(Vec3::Y, Quat::IDENTITY, Vec3::ONE));
    }
}
