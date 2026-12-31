//! Folderstorm: the building tools (folderstorm/plans/mcp-building.md) on
//! the demo plaza: which objects (owned, deeded, someone else's, no move,
//! physical, a child), revisions and staleness, vectors and limits, the
//! parcel, textures and materials with full rights only, rezzes (never an
//! id guessed, candidates, `object_rez_identify`), next owner rights with
//! the Properties rules (its own class's level), outcomes, RLVa, no asset id in any
//! answer, and end to end over a real socket.

use super::building::{self, Send};
use super::changes::Work;
use super::desk::{Bake, Desk};
use super::objects::{Scene, Want};
use super::tools::{Ctx, Session};
use crate::demo::DEMO_AGENT;
use crate::world::World;
use crate::world::inventory::{FetchState, Folder, actions};
use aurora_net::build::{BuildCmd, ObjectProps};
use aurora_net::inventory::{InvFolder, InvItem};
use aurora_net::{NetEvent, ParcelInfo};
use folderstorm_mcp_bridge::protocol::building::{
    MATERIAL, NEXT_OWNER_SET, OBJECT_GET, OBJECT_INSPECT, OBJECT_NEXT_OWNER, PERMISSIONS_GET, PROPERTY_CATALOGUE, REZ_INVENTORY,
    REZ_PRIMITIVE, SURFACE, TRANSFORM,
};
use folderstorm_mcp_bridge::protocol::objects::{REZ_IDENTIFY, STATUS};
use folderstorm_mcp_bridge::server::Pending;
use folderstorm_mcp_bridge::{Class, ErrorCode, Level, Permissions, Preset, ToolError};
use glam::Vec3;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The plaza's cut box (local id 118): the agent's in the demo.
const BOX_LOCAL: u32 = 118;
const OBJECT: Uuid = Uuid::from_u128(8100);
const NOTECARD: Uuid = Uuid::from_u128(8103);
const TEXTURE: Uuid = Uuid::from_u128(8104);
const SKY: Uuid = Uuid::from_u128(8107);
const MATERIAL_ITEM: Uuid = Uuid::from_u128(8108);
const NO_COPY: Uuid = Uuid::from_u128(8109);
const NO_TRANSFER: Uuid = Uuid::from_u128(8110);
const STRANGER: Uuid = Uuid::from_u128(0x5747);
const IDLE: Bake = Bake {
    outfit_change_pending: false,
    cof_version: 3,
    appearance_cof_version: 3,
    server_bakes: true,
};

fn prim_id(local: u32) -> Uuid {
    Uuid::from_u128(0xA0E0_0000_0000_0000_0000_0000_0000_0000 | local as u128)
}

fn the_box() -> Uuid {
    prim_id(BOX_LOCAL)
}

/// The demo region and its prims, the demo inventory, the avatar next to
/// the cut box, on a parcel of the agent's covering the region.
pub(super) fn plaza() -> World {
    let mut world = World::new(Arc::new(crate::scene::avatar::AvatarLibrary::load()));
    world.agent_id = DEMO_AGENT;
    for ev in crate::demo::events() {
        if matches!(
            ev,
            NetEvent::MainRegionChanged { .. } | NetEvent::RegionHandshake(_) | NetEvent::ObjectUpdates { .. }
        ) {
            let _ = world.apply(ev);
        }
    }
    let root = Uuid::from_u128(80);
    world.inventory.root = root;
    world.inventory.owner = DEMO_AGENT;
    world.inventory.folders.insert(
        root,
        Folder {
            info: InvFolder {
                id: root,
                name: "My Inventory".into(),
                type_default: 8,
                ..Default::default()
            },
            children: vec![],
            items: vec![],
            state: FetchState::Fetched,
            library: false,
        },
    );
    crate::world::inventory::demo::seed(&mut world.inventory, DEMO_AGENT);
    world.agent.position = position(&world) + Vec3::new(2.0, 0.0, 0.0);
    world.parcel = Some(Arc::new(ParcelInfo {
        local_id: 1,
        owner_id: DEMO_AGENT,
        bitmap: vec![0xFF; 512],
        ..Default::default()
    }));
    world
}

fn index(world: &World) -> usize {
    world.objects.index_of_uuid(&the_box()).expect("the prim")
}

fn position(world: &World) -> Vec3 {
    world.objects.get(index(world)).map(|o| o.position).expect("placed")
}

fn object_mut(world: &mut World) -> &mut crate::world::objects::Object {
    let idx = index(world);
    world.objects.get_mut(idx).expect("the prim")
}

pub(super) fn ctx(world: &World) -> Ctx<'_> {
    Ctx {
        legacy_textures: None,
        inv: &world.inventory,
        session: Session::Demo,
        worn: HashSet::new(),
        attachment_points: HashMap::new(),
        inventory_locked: world.rlva.has("showinv"),
        protected: HashSet::new(),
        outfit_points: HashMap::new(),
        stage: Default::default(),
        viewer_session: None,
        identity: Default::default(),
        nav: Default::default(),
        content: Default::default(),
        objects: Scene {
            world: Some(world),
            props: &[],
        },
        avatar: Default::default(),
    }
}

fn allow_all() -> Permissions {
    let mut p = Permissions::default();
    for class in Class::ALL {
        p.set(class, Level::Allow);
    }
    p
}

fn desk_with(permissions: Permissions) -> Desk {
    let mut desk = Desk::default();
    desk.set_permissions(permissions);
    desk
}

fn call(tool: &str, args: Value) -> (Pending, Receiver<Result<Value, ToolError>>) {
    Pending::detached(tool, args, false, Some("Claude Code"))
}

fn answered(answer: &Receiver<Result<Value, ToolError>>) -> Result<Value, ToolError> {
    answer.try_recv().expect("answered")
}

fn code(result: Result<Value, ToolError>) -> ErrorCode {
    result.expect_err("refused").code
}

/// The server answers the owner the tools asked for (`owner` for every
/// object), then the desk moves on.
fn serve(desk: &mut Desk, world: &World, owner: Uuid, now: Instant) {
    for want in desk.objects().wanted() {
        if let Want::Properties { object, .. } = want {
            let event = NetEvent::ObjectProperties(vec![ObjectProps {
                object_id: object,
                owner_id: owner,
                name: "Cut box".into(),
                ..Default::default()
            }]);
            desk.objects().observe(&event, now);
        }
    }
    desk.tick_reads(world, now);
}

/// Read the box through the desk, the server saying who owns it.
fn read(desk: &mut Desk, world: &World, now: Instant) -> Result<Value, ToolError> {
    let (c, answer) = call(OBJECT_GET, json!({"object_id": the_box().to_string()}));
    desk.take(c, &ctx(world), now);
    serve(desk, world, DEMO_AGENT, now);
    answered(&answer)
}

fn revision(desk: &mut Desk, world: &World, now: Instant) -> String {
    read(desk, world, now).expect("read")["revision"]
        .as_str()
        .expect("revision")
        .to_owned()
}

/// What a change answers when planned now (refusals and plans, nothing
/// run).
fn plan(desk: &mut Desk, world: &World, tool: &str, args: Value, now: Instant) -> Result<Value, ToolError> {
    let (c, answer) = call(tool, args);
    desk.take(c, &ctx(world), now);
    match answer.try_recv() {
        Ok(result) => result,
        Err(_) => Ok(json!({"waiting": true})),
    }
}

/// The change the desk lets run now, planned again as just before the
/// send, and sent; the planned work comes back (a send or an inventory
/// change).
fn run(desk: &mut Desk, world: &World, now: Instant) -> Option<Work> {
    let call = desk.tick(&IDLE, now).into_iter().next()?;
    let login = desk.login();
    let call = desk.recheck(call, login, None, &ctx(world), now)?;
    let planned = match desk.building_plan(&call, &ctx(world), now) {
        Ok(planned) => planned,
        Err(e) => {
            call.answer(Err(e));
            return None;
        }
    };
    match &planned.work {
        Work::Build(send) => desk.build_sending(call, send, planned.reply.clone(), world, now),
        Work::Inventory(_) => call.answer(Ok(planned.reply.clone())),
        other => panic!("not a building change: {other:?}"),
    }
    Some(planned.work)
}

fn sent(work: Option<Work>) -> Send {
    match work {
        Some(Work::Build(send)) => *send,
        other => panic!("not sent: {other:?}"),
    }
}

/// The simulator's echo of a transform (an object update).
fn echo(world: &mut World, command: &BuildCmd) {
    if let BuildCmd::Transform { updates, .. } = command {
        let o = object_mut(world);
        for u in updates {
            if let Some(p) = u.position {
                o.position = p;
            }
            if let Some(r) = u.rotation {
                o.rotation = r;
            }
            if let Some(s) = u.scale {
                o.scale = s;
            }
        }
    }
}

fn no_asset_ids(value: &Value, world: &World) {
    let text = value.to_string();
    for item in world.inventory.items.values() {
        if !item.asset_id.is_nil() {
            assert!(!text.contains(&item.asset_id.to_string()), "an asset id leaked: {text}");
        }
    }
    if let Some(te) = world.objects.get(index(world)).and_then(|o| o.te.clone()) {
        for f in &te.faces {
            assert!(!text.contains(&f.texture.to_string()), "a texture id leaked: {text}");
        }
    }
}

#[test]
fn a_read_asks_the_owner_then_answers_the_object_with_a_revision() {
    let world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let (c, answer) = call(OBJECT_GET, json!({"object_id": the_box().to_string()}));
    desk.take(c, &ctx(&world), now);
    // the owner is not known yet: the properties are asked for
    assert!(answer.try_recv().is_err());
    serve(&mut desk, &world, DEMO_AGENT, now);
    let read = answered(&answer).expect("read");
    assert_eq!(read["object_id"], json!(the_box()));
    assert!(read["revision"].as_str().is_some_and(|r| r.starts_with("rev-")), "{read}");
    assert_eq!(read["revision_seconds"], 120);
    assert!(read["position"].as_array().is_some_and(|p| p.len() == 3));
    assert!(read["rotation"].as_array().is_some_and(|r| r.len() == 4));
    let faces = read["faces"].as_array().expect("faces");
    assert!(!faces.is_empty() && faces.len() <= 64);
    assert!(faces.iter().all(|f| f["texture"].is_string() && f["pbr_material"].is_boolean()));
    no_asset_ids(&read, &world);
    // a second read needs no question to the server
    let (c, answer) = call(OBJECT_GET, json!({"object_id": the_box().to_string()}));
    desk.take(c, &ctx(&world), now);
    assert!(answered(&answer).is_ok());
}

#[test]
fn build_reads_confirm_personal_ownership_and_require_effective_rights_for_others() {
    let now = Instant::now();
    // someone else's (or a group's, as the server's owner says)
    let world = plaza();
    let mut desk = desk_with(allow_all());
    let (c, answer) = call(OBJECT_GET, json!({"object_id": the_box().to_string()}));
    desk.take(c, &ctx(&world), now);
    serve(&mut desk, &world, STRANGER, now);
    assert_eq!(code(answered(&answer)), ErrorCode::NotAllowed);
    // An owned no-modify object remains readable and reports its denied Modify.
    let mut world = plaza();
    object_mut(&mut world).update_flags &= !crate::ui::context::flags::OBJECT_MODIFY;
    let mut desk = desk_with(allow_all());
    let owned = read(&mut desk, &world, now).expect("owned no-mod read");
    assert_eq!(owned["effective_rights"]["modify"], false);
    // an unknown object
    let world = plaza();
    let mut desk = desk_with(allow_all());
    let (c, answer) = call(OBJECT_GET, json!({"object_id": Uuid::from_u128(0xDEAD).to_string()}));
    desk.take(c, &ctx(&world), now);
    assert_eq!(code(answered(&answer)), ErrorCode::NotFound);
    // RLVa @edit
    let mut world = plaza();
    world.rlva.configure(true);
    world.rlva_console_input("@edit=n");
    let mut desk = desk_with(allow_all());
    assert_eq!(code(read(&mut desk, &world, now)), ErrorCode::NotAllowed);
    // the server never says: a timeout
    let world = plaza();
    let mut desk = desk_with(allow_all());
    let (c, answer) = call(OBJECT_GET, json!({"object_id": the_box().to_string()}));
    desk.take(c, &ctx(&world), now);
    desk.objects().wanted();
    desk.tick_reads(&world, now + Duration::from_secs(21));
    assert_eq!(code(answered(&answer)), ErrorCode::Timeout);
}

#[test]
fn a_transform_is_confirmed_by_the_object_update() {
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let rev = revision(&mut desk, &world, now);
    let to = position(&world) + Vec3::new(0.0, 0.0, 0.5);
    let (c, answer) = call(
        TRANSFORM,
        json!({"object_id": the_box().to_string(), "revision": rev, "position": [to.x, to.y, to.z], "client_request_id": "t-1"}),
    );
    desk.take(c, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    let BuildCmd::Transform { updates, .. } = &send.command else {
        panic!("a MultipleObjectUpdate")
    };
    assert_eq!(updates.len(), 1);
    assert!(updates[0].linked && updates[0].position == Some(to) && updates[0].scale.is_none());
    desk.tick_reads(&world, now);
    assert!(answer.try_recv().is_err(), "waits for the update");
    echo(&mut world, &send.command);
    desk.tick_reads(&world, now + Duration::from_secs(1));
    let reply = answered(&answer).expect("done");
    assert_eq!(reply["done"], true, "{reply}");
    assert_eq!(reply["state"], "done", "{reply}");
    // the old revision is stale now (the assistant changed the object)
    let (c, answer) = call(
        TRANSFORM,
        json!({"object_id": the_box().to_string(), "revision": rev, "position": [to.x, to.y, to.z + 0.5], "client_request_id": "t-2"}),
    );
    desk.take(c, &ctx(&world), now);
    assert_eq!(code(answered(&answer)), ErrorCode::Stale);
}

#[test]
fn a_transform_without_an_update_ends_unconfirmed_then_settles_late() {
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let rev = revision(&mut desk, &world, now);
    let (c, answer) = call(
        TRANSFORM,
        json!({"object_id": the_box().to_string(), "revision": rev, "rotation": [0.0, 0.0, 0.6, 0.8], "client_request_id": "t-3"}),
    );
    desk.take(c, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    desk.tick_reads(&world, now + Duration::from_secs(31));
    let reply = answered(&answer).expect("answered");
    assert_eq!(
        (reply["done"].as_bool(), reply["unconfirmed"].as_bool()),
        (Some(false), Some(true)),
        "{reply}"
    );
    assert_eq!(reply["state"], "unconfirmed");
    let operation = reply["operation_id"].as_str().expect("operation").to_owned();
    echo(&mut world, &send.command);
    desk.tick_reads(&world, now + Duration::from_secs(40));
    let state = desk.ledger().with(|s| s.find(None, &operation).map(|r| r.state));
    assert_eq!(state, Some(folderstorm_mcp_bridge::receipts::State::Done));
}

#[test]
fn transforms_are_checked_against_the_object_and_the_limits() {
    let now = Instant::now();
    let world = plaza();
    let mut desk = desk_with(allow_all());
    let rev = revision(&mut desk, &world, now);
    let p = position(&world);
    let at = |args: Value| {
        let mut a = json!({"object_id": the_box().to_string(), "revision": rev, "client_request_id": Uuid::new_v4().to_string()});
        for (k, v) in args.as_object().expect("map") {
            a[k] = v.clone();
        }
        a
    };
    for (args, expected) in [
        (json!({}), ErrorCode::InvalidArguments),
        (json!({"rotation": [0.0, 0.0, 0.5, 0.5]}), ErrorCode::InvalidArguments),
        (json!({"position": [p.x, p.y]}), ErrorCode::InvalidArguments),
        (json!({"position": [p.x + 80.0, p.y, p.z]}), ErrorCode::NotAllowed),
        (json!({"position": [-1.0, p.y, p.z]}), ErrorCode::NotAllowed),
        (json!({"position": [p.x, p.y, 5000.0]}), ErrorCode::NotAllowed),
        (json!({"scale": [0.0001, 1.0, 1.0]}), ErrorCode::NotAllowed),
        (json!({"scale": [65.0, 1.0, 1.0]}), ErrorCode::NotAllowed),
        (json!({"position": [p.x, p.y, p.z], "extra": 1}), ErrorCode::InvalidArguments),
    ] {
        assert_eq!(code(plan(&mut desk, &world, TRANSFORM, at(args.clone()), now)), expected, "{args}");
    }
    // a revision of another login or unknown, and an expired one
    let unknown =
        json!({"object_id": the_box().to_string(), "revision": "rev-nope", "position": [p.x, p.y, p.z + 0.1], "client_request_id": "x-1"});
    assert_eq!(code(plan(&mut desk, &world, TRANSFORM, unknown, now)), ErrorCode::NotFound);
    let late = at(json!({"position": [p.x, p.y, p.z + 0.1]}));
    assert_eq!(
        code(plan(&mut desk, &world, TRANSFORM, late, now + Duration::from_secs(121))),
        ErrorCode::Stale
    );
    // the object changed since the read
    let mut moved = plaza();
    let mut desk = desk_with(allow_all());
    let rev = revision(&mut desk, &moved, now);
    object_mut(&mut moved).position.x += 1.0;
    let args = json!({"object_id": the_box().to_string(), "revision": rev, "position": [p.x, p.y, p.z + 0.1], "client_request_id": "x-2"});
    assert_eq!(code(plan(&mut desk, &moved, TRANSFORM, args, now)), ErrorCode::Stale);
    // physical, or not movable: refused
    for change in [building_flags::PHYSICAL, building_flags::NO_MOVE] {
        let mut world = plaza();
        let mut desk = desk_with(allow_all());
        let rev = revision(&mut desk, &world, now);
        match change {
            building_flags::PHYSICAL => object_mut(&mut world).update_flags |= crate::build::edits::FLAGS_USE_PHYSICS,
            _ => object_mut(&mut world).update_flags &= !crate::ui::context::flags::OBJECT_MOVE,
        }
        let args =
            json!({"object_id": the_box().to_string(), "revision": rev, "position": [p.x, p.y, p.z + 0.1], "client_request_id": "x-3"});
        assert_eq!(code(plan(&mut desk, &world, TRANSFORM, args, now)), ErrorCode::NotAllowed);
    }
}

mod building_flags {
    pub const PHYSICAL: u8 = 0;
    pub const NO_MOVE: u8 = 1;
}

#[test]
fn a_surface_change_sends_the_whole_entry_and_needs_a_full_permission_texture() {
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let rev = revision(&mut desk, &world, now);
    let args = |item: Uuid, id: &str| {
        json!({
            "object_id": the_box().to_string(),
            "revision": rev,
            "face": 0,
            "color": [1.0, 0.0, 0.0, 1.0],
            "glow": 0.2,
            "texture_item": item.to_string(),
            "client_request_id": id,
        })
    };
    // a texture without full rights, a non-texture, a link to nowhere
    if let Some(it) = world.inventory.items.get_mut(&TEXTURE) {
        it.owner_mask &= !actions::TRANSFER;
    }
    assert_eq!(
        code(plan(&mut desk, &world, SURFACE, args(TEXTURE, "s-0"), now)),
        ErrorCode::NotAllowed
    );
    if let Some(it) = world.inventory.items.get_mut(&TEXTURE) {
        it.owner_mask |= actions::TRANSFER;
    }
    assert_eq!(
        code(plan(&mut desk, &world, SURFACE, args(NOTECARD, "s-1"), now)),
        ErrorCode::NotAllowed
    );
    assert_eq!(
        code(plan(&mut desk, &world, SURFACE, args(Uuid::from_u128(1), "s-2"), now)),
        ErrorCode::NotFound
    );
    let (c, answer) = call(SURFACE, args(TEXTURE, "s-3"));
    desk.take(c, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    let BuildCmd::SetTextures { texture_entry, .. } = &send.command else {
        panic!("an ObjectImage")
    };
    let faces = read(&mut desk, &world, now).expect("read")["face_count"].as_u64().expect("count") as usize;
    assert!((1..=9).contains(&faces), "a box's faces, not the entry's 45: {faces}");
    let mut te = aurora_prim::te::parse_texture_entry(texture_entry).expect("an entry");
    te.faces.truncate(faces);
    let asset = world.inventory.items[&TEXTURE].asset_id;
    assert_eq!(te.faces[0].texture, asset);
    assert!((te.faces[0].color[0] - 1.0).abs() < 0.01 && te.faces[0].color[1] < 0.01);
    // the echo: the object's entry shows it
    object_mut(&mut world).te = Some(Arc::new(te));
    desk.tick_reads(&world, now + Duration::from_secs(1));
    let reply = answered(&answer).expect("done");
    assert_eq!(reply["done"], true, "{reply}");
    no_asset_ids(&reply, &world);
}

#[test]
fn a_pbr_face_is_left_to_the_material_tool_which_needs_a_full_permission_material() {
    let mut world = plaza();
    object_mut(&mut world).extra.render_materials = vec![(0, Uuid::from_u128(0x3A7))];
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let rev = revision(&mut desk, &world, now);
    let surface = json!({"object_id": the_box().to_string(), "revision": rev, "face": 0, "glow": 0.5, "client_request_id": "m-0"});
    assert_eq!(code(plan(&mut desk, &world, SURFACE, surface, now)), ErrorCode::NotAllowed);
    let material = |item: Uuid, id: &str| json!({"object_id": the_box().to_string(), "revision": rev, "face": 0, "material_item": item.to_string(), "client_request_id": id});
    assert_eq!(
        code(plan(&mut desk, &world, MATERIAL, material(TEXTURE, "m-1"), now)),
        ErrorCode::NotAllowed
    );
    let faces = json!({"object_id": the_box().to_string(), "revision": rev, "face": 63, "material_item": MATERIAL_ITEM.to_string(), "client_request_id": "m-2"});
    assert_eq!(code(plan(&mut desk, &world, MATERIAL, faces, now)), ErrorCode::InvalidArguments);
    let (c, answer) = call(MATERIAL, material(MATERIAL_ITEM, "m-3"));
    desk.take(c, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    let BuildCmd::Cap { cap, body, tag, .. } = &send.command else {
        panic!("a ModifyMaterialParams post")
    };
    assert_eq!(cap, "ModifyMaterialParams");
    assert!(*tag >= 1 << 62, "far from the build tool's tags");
    let asset = world.inventory.items[&MATERIAL_ITEM].asset_id;
    assert_eq!(body.as_array()[0]["asset_id"].as_uuid(), asset);
    assert_eq!(body.as_array()[0]["gltf_json"].to_string_value(), "");
    object_mut(&mut world).extra.render_materials = vec![(0, asset)];
    desk.tick_reads(&world, now + Duration::from_secs(1));
    let reply = answered(&answer).expect("done");
    assert_eq!(reply["done"], true, "{reply}");
    no_asset_ids(&reply, &world);
}

#[test]
fn a_rez_never_guesses_the_object_and_its_receipt_can_be_identified() {
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let at = world.agent.position + Vec3::new(2.0, 0.0, 0.0);
    let (c, answer) = call(
        REZ_PRIMITIVE,
        json!({"shape": "cube", "position": [at.x, at.y, at.z], "rotation": [0.0, 0.0, 0.0, 1.0], "scale": [0.5, 0.5, 0.5], "client_request_id": "r-1"}),
    );
    desk.take(c, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    let BuildCmd::Add(prim) = &send.command else {
        panic!("an ObjectAdd")
    };
    assert!(prim.bypass_raycast && prim.ray_end == at - Vec3::Z * 0.25 && prim.add_flags == 0);
    assert!(answer.try_recv().is_err(), "waits for candidates");
    // the demo simulator makes the object
    let mut sim = crate::build::demo_sim::DemoSim::default();
    for ev in sim.reply(&world, &send.command) {
        let _ = world.apply(ev);
    }
    desk.tick_reads(&world, now + Duration::from_secs(1));
    let reply = answered(&answer).expect("answered");
    assert_eq!(reply["object_id_confirmed"], false, "{reply}");
    assert_eq!(reply["state"], "unconfirmed", "{reply}");
    let candidates = reply["candidates"].as_array().expect("candidates").clone();
    assert_eq!(candidates.len(), 1, "{reply}");
    let operation = reply["operation_id"].as_str().expect("operation").to_owned();
    // object_operation_status reads the rez receipt
    let (c, status) = call(STATUS, json!({"operation_id": operation}));
    desk.take(c, &ctx(&world), now);
    assert!(answered(&status).is_ok());
    // object_rez_identify records the choice, once the viewer knows the
    // candidate's owner (a read of it asks the server, as for any object)
    let new = candidates[0].as_str().and_then(|s| Uuid::parse_str(s).ok()).expect("id");
    let (c, ident) = call(
        REZ_IDENTIFY,
        json!({"operation_id": operation, "object_id": new.to_string(), "client_request_id": "r-2"}),
    );
    desk.take(c, &ctx(&world), now);
    assert_eq!(code(answered(&ident)), ErrorCode::NotReady);
    let (c, answer) = call(OBJECT_GET, json!({"object_id": new.to_string()}));
    desk.take(c, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    assert!(answered(&answer).is_ok());
    let (c, ident) = call(
        REZ_IDENTIFY,
        json!({"operation_id": operation, "object_id": new.to_string(), "client_request_id": "r-3"}),
    );
    desk.take(c, &ctx(&world), now);
    let allowed = desk.tick(&IDLE, now).into_iter().next().expect("allowed");
    let planned = desk.objects().plan(&allowed, &ctx(&world), now, true).expect("planned");
    desk.objects().associate(allowed, planned.reply);
    let identified = answered(&ident).expect("identified");
    assert_eq!(identified["association"], "chosen", "{identified}");
    assert_eq!(identified["object_id_confirmed"], false);
    // an object that was there before the rez is never chosen
    let (c, ident) = call(
        REZ_IDENTIFY,
        json!({"operation_id": operation, "object_id": the_box().to_string(), "client_request_id": "r-4"}),
    );
    desk.take(c, &ctx(&world), now);
    let refused = match answer_or_run(&mut desk, &world, &ident, now) {
        Err(e) => e.code,
        Ok(v) => panic!("chosen: {v}"),
    };
    assert_eq!(refused, ErrorCode::NotAllowed);
}

/// The call's answer now, or once the desk lets it run and plans it.
fn answer_or_run(desk: &mut Desk, world: &World, answer: &Receiver<Result<Value, ToolError>>, now: Instant) -> Result<Value, ToolError> {
    if let Ok(result) = answer.try_recv() {
        return result;
    }
    let allowed = desk.tick(&IDLE, now).into_iter().next().expect("allowed");
    match desk.objects().plan(&allowed, &ctx(world), now, true) {
        Ok(planned) => desk.objects().associate(allowed, planned.reply),
        Err(e) => allowed.answer(Err(e)),
    }
    answered(answer)
}

#[test]
fn rezzing_needs_buildable_land_of_the_parcel_and_no_rlv_rez() {
    let now = Instant::now();
    let rez = |world: &World, offset: Vec3| {
        let at = world.agent.position + offset;
        json!({"shape": "sphere", "position": [at.x, at.y, at.z], "rotation": [0.0, 0.0, 0.0, 1.0], "scale": [1.0, 1.0, 1.0], "client_request_id": Uuid::new_v4().to_string()})
    };
    // someone else's land, closed to building
    let mut world = plaza();
    world.parcel = Some(Arc::new(ParcelInfo {
        owner_id: STRANGER,
        bitmap: vec![0xFF; 512],
        ..Default::default()
    }));
    let mut desk = desk_with(allow_all());
    assert_eq!(
        code(plan(&mut desk, &world, REZ_PRIMITIVE, rez(&world, Vec3::X), now)),
        ErrorCode::NotAllowed
    );
    // another parcel than the one the agent stands on
    let mut world = plaza();
    let p = world.agent.position;
    let mut bitmap = vec![0u8; 512];
    let cell = (p.y as usize / 4) * 64 + p.x as usize / 4;
    bitmap[cell / 8] |= 1 << (cell % 8);
    world.parcel = Some(Arc::new(ParcelInfo {
        owner_id: DEMO_AGENT,
        bitmap,
        ..Default::default()
    }));
    let mut desk = desk_with(allow_all());
    assert_eq!(
        code(plan(&mut desk, &world, REZ_PRIMITIVE, rez(&world, Vec3::new(20.0, 0.0, 0.0)), now)),
        ErrorCode::NotAllowed
    );
    // the parcel unknown
    let mut world = plaza();
    world.parcel = None;
    let mut desk = desk_with(allow_all());
    assert_eq!(
        code(plan(&mut desk, &world, REZ_PRIMITIVE, rez(&world, Vec3::X), now)),
        ErrorCode::NotReady
    );
    // RLVa @rez
    let mut world = plaza();
    world.rlva.configure(true);
    world.rlva_console_input("@rez=n");
    let mut desk = desk_with(allow_all());
    assert_eq!(
        code(plan(&mut desk, &world, REZ_PRIMITIVE, rez(&world, Vec3::X), now)),
        ErrorCode::NotAllowed
    );
    // an unknown shape
    let world = plaza();
    let mut desk = desk_with(allow_all());
    let mut args = rez(&world, Vec3::X);
    args["shape"] = json!("torus");
    assert_eq!(code(plan(&mut desk, &world, REZ_PRIMITIVE, args, now)), ErrorCode::InvalidArguments);
    // the client_request_id is required
    let mut args = rez(&world, Vec3::X);
    args.as_object_mut().map(|a| a.remove("client_request_id"));
    assert_eq!(code(plan(&mut desk, &world, REZ_PRIMITIVE, args, now)), ErrorCode::InvalidArguments);
}

#[test]
fn a_rez_from_the_inventory_needs_a_copyable_object_and_keeps_the_item() {
    let world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let at = world.agent.position + Vec3::new(1.0, 1.0, 0.0);
    let rez =
        |item: Uuid| json!({"item_id": item.to_string(), "position": [at.x, at.y, at.z], "client_request_id": Uuid::new_v4().to_string()});
    assert_eq!(
        code(plan(&mut desk, &world, REZ_INVENTORY, rez(NO_COPY), now)),
        ErrorCode::NotAllowed
    );
    assert_eq!(
        code(plan(&mut desk, &world, REZ_INVENTORY, rez(NOTECARD), now)),
        ErrorCode::NotAllowed
    );
    let (c, answer) = call(REZ_INVENTORY, rez(OBJECT));
    desk.take(c, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    let BuildCmd::RezInventory(r) = &send.command else {
        panic!("a RezObject")
    };
    assert!(!r.remove && !r.selected && r.target.is_nil() && r.from_task.is_nil());
    assert_eq!(r.item.id, OBJECT);
    assert_eq!(r.ray_end, at);
    desk.tick_reads(&world, now + building::REZ_WAIT + Duration::from_secs(1));
    let reply = answered(&answer).expect("answered");
    assert_eq!(reply["candidates"], json!([]), "{reply}");
    assert_eq!(reply["object_id_confirmed"], false);
}

#[test]
fn a_calling_card_permission_read_hides_the_resident() {
    let mut world = plaza();
    let card = Uuid::from_u128(99_800);
    let parent = world.inventory.items[&NOTECARD].parent;
    let friend = "Example Resident";
    world.inventory.add_items(vec![InvItem {
        id: card,
        parent,
        name: friend.into(),
        desc: "private note".into(),
        asset_type: super::tools::AT_CALLING_CARD,
        inv_type: 2,
        creator: STRANGER,
        owner: DEMO_AGENT,
        owner_mask: actions::FULL,
        ..Default::default()
    }]);

    let mut desk = desk_with(allow_all());
    let (c, answer) = call(PERMISSIONS_GET, json!({"item_id": card.to_string()}));
    desk.take(c, &ctx(&world), Instant::now());
    let read = answered(&answer).expect("read");
    assert_eq!(read["name"], "Calling card");
    assert_eq!(read["type"], "calling_card");
    assert_eq!(read["owner"], json!({"copy": true, "modify": true, "transfer": true}));
    assert_eq!(read["next_owner_editable"], false);
    let text = read.to_string();
    assert!(!text.contains(friend));
    assert!(!text.contains("private note"));
    assert!(!text.contains(&STRANGER.to_string()));
}

#[test]
fn permissions_are_read_with_a_revision_and_no_asset_id() {
    let world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let (c, answer) = call(PERMISSIONS_GET, json!({"item_id": NOTECARD.to_string()}));
    desk.take(c, &ctx(&world), now);
    let read = answered(&answer).expect("read");
    assert_eq!(read["next_owner"], json!({"copy": true, "modify": true, "transfer": true}));
    assert_eq!(read["next_owner_editable"], true);
    assert!(read["revision"].as_str().is_some_and(|r| r.starts_with("perm-")));
    no_asset_ids(&read, &world);
    // An inventory object uses the Properties patch, including its rez flag.
    let (c, answer) = call(PERMISSIONS_GET, json!({"item_id": OBJECT.to_string()}));
    desk.take(c, &ctx(&world), now);
    let read = answered(&answer).expect("read");
    assert_eq!(read["next_owner_editable"], true);
    let result = next_owner(&mut desk, &world, OBJECT, (true, true, false), "object-rights", now);
    let Some(Work::Inventory(change)) = run(&mut desk, &world, now) else {
        panic!("object patch")
    };
    assert!(answered(&result).expect("changed")["changed"] == true);
    let body = format!("{:?}", change.operations);
    assert!(
        body.contains("flags")
            && body.contains(&(world.inventory.items[&OBJECT].flags | crate::folderstorm::rez_overrides::SLAM_PERM).to_string()),
        "{body}"
    );
    // not transferable by you: the window does not change it
    let (c, answer) = call(PERMISSIONS_GET, json!({"item_id": NO_TRANSFER.to_string()}));
    desk.take(c, &ctx(&world), now);
    assert_eq!(answered(&answer).expect("read")["next_owner_editable"], false);
}

#[test]
fn link_edit_child_and_unlink_through_the_demo_simulator() {
    use folderstorm_mcp_bridge::protocol::building::EDIT;
    let mut world = plaza();
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let now = Instant::now();
    let mut desk = desk_with(allow_all());
    let object = the_box();
    let child = world
        .objects
        .slots
        .iter()
        .flatten()
        .find(|o| {
            o.full_id != object
                && o.parent_id == 0
                && o.pcode == aurora_prim::params::LL_PCODE_VOLUME
                && o.update_flags == world.objects.get(index(&world)).expect("box").update_flags
                && world.objects.children_of(&o.key).is_empty()
        })
        .expect("another standalone prim")
        .full_id;
    let get = |desk: &mut Desk, world: &World, id: Uuid| {
        let (get, read) = call(OBJECT_GET, json!({"object_id":id,"permissions":true}));
        desk.take(get, &ctx(world), now);
        serve(desk, world, DEMO_AGENT, now);
        answered(&read).expect("permission read")
    };
    let mut edit = |desk: &mut Desk, world: &mut World, tool: &str, args: Value| {
        let (change, answer) = call(tool, args);
        desk.take(change, &ctx(world), now);
        let command = sent(run(desk, world, now)).command;
        for ev in sim.reply(world, &command) {
            let _ = world.apply(ev);
        }
        desk.tick_reads(world, now);
        assert_eq!(answered(&answer).expect("edit")["done"], true);
        command
    };
    let root_rev = get(&mut desk, &world, object);
    let child_rev = get(&mut desk, &world, child);
    edit(
        &mut desk,
        &mut world,
        EDIT,
        json!({"action":"link","object_id":object,"revision":root_rev["revision"],
        "children":[{"object_id":child,"revision":child_rev["revision"]}],"client_request_id":"link"}),
    );
    let linked = get(&mut desk, &world, child);
    assert_eq!(linked["root_id"], json!(object));
    let command = edit(
        &mut desk,
        &mut world,
        TRANSFORM,
        json!({"object_id":child,"revision":linked["revision"],"position":[0.25,0.0,0.0],"client_request_id":"child"}),
    );
    assert!(matches!(&command,BuildCmd::Transform{updates,..} if !updates[0].linked && updates[0].position==Some(Vec3::X*0.25)));
    let updated = get(&mut desk, &world, child);
    edit(
        &mut desk,
        &mut world,
        EDIT,
        json!({"action":"unlink","object_id":child,"revision":updated["revision"],"client_request_id":"unlink"}),
    );
    assert_eq!(get(&mut desk, &world, child)["root_id"], json!(child));
}

fn demo_roots(world: &mut World, count: u32) -> Vec<Uuid> {
    let sample = world.objects.get(index(world)).expect("demo prim");
    let handle = sample.key.region;
    let mut ids = vec![sample.full_id];
    let objects = (1..count)
        .map(|n| {
            let mut o = crate::build::replace::demo_update(sample);
            o.local_id = 1_700_000 + n;
            o.full_id = prim_id(o.local_id);
            o.owner_id = DEMO_AGENT;
            o.position += Vec3::new((n % 16) as f32 * 0.38, (n / 16) as f32 * 0.38, 0.0);
            o.rotation = glam::Quat::from_rotation_z(n as f32 * 0.3);
            ids.push(o.full_id);
            o
        })
        .collect();
    let _ = world.apply(NetEvent::ObjectUpdates { handle, objects });
    ids
}

fn link_read(desk: &mut Desk, world: &World, id: Uuid, now: Instant) -> Value {
    let (get, read) = call(OBJECT_GET, json!({"object_id":id,"permissions":true}));
    desk.take(get, &ctx(world), now);
    serve(desk, world, DEMO_AGENT, now);
    let v = answered(&read).expect("permission read");
    json!({"object_id":id,"revision":v["revision"]})
}

fn link_request(desk: &mut Desk, world: &World, ids: &[Uuid], key: &str, now: Instant) -> Value {
    let mut args = link_read(desk, world, ids[0], now);
    args["client_request_id"] = json!(key);
    if ids.len() > 1 {
        args["children"] = Value::Array(ids[1..].iter().map(|id| link_read(desk, world, *id, now)).collect());
    }
    args
}

#[test]
fn named_link_and_unlink_preserve_transforms_and_unselected_children() {
    use folderstorm_mcp_bridge::protocol::building::{LINK, UNLINK};
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let now = Instant::now();
    let ids = demo_roots(&mut world, 6);
    let transform = |world: &World, id: &Uuid| {
        let idx = world.objects.index_of_uuid(id).expect("loaded");
        crate::build::replace::region_transform(world, idx).expect("region transform")
    };
    let initial: Vec<_> = ids.iter().map(|id| transform(&world, id)).collect();
    let mut apply = |tool: &str, selection: &[Uuid], key: &str, all: bool| {
        let mut args = link_request(&mut desk, &world, selection, key, now);
        if all {
            args["all"] = json!(true);
        }
        let (change, answer) = call(tool, args);
        desk.take(change, &ctx(&world), now);
        let Some(work) = run(&mut desk, &world, now) else {
            panic!("request failed: {:?}", answer.try_recv());
        };
        let cmd = sent(Some(work)).command;
        desk.tick_reads(&world, now);
        assert!(answer.try_recv().is_err(), "no success before a scene update");
        for ev in sim.reply(&world, &cmd) {
            let _ = world.apply(ev);
        }
        desk.tick_reads(&world, now);
        let reply = answered(&answer).expect("change");
        assert_eq!(reply["done"], true);
        for (i, id) in ids.iter().enumerate() {
            let (p, r) = transform(&world, id);
            assert!(
                p.distance(initial[i].0) < 0.001 && r.dot(initial[i].1).abs() > 0.9999,
                "changed pose of prim {i}"
            );
        }
        (cmd, reply)
    };
    apply(LINK, &ids[..2], "first-pair", false);
    apply(LINK, &ids[2..5], "second-group", false);
    let (cmd, merged) = apply(LINK, &[ids[0], ids[2], ids[5]], "merge-sets", false);
    assert!(matches!(cmd,BuildCmd::Link{local_ids,..} if local_ids==vec![BOX_LOCAL,1_700_002,1_700_005]));
    assert_eq!(merged["prim_ids"].as_array().expect("family").len(), 6);
    let (cmd, partial) = apply(UNLINK, &[ids[0], ids[1], ids[3]], "separate-two", false);
    assert!(matches!(cmd,BuildCmd::Delink{local_ids,..} if local_ids.len()==2 && !local_ids.contains(&BOX_LOCAL)));
    assert_eq!(partial["detached_ids"].as_array().expect("detached").len(), 2);
    assert!(partial["prim_ids"].as_array().expect("preserved").contains(&json!(ids[2])));
    let (_, one) = apply(UNLINK, &ids[4..5], "separate-one", false);
    assert_eq!(one["detached_ids"], json!([ids[4]]));
    let (_, again) = apply(LINK, &[ids[0], ids[4]], "append-one", false);
    assert_eq!(again["prim_ids"].as_array().expect("children").len(), 4);
    let (_, all) = apply(UNLINK, &ids[..1], "unlink-all", true);
    assert_eq!(all["prim_ids"], json!([ids[0]]));
    for id in ids {
        assert_eq!(
            world
                .objects
                .get(world.objects.index_of_uuid(&id).expect("present"))
                .expect("prim")
                .parent_id,
            0
        );
    }
}

#[test]
fn linkset_rejects_ambiguous_root_stale_member_and_non_member_at_send() {
    use folderstorm_mcp_bridge::protocol::building::{LINK, UNLINK};
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let ids = demo_roots(&mut world, 4);
    for (i, bad) in [
        json!({"all":false}),
        json!({"all":true,"children":[]}),
        json!({"children":[]}),
        json!({"action":"delete"}),
        json!({}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut args = link_request(&mut desk, &world, &ids[..1], &format!("bad-{i}"), now);
        args.as_object_mut()
            .expect("request")
            .extend(bad.as_object().expect("fields").clone());
        assert!(plan(&mut desk, &world, UNLINK, args, now).is_err());
    }
    let dup = link_request(&mut desk, &world, &[ids[0], ids[1], ids[1]], "duplicate", now);
    assert!(plan(&mut desk, &world, LINK, dup, now).is_err());
    let selection = link_request(&mut desk, &world, &ids[..3], "changed", now);
    let (change, answer) = call(LINK, selection);
    desk.take(change, &ctx(&world), now);
    let child = world.objects.index_of_uuid(&ids[2]).expect("child");
    world.objects.get_mut(child).expect("child").position.z += 0.1;
    assert!(run(&mut desk, &world, now).is_none());
    assert_eq!(code(answered(&answer)), ErrorCode::Stale);
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let selection = link_request(&mut desk, &world, &ids[..3], "group", now);
    let (change, answer) = call(LINK, selection);
    desk.take(change, &ctx(&world), now);
    let cmd = sent(run(&mut desk, &world, now)).command;
    let mut intermediate = link_request(&mut desk, &world, &ids[1..2], "no-racing-return", now);
    intermediate["action"] = json!("return");
    assert_eq!(
        code(plan(
            &mut desk,
            &world,
            folderstorm_mcp_bridge::protocol::building::EDIT,
            intermediate,
            now
        )),
        ErrorCode::Busy
    );
    for ev in sim.reply(&world, &cmd) {
        if let NetEvent::ObjectUpdates { handle, mut objects } = ev {
            let last = objects.pop().expect("last");
            let _ = world.apply(NetEvent::ObjectUpdates { handle, objects });
            desk.tick_reads(&world, now);
            assert!(answer.try_recv().is_err(), "partial scene update acknowledged");
            let _ = world.apply(NetEvent::ObjectUpdates {
                handle,
                objects: vec![last],
            });
        }
    }
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("linked")["done"], true);
    let outsider = link_request(&mut desk, &world, &[ids[0], ids[3]], "wrong-family", now);
    assert!(plan(&mut desk, &world, UNLINK, outsider, now).is_err());
    let mut all = link_request(&mut desk, &world, &ids[..1], "protected-member", now);
    all["all"] = json!(true);
    world.objects.get_mut(child).expect("child").update_flags &= !crate::ui::context::flags::OBJECT_MODIFY;
    assert_eq!(code(plan(&mut desk, &world, UNLINK, all, now)), ErrorCode::Stale);
    let mut fresh = link_request(&mut desk, &world, &ids[..1], "root-revoked", now);
    fresh["all"] = json!(true);
    let (change, answer) = call(UNLINK, fresh);
    desk.take(change, &ctx(&world), now);
    assert!(answer.try_recv().is_err(), "a child inherits the editable root's rights");
    object_mut(&mut world).update_flags &= !crate::ui::context::flags::OBJECT_MODIFY;
    assert!(run(&mut desk, &world, now).is_none());
    assert_eq!(code(answered(&answer)), ErrorCode::NotAllowed);
}

#[test]
fn link_revision_window_preserves_large_selection_after_earlier_reads() {
    use folderstorm_mcp_bridge::protocol::building::{LINK, LINK_MAX};
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let ids = demo_roots(&mut world, LINK_MAX as u32 + 1);
    let _ = link_read(&mut desk, &world, ids[LINK_MAX], now);
    let batch = link_request(&mut desk, &world, &ids[..LINK_MAX], "whole-selection", now);
    let (change, answer) = call(LINK, batch);
    desk.take(change, &ctx(&world), now);
    let Some(work) = run(&mut desk, &world, now) else {
        panic!("batch failed: {:?}", answer.try_recv());
    };
    assert!(matches!(sent(Some(work)).command,BuildCmd::Link{local_ids,..} if local_ids.len()==LINK_MAX));
}

#[test]
fn single_prim_edits_require_fresh_properties_and_valid_arguments() {
    use folderstorm_mcp_bridge::protocol::building::EDIT;
    let world = plaza();
    let now = Instant::now();
    let mut desk = desk_with(allow_all());
    let object = the_box();
    let old = revision(&mut desk, &world, now);
    assert!(
        plan(
            &mut desk,
            &world,
            EDIT,
            json!({"object_id":object,"revision":old,"action":"name","value":"Box","client_request_id":"old"}),
            now
        )
        .is_err()
    );
    let (get, read) = call(OBJECT_GET, json!({"object_id":object,"permissions":true}));
    desk.take(get, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    let read = answered(&read).expect("properties");
    assert_eq!(read["root_id"], json!(object));
    let rev = &read["revision"];
    for (i, args) in [
        json!({"action":"name","value":"bad|name"}),
        json!({"action":"description","value":"bad\nline"}),
        json!({"action":"unlink"}),
        json!({"action":"link","children":[{"object_id":object,"revision":rev}]}),
        json!({"action":"delete","value":"unexpected"}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut args = args;
        args["object_id"] = json!(object);
        args["revision"] = rev.clone();
        args["client_request_id"] = json!(format!("refuse-{i}"));
        assert!(plan(&mut desk, &world, EDIT, args, now).is_err());
    }
    let args = json!({"object_id":object,"revision":rev,"action":"name","value":"Relay","client_request_id":"name"});
    assert!(plan(&mut desk, &world, EDIT, args, now).is_ok());
    assert!(
        matches!(run(&mut desk,&world,now),Some(Work::Build(send)) if matches!(&send.command,BuildCmd::SetName{name,..} if name=="Relay"))
    );
}

#[test]
fn rezzed_permissions_require_fresh_masks_and_a_server_echo() {
    let world = plaza();
    let now = Instant::now();
    let mut desk = desk_with(allow_all());
    let object = the_box();
    let (get, read) = call(OBJECT_GET, json!({"object_id":object,"permissions":true}));
    desk.take(get, &ctx(&world), now);
    let echo = |desk: &mut Desk, mask| {
        assert!(
            desk.objects()
                .wanted()
                .iter()
                .any(|w| matches!(w, Want::Properties {object:id, ..} if *id == object))
        );
        desk.objects().observe(
            &NetEvent::ObjectProperties(vec![ObjectProps {
                object_id: object,
                owner_id: DEMO_AGENT,
                base_mask: actions::FULL,
                owner_mask: actions::FULL,
                next_owner_mask: mask,
                ..Default::default()
            }]),
            now,
        );
        desk.tick_reads(&world, now);
    };
    echo(&mut desk, actions::FULL);
    let perms = answered(&read).expect("permission read");
    assert_eq!(perms["next_owner"]["transfer"], true);
    let request = |id: &str, copy| json!({"object_id":object, "revision":perms["revision"],"copy":copy, "modify":false, "transfer":false, "client_request_id":id});
    assert_eq!(
        code(plan(&mut desk, &world, OBJECT_NEXT_OWNER, request("neither", false), now)),
        ErrorCode::NotAllowed
    );
    let (set, answer) = call(OBJECT_NEXT_OWNER, request("copy", true));
    desk.take(set, &ctx(&world), now);
    let command = sent(run(&mut desk, &world, now)).command;
    assert!(matches!(
        command,
        BuildCmd::SetNewObjectNextOwner {
            copy: true,
            modify: false,
            transfer: false,
            ..
        }
    ));
    assert!(answer.try_recv().is_err());
    echo(&mut desk, actions::COPY);
    assert_eq!(answered(&answer).expect("observed")["done"], true);
    assert_eq!(
        code(plan(&mut desk, &world, OBJECT_NEXT_OWNER, request("stale", true), now)),
        ErrorCode::Stale
    );
}

/// The next owner change of `item` to (copy, modify, transfer).
fn next_owner(
    desk: &mut Desk,
    world: &World,
    item: Uuid,
    rights: (bool, bool, bool),
    id: &str,
    now: Instant,
) -> Receiver<Result<Value, ToolError>> {
    let (c, answer) = call(PERMISSIONS_GET, json!({"item_id": item.to_string()}));
    desk.take(c, &ctx(world), now);
    let rev = answered(&answer).map(|r| r["revision"].clone()).unwrap_or(json!("perm-none"));
    let (c, answer) = call(
        NEXT_OWNER_SET,
        json!({"item_id": item.to_string(), "revision": rev, "copy": rights.0, "modify": rights.1, "transfer": rights.2, "client_request_id": id}),
    );
    desk.take(c, &ctx(world), now);
    answer
}

#[test]
fn next_owner_rights_follow_their_class_and_the_properties_rules() {
    let world = plaza();
    let now = Instant::now();
    // NextOwner on Ask: asks, the sentence shows the rights
    let mut ask = allow_all();
    ask.set(Class::NextOwner, Level::Ask);
    let mut asking = desk_with(ask);
    let _ = next_owner(&mut asking, &world, NOTECARD, (true, true, false), "n-0", now);
    let q = asking.question(now).expect("asks on Ask");
    assert!(q.summary.contains('✗'), "{}", q.summary);
    // on Allow: no dialog
    let mut desk = desk_with(allow_all());
    let answer = next_owner(&mut desk, &world, NOTECARD, (true, true, false), "n-1", now);
    assert!(desk.question(now).is_none(), "NextOwner on Allow: no dialog");
    let Some(Work::Inventory(change)) = run(&mut desk, &world, now) else {
        panic!("the Properties window's inventory patch")
    };
    let body = format!("{:?}", change.operations);
    let item = &world.inventory.items[&NOTECARD];
    let expected = (item.next_owner_mask & !actions::TRANSFER) as i32;
    assert!(body.contains(&expected.to_string()), "{body}");
    assert!(!body.contains("sale_info") && !body.contains("\"name\""), "{body}");
    let reply = answered(&answer).expect("answered");
    assert_eq!(reply["next_owner"], json!({"copy": true, "modify": true, "transfer": false}));
    // the rules: no copy and no transfer, settings' copy, rights
    // you do not have, a stale revision
    for (item, rights, expected) in [
        (NOTECARD, (false, true, false), ErrorCode::NotAllowed),
        (SKY, (false, true, true), ErrorCode::NotAllowed),
        (NO_TRANSFER, (true, true, true), ErrorCode::NotAllowed),
        (NO_COPY, (true, true, true), ErrorCode::NotAllowed),
    ] {
        let answer = next_owner(&mut desk, &world, item, rights, &Uuid::new_v4().to_string(), now);
        assert_eq!(code(answered(&answer)), expected, "{item} {rights:?}");
    }
    let (c, answer) = call(
        NEXT_OWNER_SET,
        json!({"item_id": NOTECARD.to_string(), "revision": "perm-0000", "copy": true, "modify": false, "transfer": true, "client_request_id": "n-9"}),
    );
    desk.take(c, &ctx(&world), now);
    assert_eq!(code(answered(&answer)), ErrorCode::Stale);
    // Never on NextOwner refuses it; Edit no longer counts
    let mut permissions = allow_all();
    permissions.set(Class::NextOwner, Level::Never);
    let mut desk = desk_with(permissions);
    let answer = next_owner(&mut desk, &world, NOTECARD, (true, false, true), "n-10", now);
    assert_eq!(code(answered(&answer)), ErrorCode::PermissionDenied);
    let mut permissions = allow_all();
    permissions.set(Class::Edit, Level::Never);
    let mut desk = desk_with(permissions);
    let answer = next_owner(&mut desk, &world, NOTECARD, (true, false, true), "n-11", now);
    assert!(desk.question(now).is_none());
    assert!(run(&mut desk, &world, now).is_some(), "Edit on Never does not refuse it");
    drop(answer);
}

#[test]
fn building_asks_in_ask_before_changes_and_never_refuses() {
    let world = plaza();
    let now = Instant::now();
    let mut desk = desk_with(Preset::AskBeforeChanges.permissions());
    let rev = revision(&mut desk, &world, now);
    let p = position(&world);
    let (c, _answer) = call(
        TRANSFORM,
        json!({"object_id": the_box().to_string(), "revision": rev, "position": [p.x, p.y, p.z + 0.2], "client_request_id": "a-1"}),
    );
    desk.take(c, &ctx(&world), now);
    let q = desk.question(now).expect("asks");
    assert!(q.summary.contains("Cut box"), "{}", q.summary);
    // Never on Build refuses
    let mut permissions = allow_all();
    permissions.set(Class::Build, Level::Never);
    let mut desk = desk_with(permissions);
    let at = world.agent.position + Vec3::X;
    let (c, answer) = call(
        REZ_PRIMITIVE,
        json!({"shape": "cube", "position": [at.x, at.y, at.z], "rotation": [0.0, 0.0, 0.0, 1.0], "scale": [0.5, 0.5, 0.5], "client_request_id": "a-2"}),
    );
    desk.take(c, &ctx(&world), now);
    assert_eq!(code(answered(&answer)), ErrorCode::PermissionDenied);
    // a duplicate client_request_id answers the first receipt
    let mut desk = desk_with(allow_all());
    let args = json!({"shape": "cube", "position": [at.x, at.y, at.z], "rotation": [0.0, 0.0, 0.0, 1.0], "scale": [0.5, 0.5, 0.5], "client_request_id": "dup-1"});
    let (c, _first) = call(REZ_PRIMITIVE, args.clone());
    desk.take(c, &ctx(&world), now);
    let (c, second) = call(REZ_PRIMITIVE, args);
    desk.take(c, &ctx(&world), now);
    assert_eq!(answered(&second).expect("duplicate")["duplicate"], true);
}

/// The sidecar's MCP layer → a real 127.0.0.1 socket → the bridge (Ask
/// before changes) → the desk, the dialog allowed: a read, then a move,
/// confirmed by the object update.
#[test]
fn an_assistant_reads_and_moves_an_owned_object_end_to_end() {
    use folderstorm_mcp::connect::Viewer;
    use folderstorm_mcp::jsonrpc::{Backend, Server};
    use folderstorm_mcp_bridge::Bridge;
    use folderstorm_mcp_bridge::server::Config;

    struct Live(Viewer);
    impl Backend for Live {
        fn call(&mut self, tool: &str, arguments: Value) -> Result<Value, ToolError> {
            self.0.call(tool, arguments)
        }
        fn client_name(&mut self, name: &str) {
            self.0.set_client_name(name);
        }
    }

    let dir = tempfile::tempdir().expect("temp dir");
    let (bridge, calls) = Bridge::start(Config {
        discovery_dir: Some(dir.path().to_path_buf()),
        pid: std::process::id(),
        version: "test".into(),
        permissions: Preset::AskBeforeChanges.permissions(),
        viewer_timeout: Duration::from_secs(10),
    })
    .expect("bridge started");
    let folder = dir.path().to_path_buf();
    let object = the_box();
    let mut world = plaza();
    let to = position(&world) + Vec3::new(0.0, 0.0, 0.5);
    let assistant = std::thread::spawn(move || {
        let mut server = Server::new(Live(Viewer::new(Some(folder), None)));
        let mut ask = |line: &str| -> Value { serde_json::from_str(&server.handle_line(line).expect("answer")).expect("json") };
        ask(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"Claude Code"}}}"#,
        );
        let read = ask(&format!(
            r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"build_object_get","arguments":{{"object_id":"{object}"}}}}}}"#
        ));
        let revision = read["result"]["structuredContent"]["revision"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let moved = ask(&format!(
            r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"build_object_transform","arguments":{{"object_id":"{object}","revision":"{revision}","position":[{},{},{}],"client_request_id":"e2e-build-1"}}}}}}"#,
            to.x, to.y, to.z
        ));
        (read, moved)
    });
    let mut desk = desk_with(Preset::AskBeforeChanges.permissions());
    let mut questions = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(60);
    while !assistant.is_finished() && Instant::now() < deadline {
        let now = Instant::now();
        while let Ok(pending) = calls.try_recv() {
            desk.take(pending, &ctx(&world), now);
        }
        if let Some(q) = desk.question(now) {
            questions.push(q.summary.clone());
            desk.decide(q.number, true);
        }
        if let Some(Work::Build(send)) = run(&mut desk, &world, now) {
            echo(&mut world, &send.command);
        }
        serve(&mut desk, &world, DEMO_AGENT, now);
        std::thread::sleep(Duration::from_millis(5));
    }
    let (read, moved) = assistant.join().expect("assistant");
    assert_eq!(read["result"]["isError"], false, "{read}");
    assert_eq!(moved["result"]["isError"], false, "{moved}");
    assert_eq!(moved["result"]["structuredContent"]["done"], true, "{moved}");
    assert_eq!(questions.len(), 1, "{questions:?}");
    assert!((position(&world) - to).length() < 0.001);
    bridge.stop();
}

#[test]
fn the_demo_recipe_reads_moves_rezzes_and_asks_for_the_next_owner() {
    let world = plaza();
    let (tool, args) = building::demo::get();
    assert_eq!(tool, OBJECT_GET);
    assert_eq!(args["object_id"], json!(the_box().to_string()));
    let read = json!({"revision": "rev-1", "position": [10.0, 20.0, 30.0]});
    let (tool, args) = building::demo::move_after(&read).expect("move");
    assert_eq!(tool, TRANSFORM);
    assert_eq!(args["position"], json!([10.0, 20.0, 30.5]));
    let (tool, args) = building::demo::rez(world.agent.position);
    assert_eq!(tool, REZ_PRIMITIVE);
    assert_eq!(args["shape"], "cube");
    let (tool, _) = building::demo::permissions();
    assert_eq!(tool, PERMISSIONS_GET);
    let (tool, args) = building::demo::next_owner_after(&json!({"revision": "perm-1", "next_owner_editable": true})).expect("set");
    assert_eq!(tool, NEXT_OWNER_SET);
    assert_eq!((args["copy"].as_bool(), args["transfer"].as_bool()), (Some(true), Some(false)));
    assert!(building::demo::next_owner_after(&json!({"revision": "perm-1", "next_owner_editable": false})).is_none());
    // the demo's box, notecard and parcel are there
    assert!(building::demo::ready(&world));
    let _: Option<InvItem> = None;
}

#[test]
fn effective_build_rights_distinguish_move_modify_group_and_unrelated_ownership() {
    use crate::ui::context::flags::*;
    let cases = [
        (OBJECT_MOVE, true, false),
        (OBJECT_MODIFY, false, true),
        (OBJECT_MOVE | OBJECT_MODIFY, true, true),
        (OBJECT_GROUP_OWNED | OBJECT_MOVE | OBJECT_MODIFY, true, true),
        (OBJECT_COPY | OBJECT_TRANSFER, false, false),
        (0, false, false),
    ];
    for (bits, move_allowed, modify_allowed) in cases {
        let now = Instant::now();
        let mut world = plaza();
        let object = object_mut(&mut world);
        object.update_flags = OBJECT_ANY_OWNER | bits;
        object.owner_id = STRANGER;
        let mut desk = desk_with(allow_all());
        let (get, answer) = call(OBJECT_GET, json!({"object_id":the_box(), "permissions":true}));
        desk.take(get, &ctx(&world), now);
        serve(&mut desk, &world, STRANGER, now);
        let result = answered(&answer);
        assert_eq!(result.is_ok(), move_allowed || modify_allowed, "flags {bits:#x}");
        let Ok(row) = result else { continue };
        assert_eq!(row["effective_rights"]["personal_owner"], false);
        assert_eq!(row["effective_rights"]["move"], move_allowed);
        assert_eq!(row["effective_rights"]["modify"], modify_allowed);
        assert_eq!(row["action_permissions"]["move"]["eligible"], move_allowed);
        assert_eq!(row["action_permissions"]["surface"]["eligible"], modify_allowed);
        assert_eq!(row["action_permissions"]["delete"]["reason"], "personal_owner_required");
        assert!(row.get("owner").is_none() && row.get("base").is_none(), "no owner's raw masks");
        no_asset_ids(&row, &world);
        let to = position(&world) + Vec3::Z * 0.2;
        let transform = plan(
            &mut desk,
            &world,
            TRANSFORM,
            json!({"object_id":the_box(),"revision":row["revision"],"position":to.to_array(),"client_request_id":"effective-move"}),
            now,
        );
        assert_eq!(transform.is_ok(), move_allowed, "native move flag {bits:#x}");
        let surface = plan(
            &mut desk,
            &world,
            SURFACE,
            json!({"object_id":the_box(),"revision":row["revision"],"face":0,"glow":0.02,"client_request_id":"effective-surface"}),
            now,
        );
        assert_eq!(surface.is_ok(), modify_allowed, "native modify flag {bits:#x}");
        let destroy = plan(
            &mut desk,
            &world,
            folderstorm_mcp_bridge::protocol::building::EDIT,
            json!({"action":"delete","object_id":the_box(),"revision":row["revision"],"client_request_id":"delete"}),
            now,
        );
        assert_eq!(code(destroy), ErrorCode::NotAllowed);
    }
}

#[test]
fn delegated_move_revoked_before_send_never_mutates() {
    use crate::ui::context::flags::*;
    let now = Instant::now();
    let mut world = plaza();
    let object = object_mut(&mut world);
    object.update_flags = OBJECT_MOVE | OBJECT_ANY_OWNER;
    object.owner_id = STRANGER;
    let mut desk = desk_with(allow_all());
    let (get, answer) = call(OBJECT_GET, json!({"object_id":the_box()}));
    desk.take(get, &ctx(&world), now);
    let row = answered(&answer).expect("delegated read");
    let (change, answer) = call(
        TRANSFORM,
        json!({"object_id":the_box(),"revision":row["revision"],"position":(position(&world)+Vec3::Z*0.2).to_array(),"client_request_id":"revoked"}),
    );
    desk.take(change, &ctx(&world), now);
    assert!(answer.try_recv().is_err(), "movement queued");
    object_mut(&mut world).update_flags &= !OBJECT_MOVE;
    assert!(run(&mut desk, &world, now).is_none());
    assert_eq!(code(answered(&answer)), ErrorCode::NotAllowed);
}

#[test]
fn delegated_group_link_requires_matching_confirmed_group_principals() {
    use crate::ui::context::flags::*;
    use folderstorm_mcp_bridge::protocol::building::LINK;
    let now = Instant::now();
    let mut world = plaza();
    let ids = demo_roots(&mut world, 2);
    for id in &ids {
        let index = world.objects.index_of_uuid(id).expect("prim");
        let prim = world.objects.get_mut(index).expect("prim");
        prim.owner_id = Uuid::nil();
        prim.update_flags = OBJECT_ANY_OWNER | OBJECT_GROUP_OWNED | OBJECT_MOVE | OBJECT_MODIFY;
    }
    let group = Uuid::from_u128(5001);
    for same_group in [false, true] {
        let mut desk = desk_with(allow_all());
        let mut refs = Vec::new();
        for (i, id) in ids.iter().enumerate() {
            let (get, answer) = call(OBJECT_GET, json!({"object_id":id,"permissions":true}));
            desk.take(get, &ctx(&world), now);
            for want in desk.objects().wanted() {
                if let Want::Properties { object, .. } = want {
                    desk.objects().observe(
                        &NetEvent::ObjectProperties(vec![ObjectProps {
                            object_id: object,
                            group_id: if same_group || i == 0 { group } else { Uuid::from_u128(5002) },
                            name: "Deeded prim".into(),
                            ..Default::default()
                        }]),
                        now,
                    );
                }
            }
            desk.tick_reads(&world, now);
            let row = answered(&answer).expect("group read");
            assert_eq!(row["effective_rights"]["group_owned"], true);
            assert!(row.get("owner").is_none());
            refs.push(json!({"object_id":id,"revision":row["revision"]}));
        }
        let (edit, answer) = call(
            LINK,
            json!({"object_id":refs[0]["object_id"],"revision":refs[0]["revision"],"children":[refs[1]],"client_request_id":"group-link"}),
        );
        desk.take(edit, &ctx(&world), now);
        if same_group {
            let cmd = sent(run(&mut desk, &world, now)).command;
            assert!(matches!(cmd, BuildCmd::Link { .. }));
        } else {
            assert_eq!(code(answered(&answer)), ErrorCode::NotAllowed);
            assert!(run(&mut desk, &world, now).is_none());
        }
    }
}

#[test]
fn object_property_catalogue_and_selective_snapshots_preserve_unknowns_and_deltas() {
    use folderstorm_mcp_bridge::object_properties::{Snapshot, VERSION};
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let (catalogue, answer) = call(PROPERTY_CATALOGUE, json!({}));
    desk.take(catalogue, &ctx(&world), now);
    let catalogue = answered(&answer).expect("catalogue");
    assert_eq!(catalogue["schema_version"], VERSION);
    assert!(
        catalogue["fields"]
            .as_array()
            .expect("paths")
            .iter()
            .any(|v| v["path"] == "transform.position")
    );

    let paths = json!(["transform.position", "physics.mass", "face.color", "future.field"]);
    let (c, answer) = call(
        OBJECT_INSPECT,
        json!({"targets":[{"object_id":the_box(),"faces":[0]}],"fields":paths}),
    );
    desk.take(c, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    let first = answered(&answer).expect("first snapshot");
    let snapshot: Snapshot = serde_json::from_value(first["targets"][0]["snapshot"].clone()).expect("typed snapshot");
    assert_eq!(
        snapshot.fields["transform.position"].value,
        Some(json!(position(&world).to_array()))
    );
    assert!(snapshot.fields["physics.mass"].value.is_none());
    assert!(snapshot.fields["future.field"].value.is_none());
    assert!(snapshot.faces[&0].contains_key("face.color"));
    // Recorder fixture can preserve the inspector's typed values exactly.
    let round_trip: Snapshot = serde_json::from_value(serde_json::to_value(&snapshot).expect("serialized")).expect("restored");
    assert_eq!(round_trip, snapshot);
    object_mut(&mut world).position.x += 0.25;
    let (c, answer) = call(
        OBJECT_INSPECT,
        json!({"targets":[{"object_id":the_box(),"faces":[0],"since_revision":snapshot.revision}],"fields":paths}),
    );
    desk.take(c, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    let second = answered(&answer).expect("delta");
    assert_eq!(second["targets"][0]["delta_status"], "available");
    assert_eq!(second["targets"][0]["changes"], json!([{"path":"transform.position"}]));
}

#[test]
fn inspection_never_returns_protected_fields_for_other_owners() {
    let world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let (c, answer) = call(
        OBJECT_INSPECT,
        json!({"targets":[{"object_id":the_box()}],"fields":["object.name","transform.position"]}),
    );
    desk.take(c, &ctx(&world), now);
    serve(&mut desk, &world, STRANGER, now);
    let result = answered(&answer).expect("denied target result");
    assert_eq!(result["targets"][0]["availability"], "permission_denied");
    assert!(result["targets"][0].get("snapshot").is_none());
}

#[test]
fn inspection_and_recording_fixture_agree_on_linkset_frames_and_units() {
    use folderstorm_mcp_bridge::object_properties::{Frame, Snapshot};
    use folderstorm_mcp_bridge::protocol::building::LINK;
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let now = Instant::now();
    let ids = demo_roots(&mut world, 2);
    let args = link_request(&mut desk, &world, &ids, "inspection-link", now);
    let (change, linked) = call(LINK, args);
    desk.take(change, &ctx(&world), now);
    let command = sent(run(&mut desk, &world, now)).command;
    for ev in sim.reply(&world, &command) {
        let _ = world.apply(ev);
    }
    desk.tick_reads(&world, now);
    assert_eq!(answered(&linked).expect("link")["done"], true);

    let fields = json!(["object.parent_id", "object.root_id", "transform.position", "transform.scale"]);
    let (inspect, answer) = call(
        OBJECT_INSPECT,
        json!({"targets":[{"object_id":ids[0]}, {"object_id":ids[1]}], "fields":fields}),
    );
    desk.take(inspect, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    let reply = answered(&answer).expect("batch snapshot");
    let root: Snapshot = serde_json::from_value(reply["targets"][0]["snapshot"].clone()).expect("root");
    let child: Snapshot = serde_json::from_value(reply["targets"][1]["snapshot"].clone()).expect("child");
    assert_eq!(root.fields["transform.position"].frame, Some(Frame::Region));
    assert_eq!(child.fields["transform.position"].frame, Some(Frame::Parent));
    assert_eq!(child.fields["object.parent_id"].value, Some(json!(ids[0])));
    assert_eq!(root.sampled_at_unix_ms, child.sampled_at_unix_ms);
    for sample in [&root, &child] {
        assert_eq!(sample.fields["transform.scale"].units.as_deref(), Some("m"));
        let recorded: Snapshot = serde_json::from_value(serde_json::to_value(sample).expect("capture")).expect("replay");
        assert_eq!(&recorded, sample);
    }
    let (inspect, answer) = call(
        OBJECT_INSPECT,
        json!({"targets":[{"object_id":ids[0], "since_revision":"expired"}], "fields":fields}),
    );
    desk.take(inspect, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    assert_eq!(answered(&answer).expect("stale response")["targets"][0]["delta_status"], "stale");
}

#[test]
fn selective_inspection_redacts_owner_masks_and_expires_history_on_revocation() {
    use crate::ui::context::flags::*;
    let now = Instant::now();
    let mut world = plaza();
    let target = object_mut(&mut world);
    target.update_flags = OBJECT_ANY_OWNER | OBJECT_MOVE | OBJECT_MODIFY;
    target.owner_id = STRANGER;
    let mut desk = desk_with(allow_all());
    let fields = json!([
        "permissions.effective",
        "permissions.actions",
        "permissions.owner",
        "transform.position"
    ]);
    let (inspect, answer) = call(
        OBJECT_INSPECT,
        json!({"targets":[{"object_id":the_box()}],"fields":fields,"refresh":true}),
    );
    desk.take(inspect, &ctx(&world), now);
    serve(&mut desk, &world, STRANGER, now);
    let row = answered(&answer).expect("delegated inspection");
    let sample = &row["targets"][0]["snapshot"];
    assert_eq!(sample["fields"]["permissions.effective"]["value"]["modify"], true);
    assert_eq!(sample["fields"]["permissions.actions"]["value"]["surface"]["eligible"], true);
    assert_eq!(sample["fields"]["permissions.owner"]["availability"], "permission_denied");
    assert!(sample["fields"]["permissions.owner"].get("value").is_none());
    let revision = &sample["revision"];
    object_mut(&mut world).update_flags &= !(OBJECT_MOVE | OBJECT_MODIFY);
    desk.tick_reads(&world, now);
    object_mut(&mut world).update_flags |= OBJECT_MOVE | OBJECT_MODIFY;
    let (inspect, answer) = call(
        OBJECT_INSPECT,
        json!({"targets":[{"object_id":the_box(),"since_revision":revision}],"fields":fields}),
    );
    desk.take(inspect, &ctx(&world), now);
    let row = answered(&answer).expect("re-authorized inspection");
    assert_eq!(row["targets"][0]["delta_status"], "stale");
}

#[test]
fn delegated_modify_does_not_grant_restricted_texture_permissions() {
    use crate::ui::context::flags::*;
    let now = Instant::now();
    for case in 0..4 {
        let mut world = plaza();
        let target = object_mut(&mut world);
        target.owner_id = STRANGER;
        target.update_flags = OBJECT_ANY_OWNER | OBJECT_MODIFY;
        let mut desk = desk_with(allow_all());
        let rev = revision(&mut desk, &world, now);
        let parent = world.inventory.items[&TEXTURE].parent;
        let item = world.inventory.items.get_mut(&TEXTURE).expect("texture");
        match case {
            0 => item.owner_mask &= !actions::TRANSFER,
            1 => {
                item.owner = STRANGER;
                item.owner_mask = actions::FULL;
            }
            2 => {
                item.group_owned = true;
                item.everyone_mask = actions::FULL;
            }
            3 => {
                item.everyone_mask = actions::FULL;
                world.inventory.folders.get_mut(&parent).expect("folder").library = true;
            }
            _ => unreachable!(),
        }
        let (edit, answer) = call(
            SURFACE,
            json!({"object_id":the_box(),"revision":rev,"face":0,"texture_item":TEXTURE,"client_request_id":"restricted-texture"}),
        );
        desk.take(edit, &ctx(&world), now);
        let err = answered(&answer).expect_err("restricted asset must be refused");
        assert_eq!(err.code, ErrorCode::NotAllowed);
        assert!(run(&mut desk, &world, now).is_none());
    }
}

#[test]
fn paginated_linkset_inspection_detects_native_unlink_and_keeps_region_pose() {
    use folderstorm_mcp_bridge::protocol::building::{LINK, LINKSET_INSPECT, UNLINK};
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let now = Instant::now();
    let ids = demo_roots(&mut world, 3);
    let args = link_request(&mut desk, &world, &ids, "page-link", now);
    let (change, answer) = call(LINK, args);
    desk.take(change, &ctx(&world), now);
    let command = sent(run(&mut desk, &world, now)).command;
    for event in sim.reply(&world, &command) {
        let _ = world.apply(event);
    }
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("linked")["done"], true);

    let fields = json!([
        "object.parent_id",
        "transform.region_position",
        "transform.global_position",
        "geometry.kind",
        "geometry.profile_cut",
        "bounds.region_min",
        "motion.velocity"
    ]);
    let (inspect, answer) = call(LINKSET_INSPECT, json!({"object_id":ids[1],"fields":fields,"limit":1}));
    desk.take(inspect, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    let first = answered(&answer).expect("first page");
    assert_eq!(first["linkset"]["root_id"], json!(ids[0]));
    assert_eq!(first["linkset"]["loaded_prim_count"], 3);
    assert_eq!(first["linkset"]["next_offset"], 1);
    assert_eq!(first["targets"][0]["object_id"], json!(ids[0]));
    assert_eq!(first["targets"][0]["snapshot"]["fields"]["geometry.kind"]["value"], "parametric");

    let next = json!({"object_id":ids[1],"fields":fields,"offset":1,"limit":2,
        "topology_revision":first["linkset"]["topology_revision"]});
    let (inspect, answer) = call(LINKSET_INSPECT, next.clone());
    desk.take(inspect, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    let second = answered(&answer).expect("second page");
    assert_eq!(second["linkset"]["topology_revision"], first["linkset"]["topology_revision"]);
    assert!(second["linkset"]["next_offset"].is_null());
    assert_eq!(second["targets"].as_array().expect("children").len(), 2);
    for row in second["targets"].as_array().expect("children") {
        let id = Uuid::parse_str(row["object_id"].as_str().expect("id")).expect("uuid");
        let index = world.objects.index_of_uuid(&id).expect("prim");
        let (position, _) = crate::build::replace::region_transform(&world, index).expect("native pose");
        let observed = row["snapshot"]["fields"]["transform.region_position"]["value"]
            .as_array()
            .expect("position");
        for (value, expected) in observed.iter().zip(position.to_array()) {
            assert!((value.as_f64().expect("number") - f64::from(expected)).abs() < 0.001);
        }
        assert_eq!(row["snapshot"]["fields"]["object.parent_id"]["value"], json!(ids[0]));
    }

    let args = link_request(&mut desk, &world, &ids[2..], "page-unlink", now);
    let (change, answer) = call(UNLINK, args);
    desk.take(change, &ctx(&world), now);
    let command = sent(run(&mut desk, &world, now)).command;
    for event in sim.reply(&world, &command) {
        let _ = world.apply(event);
    }
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("unlinked")["done"], true);
    let (inspect, answer) = call(LINKSET_INSPECT, next);
    desk.take(inspect, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    assert_eq!(code(answered(&answer)), ErrorCode::Stale);
}

#[test]
fn primitive_shape_uses_native_packed_controls_and_requires_simulator_readback() {
    use crate::build::shape_edit;
    use folderstorm_mcp_bridge::protocol::building::SHAPE;
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let now = Instant::now();
    let original = crate::build::shapes::shapes()[0].raw().to_params();
    object_mut(&mut world).volume = original;
    let changes = json!({"cut":[0.15,0.9],"hollow":[25],"twist":[0,36],"slice":[0,0.75]});
    let expected = shape_edit::reshape(&original, &changes).expect("native shape");
    let mut args = link_read(&mut desk, &world, the_box(), now);
    args["changes"] = changes;
    args["client_request_id"] = json!("native-shape");
    let (call, answer) = call(SHAPE, args);
    desk.take(call, &ctx(&world), now);
    let command = sent(run(&mut desk, &world, now)).command;
    let BuildCmd::SetShape { ref local_ids, shape, .. } = command else {
        panic!("native ObjectShape")
    };
    assert_eq!(local_ids, &[BOX_LOCAL]);
    assert_eq!(shape, expected.to_raw());
    desk.tick_reads(&world, now);
    assert!(answer.try_recv().is_err(), "no acknowledgement before a full report");
    for event in sim.reply(&world, &command) {
        let _ = world.apply(event);
    }
    desk.tick_reads(&world, now);
    let reply = answered(&answer).expect("simulator confirmed shape");
    assert_eq!(reply["done"], true);
    assert_eq!(world.objects.get(index(&world)).expect("prim").volume.to_raw(), expected.to_raw());
    let actual = read(&mut desk, &world, now).expect("shape readback");
    assert_eq!(actual["geometry_controls"], reply["geometry_controls"]);
    assert_eq!(actual["action_permissions"]["shape"]["eligible"], true);
    assert_eq!(
        reply["expected_geometry_face_count"],
        json!(aurora_prim::volume::num_faces(&expected))
    );

    let mut invalid = link_read(&mut desk, &world, the_box(), now);
    invalid["client_request_id"] = json!("shape-invalid");
    invalid["changes"] = json!({"cut":[0.9,0.2]});
    assert_eq!(code(plan(&mut desk, &world, SHAPE, invalid, now)), ErrorCode::InvalidArguments);
    let mut stale = link_read(&mut desk, &world, the_box(), now);
    stale["client_request_id"] = json!("shape-stale");
    stale["changes"] = json!({"hollow":[40]});
    object_mut(&mut world).volume = original;
    assert_eq!(code(plan(&mut desk, &world, SHAPE, stale, now)), ErrorCode::Stale);

    let mut denied = link_read(&mut desk, &world, the_box(), now);
    denied["client_request_id"] = json!("shape-denied");
    denied["changes"] = json!({"hollow":[40]});
    let flags = object_mut(&mut world).update_flags;
    object_mut(&mut world).update_flags &= !crate::ui::context::flags::OBJECT_MODIFY;
    assert_eq!(code(plan(&mut desk, &world, SHAPE, denied, now)), ErrorCode::NotAllowed);
    object_mut(&mut world).update_flags = flags;

    object_mut(&mut world).volume.sculpt = Some(aurora_prim::params::SculptParams {
        texture: Uuid::from_u128(0x123f),
        sculpt_type: aurora_prim::params::LL_SCULPT_TYPE_MESH,
    });
    let mut mesh = link_read(&mut desk, &world, the_box(), now);
    mesh["client_request_id"] = json!("shape-mesh");
    mesh["changes"] = json!({"hollow":[40]});
    assert_eq!(code(plan(&mut desk, &world, SHAPE, mesh, now)), ErrorCode::NotAllowed);
    let mesh_read = read(&mut desk, &world, now).expect("permitted mesh read");
    assert!(mesh_read["geometry_controls"].is_null());
    assert_eq!(mesh_read["action_permissions"]["shape"]["eligible"], false);
    assert!(!mesh_read.to_string().contains(&Uuid::from_u128(0x123f).to_string()));
}

#[test]
fn selective_physics_refresh_uses_one_cap_and_preserves_missing_child_materials() {
    use aurora_llsd::{Llsd, llsd_map};
    use folderstorm_mcp_bridge::protocol::building::LINK;
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let now = Instant::now();
    let ids = demo_roots(&mut world, 2);
    let args = link_request(&mut desk, &world, &ids, "physics-link", now);
    let (link, answer) = call(LINK, args);
    desk.take(link, &ctx(&world), now);
    let command = sent(run(&mut desk, &world, now)).command;
    for event in sim.reply(&world, &command) {
        let _ = world.apply(event);
    }
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("linked")["done"], true);
    let root = world.objects.index_of_uuid(&ids[0]).expect("root");
    let child = world.objects.index_of_uuid(&ids[1]).expect("child");
    world.objects.get_mut(root).expect("root").update_flags |= crate::build::edits::FLAGS_USE_PHYSICS;
    world.objects.get_mut(child).expect("child").update_flags &= !crate::build::edits::FLAGS_USE_PHYSICS;
    let fields = json!([
        "physics.shape",
        "physics.density",
        "physics.friction",
        "physics.restitution",
        "physics.gravity_multiplier",
        "physics.linkset_physical",
        "physics.data_age",
        "physics.mass_kg"
    ]);
    let args = json!({"targets":[{"object_id":ids[0]},{"object_id":ids[1]}],"fields":fields,"refresh":true});
    let (inspect, answer) = call(OBJECT_INSPECT, args.clone());
    desk.take(inspect, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    let requests = desk.objects().physics_wants();
    let [
        BuildCmd::Cap {
            handle, cap, body, tag, ..
        },
    ] = requests.as_slice()
    else {
        panic!("one batched capability")
    };
    assert_eq!(Some(*handle), world.main_region);
    assert_eq!(cap, "GetObjectPhysicsData");
    assert_eq!(body["object_ids"].as_array().iter().map(Llsd::as_uuid).collect::<Vec<_>>(), ids);
    let mut report = Llsd::new_map();
    report.insert(
        ids[0].to_string(),
        llsd_map! {
            "PhysicsShapeType" => 2, "Density" => 1500.0, "Friction" => 0.25,
            "Restitution" => 0.5, "GravityMultiplier" => 1.0,
        },
    );
    report.insert(ids[1].to_string(), llsd_map! {"PhysicsShapeType" => 1});
    desk.objects().observe(
        &NetEvent::CapReply {
            tag: *tag + 1,
            result: Ok(report.clone()),
        },
        now,
    );
    desk.tick_reads(&world, now);
    assert!(answer.try_recv().is_err());
    desk.objects().observe(
        &NetEvent::CapReply {
            tag: *tag,
            result: Ok(report),
        },
        now,
    );
    desk.tick_reads(&world, now);
    let result = answered(&answer).expect("physics snapshot");
    let root_fields = &result["targets"][0]["snapshot"]["fields"];
    let child_fields = &result["targets"][1]["snapshot"]["fields"];
    assert_eq!(root_fields["physics.shape"]["value"], "convex_hull");
    assert_eq!(root_fields["physics.density"]["value"], 1500.0);
    assert_eq!(root_fields["physics.friction"]["value"], 0.25);
    assert_eq!(root_fields["physics.density"]["source"], "received");
    assert_eq!(root_fields["physics.density"]["freshness"], "refreshed");
    assert_eq!(child_fields["physics.shape"]["value"], "none");
    assert_eq!(child_fields["physics.density"]["availability"], "unknown");
    assert_eq!(child_fields["physics.friction"]["availability"], "unknown");
    assert_eq!(child_fields["physics.linkset_physical"]["value"], true);
    assert_eq!(child_fields["physics.mass_kg"]["availability"], "unsupported");
    let mut cached_args = args;
    cached_args["refresh"] = json!(false);
    let (cached, answer) = call(OBJECT_INSPECT, cached_args);
    desk.take(cached, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    assert_eq!(
        answered(&answer).expect("cached")["targets"][0]["snapshot"]["fields"]["physics.shape"]["freshness"],
        "cached"
    );
    assert!(desk.objects().physics_wants().is_empty());
    use folderstorm_mcp_bridge::protocol::building::PHYSICS;
    let child_args = json!({"targets":[{"object_id":ids[1]}],"fields":["physics.revision","physics.shape"],"refresh":true});
    let (inspect, answer) = call(OBJECT_INSPECT, child_args);
    desk.take(inspect, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    let requests = desk.objects().physics_wants();
    let [BuildCmd::Cap { tag, .. }] = requests.as_slice() else {
        panic!("child capability")
    };
    let mut report = Llsd::new_map();
    report.insert(
        ids[1].to_string(),
        llsd_map! {"PhysicsShapeType"=>1,"Density"=>500.0,"Friction"=>0.2,"Restitution"=>0.5,"GravityMultiplier"=>1.0},
    );
    desk.objects().observe(
        &NetEvent::CapReply {
            tag: *tag,
            result: Ok(report),
        },
        now,
    );
    desk.tick_reads(&world, now);
    let child_read = answered(&answer).expect("complete child physics");
    let snapshot = &child_read["targets"][0]["snapshot"];
    let (edit, answer) = call(
        PHYSICS,
        json!({"object_id":ids[1],"revision":snapshot["revision"],"physics_revision":snapshot["fields"]["physics.revision"]["value"],"params":{"friction":0.7},"client_request_id":"child-physics"}),
    );
    desk.take(edit, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    let BuildCmd::SetPhysicsParams {
        local_id, physics, params, ..
    } = send.command
    else {
        panic!("child physics mutation")
    };
    assert_eq!(local_id, world.objects.get(child).expect("child").key.local_id);
    assert!(physics, "child local flags did not turn root physics off");
    assert_eq!(params.shape_type, 1);
    assert_eq!(params.density, 500.0);
    assert_eq!(params.friction, 0.7);
    let after = now + Duration::from_millis(600);
    desk.tick_reads(&world, after);
    let wants = desk.objects().physics_wants();
    let [BuildCmd::Cap { tag, .. }] = wants.as_slice() else {
        panic!("child confirmation")
    };
    let mut report = Llsd::new_map();
    report.insert(
        ids[1].to_string(),
        llsd_map! {"PhysicsShapeType"=>1,"Density"=>500.0,"Friction"=>0.7,"Restitution"=>0.5,"GravityMultiplier"=>1.0},
    );
    desk.objects().observe(
        &NetEvent::CapReply {
            tag: *tag,
            result: Ok(report),
        },
        after,
    );
    desk.tick_reads(&world, after);
    assert_eq!(answered(&answer).expect("child physics verified")["done"], true);
}

#[test]
fn per_link_physics_edit_uses_complete_revision_and_preserves_root_flags_and_material_channels() {
    use crate::build::edits::{FLAGS_PHANTOM, FLAGS_USE_PHYSICS};
    use aurora_llsd::{Llsd, llsd_map};
    use folderstorm_mcp_bridge::protocol::building::PHYSICS;
    let mut world = plaza();
    let now = Instant::now();
    let mut desk = desk_with(allow_all());
    object_mut(&mut world).update_flags |= FLAGS_USE_PHYSICS | FLAGS_PHANTOM;
    let get = |desk: &mut Desk, root: &World, report: Llsd, at: Instant| {
        let (inspect, answer) = call(
            OBJECT_INSPECT,
            json!({"targets":[{"object_id":the_box()}],"fields":["physics.revision","physics.shape","physics.friction"],"refresh":true}),
        );
        desk.take(inspect, &ctx(root), at);
        serve(desk, root, DEMO_AGENT, at);
        // A cached owner can defer the explicit refresh until the first tick.
        serve(desk, root, DEMO_AGENT, at);
        let wants = desk.objects().physics_wants();
        let [BuildCmd::Cap { tag, .. }] = wants.as_slice() else {
            panic!("physics readback request")
        };
        let mut response = Llsd::new_map();
        response.insert(the_box().to_string(), report);
        desk.objects().observe(
            &NetEvent::CapReply {
                tag: *tag,
                result: Ok(response),
            },
            at,
        );
        desk.tick_reads(root, at);
        answered(&answer).expect("inspected physics")["targets"][0]["snapshot"].clone()
    };
    let missing = get(&mut desk, &world, llsd_map! {"PhysicsShapeType"=>2}, now);
    assert_eq!(missing["fields"]["physics.revision"]["availability"], "unknown");
    let args = json!({"object_id":the_box(),"revision":missing["revision"],"physics_revision":"phys-missing","params":{"friction":0.75},"client_request_id":"missing-baseline"});
    assert_eq!(code(plan(&mut desk, &world, PHYSICS, args, now)), ErrorCode::NotReady);
    let report = |friction: f64| llsd_map! {"PhysicsShapeType"=>2,"Density"=>1500.0,"Friction"=>friction,"Restitution"=>0.3,"GravityMultiplier"=>1.0};
    let current = get(&mut desk, &world, report(0.25), now);
    let rev = current["revision"].clone();
    let phys_rev = current["fields"]["physics.revision"]["value"].clone();
    let args = json!({"object_id":the_box(),"revision":rev,"physics_revision":phys_rev,"params":{"friction":0.75},"client_request_id":"edit-physics"});
    let (change, answer) = call(PHYSICS, args);
    desk.take(change, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    let BuildCmd::SetPhysicsParams {
        physics,
        phantom,
        temporary,
        params,
        ..
    } = send.command
    else {
        panic!("native physics update")
    };
    assert!(physics && phantom && !temporary);
    assert_eq!(params.shape_type, 2);
    assert_eq!(params.density, 1500.0);
    assert_eq!(params.friction, 0.75);
    assert_eq!(params.restitution, 0.3);
    assert_eq!(params.gravity_multiplier, 1.0);
    let after = now + Duration::from_millis(600);
    desk.tick_reads(&world, after);
    let requests = desk.objects().physics_wants();
    let [BuildCmd::Cap { tag, .. }] = requests.as_slice() else {
        panic!("confirmation read")
    };
    let mut response = Llsd::new_map();
    response.insert(the_box().to_string(), report(0.75));
    desk.objects().observe(
        &NetEvent::CapReply {
            tag: *tag,
            result: Ok(response),
        },
        after,
    );
    desk.tick_reads(&world, after);
    let result = answered(&answer).expect("physics observed");
    assert_eq!(result["done"], true);
    assert_eq!(result["observed_physics"]["friction"], 0.75);
    assert_eq!(
        object_mut(&mut world).update_flags & (FLAGS_USE_PHYSICS | FLAGS_PHANTOM),
        FLAGS_USE_PHYSICS | FLAGS_PHANTOM
    );
}

#[test]
fn surface_face_mask_preserves_unselected_faces_and_unrequested_channels() {
    let mut world = plaza();
    let now = Instant::now();
    let mut desk = desk_with(allow_all());
    let before = object_mut(&mut world).te.clone().expect("texture entry");
    let rev = revision(&mut desk, &world, now);
    let (change, answer) = call(
        SURFACE,
        json!({"object_id":the_box(),"revision":rev,"faces":[0,2],"bump":7,"shininess":3,"planar":true,"client_request_id":"face-mask"}),
    );
    desk.take(change, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    let BuildCmd::SetTextures { texture_entry, .. } = &send.command else {
        panic!("texture entry")
    };
    let actual = aurora_prim::te::parse_texture_entry(texture_entry).expect("parsed");
    let original = aurora_prim::te::parse_texture_entry(&aurora_prim::te::pack_texture_entry(
        &before,
        building::face_count(&world, index(&world)),
    ))
    .expect("quantized baseline");
    for face in 0..building::face_count(&world, index(&world)) {
        let mut expected = original.faces[face];
        if [0, 2].contains(&face) {
            expected.bump_shiny_fullbright = (expected.bump_shiny_fullbright & 0x20) | 7 | (3 << 6);
            expected.media_flags = (expected.media_flags & !0x06) | 0x02;
        }
        assert_eq!(actual.faces[face], expected, "face {face}");
    }
    object_mut(&mut world).te = Some(Arc::new(actual));
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("mask readback")["done"], true);
}

#[test]
fn pbr_override_patch_preserves_other_channels_and_rejects_restricted_texture_items() {
    use aurora_assets::material::PbrOverride;
    let mut world = plaza();
    let now = Instant::now();
    let private_asset = Uuid::from_u128(0xfeed);
    let material_asset = Uuid::from_u128(0x1234);
    let o = object_mut(&mut world);
    o.extra.render_materials = vec![(0, material_asset), (1, material_asset)];
    let key = o.key;
    let mut before = PbrOverride {
        metallic_factor: Some(0.8),
        roughness_factor: Some(0.6),
        ..Default::default()
    };
    before.textures[1] = private_asset;
    world
        .gltf_overrides
        .insert(key, Arc::from(vec![(0, before.clone()), (1, before.clone())]));
    let mut desk = desk_with(allow_all());
    let rev = revision(&mut desk, &world, now);
    let initial = read(&mut desk, &world, now).expect("safe PBR read");
    let safe = &initial["faces"][0]["pbr_override"];
    assert_eq!(safe["textures"]["normal"], "overridden");
    assert_eq!(safe["alpha_mode"], Value::Null);
    assert!(!initial.to_string().contains(&private_asset.to_string()));
    assert!(!initial.to_string().contains(&material_asset.to_string()));
    world.inventory.items.get_mut(&TEXTURE).expect("test texture").owner_mask &= !actions::TRANSFER;
    let args = json!({"object_id":the_box(),"revision":rev,"face":0,"overrides":{"textures":{"normal":TEXTURE}},"client_request_id":"pbr-restricted"});
    assert_eq!(code(plan(&mut desk, &world, MATERIAL, args, now)), ErrorCode::NotAllowed);
    let (change, answer) = call(
        MATERIAL,
        json!({"object_id":the_box(),"revision":rev,"face":0,"overrides":{"roughness":0.25},"client_request_id":"pbr-channel"}),
    );
    desk.take(change, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    let BuildCmd::Cap { body, .. } = &send.command else {
        panic!("native material capability")
    };
    let entry = &body.as_array()[0];
    assert!(entry["asset_id"].is_undef());
    let mut wanted = before.clone();
    wanted.roughness_factor = Some(0.25);
    assert_eq!(entry["gltf_json"].to_string_value(), wanted.to_gltf_json());
    assert!(answer.try_recv().is_err());
    world.gltf_overrides.insert(key, Arc::from(vec![(0, wanted), (1, before)]));
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("patch confirmed")["done"], true);
    let read = read(&mut desk, &world, now).expect("updated override");
    assert!((read["faces"][0]["pbr_override"]["roughness"].as_f64().expect("roughness") - 0.25).abs() < 1e-6);
    assert!((read["faces"][1]["pbr_override"]["roughness"].as_f64().expect("untouched roughness") - 0.6).abs() < 1e-6);
    let rev = read["revision"].clone();
    let (reset, answer) = call(
        MATERIAL,
        json!({"object_id":the_box(),"revision":rev,"face":0,"reset_overrides":true,"client_request_id":"pbr-reset"}),
    );
    desk.take(reset, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    let BuildCmd::Cap { body, .. } = send.command else {
        panic!("reset capability")
    };
    assert_eq!(body.as_array()[0]["gltf_json"].to_string_value(), "");
    let untouched = world.gltf_overrides.get(&key).expect("overrides")[1].clone();
    world.gltf_overrides.insert(key, Arc::from(vec![untouched]));
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("reset confirmed")["done"], true);
}

#[test]
fn legacy_material_patch_preserves_unselected_faces_and_protected_map_identity() {
    use crate::scene::legacy_mat::{LegacyMaterial, alpha_mode, unzip_llsd};
    let mut world = plaza();
    let now = Instant::now();
    let mut desk = desk_with(allow_all());
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let original_id = Uuid::from_u128(0x1234);
    let private_normal = Uuid::from_u128(0xfeed);
    let private_specular = Uuid::from_u128(0xbeef);
    let original = LegacyMaterial {
        normal_map: private_normal,
        specular_map: private_specular,
        normal_st: [2.0, 3.0, 0.1, 0.2],
        specular_exp: 50,
        env_intensity: 30,
        diffuse_alpha_mode: alpha_mode::MASK,
        alpha_cutoff: 75,
        ..Default::default()
    };
    world.legacy_materials.insert(original_id, original.clone());
    let entry = object_mut(&mut world).te.as_mut().expect("texture entry");
    Arc::make_mut(entry).faces[0].material_id = original_id;
    Arc::make_mut(entry).faces[1].material_id = original_id;
    let before = read(&mut desk, &world, now).expect("legacy read");
    assert_eq!(before["faces"][0]["legacy_normal_present"], true);
    assert_eq!(before["faces"][0]["legacy_alpha_mode"], "mask");
    assert_eq!(before["faces"][0]["legacy_glossiness"], 50);
    for protected in [private_normal, private_specular, original_id] {
        assert!(!before.to_string().contains(&protected.to_string()));
    }
    let rev = before["revision"].clone();
    world.inventory.items.get_mut(&TEXTURE).expect("fixture texture").owner_mask &= !actions::TRANSFER;
    assert_eq!(
        code(plan(
            &mut desk,
            &world,
            MATERIAL,
            json!({"object_id":the_box(),"revision":rev,"face":0,"legacy":{"normal_item":TEXTURE},"client_request_id":"legacy-denied"}),
            now
        )),
        ErrorCode::NotAllowed
    );
    let (change, answer) = call(
        MATERIAL,
        json!({"object_id":the_box(),"revision":rev,"face":0,"legacy":{"glossiness":180,"normal_rotation":0.25},"client_request_id":"legacy-patch"}),
    );
    desk.take(change, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    let BuildCmd::Cap { cap, put, body, .. } = &send.command else {
        panic!("native material capability")
    };
    assert_eq!(cap, "RenderMaterials");
    assert!(*put);
    let decoded = unzip_llsd(body["Zipped"].as_binary()).expect("native body");
    let entries = decoded["FullMaterialsPerFace"].as_array();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["Face"].as_i32(), 0);
    let mut expected = original.clone();
    expected.specular_exp = 180;
    expected.normal_rot = 0.25;
    assert_eq!(entries[0]["Material"], expected.to_llsd());
    assert!(answer.try_recv().is_err());
    for event in sim.reply(&world, &send.command) {
        let _ = world.apply(event);
    }
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("native readback")["done"], true);
    let after = read(&mut desk, &world, now).expect("updated material");
    assert_eq!(after["faces"][0]["legacy_glossiness"], 180);
    assert_eq!(after["faces"][1]["legacy_glossiness"], 50);
    assert_eq!(after["faces"][0]["legacy_environment"], 30);
    assert!(!after.to_string().contains(&private_normal.to_string()));
    let (reset, answer) = call(
        MATERIAL,
        json!({"object_id":the_box(),"revision":after["revision"],"face":0,"reset_legacy":true,"client_request_id":"legacy-reset"}),
    );
    desk.take(reset, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    for event in sim.reply(&world, &send.command) {
        let _ = world.apply(event);
    }
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("reset readback")["done"], true);
    let after = read(&mut desk, &world, now).expect("reset material");
    assert_eq!(after["faces"][0]["legacy_alpha_mode"], "inherited");
    assert_eq!(after["faces"][0]["legacy_normal_present"], false);
    assert_eq!(after["faces"][1]["legacy_glossiness"], 50);
}

#[test]
fn native_feature_patch_preserves_unselected_channels_and_waits_for_full_readback() {
    use crate::build::edits::{LIGHT_DEFAULT, LIGHT_IMAGE_DEFAULT};
    use aurora_prim::extra;
    use folderstorm_mcp_bridge::protocol::building::{FEATURE, OBJECT_INSPECT};
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let mut light = LIGHT_DEFAULT;
    light.color = [0.4, 0.2, 0.8, 0.75];
    light.radius = 8.0;
    let mut projector = LIGHT_IMAGE_DEFAULT;
    projector.texture = Uuid::from_u128(0xabc123);
    object_mut(&mut world).extra.light = Some(light);
    object_mut(&mut world).extra.light_image = Some(projector);
    let mut args = link_read(&mut desk, &world, the_box(), now);
    args["kind"] = json!("light");
    args["changes"] = json!({"radius":12.0});
    args["client_request_id"] = json!("feature-radius");
    let (change, answer) = call(FEATURE, args);
    desk.take(change, &ctx(&world), now);
    let command = sent(run(&mut desk, &world, now)).command;
    let BuildCmd::SetExtraParam {
        param_type, in_use, data, ..
    } = command
    else {
        panic!("native light parameter block")
    };
    assert_eq!(param_type, extra::PARAMS_LIGHT);
    assert!(in_use);
    light.radius = 12.0;
    assert_eq!(data, extra::pack_light(&light));
    object_mut(&mut world).extra.light = Some(light);
    desk.tick_reads(&world, now);
    assert!(answer.try_recv().is_err(), "local values alone are not readback");
    object_mut(&mut world).full_update_serial += 1;
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("full feature report")["done"], true);
    assert_eq!(object_mut(&mut world).extra.light_image, Some(projector));
    let (inspect, answer) = call(
        OBJECT_INSPECT,
        json!({"targets":[{"object_id":the_box()}],"fields":["feature.light.radius","feature.light.color","feature.projector.enabled","feature.projector.parameters"]}),
    );
    desk.take(inspect, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    let report = answered(&answer).expect("typed features");
    let fields = &report["targets"][0]["snapshot"]["fields"];
    assert_eq!(fields["feature.light.radius"]["value"], 12.0);
    assert_eq!(fields["feature.projector.enabled"]["value"], true);
    assert!(!report.to_string().contains(&projector.texture.to_string()));
    let mut denied = link_read(&mut desk, &world, the_box(), now);
    denied["kind"] = json!("light");
    denied["changes"] = json!({"radius":100.0});
    denied["client_request_id"] = json!("feature-invalid");
    assert_eq!(code(plan(&mut desk, &world, FEATURE, denied, now)), ErrorCode::InvalidArguments);
}

#[test]
fn native_click_action_requires_modify_and_full_simulator_readback() {
    use folderstorm_mcp_bridge::protocol::building::EDIT;
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let mut args = link_read(&mut desk, &world, the_box(), now);
    args["action"] = json!("click_action");
    args["value"] = json!("buy");
    args["client_request_id"] = json!("click-action-buy");
    assert_eq!(code(plan(&mut desk, &world, EDIT, args.clone(), now)), ErrorCode::NotAllowed);
    args["value"] = json!("sit");
    args["client_request_id"] = json!("click-action-sit");
    let (change, answer) = call(EDIT, args);
    desk.take(change, &ctx(&world), now);
    let command = sent(run(&mut desk, &world, now)).command;
    assert!(matches!(command, BuildCmd::SetClickAction { action: 1, .. }));
    object_mut(&mut world).click_action = 1;
    desk.tick_reads(&world, now);
    assert!(answer.try_recv().is_err(), "local values alone are not readback");
    object_mut(&mut world).full_update_serial += 1;
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("full readback")["done"], true);
    assert_eq!(read(&mut desk, &world, now).expect("updated click action")["click_action"], 1);
    let mut denied = link_read(&mut desk, &world, the_box(), now);
    denied["action"] = json!("click_action");
    denied["value"] = json!("touch");
    denied["client_request_id"] = json!("click-action-denied");
    object_mut(&mut world).update_flags &= !crate::ui::context::flags::OBJECT_MODIFY;
    assert!(plan(&mut desk, &world, EDIT, denied, now).is_err());
}

#[test]
fn duplicate_uses_native_copy_permission_and_reports_new_unconfirmed_root() {
    use folderstorm_mcp_bridge::protocol::building::EDIT;
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let now = Instant::now();
    let mut args = link_read(&mut desk, &world, the_box(), now);
    args["action"] = json!("duplicate");
    args["offset"] = json!([1.0, 0.0, 0.0]);
    args["client_request_id"] = json!("duplicate-root");
    let (change, answer) = call(EDIT, args);
    desk.take(change, &ctx(&world), now);
    let command = sent(run(&mut desk, &world, now)).command;
    assert!(matches!(&command, BuildCmd::Duplicate { offset, flags: 0, .. } if *offset == Vec3::X));
    for event in sim.reply(&world, &command) {
        let _ = world.apply(event);
    }
    desk.tick_reads(&world, now);
    let result = answered(&answer).expect("duplicate candidates");
    assert_eq!(result["object_id_confirmed"], false);
    assert_eq!(result["candidates"].as_array().expect("candidate roots").len(), 1);
    assert_ne!(result["candidates"][0], json!(the_box()));
    let mut denied = link_read(&mut desk, &world, the_box(), now);
    denied["action"] = json!("duplicate");
    denied["offset"] = json!([1.0, 0.0, 0.0]);
    denied["client_request_id"] = json!("duplicate-copy-denied");
    object_mut(&mut world).update_flags &= !crate::ui::context::flags::OBJECT_COPY;
    assert_eq!(code(plan(&mut desk, &world, EDIT, denied, now)), ErrorCode::NotAllowed);
}

#[test]
fn native_pivot_rotation_keeps_the_cut_prim_edge_fixed() {
    use glam::Quat;
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let old_rotation = Quat::from_rotation_z(0.4);
    object_mut(&mut world).rotation = old_rotation;
    let start = position(&world);
    let pivot = Vec3::new(0.5, -0.25, 0.0);
    let fixed = start + old_rotation * pivot;
    let rotation = Quat::from_rotation_z(1.5);
    let revision = revision(&mut desk, &world, now);
    let (change, answer) = call(
        TRANSFORM,
        json!({"object_id":the_box(),"revision":revision,"rotation":rotation.to_array(),"pivot_local":pivot.to_array(),"client_request_id":"pivot-edge"}),
    );
    desk.take(change, &ctx(&world), now);
    let command = sent(run(&mut desk, &world, now)).command;
    let BuildCmd::Transform { updates, .. } = &command else {
        panic!("native transform")
    };
    let update = &updates[0];
    assert!(update.linked);
    assert!((update.position.expect("pivot displacement") + update.rotation.expect("rotation") * pivot - fixed).length() < 1e-4);
    echo(&mut world, &command);
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("pivot readback")["done"], true);
    assert!((position(&world) + object_mut(&mut world).rotation * pivot - fixed).length() < 1e-4);
}

#[test]
fn flexible_toggle_uses_all_native_messages_and_waits_for_complete_readback() {
    use crate::build::edits::{CLICK_ACTION_SIT, CLICK_ACTION_TOUCH, FLAGS_PHANTOM, FLAGS_USE_PHYSICS};
    use aurora_prim::params::{LL_PCODE_PATH_FLEXIBLE, LL_PCODE_PATH_LINE};
    use folderstorm_mcp_bridge::protocol::building::FEATURE;
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let now = Instant::now();
    object_mut(&mut world).click_action = CLICK_ACTION_SIT;
    object_mut(&mut world).update_flags |= FLAGS_USE_PHYSICS;
    let mut args = link_read(&mut desk, &world, the_box(), now);
    args["kind"] = json!("flexible");
    args["changes"] = json!({"enabled":true,"gravity":0.5});
    args["client_request_id"] = json!("feature-flex-on");
    let (change, answer) = call(FEATURE, args);
    desk.take(change, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    assert!(matches!(
        send.command,
        BuildCmd::SetClickAction {
            action: CLICK_ACTION_TOUCH,
            ..
        }
    ));
    assert_eq!(send.followups.len(), 3);
    let commands = std::iter::once(&send.command).chain(&send.followups).collect::<Vec<_>>();
    for (index, command) in commands.iter().enumerate() {
        for event in sim.reply(&world, command) {
            let _ = world.apply(event);
        }
        desk.tick_reads(&world, now);
        if index + 1 < commands.len() {
            assert!(answer.try_recv().is_err(), "partial feature update");
        }
    }
    assert_eq!(answered(&answer).expect("complete flexible readback")["done"], true);
    let object = object_mut(&mut world);
    assert_eq!(object.volume.path.curve_type, LL_PCODE_PATH_FLEXIBLE);
    assert_eq!(object.update_flags & (FLAGS_PHANTOM | FLAGS_USE_PHYSICS), FLAGS_PHANTOM);
    assert_eq!(object.click_action, CLICK_ACTION_TOUCH);
    assert_eq!(object.extra.flexible.expect("flexible params").gravity, 0.5);
    let mut args = link_read(&mut desk, &world, the_box(), now);
    args["kind"] = json!("flexible");
    args["changes"] = json!({"enabled":false});
    args["client_request_id"] = json!("feature-flex-off");
    let (change, answer) = call(FEATURE, args);
    desk.take(change, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    for command in std::iter::once(&send.command).chain(&send.followups) {
        for event in sim.reply(&world, command) {
            let _ = world.apply(event);
        }
        desk.tick_reads(&world, now);
    }
    assert_eq!(answered(&answer).expect("flexible disabled")["done"], true);
    let object = object_mut(&mut world);
    assert_eq!(object.volume.path.curve_type, LL_PCODE_PATH_LINE);
    assert!(object.extra.flexible.is_none());
    assert_eq!(object.update_flags & FLAGS_PHANTOM, 0);
}

#[test]
fn probe_conversion_matches_native_shape_flags_and_transparency() {
    use crate::build::edits::{FLAGS_PHANTOM, PROBE_BOX, PROBE_MIRROR, PROBE_UPDATE};
    use folderstorm_mcp_bridge::protocol::building::FEATURE;
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let now = Instant::now();
    let mut args = link_read(&mut desk, &world, the_box(), now);
    args["kind"] = json!("reflection_probe");
    args["changes"] = json!({"enabled":true,"shape":"box","mode":"mirror_everything"});
    args["client_request_id"] = json!("probe-convert");
    let (change, answer) = call(FEATURE, args);
    desk.take(change, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    assert!(matches!(
        &send.command,
        BuildCmd::SetExtraParam {
            param_type: aurora_prim::extra::PARAMS_REFLECTION_PROBE,
            ..
        }
    ));
    assert_eq!(send.followups.len(), 3);
    let commands = std::iter::once(&send.command).chain(&send.followups).collect::<Vec<_>>();
    for (index, command) in commands.iter().enumerate() {
        for event in sim.reply(&world, command) {
            let _ = world.apply(event);
        }
        desk.tick_reads(&world, now);
        if index + 1 < commands.len() {
            assert!(answer.try_recv().is_err(), "partial probe update");
        }
    }
    assert_eq!(answered(&answer).expect("probe readback")["done"], true);
    let object = object_mut(&mut world);
    assert_eq!(object.update_flags & FLAGS_PHANTOM, FLAGS_PHANTOM);
    assert_eq!(object.volume.to_raw(), crate::build::shapes::shapes()[0].raw());
    let probe = object.extra.reflection_probe.expect("probe");
    assert_eq!(probe.flags & (PROBE_BOX | PROBE_UPDATE), PROBE_BOX | PROBE_UPDATE);
    assert_ne!(probe.flags & PROBE_MIRROR, 0);
    let count = aurora_prim::volume::num_faces(&object.volume);
    assert!(
        object.te.as_ref().expect("texture entry").faces[..count]
            .iter()
            .all(|face| face.color[3] == 0.0)
    );
    let mut denied = link_read(&mut desk, &world, the_box(), now);
    denied["kind"] = json!("reflection_probe");
    denied["changes"] = json!({"shape":"sphere"});
    denied["client_request_id"] = json!("probe-invalid-shape");
    assert_eq!(code(plan(&mut desk, &world, FEATURE, denied, now)), ErrorCode::NotAllowed);
}

#[test]
fn native_arrangement_verifies_each_rotated_root_and_uses_native_grid() {
    use folderstorm_mcp_bridge::protocol::building::{ALIGN, SNAP};
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let now = Instant::now();
    let roots = demo_roots(&mut world, 3);
    let targets = roots.iter().map(|id| link_read(&mut desk, &world, *id, now)).collect::<Vec<_>>();
    let (change, answer) = call(
        ALIGN,
        json!({"targets":targets,"axis":"x","direction":"min","force":true,"client_request_id":"align-roots"}),
    );
    desk.take(change, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    let BuildCmd::Transform { handle, updates } = &send.command else {
        panic!("native transform set")
    };
    assert!(updates.len() >= 2 && updates.iter().all(|update| update.linked && update.rotation.is_none()));
    let first = BuildCmd::Transform {
        handle: *handle,
        updates: vec![updates[0]],
    };
    for event in sim.reply(&world, &first) {
        let _ = world.apply(event);
    }
    desk.tick_reads(&world, now);
    assert!(answer.try_recv().is_err(), "partial update must not confirm alignment");
    let remainder = BuildCmd::Transform {
        handle: *handle,
        updates: updates[1..].to_vec(),
    };
    for event in sim.reply(&world, &remainder) {
        let _ = world.apply(event);
    }
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("alignment observed")["done"], true);
    let targets = roots.iter().map(|id| link_read(&mut desk, &world, *id, now)).collect::<Vec<_>>();
    let (change, answer) = call(
        SNAP,
        json!({"targets":targets,"grid_resolution":0.6,"client_request_id":"snap-roots"}),
    );
    desk.take(change, &ctx(&world), now);
    let send = sent(run(&mut desk, &world, now));
    let BuildCmd::Transform { handle, updates } = &send.command else {
        panic!("native grid snap")
    };
    let offset = world.region_offset(*handle).expect("region offset");
    for update in updates {
        let idx = world
            .objects
            .index_of(&crate::world::objects::ObjKey {
                region: *handle,
                local_id: update.local_id,
            })
            .expect("target root");
        let pos = world.objects.get(idx).expect("root").position;
        assert_eq!(update.position, Some(crate::build::ui::snap_xy_position(pos, offset, 0.6)));
    }
    for event in sim.reply(&world, &send.command) {
        let _ = world.apply(event);
    }
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("snap observed")["done"], true);
}
