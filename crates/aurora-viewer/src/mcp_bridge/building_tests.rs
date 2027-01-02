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
    // Effective Move must still be checked when a new flag arrives.
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let rev = revision(&mut desk, &world, now);
    object_mut(&mut world).update_flags &= !crate::ui::context::flags::OBJECT_MOVE;
    let args = json!({"object_id": the_box(), "revision": rev, "position": [p.x, p.y, p.z + 0.1], "client_request_id": "x-3"});
    assert_eq!(code(plan(&mut desk, &world, TRANSFORM, args, now)), ErrorCode::NotAllowed);
}

#[test]
fn physical_root_moves_with_native_permissions_without_changing_occupant_or_physics() {
    use crate::build::edits::FLAGS_USE_PHYSICS;
    let now = Instant::now();
    for occupied in [false, true] {
        let mut world = plaza();
        let region = world.main_region.expect("region");
        let position = position(&world);
        object_mut(&mut world).update_flags |= FLAGS_USE_PHYSICS;
        object_mut(&mut world).velocity = Vec3::X;
        if occupied {
            let size = object_mut(&mut world).scale;
            for event in crate::demo::sit_on_prim(BOX_LOCAL, the_box(), size) {
                let _ = world.apply(event);
            }
        }
        assert_eq!(world.main_region, Some(region));
        let occupant = world
            .objects
            .index_of_uuid(&DEMO_AGENT)
            .and_then(|idx| world.objects.get(idx))
            .map(|avatar| (avatar.parent_id, avatar.position, avatar.rotation));
        assert_eq!(occupant.is_some_and(|(parent, _, _)| parent == BOX_LOCAL), occupied);
        let flags = object_mut(&mut world).update_flags;
        let mut desk = desk_with(allow_all());
        let read = read(&mut desk, &world, now).expect("physical read");
        let rev = read["revision"].clone();
        let args = json!({"object_id":the_box(),"revision":rev,"scale":[1,1,1],"client_request_id":"physical-scale"});
        assert_eq!(code(plan(&mut desk, &world, TRANSFORM, args, now)), ErrorCode::NotAllowed);
        let target = position + Vec3::Z;
        let rotation = glam::Quat::from_rotation_z(0.6);
        let (change, answer) = call(
            TRANSFORM,
            json!({"object_id":the_box(),"revision":rev,"position":target.to_array(),"rotation":rotation.to_array(),"client_request_id":"physical-root"}),
        );
        desk.take(change, &ctx(&world), now);
        let sent = sent(run(&mut desk, &world, now));
        assert!(
            matches!(&sent.command, BuildCmd::Transform { updates, .. } if updates.len()==1 && updates[0].linked && updates[0].scale.is_none())
        );
        assert_eq!(object_mut(&mut world).position, position);
        assert_eq!(object_mut(&mut world).velocity, Vec3::X);
        assert!(answer.try_recv().is_err());
        echo(&mut world, &sent.command);
        desk.tick_reads(&world, now);
        let result = answered(&answer).expect("observed physical movement");
        assert_eq!(result["done"], true);
        assert_eq!(result["physical_motion"]["momentum"], "unknown");
        assert_eq!(object_mut(&mut world).position, target);
        assert_eq!(object_mut(&mut world).update_flags, flags);
        assert_eq!(
            world
                .objects
                .index_of_uuid(&DEMO_AGENT)
                .and_then(|idx| world.objects.get(idx))
                .map(|avatar| (avatar.parent_id, avatar.position, avatar.rotation)),
            occupant
        );
    }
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
fn rez_primitive_supports_every_native_parametric_create_shape() {
    let world = plaza();
    let now = Instant::now();
    let at = world.agent.position + Vec3::X;
    let templates = crate::build::shapes::shapes();
    for (name, index) in [
        ("cube", 0),
        ("box", 0),
        ("prism", 1),
        ("pyramid", 2),
        ("tetrahedron", 3),
        ("cylinder", 4),
        ("half_cylinder", 5),
        ("cone", 6),
        ("half_cone", 7),
        ("sphere", 8),
        ("half_sphere", 9),
        ("torus", 10),
        ("tube", 11),
        ("ring", 12),
    ] {
        let mut desk = desk_with(allow_all());
        let rotation = glam::Quat::from_rotation_z(0.5);
        let (command, _answer) = call(
            REZ_PRIMITIVE,
            json!({
                "shape": name, "position": at.to_array(), "rotation": rotation.to_array(),
                "scale": [0.5, 0.6, 0.7], "client_request_id": format!("rez-{name}")
            }),
        );
        desk.take(command, &ctx(&world), now);
        let sent = sent(run(&mut desk, &world, now));
        let BuildCmd::Add(prim) = sent.command else {
            panic!("native ObjectAdd for {name}")
        };
        assert_eq!(prim.shape, templates[index].raw(), "{name}");
        assert!(prim.rotation.dot(rotation).abs() > 0.99999, "{name}");
        assert_eq!(prim.scale, Vec3::new(0.5, 0.6, 0.7));
    }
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
    args["shape"] = json!("not_a_primitive");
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
fn viewport_cancel_refuses_a_queued_transform_without_a_grid_mutation() {
    let world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let rev = revision(&mut desk, &world, now);
    let target = position(&world) + Vec3::Z * 0.2;
    let (pending, answer) = call(
        TRANSFORM,
        json!({"object_id":the_box(),"revision":rev,"position":target.to_array(),"client_request_id":"cancel-viewport"}),
    );
    desk.take(pending, &ctx(&world), now);
    assert!(answer.try_recv().is_err(), "queued but unsent");
    desk.cancel_activity();
    assert_eq!(code(answered(&answer)), ErrorCode::Cancelled);
    assert!(run(&mut desk, &world, now).is_none());
    // A newly authorised call after cancellation remains possible.
    desk.set_permissions(allow_all());
    let row = read(&mut desk, &world, now).expect("fresh read");
    assert_eq!(row["position"], json!(position(&world).to_array()));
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
fn mcp_recording_runs_without_polling_updates_cadence_and_finalizes_in_demo() {
    use folderstorm_mcp_bridge::protocol::recording;
    let now = Instant::now();
    let mut world = plaza();
    object_mut(&mut world).owner_id = DEMO_AGENT;
    object_mut(&mut world).velocity = Vec3::new(3.0, 4.0, 0.0);
    let mut desk = desk_with(allow_all());
    let session = format!("vs-{}", Uuid::new_v4().simple());
    desk.set_login(1, Some(session.clone()));
    let mut view = ctx(&world);
    view.viewer_session = Some(session.clone());
    let config = json!({"tracks":[
        {"track_id":"fast","object_id":the_box(),"fields":["transform.position","motion.reported_position","motion.predicted_position","motion.speed","motion.velocity","motion.full_update_serial","object.parent_id","object.root_id","transform.region_position","transform.region_rotation","transform.scale"],"cadence":{"mode":"hz","hz":2}},
        {"track_id":"slow","object_id":the_box(),"fields":["transform.scale"],"cadence":{"mode":"hz","hz":1}}
    ],"duration_ms":30000,"capture_controls":true});
    let create_args = json!({"viewer_session":session,"client_request_id":"test-recording","config":config});
    let (create, answer) = call(recording::CREATE, create_args.clone());
    desk.take(create, &view, now);
    let created = answered(&answer).expect("create");
    assert_eq!(created["phase"], "created");
    let recording_id = created["recording_id"].clone();
    let args = json!({"viewer_session":session,"recording_id":recording_id});
    let (repeat, answer) = call(recording::CREATE, create_args);
    desk.take(repeat, &view, now);
    assert_eq!(answered(&answer).expect("idempotent create")["recording_id"], recording_id);
    let (start, answer) = call(recording::START, args.clone());
    desk.take(start, &view, now);
    assert_eq!(answered(&answer).expect("start")["phase"], "running");
    let (arm, answer) = call(
        recording::TRIGGERS,
        json!({"viewer_session":session,"recording_id":recording_id,"action":"arm","rules":[{"id":"speed","predicates":[{"track_id":"fast","field":"motion.speed","condition":{"kind":"above","threshold":4.0,"hysteresis":0.5}}],"combine":"all","debounce_us":100000,"cooldown_us":1000000,"max_age_us":1000000,"pre_us":1000000,"post_us":1000000}]}),
    );
    desk.take(arm, &view, now);
    assert_eq!(answered(&answer).expect("trigger armed")["armed"], true);
    let (early_delete, answer) = call(recording::DELETE, args.clone());
    desk.take(early_delete, &view, now);
    assert_eq!(code(answered(&answer)), ErrorCode::Busy);
    for step in 0..300 {
        let instant = now + Duration::from_millis(step * 100);
        if step == 10 {
            use aurora_net::control;
            use folderstorm_mcp_bridge::recording::ControlState;
            let throttle_brake = ControlState {
                requested_flags: control::AT_POS | control::STOP,
                prepared_flags: control::AT_POS | control::STOP,
                captured_flags: control::AT_POS,
                focused: true,
                seated: true,
                ..ControlState::default()
            };
            assert!(desk.recording_controls_enabled());
            desk.record_control_state(throttle_brake, instant);
            desk.record_control_state(
                ControlState {
                    pad_yaw_millirad_per_sec: 5,
                    ..throttle_brake
                },
                instant + Duration::from_millis(10),
            );
        }
        if step == 12 {
            use aurora_net::control;
            desk.record_control_state(
                folderstorm_mcp_bridge::recording::ControlState {
                    requested_flags: control::TURN_RIGHT,
                    prepared_flags: control::YAW_NEG,
                    focused: true,
                    seated: true,
                    ..Default::default()
                },
                instant,
            );
        }
        if step == 13 {
            desk.record_control_state(
                folderstorm_mcp_bridge::recording::ControlState {
                    focused: false,
                    seated: true,
                    ..Default::default()
                },
                instant,
            );
        }
        if step == 80 {
            let marker_args = json!({"viewer_session":session,"recording_id":recording_id,
                "client_request_id":"impact-1","elapsed_us":7_500_000,"text":"External impact",
                "tags":["impact"],"severity":"warning","exclusion_reason":"Unmatched external collision"});
            let (mark, answer) = call(recording::MARK, marker_args.clone());
            desk.take(mark, &view, instant);
            let marked = answered(&answer).expect("delayed marker");
            assert_eq!(marked["marker"]["elapsed_us"], 7_500_000);
            assert_eq!(marked["marker"]["submitted_us"], 8_000_000);
            let (duplicate, answer) = call(recording::MARK, marker_args.clone());
            desk.take(duplicate, &view, instant);
            assert_eq!(answered(&answer).expect("idempotent marker")["marker"], marked["marker"]);
            let mut conflict = marker_args;
            conflict["text"] = json!("different annotation");
            let (different, answer) = call(recording::MARK, conflict);
            desk.take(different, &view, instant);
            assert_eq!(code(answered(&answer)), ErrorCode::Conflict);
        }
        if step == 120 {
            let (mark, answer) = call(
                recording::MARK,
                json!({"viewer_session":session,"recording_id":recording_id,
                "client_request_id":"baseline-1","text":"Baseline recovery","tags":["baseline"]}),
            );
            desk.take(mark, &view, instant);
            assert_eq!(answered(&answer).expect("current marker")["marker"]["sequence"], 3);
        }
        if step == 100 {
            let (update, answer) = call(
                recording::UPDATE,
                json!({"viewer_session":session,"recording_id":recording_id,"track_id":"slow","cadence":{"mode":"hz","hz":2}}),
            );
            desk.take(update, &view, instant);
            assert_eq!(answered(&answer).expect("update")["configuration_revision"], 2);
        }
        desk.tick_reads(&world, instant);
        // Let the background writer drain while advancing the deterministic
        // demo clock; no MCP reads or requests drive the sampling loop.
        std::thread::sleep(Duration::from_millis(1));
    }
    let end = now + Duration::from_secs(30);
    desk.tick_reads(&world, end);
    let mut last = json!(null);
    for _ in 0..300 {
        let (status, answer) = call(recording::STATUS, args.clone());
        desk.take(status, &view, end);
        last = answered(&answer).expect("status");
        if last["storage"]["finalized"] == true {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(last["phase"], "stopped");
    assert_eq!(last["stop_reason"], "duration_complete");
    assert_eq!(last["tracks"]["fast"]["due"], 60);
    assert_eq!(last["track_rates"]["fast"]["requested_max_hz"], 2.0);
    assert!(last["track_rates"]["fast"]["committed_hz"].as_f64().expect("actual rate") > 0.0);

    assert_eq!(last["tracks"]["slow"]["due"], 49);
    assert_eq!(last["storage"]["finalized"], true);
    assert_eq!(last["storage"]["markers_written"], 3);
    let (trigger_status, answer) = call(
        recording::TRIGGERS,
        json!({"viewer_session":session,"recording_id":recording_id,"action":"status"}),
    );
    desk.take(trigger_status, &view, end);
    let trigger_status = answered(&answer).expect("trigger status");
    assert_eq!(trigger_status["windows"].as_array().expect("windows").len(), 1);
    assert_eq!(trigger_status["windows"][0]["post_complete"], true);
    assert_eq!(trigger_status["windows"][0]["marker_queued"], true);
    assert_eq!(last["storage"]["control_events_written"], 3);
    assert_eq!(last["controls"]["accepted_events"], 3);
    assert_eq!(last["controls"]["coalesced_analog_observations"], 1);
    let (controls, answer) = call(
        recording::EVENTS,
        json!({"viewer_session":session,"recording_id":recording_id,
        "kind":"controls","start_us":1_000_000,"end_us":2_000_000,"limit":2}),
    );
    desk.take(controls, &view, end);
    let controls = answered(&answer).expect("committed controls");
    assert_eq!(controls["kind"], "controls");
    assert_eq!(
        controls["events"][0]["control"]["state"]["requested_flags"],
        aurora_net::control::AT_POS | aurora_net::control::STOP
    );
    assert_eq!(
        controls["events"][1]["control"]["state"]["prepared_flags"],
        aurora_net::control::YAW_NEG
    );
    assert_eq!(controls["events"][0]["committed"], true);
    let (release, answer) = call(
        recording::EVENTS,
        json!({"viewer_session":session,"recording_id":recording_id,
        "kind":"controls","after_sequence":controls["next_after_sequence"]}),
    );
    desk.take(release, &view, end);
    let release = answered(&answer).expect("focus release");
    assert_eq!(release["events"][0]["control"]["state"]["focused"], false);
    assert_eq!(release["events"][0]["control"]["state"]["requested_flags"], 0);
    assert!(release["events"][0]["control"]["state"].get("text").is_none());

    assert!(last["sampling_work"]["due_frames"].as_u64().expect("measured frames") > 0);
    assert!(last["tracks"]["fast"]["sampling_attempts"].as_u64().expect("attempts") > 0);
    assert!(
        last["storage"]["peak_queue_depth"].as_u64().expect("queue peak") <= folderstorm_mcp_bridge::recording_store::QUEUE_CAPACITY as u64
    );

    let (events, answer) = call(
        recording::EVENTS,
        json!({"viewer_session":session,"recording_id":recording_id,
        "start_us":7_000_000,"end_us":8_000_000,"tag":"impact","severity":"warning"}),
    );
    desk.take(events, &view, end);
    let event_page = answered(&answer).expect("committed markers");
    assert_eq!(event_page["events"].as_array().expect("one filtered marker").len(), 1);
    assert_eq!(event_page["events"][0]["committed"], true);
    assert_eq!(
        event_page["events"][0]["marker"]["exclusion_reason"],
        "Unmatched external collision"
    );
    let (first_event, answer) = call(
        recording::EVENTS,
        json!({"viewer_session":session,"recording_id":recording_id,"limit":1}),
    );
    desk.take(first_event, &view, end);
    let first_event = answered(&answer).expect("first marker page");
    assert_eq!(first_event["next_after_sequence"], 1);
    let (second_event, answer) = call(
        recording::EVENTS,
        json!({"viewer_session":session,"recording_id":recording_id,
        "limit":1,"after_sequence":first_event["next_after_sequence"]}),
    );
    desk.take(second_event, &view, end);
    assert_eq!(answered(&answer).expect("second marker page")["events"][0]["marker"]["sequence"], 2);

    assert!(last["storage"]["error"].is_null());
    assert_eq!(
        last["storage"]["samples_written"],
        last["tracks"]["fast"]["queued"].as_u64().expect("queued") + last["tracks"]["slow"]["queued"].as_u64().expect("queued")
    );
    let root = super::recording::session_root(&world, &session);
    let window = folderstorm_mcp_bridge::recording_store::read_track_interval(
        &root,
        recording_id.as_str().expect("recording id"),
        "fast",
        0,
        30_000_000,
        128,
    )
    .expect("reconstruct stored motion track");
    let snapshot = window.samples.iter().find_map(|s| s.snapshot.as_ref()).expect("recorded snapshot");
    use folderstorm_mcp_bridge::object_properties::{Frame, Source};
    assert_eq!(snapshot.fields["motion.predicted_position"].source, Some(Source::Predicted));
    assert_eq!(snapshot.fields["motion.predicted_position"].frame, Some(Frame::Region));
    assert_eq!(snapshot.fields["motion.reported_position"].source, Some(Source::ViewerState));
    assert_eq!(snapshot.fields["motion.speed"].value, Some(json!(5.0)));
    assert!(
        snapshot.fields["motion.full_update_serial"]
            .value
            .as_ref()
            .and_then(Value::as_u64)
            .unwrap_or(0)
            > 0
    );

    let mut query_args = json!({"viewer_session":session,"recording_id":recording_id,"track_id":"fast",
        "start_us":0,"end_us":30_000_000,"limit":2,"fields":["motion.speed"]});
    let request_page = |desk: &mut Desk, query_args: Value| {
        let (query, answer) = call(recording::QUERY, query_args);
        desk.take(query, &view, end);
        for _ in 0..300 {
            desk.tick_reads(&world, end);
            if let Ok(result) = answer.try_recv() {
                return result.expect("query result");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("query worker did not complete");
    };
    let mut summary_args = json!({"viewer_session":session,"recording_id":recording_id,"track_id":"fast","start_us":0,"end_us":30_000_000,"summary":{"field":"motion.speed","buckets":8,"exclude":[{"start_us":7_500_000,"end_us":7_500_000,"reason":"Unmatched external collision"}]}});
    let summarized = request_page(&mut desk, summary_args.clone());
    let summary = &summarized["summary"];
    let excluded = window.samples.iter().filter(|sample| sample.timing.elapsed_us == 7_500_000).count();
    assert_eq!(excluded, 1);
    assert_eq!(summary["coverage"]["excluded"], excluded);
    assert_eq!(summary["count"], window.samples.len() - excluded);
    assert_eq!(summary["percentiles"]["p50"], json!(5.0));
    assert_eq!(summary["minimum"]["value"], json!(5.0));
    assert_eq!(summary["maximum"]["value"], json!(5.0));
    assert_eq!(summary["raw_evidence_retained"], true);
    let raw = request_page(
        &mut desk,
        json!({"viewer_session":session,"recording_id":recording_id,"track_id":"fast","start_us":7_500_000,"end_us":7_500_000,"fields":["motion.speed"]}),
    );
    assert_eq!(raw["samples"][0]["snapshot"]["fields"]["motion.speed"]["value"], json!(5.0));
    summary_args["summary"]["source"] = json!("script_reported");
    let filtered = request_page(&mut desk, summary_args);
    assert_eq!(filtered["summary"]["count"], 0);
    assert_eq!(filtered["summary"]["coverage"]["filtered"], window.samples.len() - excluded);
    let components = request_page(
        &mut desk,
        json!({"viewer_session":session,"recording_id":recording_id,"track_id":"fast","start_us":0,"end_us":30_000_000,"summary":{"field":"motion.velocity","motion_metric":"component_x"}}),
    );
    assert_eq!(components["summary"]["motion_analysis"]["source"], "calculated");
    assert_eq!(components["summary"]["minimum"]["value"], json!(3.0));
    assert_eq!(components["summary"]["maximum"]["value"], json!(3.0));
    assert_eq!(components["summary"]["units"], "m/s");
    let invalid_summary = json!({"viewer_session":session,"recording_id":recording_id,"track_id":"fast","start_us":0,"end_us":30_000_000,"summary":{"field":"motion.velocity","motion_metric":"jerk"}});
    let (request, answer) = call(recording::QUERY, invalid_summary);
    desk.take(request, &view, end);
    assert_eq!(code(answered(&answer)), ErrorCode::InvalidArguments);

    let first = request_page(&mut desk, query_args.clone());
    assert_eq!(first["truncated"], true);
    assert_eq!(first["samples"].as_array().expect("page").len(), 2);
    assert_eq!(first["samples"][0]["snapshot"]["fields"]["motion.speed"]["value"], json!(5.0));
    assert!(first["samples"][0]["snapshot"]["fields"].get("transform.position").is_none());
    query_args["after_sequence"] = first["next_after_sequence"].clone();
    let next = request_page(&mut desk, query_args.clone());
    assert!(next["samples"][0]["timing"]["sequence"].as_u64().expect("sequence") > first["last_sequence"].as_u64().expect("cursor"));
    assert_eq!(next["storage_finalized_at_request"], true);

    let compare_args = json!({"viewer_session":session,"field":"motion.speed",
        "baseline":{"recording_id":recording_id,"track_id":"fast","anchor":{"kind":"marker","sequence":2}},
        "candidate":{"recording_id":recording_id,"track_id":"fast","anchor":{"kind":"control","sequence":1}},
        "start_offset_us":0,"step_us":500000,"points":3,"max_distance_us":100000,"tolerance":0.0,"minimum_coverage":1.0});
    let (comparison, answer) = call(recording::COMPARE, compare_args);
    desk.take(comparison, &view, end);
    let mut compared = None;
    for _ in 0..300 {
        desk.tick_reads(&world, end);
        if let Ok(result) = answer.try_recv() {
            compared = Some(result.expect("comparison"));
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let compared = compared.expect("comparison worker completed");
    assert_eq!(compared["status"], "pass");
    assert_eq!(compared["matched_points"], 3);
    assert_eq!(compared["baseline_context"]["anchor_us"], 7_500_000);
    assert_eq!(compared["candidate_context"]["anchor_us"], 1_000_000);
    assert_eq!(compared["rows"][1]["delta"], 0.0);

    let export_args = json!({"viewer_session":session,"recording_id":recording_id,"track_id":"fast","fields":["motion.speed"],"start_us":7_000_000,"end_us":8_000_000,"limit":3,"format":"archive"});
    let (export, answer) = call(recording::EXPORT, export_args);
    desk.take(export, &view, end);
    let mut exported = None;
    for _ in 0..300 {
        desk.tick_reads(&world, end);
        if let Ok(result) = answer.try_recv() {
            exported = Some(result.expect("export"));
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let exported = exported.expect("export worker completed");
    let payload = exported["payload"].as_str().expect("archive payload");
    use sha2::{Digest, Sha256};
    let expected: String = Sha256::digest(payload.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(exported["sha256"], expected);
    assert!(!payload.contains(&the_box().to_string()));
    assert!(!payload.contains("Unmatched external collision"));
    assert!(!payload.contains("External impact"));
    let reopened: Value = serde_json::from_str(payload).expect("portable archive");
    assert_eq!(reopened["manifest"]["context"]["markers"][0]["elapsed_us"], 7_500_000);
    assert_eq!(reopened["samples"][0]["fields"]["motion.speed"]["value"], 5.0);
    assert!(reopened["samples"][0].get("snapshot").is_none());
    let mut clean_desk = desk_with(allow_all());
    let clean_session = format!("vs-{}", Uuid::new_v4().simple());
    clean_desk.set_login(1, Some(clean_session.clone()));
    let mut clean_view = ctx(&world);
    clean_view.viewer_session = Some(clean_session.clone());
    let (import, answer) = call(
        recording::ARCHIVE,
        json!({"viewer_session":clean_session,"action":"open","payload":payload,"sha256":expected}),
    );
    clean_desk.take(import, &clean_view, end);
    let imported = answered(&answer).expect("reopened in independent session");
    assert_eq!(imported["archive"]["samples"], reopened["samples"]);
    assert_eq!(imported["archive"]["manifest"], reopened["manifest"]);
    assert_eq!(imported["world_objects_bound"], false);
    let archive_id = imported["archive_id"].clone();
    let (close, answer) = call(
        recording::ARCHIVE,
        json!({"viewer_session":clean_session,"action":"close","archive_id":archive_id}),
    );
    clean_desk.take(close, &clean_view, end);
    assert_eq!(answered(&answer).expect("archive closed")["closed"], true);
    clean_desk.close();

    let (revoked, answer) = call(recording::QUERY, query_args);
    desk.take(revoked, &view, end);
    let mut denied = plaza();
    let prim = object_mut(&mut denied);
    prim.owner_id = STRANGER;
    prim.update_flags &=
        !(crate::ui::context::flags::OBJECT_YOU_OWNER | crate::ui::context::flags::OBJECT_MOVE | crate::ui::context::flags::OBJECT_MODIFY);
    let mut refusal = None;
    for _ in 0..300 {
        desk.tick_reads(&denied, end);
        if let Ok(result) = answer.try_recv() {
            refusal = Some(result);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(code(refusal.expect("reauthorized reply")), ErrorCode::PermissionDenied);
    let (open, answer) = call(
        recording::REPLAY,
        json!({"viewer_session":session,"action":"open",
        "tracks":[{"recording_id":recording_id,"track_id":"fast","marker_sequence":2}],
        "start_offset_us":0,"duration_us":1_000_000,"max_gap_us":600_000,"stream":"stored"}),
    );
    desk.take(open, &view, end);
    assert_eq!(answered(&answer).expect("open replay")["phase"], "loading");
    let mut status = json!(null);
    for _ in 0..300 {
        desk.tick_reads(&world, end);
        let (request, answer) = call(recording::REPLAY, json!({"viewer_session":session,"action":"status"}));
        desk.take(request, &view, end);
        status = answered(&answer).expect("replay status");
        if status["phase"] != "loading" {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(status["phase"], "paused");
    let (seek, answer) = call(
        recording::REPLAY,
        json!({"viewer_session":session,"action":"seek","offset_us":500_000}),
    );
    desk.take(seek, &view, end);
    let seek = answered(&answer).expect("seek replay");
    assert_eq!(seek["cursor_us"], 500_000);
    assert_eq!(seek["tracks"][0]["available"], true);
    assert!(seek["tracks"][0]["last_observed_local_control"].is_null());
    let (step, answer) = call(recording::REPLAY, json!({"viewer_session":session,"action":"step","reverse":true}));
    desk.take(step, &view, end);
    assert!(answered(&answer).expect("step replay")["cursor_us"].as_u64().expect("cursor") < 500_000);
    let (close, answer) = call(recording::REPLAY, json!({"viewer_session":session,"action":"close"}));
    desk.take(close, &view, end);
    assert_eq!(answered(&answer).expect("close replay")["phase"], "closed");
    let (open, answer) = call(
        recording::REPLAY,
        json!({"viewer_session":session,"action":"open","tracks":[{"recording_id":recording_id,
        "track_id":"fast","anchor_us":1_000_000}],"start_offset_us":0,"duration_us":1_000_000,
        "max_gap_us":600_000,"stream":"stored"}),
    );
    desk.take(open, &view, end);
    assert_eq!(answered(&answer).expect("control replay")["phase"], "loading");
    for _ in 0..300 {
        desk.tick_reads(&world, end);
        let (request, answer) = call(recording::REPLAY, json!({"viewer_session":session,"action":"status"}));
        desk.take(request, &view, end);
        status = answered(&answer).expect("control replay status");
        if status["phase"] != "loading" {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(status["phase"], "paused");
    assert_eq!(status["tracks"][0]["last_observed_local_control"]["sequence"], 1);
    assert_eq!(
        status["tracks"][0]["last_observed_local_control"]["state"]["requested_flags"],
        aurora_net::control::AT_POS | aurora_net::control::STOP
    );
    let (seek, answer) = call(
        recording::REPLAY,
        json!({"viewer_session":session,"action":"seek","offset_us":300_000}),
    );
    desk.take(seek, &view, end);
    let seek = answered(&answer).expect("seek release");
    assert_eq!(seek["tracks"][0]["last_observed_local_control"]["sequence"], 3);
    assert_eq!(seek["tracks"][0]["last_observed_local_control"]["state"]["focused"], false);
    let (close, answer) = call(recording::REPLAY, json!({"viewer_session":session,"action":"close"}));
    desk.take(close, &view, end);
    assert_eq!(answered(&answer).expect("close control replay")["phase"], "closed");

    let (stop, answer) = call(recording::STOP, args.clone());
    desk.take(stop, &view, end);
    assert_eq!(answered(&answer).expect("repeat stop")["stop_reason"], "duration_complete");
    let other = format!("vs-{}", Uuid::new_v4().simple());
    let (wrong, answer) = call(recording::DELETE, json!({"viewer_session":other,"recording_id":recording_id}));
    desk.take(wrong, &view, end);
    assert_eq!(code(answered(&answer)), ErrorCode::NotReady);
    let (delete, answer) = call(recording::DELETE, args.clone());
    desk.take(delete, &view, end);
    assert_eq!(answered(&answer).expect("delete request")["deleting"], true);
    for _ in 0..300 {
        desk.tick_reads(&world, end);
        let (delete, answer) = call(recording::DELETE, args.clone());
        desk.take(delete, &view, end);
        if answered(&answer).expect("delete progress")["deleted"] == true {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("isolated recording deletion did not finish");
}

#[test]
fn native_trigger_burst_journals_faster_rate_and_restores_base_cadence() {
    use folderstorm_mcp_bridge::protocol::recording;
    let now = Instant::now();
    let mut world = plaza();
    object_mut(&mut world).owner_id = DEMO_AGENT;
    object_mut(&mut world).velocity = Vec3::new(5.0, 0.0, 0.0);
    let mut desk = desk_with(allow_all());
    let session = format!("vs-{}", Uuid::new_v4().simple());
    desk.set_login(1, Some(session.clone()));
    let mut view = ctx(&world);
    view.viewer_session = Some(session.clone());
    let (create, answer) = call(
        recording::CREATE,
        json!({"viewer_session":session,"client_request_id":"burst-fixture","config":{"duration_ms":2000,"tracks":[{"track_id":"root","object_id":the_box(),"fields":["motion.speed"],"cadence":{"mode":"hz","hz":2}}]}}),
    );
    desk.take(create, &view, now);
    let id = answered(&answer).expect("create")["recording_id"].clone();
    let args = json!({"viewer_session":session,"recording_id":id});
    let (arm, answer) = call(
        recording::TRIGGERS,
        json!({"viewer_session":session,"recording_id":id,"action":"arm","rules":[{"id":"speed","predicates":[{"track_id":"root","field":"motion.speed","condition":{"kind":"above","threshold":4.0,"hysteresis":0.5}}],"combine":"all","debounce_us":0,"cooldown_us":1000000,"max_age_us":1000000,"pre_us":0,"post_us":800000,"burst":{"track_id":"root","cadence":{"mode":"hz","hz":10},"duration_us":500000}}]}),
    );
    desk.take(arm, &view, now);
    assert_eq!(answered(&answer).expect("arm")["armed"], true);
    let (start, answer) = call(recording::START, args.clone());
    desk.take(start, &view, now);
    assert_eq!(answered(&answer).expect("start")["phase"], "running");
    for step in 0..21 {
        desk.tick_reads(&world, now + Duration::from_millis(step * 100));
        std::thread::sleep(Duration::from_millis(2));
    }
    let end = now + Duration::from_secs(2);
    let mut status = Value::Null;
    for _ in 0..300 {
        let (request, answer) = call(recording::STATUS, args.clone());
        desk.take(request, &view, end);
        status = answered(&answer).expect("status");
        if status["storage"]["finalized"] == true {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(status["storage"]["finalized"], true);
    assert_eq!(status["configuration_revision"], 3);
    assert_eq!(status["config"]["tracks"][0]["cadence"], json!({"mode":"hz","hz":2}));
    let (request, answer) = call(
        recording::TRIGGERS,
        json!({"viewer_session":session,"recording_id":id,"action":"status"}),
    );
    desk.take(request, &view, end);
    let trigger = answered(&answer).expect("coverage");
    assert!(trigger["burst_error"].is_null());
    assert_eq!(trigger["active_burst_baselines"], json!({}));
    let window = &trigger["windows"][0]["window"];
    assert_eq!(window["tracks"]["root"]["post"]["available_snapshots"], 5);
    assert_eq!(window["tracks"]["root"]["post"]["last_us"], 500000);
    let root = super::recording::session_root(&world, &session);
    let raw =
        folderstorm_mcp_bridge::recording_store::read_track_interval(&root, id.as_str().expect("recording id"), "root", 0, 2_000_000, 32)
            .expect("original timestamps");
    assert!(
        raw.samples
            .iter()
            .any(|sample| sample.timing.configuration_revision == 2 && sample.timing.elapsed_us == 100000)
    );
    assert!(
        raw.samples
            .iter()
            .any(|sample| sample.timing.configuration_revision == 3 && sample.timing.elapsed_us == 1000000)
    );
    let (delete, answer) = call(recording::DELETE, args.clone());
    desk.take(delete, &view, end);
    assert_eq!(answered(&answer).expect("delete")["deleting"], true);
    for _ in 0..300 {
        desk.tick_reads(&world, end);
        let (request, answer) = call(recording::DELETE, args.clone());
        desk.take(request, &view, end);
        if answered(&answer).expect("delete progress")["deleted"] == true {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("owned recording deletion did not finish");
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

    use folderstorm_mcp_bridge::object_properties::{Frame, Source};
    use folderstorm_mcp_bridge::recording::{Cadence, Delta, TrackConfig};
    let track = TrackConfig {
        track_id: "child".into(),
        object_id: ids[2].to_string(),
        fields: [
            "object.root_id",
            "object.parent_id",
            "motion.predicted_position",
            "motion.reported_position",
            "motion.prediction_offset",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        faces: vec![],
        probes: vec![],
        cadence: Cadence::Hz { hz: 10 },
    };
    let before =
        building::Building::recording_snapshot(desk.objects(), &world, &track, "child-before", 1, now).expect("linked child capture");
    assert_eq!(before.fields["motion.predicted_position"].frame, Some(Frame::Parent));
    assert_eq!(before.fields["motion.predicted_position"].source, Some(Source::Predicted));
    assert_eq!(before.fields["object.root_id"].value, Some(json!(ids[0])));
    let args = link_request(&mut desk, &world, &ids[2..], "page-unlink", now);
    let (change, answer) = call(UNLINK, args);
    desk.take(change, &ctx(&world), now);
    let command = sent(run(&mut desk, &world, now)).command;
    for event in sim.reply(&world, &command) {
        let _ = world.apply(event);
    }
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("unlinked")["done"], true);
    let after =
        building::Building::recording_snapshot(desk.objects(), &world, &track, "child-after", 2, now).expect("unlinked child capture");
    assert_eq!(after.fields["motion.predicted_position"].frame, Some(Frame::Region));
    assert_eq!(after.fields["object.root_id"].value, Some(json!(ids[2])));
    let delta = Delta::between(&before, &after).expect("same object and region");
    assert!(delta.changed());
    assert_eq!(delta.apply(&before).fields, after.fields);
    let (inspect, answer) = call(LINKSET_INSPECT, next);
    desk.take(inspect, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    assert_eq!(code(answered(&answer)), ErrorCode::Stale);
}

#[test]
fn recorded_timing_distinguishes_sparse_reports_queue_delay_and_region_stats() {
    use aurora_net::estate::{EstateEvent, SimStats, sim_stat};
    use aurora_net::objects::TerseUpdate;
    use folderstorm_mcp_bridge::object_properties::{Availability, Source};
    use folderstorm_mcp_bridge::recording::{Cadence, TrackConfig};

    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let region = world.main_region.expect("demo region");
    let update = crate::demo::events()
        .into_iter()
        .find_map(|event| match event {
            NetEvent::ObjectUpdates { objects, .. } => objects.into_iter().find(|object| object.full_id == the_box()),
            _ => None,
        })
        .expect("demo box update");
    let first = now - Duration::from_millis(800);
    let second = now - Duration::from_millis(200);
    let idx = world.objects.upsert_at(region, update.clone(), Some(first), first);
    world.objects.apply_terse_at(
        idx,
        &TerseUpdate {
            local_id: update.local_id,
            state: update.state,
            is_avatar: false,
            foot_plane: None,
            position: update.position + Vec3::X,
            velocity: Vec3::X,
            acceleration: Vec3::ZERO,
            rotation: update.rotation,
            angular_velocity: Vec3::ZERO,
            texture_entry: None,
        },
        Some(second),
        now - Duration::from_millis(50),
    );
    let _ = world.apply_received(
        NetEvent::Estate(EstateEvent::Stats {
            handle: region,
            stats: Arc::new(SimStats {
                values: vec![
                    (sim_stat::FPS, 44.0),
                    (sim_stat::TIME_DILATION, 0.75),
                    (sim_stat::NUMAGENTCHILD, 3.0),
                    (sim_stat::NUMTASKS, 1250.0),
                    (sim_stat::NUMTASKSACTIVE, 120.0),
                    (sim_stat::NUMSCRIPTSACTIVE, 45.0),
                    (sim_stat::SIMSPARETIME, 2.5),
                ],
                object_capacity: 0,
            }),
        }),
        now - Duration::from_millis(500),
    );
    let track = TrackConfig {
        track_id: "timing".into(),
        object_id: the_box().to_string(),
        fields: [
            "timing.update_kind",
            "timing.update_serial",
            "timing.update_age",
            "timing.queue_delay",
            "timing.arrival_interval",
            "timing.sim_stats_age",
            "timing.sim_fps",
            "timing.time_dilation",
            "timing.physics_fps",
            "timing.child_agents",
            "timing.total_objects",
            "timing.active_objects",
            "timing.active_scripts",
            "timing.sim_spare_time",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        faces: vec![],
        probes: vec![],
        cadence: Cadence::Hz { hz: 10 },
    };
    read(&mut desk, &world, now).expect("object permission and identity");
    let sample = |desk: &mut Desk, world: &World, now: Instant| {
        building::Building::recording_snapshot(desk.objects(), world, &track, "timing", 1, now).expect("timing track")
    };
    let fresh = sample(&mut desk, &world, now);
    assert_eq!(fresh.fields["timing.update_kind"].value, Some(json!("terse")));
    assert_eq!(fresh.fields["timing.update_serial"].value, Some(json!(2)));
    assert_eq!(fresh.fields["timing.update_age"].value, Some(json!(0.2)));
    assert_eq!(fresh.fields["timing.queue_delay"].value, Some(json!(0.15)));
    assert_eq!(fresh.fields["timing.arrival_interval"].value, Some(json!(0.6)));
    assert_eq!(fresh.fields["timing.sim_stats_age"].value, Some(json!(0.5)));
    assert_eq!(fresh.fields["timing.sim_fps"].value, Some(json!(44.0)));
    assert_eq!(fresh.fields["timing.sim_fps"].source, Some(Source::Received));
    assert_eq!(fresh.fields["timing.physics_fps"].availability, Availability::Unknown);
    let load_fields = [
        ("timing.child_agents", 3.0),
        ("timing.total_objects", 1250.0),
        ("timing.active_objects", 120.0),
        ("timing.active_scripts", 45.0),
        ("timing.sim_spare_time", 2.5),
    ];
    for (field, expected) in load_fields {
        assert_eq!(fresh.fields[field].value, Some(json!(expected)));
        assert_eq!(fresh.fields[field].source, Some(Source::Received));
    }
    let stale = sample(&mut desk, &world, now + Duration::from_secs(4));
    assert_eq!(stale.fields["timing.sim_fps"].availability, Availability::Stale);
    for (field, _) in load_fields {
        assert_eq!(stale.fields[field].availability, Availability::Stale);
    }
    assert_eq!(stale.fields["timing.update_age"].value, Some(json!(4.2)));

    // A real report from the wrong region must never supply its valid values.
    let (_, stats) = world.estate.stats.take().expect("statistics report");
    world.estate.stats = Some((region.wrapping_add(1), stats));
    let mismatch = sample(&mut desk, &world, now);
    assert_eq!(mismatch.fields["timing.sim_stats_age"].availability, Availability::Unknown);
    assert_eq!(mismatch.fields["timing.sim_fps"].availability, Availability::Unknown);
    for (field, _) in load_fields {
        assert_eq!(mismatch.fields[field].availability, Availability::Unknown);
    }

    // A fresh matching report can omit fields or carry non-finite values.
    world.estate.stats = Some((
        region,
        Arc::new(SimStats {
            values: vec![(sim_stat::NUMSCRIPTSACTIVE, f32::NAN)],
            object_capacity: 0,
        }),
    ));
    let incomplete = sample(&mut desk, &world, now);
    assert_eq!(incomplete.fields["timing.sim_stats_age"].availability, Availability::Available);
    for (field, _) in load_fields {
        assert_eq!(incomplete.fields[field].availability, Availability::Unknown);
    }
}

#[test]
fn recording_script_diagnostics_capture_only_selected_owned_typed_events() {
    use aurora_net::{ChatMessage, ChatSourceType, ChatType};
    use folderstorm_mcp_bridge::protocol::recording;
    use folderstorm_mcp_bridge::recording::ControlState;
    let mut world = plaza();
    // A received simulator prim can omit owner UUID until ObjectProperties.
    object_mut(&mut world).owner_id = Uuid::nil();
    let now = Instant::now();
    let mut desk = desk_with(allow_all());
    let session = format!("vs-{}", Uuid::new_v4().simple());
    desk.set_login(1, Some(session.clone()));
    revision(&mut desk, &world, now);
    super::script_feed::set_capturing(true);
    let mut view = ctx(&world);
    view.viewer_session = Some(session.clone());
    let send = |source: Uuid, owner: Uuid, chat_type, text: &str| {
        super::script_feed::capture(
            &ChatMessage {
                from_name: "private object name".into(),
                source_id: source,
                owner_id: owner,
                source_type: ChatSourceType::Object,
                chat_type,
                region: None,
                position: Vec3::ZERO,
                message: text.into(),
            },
            DEMO_AGENT,
        );
    };
    let tick = |sequence, clock| {
        format!(
            r#"CYPHER_DIAG_V1 {{"version":1,"link_number":1,"source_sequence":{sequence},"source_clock_us":{clock},"metric":"tick_interval","unit":"microseconds","value":100}}"#
        )
    };
    let config = json!({"tracks":[{"track_id":"root","object_id":the_box(),"fields":["transform.position"],"cadence":{"mode":"hz","hz":5}}],
        "duration_ms":5000,"capture_controls":true,"script_diagnostics":[the_box()]});
    let (create, answer) = call(
        recording::CREATE,
        json!({"viewer_session":session,"client_request_id":"script-diagnostic","config":config}),
    );
    desk.take(create, &view, now);
    let id = answered(&answer).expect("create typed recording")["recording_id"].clone();
    let args = json!({"viewer_session":session,"recording_id":id});
    send(the_box(), DEMO_AGENT, ChatType::OwnerSay, &tick(1, 100));
    let (start, answer) = call(recording::START, args.clone());
    desk.take(start, &view, Instant::now());
    assert_eq!(answered(&answer).expect("start")["phase"], "running");
    desk.record_control_state(
        ControlState {
            requested_flags: aurora_net::control::AT_POS | aurora_net::control::STOP,
            focused: true,
            seated: true,
            ..Default::default()
        },
        Instant::now(),
    );
    send(the_box(), DEMO_AGENT, ChatType::OwnerSay, &tick(2, 200));
    send(the_box(), STRANGER, ChatType::OwnerSay, &tick(99, 999));
    send(the_box(), DEMO_AGENT, ChatType::Debug, &tick(99, 999));
    send(STRANGER, DEMO_AGENT, ChatType::OwnerSay, &tick(99, 999));
    send(the_box(), DEMO_AGENT, ChatType::Normal, &tick(99, 999));
    send(the_box(), DEMO_AGENT, ChatType::OwnerSay, "private text");
    send(the_box(), DEMO_AGENT, ChatType::OwnerSay, &format!("{}\n", tick(99, 999)));
    std::thread::sleep(Duration::from_millis(2));
    send(the_box(), DEMO_AGENT, ChatType::OwnerSay, &tick(4, 400));
    desk.tick_reads(&world, Instant::now());
    desk.record_control_state(
        ControlState {
            requested_flags: aurora_net::control::TURN_RIGHT,
            focused: true,
            seated: true,
            ..Default::default()
        },
        Instant::now(),
    );
    send(the_box(), DEMO_AGENT, ChatType::OwnerSay, &tick(3, 100));
    desk.tick_reads(&world, Instant::now());
    desk.record_control_state(
        ControlState {
            focused: false,
            seated: true,
            ..Default::default()
        },
        Instant::now(),
    );
    let (stop, answer) = call(recording::STOP, args.clone());
    desk.take(stop, &view, Instant::now());
    answered(&answer).expect("stop recording");
    let mut status = Value::Null;
    for _ in 0..200 {
        let (read, answer) = call(recording::STATUS, args.clone());
        desk.take(read, &view, Instant::now());
        status = answered(&answer).expect("typed status");
        if status["storage"]["finalized"] == true {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(status["storage"]["finalized"], true);
    assert_eq!(status["storage"]["script_diagnostics_written"], 3);
    assert_eq!(status["script_diagnostics"]["malformed"], 1);
    assert_eq!(status["storage"]["control_events_written"], 3);
    assert_eq!(status["script_diagnostics"]["clock_alignment"], "unknown");
    let page_args = json!({"viewer_session":session,"recording_id":id,"kind":"script_diagnostics","limit":2});
    let (request, answer) = call(recording::EVENTS, page_args.clone());
    desk.take(request, &view, Instant::now());
    let page = answered(&answer).expect("typed page");
    let first = &page["events"][0]["script_diagnostic"];
    let second = &page["events"][1]["script_diagnostic"];
    assert_eq!(first["diagnostic"]["source_sequence"], 2);
    assert_eq!(second["missing_source_sequences"], 1);
    assert!(second["elapsed_us"].as_u64().unwrap_or_default() >= first["elapsed_us"].as_u64().unwrap_or(u64::MAX));
    assert_eq!(page["events"][0]["committed"], true);
    assert_eq!(page["truncated"], true);
    assert!(!page.to_string().contains("private"));
    let (request, answer) = call(
        recording::EVENTS,
        json!({"viewer_session":session,"recording_id":id,"kind":"script_diagnostics","after_sequence":page["next_after_sequence"]}),
    );
    desk.take(request, &view, Instant::now());
    let last = answered(&answer).expect("typed continuation");
    assert_eq!(last["events"][0]["script_diagnostic"]["sequence_nonmonotonic"], true);
    assert_eq!(last["events"][0]["script_diagnostic"]["source_clock_regressed"], true);
    assert_eq!(last["events"][0]["script_diagnostic"]["missing_source_sequences"], Value::Null);
    let export_args = json!({"viewer_session":session,"recording_id":id,"track_id":"root","fields":["transform.position"],"start_us":0,"end_us":5_000_000,"format":"archive","include_events":true,"script_after_sequence":1});
    let (export, answer) = call(recording::EXPORT, export_args.clone());
    desk.take(export, &view, Instant::now());
    let mut exported = None;
    for _ in 0..200 {
        desk.tick_reads(&world, Instant::now());
        if let Ok(result) = answer.try_recv() {
            exported = Some(result.expect("portable anonymous events"));
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let exported = exported.expect("portable event worker completed");
    let payload = exported["payload"].as_str().expect("archive payload");
    assert!(!payload.contains(&the_box().to_string()));
    assert!(!payload.contains("private"));
    let archived: Value = serde_json::from_str(payload).expect("typed archive");
    let events = &archived["manifest"]["context"]["events"];
    assert_eq!(events["controls"]["events"].as_array().expect("controls").len(), 3);
    assert_eq!(events["script_diagnostics"]["after_sequence"], 1);
    assert_eq!(events["script_diagnostics"]["events"].as_array().expect("scripts").len(), 2);
    assert_eq!(events["script_diagnostics"]["events"][0]["diagnostic"]["source_sequence"], 4);
    let (open, answer) = call(
        recording::ARCHIVE,
        json!({"viewer_session":session,"action":"open","payload":payload,"sha256":exported["sha256"]}),
    );
    desk.take(open, &view, Instant::now());
    let opened = answered(&answer).expect("reopened portable events");
    assert_eq!(opened["archive"]["manifest"]["context"]["events"], *events);
    let (revoked_export, refused) = call(recording::EXPORT, export_args);
    desk.take(revoked_export, &view, Instant::now());
    // Current native properties override an earlier confirmed owner cache
    // even if the simulator update still omits the owner UUID.
    let foreign_props = HashMap::from([(
        the_box(),
        ObjectProps {
            object_id: the_box(),
            owner_id: STRANGER,
            ..Default::default()
        },
    )]);
    let prop_maps = [&foreign_props];
    view.objects.props = &prop_maps;
    let (query, denied) = call(recording::EVENTS, page_args.clone());
    desk.take(query, &view, Instant::now());
    assert_eq!(code(answered(&denied)), ErrorCode::NotAllowed);
    let (request, answer) = call(recording::DELETE, args.clone());
    object_mut(&mut world).owner_id = STRANGER;
    let mut changed = ctx(&world);
    changed.viewer_session = Some(session.clone());
    let (query, denied) = call(recording::EVENTS, page_args);
    desk.take(query, &changed, Instant::now());
    assert_eq!(code(answered(&denied)), ErrorCode::NotAllowed);
    let mut refusal = None;
    for _ in 0..200 {
        desk.tick_reads(&world, Instant::now());
        if let Ok(result) = refused.try_recv() {
            refusal = Some(code(result));
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(matches!(refusal, Some(ErrorCode::NotAllowed | ErrorCode::PermissionDenied)));

    desk.take(request, &changed, Instant::now());
    answered(&answer).expect("delete owned local recording");
    desk.close();
    super::script_feed::set_capturing(false);
}

#[test]
fn viewport_cancel_finalizes_recording_and_refuses_pending_window_without_losing_access() {
    use folderstorm_mcp_bridge::protocol::recording;
    let mut world = plaza();
    object_mut(&mut world).owner_id = DEMO_AGENT;
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let session = format!("vs-{}", Uuid::new_v4().simple());
    desk.set_login(1, Some(session.clone()));
    let mut view = ctx(&world);
    view.viewer_session = Some(session.clone());
    let create_args = json!({"viewer_session":session,"client_request_id":"cancel-recording",
        "config":{"tracks":[{"track_id":"root","object_id":the_box(),"fields":["transform.position"],
            "cadence":{"mode":"hz","hz":20}}],"duration_ms":30000}});
    let (create, answer) = call(recording::CREATE, create_args.clone());
    desk.take(create, &view, now);
    let id = answered(&answer).expect("create")["recording_id"].clone();
    assert!(!desk.automation_in_progress());
    let args = json!({"viewer_session":session,"recording_id":id});
    let (start, answer) = call(recording::START, args.clone());
    desk.take(start, &view, now);
    assert_eq!(answered(&answer).expect("start")["phase"], "running");
    assert!(desk.automation_in_progress());
    assert!(!desk.recording_controls_enabled());
    desk.record_control_state(folderstorm_mcp_bridge::recording::ControlState::default(), now);
    desk.tick_reads(&world, now);
    std::thread::sleep(Duration::from_millis(60));
    desk.tick_reads(&world, Instant::now());

    desk.cancel_activity();
    assert!(!desk.automation_in_progress());
    let mut status = json!(null);
    for _ in 0..300 {
        let (read, answer) = call(recording::STATUS, args.clone());
        desk.take(read, &view, Instant::now());
        status = answered(&answer).expect("same session can inspect cancelled recording");
        if status["storage"]["finalized"] == true {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(status["phase"], "stopped");
    assert_eq!(status["stop_reason"], "user_cancelled");
    assert_eq!(status["storage"]["finalized"], true);
    assert_eq!(status["storage"]["control_events_written"], 0);
    assert_eq!(status["storage"]["script_diagnostics_written"], 0);
    assert_eq!(status["script_diagnostics"]["capture_enabled"], false);
    assert!(status["storage"]["samples_written"].as_u64().expect("sample count") > 0);

    let (query, answer) = call(
        recording::QUERY,
        json!({"viewer_session":session,"recording_id":id,
        "track_id":"root","start_us":0,"end_us":30_000_000,"limit":4}),
    );
    desk.take(query, &view, Instant::now());
    assert!(desk.automation_in_progress());
    desk.cancel_activity();
    assert_eq!(code(answered(&answer)), ErrorCode::Cancelled);
    assert!(!desk.automation_in_progress());

    // Let the bounded cancelled worker finish, then verify the saved data
    // remains available and deletion is possible in the same live session.
    for _ in 0..300 {
        desk.tick_reads(&world, Instant::now());
        let (delete, answer) = call(recording::DELETE, args.clone());
        desk.take(delete, &view, Instant::now());
        match answered(&answer) {
            Ok(result) if result["deleted"] == true => return,
            Ok(_) => {}
            Err(error) if error.code == ErrorCode::Busy => {}
            Err(error) => panic!("delete failed: {error:?}"),
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("cancelled recording deletion did not complete");
}

#[test]
fn recording_camera_tracks_finalize_bounded_jpeg_events_without_world_mutation() {
    use base64::Engine as _;
    use folderstorm_mcp_bridge::protocol::recording;
    let now = Instant::now();
    let mut world = plaza();
    object_mut(&mut world).owner_id = DEMO_AGENT;
    let mut desk = desk_with(allow_all());
    let session = format!("vs-{}", Uuid::new_v4().simple());
    desk.set_login(1, Some(session.clone()));
    let mut view = ctx(&world);
    view.viewer_session = Some(session.clone());
    let p = position(&world);
    let create_args = json!({"viewer_session":session,"client_request_id":"camera-recording","config":{"duration_ms":2000,
        "tracks":[{"track_id":"root","object_id":the_box(),"fields":["transform.position"],"cadence":{"mode":"hz","hz":1}}],
        "camera":{"view":{"mode":"fixed","position":(p+Vec3::new(3.0,0.0,1.0)).to_array(),"focus":p.to_array()},"secondary_view":{"mode":"fixed","position":(p+Vec3::new(0.0,-3.0,1.0)).to_array(),"focus":p.to_array()},"hz":2,"jpeg_quality":60,"width":128,"height":128,"fov_degrees":45.0}}});
    let (create, answer) = call(recording::CREATE, create_args);
    desk.take(create, &view, now);
    let id = answered(&answer).expect("camera create")["recording_id"].clone();
    let (start, answer) = call(recording::START, json!({"viewer_session":session,"recording_id":id}));
    desk.take(start, &view, now);
    assert_eq!(answered(&answer).expect("start")["phase"], "running");
    let agent_before = world.agent.position;
    let job = desk.recording_camera_due(&world, now, true).expect("fixed camera due");
    assert_eq!(job.pose.position, (p + Vec3::new(3.0, 0.0, 1.0)).to_array());
    assert_eq!(job.pose.focus, p.to_array());
    assert_eq!(job.size, [128, 128]);
    desk.recording_camera_drawn(job.tag, Some((128, 128, vec![255; 128 * 128 * 4])));
    let mut captured = false;
    for _ in 0..300 {
        let _ = desk.recording_camera_due(&world, now + Duration::from_millis(50), true);
        let (status, answer) = call(recording::STATUS, json!({"viewer_session":session,"recording_id":id}));
        desk.take(status, &view, now + Duration::from_millis(50));
        if answered(&answer).expect("camera status")["storage"]["camera_frames_written"] == 1 {
            captured = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(captured);
    assert_eq!(world.agent.position, agent_before);
    let (frames, answer) = call(
        recording::CAMERA_FRAMES,
        json!({"viewer_session":session,"recording_id":id,"sequence":1}),
    );
    desk.take(frames, &view, now + Duration::from_millis(100));
    let captured = answered(&answer).expect("captured frame");
    let jpeg = base64::engine::general_purpose::STANDARD
        .decode(captured["frame"]["jpeg_base64"].as_str().expect("jpeg"))
        .expect("valid base64");
    let image = image::load_from_memory(&jpeg).expect("real JPEG");
    assert_eq!((image.width(), image.height()), (128, 128));
    assert_eq!(captured["frame"]["size"], json!([128, 128]));
    assert_eq!(captured["frame"]["scheduled_us"], 0);
    assert_eq!(captured["frame"]["view_index"], 1);
    std::thread::sleep(Duration::from_millis(500));
    let second = desk
        .recording_camera_due(&world, now + Duration::from_millis(500), true)
        .expect("second independent view due");
    assert_eq!(second.pose.position, (p + Vec3::new(0.0, -3.0, 1.0)).to_array());
    desk.recording_camera_drawn(second.tag, Some((128, 128, vec![128; 128 * 128 * 4])));
    let mut second_written = false;
    for _ in 0..300 {
        let _ = desk.recording_camera_due(&world, now + Duration::from_millis(550), true);
        let (status, answer) = call(recording::STATUS, json!({"viewer_session":session,"recording_id":id}));
        desk.take(status, &view, now + Duration::from_millis(550));
        if answered(&answer).expect("second view status")["storage"]["camera_frames_written"] == 2 {
            second_written = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(second_written);
    let (frames, answer) = call(
        recording::CAMERA_FRAMES,
        json!({"viewer_session":session,"recording_id":id,"view_index":2}),
    );
    desk.take(frames, &view, now + Duration::from_millis(600));
    let frames = answered(&answer).expect("second view page");
    assert_eq!(frames["frames"].as_array().expect("frames").len(), 1);
    assert_eq!(frames["frames"][0]["sequence"], 2);
    assert_eq!(frames["frames"][0]["view_index"], 2);
    assert_eq!(frames["frames"][0]["scheduled_us"], 500_000);
    assert_eq!(world.agent.position, agent_before);
    let (stop, answer) = call(recording::STOP, json!({"viewer_session":session,"recording_id":id}));
    desk.take(stop, &view, now + Duration::from_millis(600));
    assert_eq!(answered(&answer).expect("stop")["phase"], "stopped");
    assert!(!desk.recording_camera_enabled());
    let mut deleted = false;
    for _ in 0..300 {
        desk.tick_reads(&world, now + Duration::from_millis(600));
        let (delete, answer) = call(recording::DELETE, json!({"viewer_session":session,"recording_id":id}));
        desk.take(delete, &view, now + Duration::from_millis(600));
        if answered(&answer).is_ok_and(|value| value["deleted"] == true) {
            deleted = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(deleted);
    desk.close();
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
fn reversible_build_batch_applies_restores_and_refuses_stale_selected_values() {
    use aurora_llsd::{Llsd, llsd_map};
    use folderstorm_mcp_bridge::protocol::building::PHYSICS;
    use folderstorm_mcp_bridge::protocol::building::{BATCH_PREVIEW, BATCH_RESTORE, BATCH_START, BATCH_STATUS};
    let clock = std::cell::Cell::new(Instant::now());
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let original_position = position(&world);
    let original_glow = object_mut(&mut world).te.as_ref().expect("texture entry").faces[0].glow;
    let (inspect, answer) = call(
        OBJECT_INSPECT,
        json!({"targets":[{"object_id":the_box()}],"fields":["physics.revision","physics.friction"],"refresh":true}),
    );
    desk.take(inspect, &ctx(&world), clock.get());
    serve(&mut desk, &world, DEMO_AGENT, clock.get());
    serve(&mut desk, &world, DEMO_AGENT, clock.get());
    let requests = desk.objects().physics_wants();
    let [BuildCmd::Cap { tag, .. }] = requests.as_slice() else {
        panic!("physics baseline")
    };
    let mut baseline = Llsd::new_map();
    baseline.insert(
        the_box().to_string(),
        llsd_map! {"PhysicsShapeType"=>2,"Density"=>1000.0,"Friction"=>0.25,"Restitution"=>0.5,"GravityMultiplier"=>1.0},
    );
    desk.objects().observe(
        &NetEvent::CapReply {
            tag: *tag,
            result: Ok(baseline),
        },
        clock.get(),
    );
    desk.tick_reads(&world, clock.get());
    let original_physics = answered(&answer).expect("physics baseline");
    let phys_revision = original_physics["targets"][0]["snapshot"]["fields"]["physics.revision"]["value"].clone();
    let rev = revision(&mut desk, &world, clock.get());
    let preview = |desk: &mut Desk, world: &World, steps: Value| {
        let (call, answer) = call(BATCH_PREVIEW, json!({"steps":steps}));
        desk.take(call, &ctx(world), clock.get());
        answered(&answer).expect("batch preview")["plan_id"].clone()
    };
    let start = |desk: &mut Desk, world: &World, id: &Value, request: &str| {
        let (call, answer) = call(BATCH_START, json!({"plan_id":id,"client_request_id":request}));
        desk.take(call, &ctx(world), clock.get());
        assert_eq!(answered(&answer).expect("batch start")["phase"], "running");
    };
    let run_step = |desk: &mut Desk, world: &mut World| {
        desk.tick_build_batch(&ctx(world), clock.get());
        let send = sent(run(desk, world, clock.get()));
        match &send.command {
            BuildCmd::SetTextures { texture_entry, .. } => {
                object_mut(world).te = Some(Arc::new(aurora_prim::te::parse_texture_entry(texture_entry).expect("surface echo")))
            }
            BuildCmd::SetPhysicsParams { params, .. } => {
                clock.set(clock.get() + Duration::from_millis(600));
                desk.tick_reads(world, clock.get());
                let requests = desk.objects().physics_wants();
                let [BuildCmd::Cap { tag, .. }] = requests.as_slice() else {
                    panic!("physics verification")
                };
                let mut report = Llsd::new_map();
                report.insert(the_box().to_string(),llsd_map!{"PhysicsShapeType"=>i32::from(params.shape_type),"Density"=>f64::from(params.density),"Friction"=>f64::from(params.friction),"Restitution"=>f64::from(params.restitution),"GravityMultiplier"=>f64::from(params.gravity_multiplier)});
                desk.objects().observe(
                    &NetEvent::CapReply {
                        tag: *tag,
                        result: Ok(report),
                    },
                    clock.get(),
                );
            }
            _ => echo(world, &send.command),
        }
        desk.tick_reads(world, clock.get());
    };
    let id = preview(
        &mut desk,
        &world,
        json!([
            {"tool":TRANSFORM,"arguments":{"object_id":the_box(),"revision":rev,"position":(original_position+Vec3::Z).to_array()}},
            {"tool":PHYSICS,"arguments":{"object_id":the_box(),"revision":rev,"physics_revision":phys_revision,"params":{"friction":0.75}}},
            {"tool":SURFACE,"arguments":{"object_id":the_box(),"revision":rev,"face":0,"glow":0.5}}
        ]),
    );
    assert_eq!(position(&world), original_position);
    start(&mut desk, &world, &id, "run-batch");
    run_step(&mut desk, &mut world);
    run_step(&mut desk, &mut world);
    run_step(&mut desk, &mut world);
    desk.tick_build_batch(&ctx(&world), clock.get());
    let (status, answer) = call(BATCH_STATUS, json!({"plan_id":id}));
    desk.take(status, &ctx(&world), clock.get());
    let completed = answered(&answer).expect("complete batch");
    assert_eq!(completed["phase"], "completed");
    assert!(
        completed["steps"]
            .as_array()
            .expect("steps")
            .iter()
            .all(|step| step["status"] == "observed" && step["receipt"]["operation_id"].is_string())
    );
    assert_eq!(position(&world), original_position + Vec3::Z);
    assert_eq!(completed["steps"][1]["observed_after"]["params"]["friction"], 0.75);
    let (restore, answer) = call(BATCH_RESTORE, json!({"plan_id":id}));
    desk.take(restore, &ctx(&world), clock.get());
    let restore_id = answered(&answer).expect("restore preview")["plan_id"].clone();
    start(&mut desk, &world, &restore_id, "restore-batch");
    run_step(&mut desk, &mut world);
    run_step(&mut desk, &mut world);
    run_step(&mut desk, &mut world);
    desk.tick_build_batch(&ctx(&world), clock.get());
    assert_eq!(position(&world), original_position);
    let (status, answer) = call(BATCH_STATUS, json!({"plan_id":restore_id}));
    desk.take(status, &ctx(&world), clock.get());
    let restored = answered(&answer).expect("restored batch");
    assert_eq!(restored["phase"], "completed");
    assert_eq!(restored["steps"][1]["observed_after"]["params"]["friction"], 0.25);
    assert!((object_mut(&mut world).te.as_ref().expect("restored texture").faces[0].glow - original_glow).abs() <= 1.5 / 255.0);
    let rev = revision(&mut desk, &world, clock.get());
    let stale = preview(
        &mut desk,
        &world,
        json!([{"tool":TRANSFORM,"arguments":{"object_id":the_box(),"revision":rev,"position":(original_position+Vec3::Z).to_array()}}]),
    );
    object_mut(&mut world).position += Vec3::X;
    start(&mut desk, &world, &stale, "stale-batch");
    desk.tick_build_batch(&ctx(&world), clock.get());
    let (status, answer) = call(BATCH_STATUS, json!({"plan_id":stale}));
    desk.take(status, &ctx(&world), clock.get());
    let result = answered(&answer).expect("stale batch report");
    assert_eq!(result["phase"], "partial");
    assert_eq!(result["steps"][0]["status"], "refused");
    assert!(run(&mut desk, &world, clock.get()).is_none());
    assert_eq!(position(&world), original_position + Vec3::X);
}

#[test]
fn scenario_repeats_matched_passive_trials_and_releases_controls_on_cancel() {
    use folderstorm_mcp_bridge::protocol::recording::SCENARIO;
    let mut world = plaza();
    let now = Instant::now();
    object_mut(&mut world).owner_id = DEMO_AGENT;
    object_mut(&mut world).velocity = Vec3::ZERO;
    let box_pose = object_mut(&mut world);
    let position = box_pose.position.to_array();
    let rotation = box_pose.rotation.to_array();
    let region = box_pose.key.region;
    let mut desk = desk_with(allow_all());
    let session = format!("vs-{}", Uuid::new_v4().simple());
    desk.set_login(1, Some(session.clone()));
    revision(&mut desk, &world, now);
    let mut view = ctx(&world);
    view.viewer_session = Some(session.clone());
    view.nav.in_world = true;
    view.nav.world = Some(&world);
    let plan = json!({"version":1,"fixture_id":"passive-box","mode":"demo","target":the_box(),"expected_region":region,
        "initial":{"position":position,"rotation":rotation,"position_tolerance_m":0.1,"rotation_tolerance_rad":0.1,"max_speed_mps":0.1,"settle_ms":100,"timeout_ms":1500},
        "capture":{"tracks":[{"track_id":"box","object_id":the_box(),"fields":["transform.position","motion.speed"],"cadence":{"mode":"hz","hz":5}}],"duration_ms":3000},
        "trials":[{"id":"baseline","repetitions":1,"steps":[{"kind":"wait","duration_ms":200},{"kind":"mark","label":"observed"}],"assertions":[{"metric":"travel","min":0,"max":0.1}]},{"id":"regression","repetitions":1,"steps":[{"kind":"wait","duration_ms":200}],"assertions":[{"metric":"travel","min":1,"max":2}]}]});
    let (start, answer) = call(SCENARIO, json!({"viewer_session":session,"action":"start","plan":plan}));
    desk.take(start, &view, now);
    assert_eq!(answered(&answer).expect("scenario start")["phase"], "settling");
    for tick in 1..30 {
        let t = now + Duration::from_millis(tick * 50);
        desk.tick_reads(&world, t);
        desk.tick_scenario(&view, t);
        std::thread::sleep(Duration::from_millis(1));
    }
    let (report, answer) = call(SCENARIO, json!({"viewer_session":session,"action":"report"}));
    desk.take(report, &view, now + Duration::from_secs(2));
    let report = answered(&answer).expect("scenario report");
    assert_eq!(report["phase"], "complete");
    assert_eq!(report["reports"][0]["outcome"], "pass");
    assert_eq!(report["reports"][1]["outcome"], "fail");
    let mut held_plan = plan;
    held_plan["trials"] = json!([{"id":"held","repetitions":1,"steps":[{"kind":"hold","keys":["forward"],"duration_ms":1000}],"assertions":[{"metric":"travel","min":0.0,"max":1.0}]}]);
    let start_at = now + Duration::from_secs(2);
    let (start, answer) = call(SCENARIO, json!({"viewer_session":session,"action":"start","plan":held_plan}));
    desk.take(start, &view, start_at);
    assert_eq!(answered(&answer).expect("held scenario start")["phase"], "settling");
    for tick in 1..6 {
        let t = start_at + Duration::from_millis(tick * 50);
        desk.tick_reads(&world, t);
        desk.tick_scenario(&view, t);
    }
    let cancel_at = start_at + Duration::from_millis(300);
    assert!(!desk.held_input_frame(true, cancel_at).is_empty());
    let (cancel, answer) = call(SCENARIO, json!({"viewer_session":session,"action":"cancel"}));
    desk.take(cancel, &view, cancel_at);
    answered(&answer).expect("cancel");
    assert!(desk.held_input_frame(true, cancel_at).is_empty());
    desk.tick_scenario(&view, cancel_at);
    let (report, answer) = call(SCENARIO, json!({"viewer_session":session,"action":"report"}));
    desk.take(report, &view, cancel_at);
    let report = answered(&answer).expect("partial report");
    assert_eq!(report["phase"], "partial");
    assert_eq!(report["reports"][0]["outcome"], "inconclusive");
    assert_eq!(report["controls_released"], true);

    let start_at = cancel_at + Duration::from_secs(1);
    let (start, answer) = call(SCENARIO, json!({"viewer_session":session,"action":"start","plan":held_plan}));
    desk.take(start, &view, start_at);
    assert_eq!(answered(&answer).expect("held scenario restart")["phase"], "settling");
    for tick in 1..6 {
        let t = start_at + Duration::from_millis(tick * 50);
        desk.tick_reads(&world, t);
        desk.tick_scenario(&view, t);
    }
    let cancel_at = start_at + Duration::from_millis(300);
    assert!(!desk.held_input_frame(true, cancel_at).is_empty());
    desk.held_input_cancel("focus_lost", cancel_at);
    assert!(desk.held_input_frame(false, cancel_at).is_empty());
    assert_eq!(desk.held_input.status(cancel_at)["last_release_reason"], "focus_lost");
    desk.tick_scenario(&view, cancel_at);
    let (report, answer) = call(SCENARIO, json!({"viewer_session":session,"action":"report"}));
    desk.take(report, &view, cancel_at);
    let report = answered(&answer).expect("focus loss report");
    assert_eq!(report["phase"], "partial");
    assert_eq!(report["error"], "focus_lost");
    assert_eq!(report["reports"][0]["outcome"], "inconclusive");
    assert_eq!(report["controls_released"], true);
    desk.close();
}

fn scenario_view<'a>(world: &'a World, session: &str) -> Ctx<'a> {
    let mut view = ctx(world);
    view.viewer_session = Some(session.to_owned());
    view.nav.in_world = true;
    view.nav.world = Some(world);
    view
}

fn scenario_frame(desk: &mut Desk, world: &mut World, session: &str, t: Instant) {
    desk.tick_reads(world, t);
    let view = scenario_view(world, session);
    desk.tick_scenario(&view, t);
    desk.tick_build_batch(&view, t);
    if let Some(pending) = desk.tick(&IDLE, t).into_iter().next() {
        let login = desk.login();
        let pending = desk
            .recheck(pending, login, Some(session.to_owned()), &view, t)
            .expect("scenario native send recheck");
        let planned = desk.building_plan(&pending, &view, t).expect("native build plan");
        let Work::Build(send) = planned.work else {
            panic!("expected native setup command")
        };
        desk.build_sending(pending, &send, planned.reply, world, t);
        echo(world, &send.command);
        desk.tick_reads(world, t);
    }
}

#[test]
fn scenario_restores_confirmed_setup_and_reports_external_conflict() {
    use folderstorm_mcp_bridge::protocol::recording::SCENARIO;
    let mut world = plaza();
    let now = Instant::now();
    let object = object_mut(&mut world);
    object.owner_id = DEMO_AGENT;
    object.velocity = Vec3::ZERO;
    let position = object.position.to_array();
    let rotation = object.rotation.to_array();
    let region = object.key.region;
    let original_scale = object.scale;
    let configured_scale = original_scale * 1.2;
    let mut desk = desk_with(allow_all());
    let session = format!("vs-{}", Uuid::new_v4().simple());
    desk.set_login(1, Some(session.clone()));
    revision(&mut desk, &world, now);
    let plan = json!({"version":1,"fixture_id":"restore-box","mode":"demo","target":the_box(),"expected_region":region,
        "initial":{"position":position,"rotation":rotation,"position_tolerance_m":0.1,"rotation_tolerance_rad":0.1,"max_speed_mps":0.1,"settle_ms":100,"timeout_ms":1500},
        "capture":{"tracks":[{"track_id":"box","object_id":the_box(),"fields":["transform.scale"],"cadence":{"mode":"hz","hz":5}}],"duration_ms":3000},
        "trials":[{"id":"baseline","repetitions":1,"setup":[{"tool":"build_object_transform","arguments":{"object_id":the_box(),"scale":configured_scale.to_array()}}],"steps":[{"kind":"wait","duration_ms":500}],"assertions":[{"metric":"travel","min":0,"max":0.1}]}]});
    for (case, (recorded_build, conflict)) in [(false, false), (true, false), (false, true)].into_iter().enumerate() {
        let start = now + Duration::from_secs(case as u64 * 5);
        let mut trial_plan = plan.clone();
        if recorded_build {
            trial_plan["trials"][0]["steps"] = json!([
                {"kind":"build","patches":[{"tool":"build_object_transform","arguments":{"object_id":the_box(),"scale":(configured_scale * 1.1).to_array()}}],"timeout_ms":750},
                {"kind":"build","patches":[{"tool":"build_object_transform","arguments":{"object_id":the_box(),"scale":(configured_scale * 1.25).to_array()}}],"timeout_ms":750},
                {"kind":"wait","duration_ms":250}
            ]);
        }
        let (request, answer) = call(SCENARIO, json!({"viewer_session":session,"action":"start","plan":trial_plan}));
        desk.take(request, &scenario_view(&world, &session), start);
        assert_eq!(answered(&answer).expect("scenario start")["phase"], "settling");
        let mut injected = false;
        for i in 1..70 {
            let t = start + Duration::from_millis(i * 50);
            scenario_frame(&mut desk, &mut world, &session, t);
            if conflict && !injected && i >= 8 && object_mut(&mut world).scale.distance(configured_scale) < 0.01 {
                object_mut(&mut world).scale = configured_scale * 1.1;
                injected = true;
            }
            if !desk.scenario_busy() {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let (report, answer) = call(SCENARIO, json!({"viewer_session":session,"action":"report"}));
        desk.take(report, &scenario_view(&world, &session), start + Duration::from_secs(4));
        let result = answered(&answer).expect("report");
        if conflict {
            assert!(injected);
            assert_eq!(result["phase"], "partial");
            assert_eq!(
                result["reports"][0]["cleanup"]["world_restore"]["state"],
                "restore_conflict_or_refused"
            );
            assert!(object_mut(&mut world).scale.distance(configured_scale * 1.1) < 0.01);
        } else {
            assert_eq!(result["phase"], "complete");
            assert_eq!(result["reports"][0]["cleanup"]["world_restore"]["state"], "restored");
            assert!(object_mut(&mut world).scale.distance(original_scale) < 0.01);
            if recorded_build {
                let report = &result["reports"][0];
                assert_eq!(report["steps"][0]["build_receipt"]["phase"], "completed");
                assert_eq!(report["steps"][1]["build_receipt"]["phase"], "completed");
                let batches = report["cleanup"]["world_restore"]["batches"].as_array().expect("reverse receipts");
                assert_eq!(batches.len(), 3);
                assert!(batches.iter().all(|batch| batch["state"] == "restored"));
                assert_eq!(batches[0]["setup"]["plan_id"], report["steps"][1]["build_receipt"]["plan_id"]);
                assert_eq!(batches[1]["setup"]["plan_id"], report["steps"][0]["build_receipt"]["plan_id"]);
            }
        }
    }
    desk.close();
}

#[test]
fn scenario_repeats_platform_cycle_and_distinguishes_short_travel_from_missing_data() {
    use folderstorm_mcp_bridge::protocol::recording::SCENARIO;
    let mut world = plaza();
    let now = Instant::now();
    let object = object_mut(&mut world);
    object.owner_id = DEMO_AGENT;
    object.velocity = Vec3::ZERO;
    let initial = object.position;
    let rotation = object.rotation.to_array();
    let region = object.key.region;
    let mut desk = desk_with(allow_all());
    let session = format!("vs-{}", Uuid::new_v4().simple());
    desk.set_login(1, Some(session.clone()));
    revision(&mut desk, &world, now);
    let cycle = |id: &str, repetitions: u32, height: f32| {
        json!({"id":id,"repetitions":repetitions,"steps":[
            {"kind":"build","patches":[{"tool":"build_object_transform","arguments":{"object_id":the_box(),"position":(initial+Vec3::Z*height).to_array()}}],"timeout_ms":750},
            {"kind":"wait","duration_ms":600},
            {"kind":"mark","label":"open"},
            {"kind":"build","patches":[{"tool":"build_object_transform","arguments":{"object_id":the_box(),"position":initial.to_array()}}],"timeout_ms":750},
            {"kind":"wait","duration_ms":250}
        ],"assertions":[{"metric":"path_distance","min":1.9,"max":2.1}]})
    };
    let plan = json!({"version":1,"fixture_id":"platform-cycle","mode":"demo","target":the_box(),"expected_region":region,
        "initial":{"position":initial.to_array(),"rotation":rotation,"position_tolerance_m":0.1,"rotation_tolerance_rad":0.1,"max_speed_mps":0.1,"settle_ms":100,"timeout_ms":1500},
        "capture":{"tracks":[{"track_id":"platform","object_id":the_box(),"fields":["transform.position","motion.speed"],"cadence":{"mode":"hz","hz":5}}],"duration_ms":4000},
        "trials":[cycle("matched",2,1.0),cycle("regression",1,0.5),cycle("missing",1,1.0)]});
    let (request, answer) = call(SCENARIO, json!({"viewer_session":session,"action":"start","plan":plan}));
    desk.take(request, &scenario_view(&world, &session), now);
    assert_eq!(answered(&answer).expect("platform scenario start")["phase"], "settling");
    let mut tick = now;
    let mut injected_gap = false;
    let mut result = Value::Null;
    for _ in 0..300 {
        tick += Duration::from_millis(50);
        scenario_frame(&mut desk, &mut world, &session, tick);
        let (request, answer) = call(SCENARIO, json!({"viewer_session":session,"action":"report"}));
        desk.take(request, &scenario_view(&world, &session), tick);
        result = answered(&answer).expect("platform report");
        if !injected_gap && result["phase"] == "running" && result["trial_index"] == 2 && result["step"] == 1 {
            // Delay the next observation past the trace continuity bound.
            tick += Duration::from_millis(400);
            injected_gap = true;
        }
        if !desk.scenario_busy() {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(injected_gap);
    assert_eq!(result["phase"], "complete", "{result}");
    let reports = result["reports"].as_array().expect("four platform cycles");
    assert_eq!(reports.len(), 4);
    for (report, expected) in reports.iter().zip(["pass", "pass", "fail", "inconclusive"]) {
        assert_eq!(report["outcome"], expected, "{report}");
        assert_eq!(report["cleanup"]["world_restore"]["state"], "restored");
        assert_eq!(report["cleanup"]["controls_released"], true);
        assert!(report["recording_id"].is_string());
    }
    assert_eq!(reports[3]["assertions"][0]["observed"], Value::Null);
    assert!(position(&world).distance(initial) < 0.01);
    assert!(desk.held_input_frame(true, tick).is_empty());
    desk.close();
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
fn terrain_probes_record_only_received_heightmap_and_preserve_rotated_origins() {
    use folderstorm_mcp_bridge::recording::{Cadence, TrackConfig};
    let now = Instant::now();
    let mut world = plaza();
    let region = world.main_region.expect("demo region");
    let heightmap = &mut world.regions.get_mut(&region).expect("region").heightmap;
    *heightmap = crate::world::terrain::Heightmap::new(256, 256);
    let data: Vec<_> = (0..256).map(|i| 10.0 + 0.1 * (i % 16) as f32 + 0.2 * (i / 16) as f32).collect();
    heightmap.apply_patch(0, 0, 16, &data);
    let object = object_mut(&mut world);
    object.position = Vec3::new(8.0, 8.0, 20.0);
    object.scale = Vec3::new(2.0, 4.0, 2.0);
    object.rotation = glam::Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    world.agent.position = Vec3::new(8.0, 8.0, 20.0);
    let mut desk = desk_with(allow_all());
    let track = TrackConfig {
        track_id: "terrain".into(),
        object_id: the_box().to_string(),
        fields: vec!["spatial.terrain_probes".into(), "spatial.minimum_terrain_clearance".into()],
        faces: vec![],
        probes: vec![],
        cadence: Cadence::Hz { hz: 10 },
    };
    let (inspect, answer) = call(OBJECT_INSPECT, json!({"targets":[{"object_id":the_box()}],"fields":track.fields}));
    desk.take(inspect, &ctx(&world), now);
    serve(&mut desk, &world, DEMO_AGENT, now);
    let reply = answered(&answer).expect("terrain inspection");
    let field = &reply["targets"][0]["snapshot"]["fields"]["spatial.terrain_probes"]["value"];
    let probes = field["probes"].as_array().expect("five probes");
    assert_eq!(probes.len(), 5);
    assert!(probes.iter().all(|probe| probe["availability"] == "available"));
    let (ox, oy) = aurora_net::handle_to_origin(region);
    let near = |actual: &Value, expected: f64| assert!((actual.as_f64().expect("numeric value") - expected).abs() < 0.001);
    near(&probes[0]["origin_global_m"][0], f64::from(ox) + 6.0);
    near(&probes[0]["origin_global_m"][1], f64::from(oy) + 9.0);
    near(&probes[4]["terrain_global_m"][2], 12.4);
    near(&probes[4]["signed_clearance_m"], 6.6);
    let minimum = probes
        .iter()
        .filter_map(|probe| probe["signed_clearance_m"].as_f64())
        .fold(f64::INFINITY, f64::min);
    near(
        &reply["targets"][0]["snapshot"]["fields"]["spatial.minimum_terrain_clearance"]["value"],
        minimum,
    );
    let normal = Vec3::new(-0.1, -0.2, 1.0).normalize();
    near(&probes[4]["terrain_normal_global"][0], f64::from(normal.x));
    near(&probes[4]["terrain_normal_global"][1], f64::from(normal.y));
    near(&probes[4]["terrain_normal_global"][2], f64::from(normal.z));
    let sample = |desk: &mut Desk, world: &World| {
        building::Building::recording_snapshot(desk.objects(), world, &track, "terrain", 1, now)
            .expect("recorded terrain")
            .fields["spatial.terrain_probes"]
            .value
            .clone()
            .expect("terrain value")
    };
    assert_eq!(&sample(&mut desk, &world), field);
    object_mut(&mut world).position.x = 15.8;
    let partial = sample(&mut desk, &world);
    assert_eq!(partial["probes"][4]["availability"], "unknown");
    assert_eq!(partial["probes"][4]["reason"], "terrain_patch_or_border_incomplete");
    assert!(partial["probes"][4].get("terrain_global_m").is_none());
    let unresolved = building::Building::recording_snapshot(desk.objects(), &world, &track, "terrain", 1, now).expect("partial terrain");
    assert_eq!(
        unresolved.fields["spatial.minimum_terrain_clearance"].availability,
        folderstorm_mcp_bridge::object_properties::Availability::Unknown
    );
    object_mut(&mut world).position = Vec3::new(8.0, 8.0, 11.0);
    let below = sample(&mut desk, &world);
    assert_eq!(below["probes"][4]["classification"], "below_observed_surface");
    near(&below["probes"][4]["signed_clearance_m"], -2.4);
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
fn native_general_commands_are_guarded_and_wait_for_received_readback() {
    use folderstorm_mcp_bridge::protocol::building::EDIT;
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let object = the_box();
    let (get, read) = call(OBJECT_GET, json!({"object_id":object,"permissions":true}));
    desk.take(get, &ctx(&world), now);
    for want in desk.objects().wanted() {
        if let Want::Properties { object, .. } = want {
            desk.objects().observe(
                &NetEvent::ObjectProperties(vec![ObjectProps {
                    object_id: object,
                    owner_id: DEMO_AGENT,
                    base_mask: u32::MAX,
                    owner_mask: u32::MAX,
                    ..Default::default()
                }]),
                now,
            );
        }
    }
    desk.tick_reads(&world, now);
    let revision = answered(&read).expect("fresh root")["revision"].clone();
    let args = json!({"object_id":object,"revision":revision,"action":"sale","value":{"type":"copy","price":25},"client_request_id":"general-sale"});
    let (change, answer) = call(EDIT, args.clone());
    desk.take(change, &ctx(&world), now);
    let request = sent(run(&mut desk, &world, now));
    assert!(matches!(
        request.command,
        BuildCmd::SetSaleInfo {
            sale_type: 2,
            price: 25,
            ..
        }
    ));
    assert!(answer.try_recv().is_err());
    desk.tick_reads(&world, now);
    assert!(answer.try_recv().is_err());
    desk.objects().observe(
        &NetEvent::ObjectProperties(vec![ObjectProps {
            object_id: object,
            owner_id: DEMO_AGENT,
            base_mask: u32::MAX,
            owner_mask: u32::MAX,
            sale_type: 2,
            sale_price: 25,
            ..Default::default()
        }]),
        now,
    );
    for command in request.followups {
        if let BuildCmd::SetClickAction { action, .. } = command {
            let native = object_mut(&mut world);
            native.click_action = action;
            native.full_update_serial += 1;
        }
    }
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("received General readback")["done"], true);
    let mut denied = args;
    denied["action"] = json!("deed_to_group");
    denied["value"] = json!(Uuid::nil());
    denied["client_request_id"] = json!("general-invalid-deed");
    assert!(plan(&mut desk, &world, EDIT, denied, now).is_err());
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
    assert!(matches!(send.command, BuildCmd::SetExtraParam { in_use: false, .. }));
    assert!(matches!(
        send.followups.as_slice(),
        [BuildCmd::SetShape { .. }, BuildCmd::SetFlags { phantom: false, .. }]
    ));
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
fn configured_probes_preserve_ray_origins_and_refuse_unloaded_or_revoked_surfaces() {
    use folderstorm_mcp_bridge::protocol::building::LINK;
    use folderstorm_mcp_bridge::recording::{Cadence, ProbeConfig, ProbeFrame, ProbeSource, TrackConfig};
    let now = Instant::now();
    let mut world = plaza();
    let region = world.main_region.expect("region");
    let heightmap = &mut world.regions.get_mut(&region).expect("region").heightmap;
    *heightmap = crate::world::terrain::Heightmap::new(256, 256);
    let heights: Vec<_> = (0..256).map(|i| 10.0 + 0.1 * (i % 16) as f32 + 0.2 * (i / 16) as f32).collect();
    heightmap.apply_patch(0, 0, 16, &heights);
    object_mut(&mut world).position = Vec3::new(8.0, 8.0, 20.0);
    object_mut(&mut world).rotation = glam::Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    world.agent.position = Vec3::new(8.0, 8.0, 20.0);
    let ids = demo_roots(&mut world, 3);
    let mut desk = desk_with(allow_all());
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let args = link_request(&mut desk, &world, &ids[..2], "probe-self-link", now);
    let (change, answer) = call(LINK, args);
    desk.take(change, &ctx(&world), now);
    let command = sent(run(&mut desk, &world, now)).command;
    for event in sim.reply(&world, &command) {
        let _ = world.apply(event);
    }
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("linked")["done"], true);
    let track = TrackConfig {
        track_id: "configured".into(),
        object_id: ids[0].to_string(),
        fields: vec!["spatial.configured_probes".into()],
        faces: vec![],
        probes: vec![ProbeConfig {
            probe_id: "belly".into(),
            frame: ProbeFrame::PrimLocal,
            origin_mm: [1000, 0, -500],
            direction: [0, 0, -1],
            range_mm: 12000,
            sweep_radius_mm: 100,
            sources: vec![ProbeSource::Terrain, ProbeSource::ViewerGeometry],
            targets: vec![ids[1].to_string(), ids[2].to_string()],
        }],
        cadence: Cadence::Hz { hz: 5 },
    };
    let sample = |desk: &mut Desk, world: &World, track: &TrackConfig| {
        building::Building::recording_snapshot_with_scene(desk.objects(), world, None, track, "configured", 1, now)
            .expect("recorded configured probes")
            .fields["spatial.configured_probes"]
            .value
            .clone()
            .expect("probe value")
    };
    let observed = sample(&mut desk, &world, &track);
    let rays = observed["probes"][0]["rays"].as_array().expect("sampled sweep");
    assert_eq!(rays.len(), 5);
    let (ox, oy) = aurora_net::handle_to_origin(region);
    let near = |actual: &Value, expected: f64| assert!((actual.as_f64().expect("number") - expected).abs() < 0.002);
    near(&rays[0]["origin_global_m"][0], f64::from(ox) + 8.0);
    near(&rays[0]["origin_global_m"][1], f64::from(oy) + 9.0);
    near(&rays[0]["origin_global_m"][2], 19.5);
    assert_eq!(rays[0]["surfaces"][0]["status"], "hit");
    near(&rays[0]["surfaces"][0]["distance_m"], 6.9);
    assert_eq!(rays[0]["surfaces"][1]["status"], "self_excluded");
    assert_eq!(rays[0]["surfaces"][2]["availability"], "unknown");
    assert!(rays[0]["surfaces"][2].get("position_global_m").is_none());
    assert!(building::Building::recording_probe_targets_authorized(
        desk.objects(),
        &world,
        &track
    ));
    let independent = world.objects.index_of_uuid(&ids[2]).expect("surface");
    world.objects.get_mut(independent).expect("surface").update_flags = 0;
    assert!(!building::Building::recording_probe_targets_authorized(
        desk.objects(),
        &world,
        &track
    ));
    let mut edge = track.clone();
    edge.probes[0].frame = ProbeFrame::Global;
    edge.probes[0].origin_mm = [(i64::from(ox) + 15) * 1000 + 800, (i64::from(oy) + 8) * 1000, 19500];
    edge.probes[0].sweep_radius_mm = 0;
    edge.probes[0].sources = vec![ProbeSource::Terrain];
    edge.probes[0].targets.clear();
    let missing = sample(&mut desk, &world, &edge);
    assert_eq!(missing["probes"][0]["rays"][0]["surfaces"][0]["availability"], "unknown");
}

#[test]
fn recovered_recording_can_be_queried_after_login_replaced_and_deleted_without_touching_active_session() {
    use folderstorm_mcp_bridge::protocol::recording;
    let now = Instant::now();
    let world = plaza();
    let old = format!("vs-{}", Uuid::new_v4().simple());
    let current = format!("vs-{}", Uuid::new_v4().simple());
    let config = json!({"duration_ms":1000,"tracks":[{"track_id":"root","object_id":the_box(),"fields":["transform.position","motion.speed"],"cadence":{"mode":"hz","hz":10}}]});
    let mut original = desk_with(allow_all());
    original.set_login(1, Some(old.clone()));
    read(&mut original, &world, now).expect("original permitted target properties");
    let mut original_view = ctx(&world);
    original_view.viewer_session = Some(old.clone());
    let (create, answer) = call(
        recording::CREATE,
        json!({"viewer_session":old,"client_request_id":"recover-fixture","config":config}),
    );
    original.take(create, &original_view, now);
    let created = answered(&answer).expect("original recording");
    let id = created["recording_id"].as_str().expect("id").to_owned();
    let original_args = json!({"viewer_session":old,"recording_id":id});
    let (start, answer) = call(recording::START, original_args.clone());
    original.take(start, &original_view, now);
    assert_eq!(answered(&answer).expect("start")["phase"], "running");
    for step in 0..=10 {
        original.tick_reads(&world, now + Duration::from_millis(step * 100));
        std::thread::sleep(Duration::from_millis(2));
    }
    let end = now + Duration::from_secs(1);
    let mut finalized = false;
    for _ in 0..300 {
        let (status, answer) = call(recording::STATUS, original_args.clone());
        original.take(status, &original_view, end);
        if answered(&answer).expect("status")["storage"]["finalized"] == true {
            finalized = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(finalized);
    drop(original);
    let previous_folder = super::recording::session_root(&world, &old).join(&id);
    assert!(previous_folder.is_dir());
    let mut desk = desk_with(allow_all());
    desk.set_login(2, Some(current.clone()));
    let mut view = ctx(&world);
    view.viewer_session = Some(current.clone());
    let mut discovered = None;
    for _ in 0..300 {
        let (list, answer) = call(recording::LIST, json!({"viewer_session":current}));
        desk.take(list, &view, end);
        let result = answered(&answer).expect("list recovered");
        if result["recovery"]["pending"] == false {
            discovered = Some(result);
            break;
        }
        desk.tick_reads(&world, end);
        std::thread::sleep(Duration::from_millis(5));
    }
    let discovered = discovered.expect("recovery worker");
    assert_eq!(discovered["recovery"]["failed"], false);
    let prior = discovered["recovery"]["recordings"]
        .as_array()
        .expect("records")
        .iter()
        .find(|record| record["recording_id"] == id)
        .expect("prior session descriptor");
    assert_eq!(prior["recovered"], true);
    assert_eq!(prior["phase"], "stopped");
    assert!(prior.get("config").is_none());
    read(&mut desk, &world, end).expect("fresh current-login target properties");
    let (query, answer) = call(
        recording::QUERY,
        json!({"viewer_session":current,"recording_id":id,"track_id":"root","start_us":0,"end_us":1000000,"limit":8}),
    );
    desk.take(query, &view, end);
    let mut queried = None;
    for _ in 0..300 {
        desk.tick_reads(&world, end);
        if let Ok(result) = answer.try_recv() {
            queried = Some(result);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let page = queried.expect("query worker").expect("authorized recovered query");
    assert!(page["samples"].as_array().expect("samples").len() >= 3);
    let (summary, answer) = call(
        recording::QUERY,
        json!({"viewer_session":current,"recording_id":id,"track_id":"root","start_us":0,"end_us":1000000,
            "summary":{"field":"motion.speed","buckets":4}}),
    );
    desk.take(summary, &view, end);
    let mut summarized = None;
    for _ in 0..300 {
        desk.tick_reads(&world, end);
        if let Ok(result) = answer.try_recv() {
            summarized = Some(result);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let summary = summarized.expect("summary worker").expect("authorized recovered summary");
    assert!(summary["summary"]["count"].as_u64().expect("count") >= 3);

    let (export, answer) = call(
        recording::EXPORT,
        json!({"viewer_session":current,"recording_id":id,"track_id":"root","start_us":0,"end_us":1000000,
            "fields":["transform.position"],"format":"archive"}),
    );
    desk.take(export, &view, end);
    assert_eq!(code(answered(&answer)), ErrorCode::NotAllowed);
    let (start, answer) = call(recording::START, json!({"viewer_session":current,"recording_id":id}));
    desk.take(start, &view, end);
    assert_eq!(code(answered(&answer)), ErrorCode::NotAllowed);
    let (create, answer) = call(
        recording::CREATE,
        json!({"viewer_session":current,"client_request_id":"active-fixture","config":{"duration_ms":1000,"tracks":[{"track_id":"root","object_id":the_box(),"fields":["transform.position"],"cadence":{"mode":"hz","hz":1}}]}}),
    );
    desk.take(create, &view, end);
    let active = answered(&answer).expect("distinct recording")["recording_id"]
        .as_str()
        .expect("id")
        .to_owned();
    let current_folder = super::recording::session_root(&world, &current).join(&active);
    for _ in 0..300 {
        if current_folder.is_dir() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(current_folder.is_dir());
    let mut deleted = false;
    for _ in 0..300 {
        let (delete, answer) = call(recording::DELETE, json!({"viewer_session":current,"recording_id":id}));
        desk.take(delete, &view, end);
        if answered(&answer).expect("delete")["deleted"] == true {
            deleted = true;
            break;
        }
        desk.tick_reads(&world, end);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(deleted);
    assert!(!previous_folder.exists());
    assert!(current_folder.exists());
    let (stop, answer) = call(recording::STOP, json!({"viewer_session":current,"recording_id":active}));
    desk.take(stop, &view, end);
    assert_eq!(answered(&answer).expect("stop current")["phase"], "stopped");
}

#[test]
fn environment_recording_observes_received_wind_known_parcel_and_local_lighting() {
    use folderstorm_mcp_bridge::object_properties::{Availability, Frame, Source};
    use folderstorm_mcp_bridge::recording::{Cadence, TrackConfig};

    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let region = world.main_region.expect("demo region");
    world.regions.get_mut(&region).expect("region").wind_received = None;
    world.parcel = None;
    let mut time_of_day = 0;
    let (sky, _) = world.environment_frames(&mut time_of_day);
    world.sky_directions = (sky.sun_direction(), sky.moon_direction());
    let track = TrackConfig {
        track_id: "environment".into(),
        object_id: the_box().to_string(),
        fields: [
            "environment.wind_velocity",
            "environment.wind_age",
            "environment.parcel_local_id",
            "environment.parcel_flags",
            "environment.viewer_sun_direction",
            "environment.viewer_moon_direction",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        faces: vec![],
        probes: vec![],
        cadence: Cadence::Hz { hz: 5 },
    };
    read(&mut desk, &world, now).expect("authorized box");
    let sample = |desk: &mut Desk, world: &World, now: Instant| {
        building::Building::recording_snapshot(desk.objects(), world, &track, "environment", 1, now).expect("environment track")
    };
    let before = sample(&mut desk, &world, now);
    assert_eq!(before.fields["environment.wind_velocity"].availability, Availability::Unknown);
    assert_eq!(before.fields["environment.parcel_local_id"].availability, Availability::Unknown);
    let sun = &before.fields["environment.viewer_sun_direction"];
    assert_eq!(sun.source, Some(Source::ViewerState));
    assert_eq!(sun.value, Some(json!(world.sky_directions.0.to_array())));

    let grid = aurora_net::terrain::WindGrid {
        velocities: [Vec3::new(1.0, -2.0, 0.25); 256],
    };
    world.apply_received(
        NetEvent::Wind {
            handle: region,
            grid: Box::new(grid),
        },
        now - Duration::from_millis(500),
    );
    world.parcel = Some(Arc::new(aurora_net::ParcelInfo {
        local_id: 12,
        flags: 0x42,
        bitmap: vec![255; 512],
        ..Default::default()
    }));
    let fresh = sample(&mut desk, &world, now);
    let wind = &fresh.fields["environment.wind_velocity"];
    assert_eq!(wind.value, Some(json!([2.0, -4.0, 0.5])));
    assert_eq!(wind.source, Some(Source::Calculated));
    assert_eq!(wind.frame, Some(Frame::Region));
    assert_eq!(fresh.fields["environment.wind_age"].value, Some(json!(0.5)));
    assert_eq!(fresh.fields["environment.parcel_local_id"].value, Some(json!(12)));
    assert_eq!(fresh.fields["environment.parcel_flags"].value, Some(json!(0x42)));

    let still = aurora_net::terrain::WindGrid::default();
    world.apply_received(
        NetEvent::Wind {
            handle: region,
            grid: Box::new(still),
        },
        now,
    );
    world.parcel = None;
    let after = sample(&mut desk, &world, now);
    assert_eq!(after.fields["environment.wind_velocity"].value, Some(json!([0.0, 0.0, 0.0])));
    assert_eq!(after.fields["environment.wind_age"].value, Some(json!(0.0)));
    assert_eq!(after.fields["environment.parcel_flags"].availability, Availability::Unknown);
}

#[test]
fn native_received_cadence_records_full_and_terse_reports_before_the_next_frame() {
    use aurora_net::{ObjectPacketKind, ObjectPacketReceipt, objects::TerseUpdate};
    use folderstorm_mcp_bridge::protocol::recording;

    let now = Instant::now();
    let mut world = plaza();
    let region = world.main_region.expect("demo region");
    let mut desk = desk_with(allow_all());
    let session = format!("vs-{}", Uuid::new_v4().simple());
    desk.set_login(1, Some(session.clone()));
    read(&mut desk, &world, now).expect("permitted recorded object");
    let mut view = ctx(&world);
    view.viewer_session = Some(session.clone());
    let (create, answer) = call(
        recording::CREATE,
        json!({
            "viewer_session": session, "client_request_id": "native-report-cadence",
            "config": {"duration_ms":2000,"tracks":[{
                "track_id":"native", "object_id":the_box(),
                "fields":["motion.reported_position","motion.velocity","timing.update_serial","timing.packet_sequence","timing.packet_kind","motion.correction_position","timing.update_age","timing.sim_fps","timing.script_time"],
                "cadence":{"mode":"every_received_update"}
            }]}
        }),
    );
    desk.take(create, &view, now);
    let id = answered(&answer).expect("create native event track")["recording_id"].clone();
    let args = json!({"viewer_session":session,"recording_id":id});
    let (start, answer) = call(recording::START, args.clone());
    desk.take(start, &view, now);
    assert_eq!(answered(&answer).expect("start")["phase"], "running");
    assert!(desk.recording_received_targets().contains(&the_box()));

    let update = crate::demo::events()
        .into_iter()
        .find_map(|event| match event {
            NetEvent::ObjectUpdates { objects, .. } => objects.into_iter().find(|o| o.full_id == the_box()),
            _ => None,
        })
        .expect("demo full report");
    let first_pos = update.position;
    let full_raw = super::ReceivedMotion::full(&update);
    let idx = world.objects.upsert_at_with_packet(
        region,
        update.clone(),
        Some(now + Duration::from_millis(15)),
        now + Duration::from_millis(20),
        Some(ObjectPacketReceipt {
            sequence: 741,
            kind: ObjectPacketKind::Compressed,
            received_at: now + Duration::from_millis(15),
        }),
    );
    desk.record_received(&world, the_box(), full_raw);
    let second_pos = first_pos + Vec3::X;
    let terse = TerseUpdate {
        local_id: update.local_id,
        state: update.state,
        is_avatar: false,
        foot_plane: None,
        position: second_pos,
        velocity: Vec3::new(2.0, 3.0, 0.0),
        acceleration: Vec3::ZERO,
        rotation: update.rotation,
        angular_velocity: Vec3::ZERO,
        texture_entry: None,
    };
    world.objects.apply_terse_at_with_packet(
        idx,
        &terse,
        Some(now + Duration::from_millis(21)),
        now + Duration::from_millis(22),
        Some(ObjectPacketReceipt {
            sequence: 900,
            kind: ObjectPacketKind::Terse,
            received_at: now + Duration::from_millis(21),
        }),
    );
    desk.record_received(&world, the_box(), super::ReceivedMotion::terse(&terse));
    // Only now does the viewer reach its ordinary frame sampling pass.
    let end = now + Duration::from_millis(200);
    desk.tick_reads(&world, end);
    let mut view = ctx(&world);
    view.viewer_session = Some(session.clone());
    let (stop, answer) = call(recording::STOP, args.clone());
    desk.take(stop, &view, end);
    assert_eq!(answered(&answer).expect("stop")["phase"], "stopped");
    let mut status = json!(null);
    for _ in 0..300 {
        let (call, answer) = call(recording::STATUS, args.clone());
        desk.take(call, &view, end);
        status = answered(&answer).expect("status");
        if status["storage"]["finalized"] == true {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(status["storage"]["finalized"], true);
    assert_eq!(status["tracks"]["native"]["due"], 2);
    assert_eq!(status["storage"]["samples_written"], 2);
    assert_eq!(status["tracks"]["native"]["distinct_report_observations"], 2);
    assert!(status["track_rates"]["native"]["requested_max_hz"].is_null());
    let (query, answer) = call(
        recording::QUERY,
        json!({
            "viewer_session":session, "recording_id":id, "track_id":"native", "start_us":0, "end_us":500000
        }),
    );
    desk.take(query, &view, end);
    let mut page = None;
    for _ in 0..300 {
        desk.tick_reads(&world, end);
        if let Ok(result) = answer.try_recv() {
            page = Some(result.expect("native query"));
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let page = page.expect("committed query");
    let rows = page["samples"].as_array().expect("native samples");
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[0]["snapshot"]["fields"]["motion.reported_position"]["value"],
        json!(first_pos.to_array())
    );
    assert_eq!(
        rows[1]["snapshot"]["fields"]["motion.reported_position"]["value"],
        json!(second_pos.to_array())
    );
    assert_eq!(rows[1]["snapshot"]["fields"]["motion.velocity"]["value"], json!([2.0, 3.0, 0.0]));
    assert_eq!(rows[0]["timing"]["source_event"]["received_offset_us"], 15000);
    assert_eq!(rows[0]["timing"]["source_event"]["applied_us"], 20000);
    assert_eq!(rows[0]["timing"]["source_event"]["full"], true);
    assert_eq!(rows[1]["timing"]["source_event"]["received_offset_us"], 21000);
    assert_eq!(rows[1]["timing"]["source_event"]["applied_us"], 22000);
    assert_eq!(rows[1]["timing"]["source_event"]["full"], false);
    assert_eq!(rows[0]["timing"]["source_event"]["packet_sequence"], 741);
    assert_eq!(rows[1]["timing"]["source_event"]["packet_sequence"], 900);
    assert_eq!(rows[0]["snapshot"]["fields"]["timing.packet_kind"]["value"], "compressed");
    assert_eq!(
        rows[1]["snapshot"]["fields"]["motion.correction_position"]["availability"],
        "available"
    );
    assert_eq!(rows[1]["snapshot"]["fields"]["timing.update_age"]["value"], 0.001);
    assert_eq!(rows[1]["snapshot"]["fields"]["timing.sim_fps"]["availability"], "unknown");
    assert_eq!(rows[1]["snapshot"]["fields"]["timing.script_time"]["availability"], "unknown");
    assert!(rows[1]["timing"]["source_event"]["report_serial"].as_u64() > rows[0]["timing"]["source_event"]["report_serial"].as_u64());
    let (delete, answer) = call(recording::DELETE, args);
    desk.take(delete, &view, end);
    assert!(answered(&answer).is_ok());
}

#[test]
fn recorded_viewer_timing_distinguishes_frame_stall_transport_and_region_handoff() {
    use crate::world::mcp_timing::{FrameTiming, TransportTiming};
    use aurora_net::{NetStatsSnapshot, stats::MainPing};
    use folderstorm_mcp_bridge::object_properties::Availability;
    use folderstorm_mcp_bridge::recording::{Cadence, TrackConfig};
    let mut world = plaza();
    let region = world.main_region.expect("demo region");
    let now = Instant::now();
    let mut desk = desk_with(allow_all());
    read(&mut desk, &world, now).expect("object accessible");
    let track = TrackConfig {
        track_id: "viewer".into(),
        object_id: the_box().to_string(),
        fields: [
            "timing.viewer_frame_serial",
            "timing.viewer_frame_time",
            "timing.viewer_fps",
            "timing.viewer_frame_age",
            "timing.viewer_gpu_latest_time",
            "timing.viewer_gpu_frame_index",
            "timing.viewer_gpu_result_age",
            "timing.session_packets_in",
            "timing.session_in_kbps",
            "timing.session_rate_interval",
            "timing.session_confirmed_loss_percent",
            "timing.session_events_queued",
            "timing.main_ping",
            "timing.main_region_handoff_serial",
            "timing.main_region_handoff_age",
            "timing.sim_fps",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        faces: vec![],
        probes: vec![],
        cadence: Cadence::Hz { hz: 10 },
    };
    let sample = |desk: &mut Desk, world: &World, at| {
        building::Building::recording_snapshot(desk.objects(), world, &track, "viewer", 1, at).expect("timing sample")
    };
    let before = sample(&mut desk, &world, now);
    assert_eq!(before.fields["timing.viewer_frame_serial"].availability, Availability::Unknown);
    world.mcp_timing.handoff(region, now);
    let frame = |at, serial, period_ms, packets_in, bytes_in, lost, pending_events| FrameTiming {
        at,
        serial,
        period_ms,
        wall_work_ms: Some(5.0),
        cpu_encode_ms: Some(1.0),
        gpu_latest: None,
        transport: Some(TransportTiming {
            counters: NetStatsSnapshot {
                packets_in,
                bytes_in,
                packets_lost: lost,
                ..Default::default()
            },
            pending_events,
            rates: None,
            main_ping: Some(MainPing {
                region,
                received_at: now,
                milliseconds: 140.0,
            }),
        }),
    };
    world.mcp_timing.frame(frame(now, 70, 20.0, 100, 2000, 3, 1));
    let first = sample(&mut desk, &world, now);
    assert_eq!(first.fields["timing.session_in_kbps"].availability, Availability::Unknown);
    let after = now + Duration::from_millis(500);
    let mut measured = frame(after, 71, 500.0, 119, 4000, 4, 12);
    measured.gpu_latest = Some(aurora_render::PrimaryGpuTime {
        frame_index: 68,
        milliseconds: 9.5,
        harvested_at: after,
    });
    world.mcp_timing.frame(measured);
    let stalled = sample(&mut desk, &world, after);
    for (field, expected) in [
        ("timing.viewer_frame_serial", json!(71)),
        ("timing.viewer_frame_time", json!(500.0)),
        ("timing.viewer_fps", json!(2.0)),
        ("timing.session_in_kbps", json!(32.0)),
        ("timing.session_rate_interval", json!(0.5)),
        ("timing.session_confirmed_loss_percent", json!(5.0)),
        ("timing.session_events_queued", json!(12)),
        ("timing.main_ping", json!(140.0)),
    ] {
        assert_eq!(stalled.fields[field].value, Some(expected), "{field}");
    }
    assert_eq!(first.fields["timing.viewer_gpu_latest_time"].availability, Availability::Unknown);
    assert_eq!(stalled.fields["timing.viewer_gpu_latest_time"].value, Some(json!(9.5)));
    assert_eq!(stalled.fields["timing.viewer_gpu_frame_index"].value, Some(json!(68)));
    assert_eq!(stalled.fields["timing.viewer_gpu_result_age"].value, Some(json!(0.0)));
    assert_eq!(stalled.fields["timing.session_packets_in"].value, Some(json!(19)));
    assert_eq!(stalled.fields["timing.sim_fps"].availability, Availability::Unknown);
    let stale = sample(&mut desk, &world, after + Duration::from_secs(4));
    assert_eq!(stale.fields["timing.viewer_frame_time"].availability, Availability::Stale);
    assert_eq!(stale.fields["timing.session_packets_in"].availability, Availability::Stale);
    assert_eq!(stale.fields["timing.viewer_frame_age"].value, Some(json!(4.0)));

    let neighbor = region.wrapping_add(256u64 << 32);
    let changed_at = after + Duration::from_millis(50);
    let mut mismatched = frame(changed_at, 72, 50.0, 120, 4050, 4, 1);
    mismatched.transport.as_mut().expect("transport").main_ping = Some(MainPing {
        region: neighbor,
        received_at: changed_at,
        milliseconds: 141.0,
    });
    world.mcp_timing.frame(mismatched);
    let changed = sample(&mut desk, &world, changed_at);
    assert_eq!(changed.fields["timing.main_region_handoff_serial"].value, Some(json!(1)));
    assert_eq!(changed.fields["timing.main_ping"].availability, Availability::Unknown);

    world.main_region = Some(neighbor);
    world.mcp_timing.handoff(neighbor, changed_at);
    assert_eq!(world.mcp_timing.handoff_count, 2);
    assert_eq!(world.mcp_timing.handoff_at, Some(changed_at));
    assert!(matches!(
        building::Building::recording_snapshot(desk.objects(), &world, &track, "viewer", 1, changed_at),
        Err(Availability::PermissionDenied)
    ));
}

#[test]
fn recording_observes_specialist_object_state_and_only_authorized_contents_aggregates() {
    use aurora_net::{
        build::TaskItem,
        objects::{AttachedSound, TextureAnim},
    };
    use folderstorm_mcp_bridge::object_properties::Availability;
    use folderstorm_mcp_bridge::protocol::objects::LIST;
    use folderstorm_mcp_bridge::recording::{Cadence, TrackConfig};
    let now = Instant::now();
    let mut world = plaza();
    let mut desk = desk_with(allow_all());
    let protected = Uuid::from_u128(0xABCD_1234);
    let mut particle_bytes = vec![0; aurora_prim::particles::PS_LEGACY_DATA_BLOCK_SIZE];
    particle_bytes[0] = 1; // Nonzero CRC is necessary for a source block.
    let expected_particles = aurora_prim::particles::parse(&particle_bytes).expect("decoded source fixture");
    let prim = object_mut(&mut world);
    prim.owner_id = DEMO_AGENT;
    prim.tex_anim = Some(TextureAnim {
        mode: TextureAnim::ON | TextureAnim::LOOP,
        face: 2,
        size_x: 4,
        size_y: 2,
        start: 0.0,
        length: 8.0,
        rate: 3.0,
    });
    prim.particles = Some(particle_bytes);
    prim.sound = AttachedSound {
        id: protected,
        gain: 0.25,
        flags: 1,
        radius: 6.0,
    };
    prim.media_url = "https://invalid.example/private-test-url".into();
    prim.render.geom = Some(crate::scene::GeomKey::Mesh {
        id: protected,
        lod: 2,
        alt: 0,
    });
    prim.render.pending_geom = Some(crate::scene::GeomKey::Mesh {
        id: protected,
        lod: 3,
        alt: 0,
    });
    read(&mut desk, &world, now).expect("owner properties");
    let track = TrackConfig {
        track_id: "specialist".into(),
        object_id: the_box().to_string(),
        fields: [
            "feature.texture_animation.enabled",
            "feature.texture_animation.rate",
            "feature.particles.present",
            "feature.particles.burst_interval",
            "feature.sound.requested",
            "feature.sound.gain",
            "feature.media.present",
            "geometry.bound_lod",
            "geometry.pending_lod",
            "contents.item_count",
            "contents.script_count",
            "contents.inventory_serial",
            "contents.snapshot_age",
            "physics.center_of_mass",
            "physics.inertia",
            "object.seated_avatar_count",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        faces: vec![],
        probes: vec![],
        cadence: Cadence::Hz { hz: 2 },
    };
    let snapshot = |desk: &mut Desk, world: &World, at| {
        building::Building::recording_snapshot(desk.objects(), world, &track, "specialist", 1, at).expect("object state")
    };
    let before = snapshot(&mut desk, &world, now);
    assert_eq!(before.fields["feature.texture_animation.enabled"].value, Some(json!(true)));
    assert_eq!(before.fields["feature.texture_animation.rate"].value, Some(json!(3.0)));
    assert_eq!(
        before.fields["feature.particles.burst_interval"].value,
        Some(json!(expected_particles.burst_rate))
    );
    assert_eq!(before.fields["feature.sound.gain"].value, Some(json!(0.25)));
    assert_eq!(before.fields["feature.media.present"].value, Some(json!(true)));
    assert_eq!(before.fields["geometry.bound_lod"].value, Some(json!(2)));
    assert_eq!(before.fields["geometry.pending_lod"].value, Some(json!(3)));
    assert_eq!(before.fields["contents.item_count"].availability, Availability::Unknown);
    assert_eq!(before.fields["physics.center_of_mass"].availability, Availability::Unsupported);
    assert_eq!(before.fields["physics.inertia"].availability, Availability::Unsupported);
    assert!(!serde_json::to_string(&before).unwrap().contains(&protected.to_string()));
    assert!(!serde_json::to_string(&before).unwrap().contains("private-test-url"));
    let (list, answer) = call(LIST, json!({"object_id":the_box()}));
    desk.take(list, &ctx(&world), now);
    for _ in 0..4 {
        for want in desk.objects().wanted() {
            let event = match want {
                Want::Properties { object, .. } => NetEvent::ObjectProperties(vec![ObjectProps {
                    object_id: object,
                    owner_id: DEMO_AGENT,
                    ..Default::default()
                }]),
                Want::Contents { object, .. } => NetEvent::TaskInventory {
                    object,
                    serial: Some(4),
                    result: Ok(vec![
                        TaskItem {
                            item_id: Uuid::from_u128(101),
                            asset_type: 10,
                            asset_id: protected,
                            owner_id: DEMO_AGENT,
                            name: "protected-script-name".into(),
                            ..Default::default()
                        },
                        TaskItem {
                            item_id: Uuid::from_u128(102),
                            asset_type: 7,
                            owner_id: DEMO_AGENT,
                            ..Default::default()
                        },
                    ]),
                },
            };
            desk.objects().observe(&event, now);
        }
        desk.tick_reads(&world, now);
    }
    answered(&answer).expect("authorized contents listing");
    let sampled = snapshot(&mut desk, &world, now + Duration::from_secs(1));
    assert_eq!(sampled.fields["contents.item_count"].value, Some(json!(2)));
    assert_eq!(sampled.fields["contents.script_count"].value, Some(json!(1)));
    assert_eq!(sampled.fields["contents.inventory_serial"].value, Some(json!(4)));
    assert_eq!(sampled.fields["contents.snapshot_age"].value, Some(json!(1.0)));
    assert!(!serde_json::to_string(&sampled).unwrap().contains("protected-script-name"));
    assert!(!serde_json::to_string(&sampled).unwrap().contains(&protected.to_string()));
    assert!(desk.objects().wanted().is_empty(), "passive sample requests no contents or assets");
    desk.objects().observe(
        &NetEvent::TaskInventory {
            object: the_box(),
            serial: Some(5),
            result: Ok(vec![]),
        },
        now + Duration::from_secs(2),
    );
    let stale = snapshot(&mut desk, &world, now + Duration::from_secs(2));
    assert_eq!(stale.fields["contents.item_count"].availability, Availability::Stale);
    let prim = object_mut(&mut world);
    prim.update_flags &= !crate::ui::context::flags::OBJECT_YOU_OWNER;
    prim.update_flags |= crate::ui::context::flags::OBJECT_MOVE | crate::ui::context::flags::OBJECT_MODIFY;
    prim.owner_id = STRANGER;
    let denied = snapshot(&mut desk, &world, now + Duration::from_secs(2));
    assert_eq!(denied.fields["contents.item_count"].availability, Availability::PermissionDenied);
}

#[test]
fn recorded_link_pose_uses_uuid_across_region_rekey_and_starts_new_keyframe() {
    use folderstorm_mcp_bridge::object_properties::Frame;
    use folderstorm_mcp_bridge::recording::{Cadence, Delta, TrackConfig};
    let mut world = plaza();
    let now = Instant::now();
    let original_region = world.main_region.expect("demo region");
    let (x, y) = aurora_net::handle_to_origin(original_region);
    let destination = aurora_net::origin_to_handle(x + 256, y);
    let mut root = crate::build::replace::demo_update(world.objects.get(index(&world)).expect("template"));
    root.local_id = 1_840_001;
    root.full_id = prim_id(root.local_id);
    root.parent_id = 0;
    root.owner_id = DEMO_AGENT;
    root.position = Vec3::new(255.7, 20.0, 30.0);
    root.rotation = glam::Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let mut child = root.clone();
    child.local_id = 1_840_002;
    child.full_id = prim_id(child.local_id);
    child.parent_id = root.local_id;
    child.position = Vec3::new(0.0, 0.5, 0.0);
    child.rotation = glam::Quat::from_rotation_x(0.3);
    world.apply(NetEvent::ObjectUpdates {
        handle: original_region,
        objects: vec![root.clone(), child.clone()],
    });
    let mut desk = desk_with(allow_all());
    link_read(&mut desk, &world, child.full_id, now);
    let track = TrackConfig {
        track_id: "child".into(),
        object_id: child.full_id.to_string(),
        fields: [
            "object.parent_id",
            "object.root_id",
            "transform.position",
            "transform.rotation",
            "transform.region_position",
            "transform.global_position",
            "transform.region_rotation",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        faces: vec![],
        probes: vec![],
        cadence: Cadence::Hz { hz: 5 },
    };
    let before =
        building::Building::recording_snapshot(desk.objects(), &world, &track, "before", 1, now).expect("initial linked child pose");
    assert_eq!(before.fields["object.parent_id"].value, Some(json!(root.full_id)));
    assert_eq!(before.fields["transform.position"].frame, Some(Frame::Parent));
    world.apply(NetEvent::MainRegionChanged { handle: destination });
    root.local_id += 100;
    root.position.x = 0.2;
    child.local_id += 100;
    child.parent_id = root.local_id;
    world.apply(NetEvent::ObjectUpdates {
        handle: destination,
        objects: vec![root.clone(), child.clone()],
    });
    link_read(&mut desk, &world, child.full_id, now + Duration::from_millis(200));
    let after = building::Building::recording_snapshot(desk.objects(), &world, &track, "after", 2, now + Duration::from_millis(200))
        .expect("rekeyed linked child pose");
    assert_eq!(before.object_id, after.object_id);
    assert_eq!(after.region_handle, destination);
    assert_eq!(after.fields["object.root_id"].value, Some(json!(root.full_id)));
    assert_eq!(before.fields["transform.position"].value, after.fields["transform.position"].value);
    assert_eq!(after.fields["transform.position"].frame, Some(Frame::Parent));
    let global_x = |snapshot: &folderstorm_mcp_bridge::object_properties::Snapshot| {
        snapshot.fields["transform.global_position"]
            .value
            .as_ref()
            .expect("global position")[0]
            .as_f64()
            .expect("coordinate")
    };
    assert!((global_x(&after) - global_x(&before) - 0.5).abs() < 0.001);
    assert!(Delta::between(&before, &after).is_none(), "crossing needs an independent keyframe");
}

#[test]
fn unsupported_specialist_build_writes_are_refused_before_any_send() {
    use folderstorm_mcp_bridge::protocol::building::{EDIT, FEATURE, SHAPE};
    let world = plaza();
    let mut desk = desk_with(allow_all());
    let now = Instant::now();
    let revision = link_read(&mut desk, &world, the_box(), now)["revision"].clone();
    for action in ["group_deed", "search_visibility", "set_owner"] {
        let args = json!({"object_id":the_box(),"revision":revision,"action":action,"value":true,"client_request_id":format!("unsupported-{action}")});
        assert_eq!(code(plan(&mut desk, &world, EDIT, args, now)), ErrorCode::InvalidArguments);
    }
    for kind in ["particles", "media", "sound"] {
        let args = json!({"object_id":the_box(),"revision":revision,"kind":kind,"changes":{"enabled":true},"client_request_id":format!("unsupported-{kind}")});
        assert_eq!(code(plan(&mut desk, &world, FEATURE, args, now)), ErrorCode::InvalidArguments);
    }
    let args =
        json!({"object_id":the_box(),"revision":revision,"changes":{"base_type":"mesh"},"client_request_id":"unsupported-mesh-conversion"});
    assert_eq!(code(plan(&mut desk, &world, SHAPE, args, now)), ErrorCode::InvalidArguments);
    assert!(run(&mut desk, &world, now).is_none());
}

#[test]
fn delete_owned_root_and_linkset_to_trash_with_confirmation_and_idempotent_receipt() {
    use folderstorm_mcp_bridge::protocol::building::{EDIT, LINK};

    let mut world = plaza();
    let trash = actions::system(&world.inventory, 14).expect("Trash");
    let mut desk = desk_with(allow_all());
    let mut sim = crate::build::demo_sim::DemoSim::default();
    let now = Instant::now();
    let ids = demo_roots(&mut world, 4);

    let link_args = link_request(&mut desk, &world, &ids[..2], "delete-pair", now);
    let (link, answer) = call(LINK, link_args);
    desk.take(link, &ctx(&world), now);
    let command = sent(run(&mut desk, &world, now)).command;
    for event in sim.reply(&world, &command) {
        let _ = world.apply(event);
    }
    desk.tick_reads(&world, now);
    assert_eq!(answered(&answer).expect("linkset")["done"], true);

    let mut child_args = link_request(&mut desk, &world, &ids[1..2], "delete-child", now);
    child_args["action"] = json!("delete");
    assert!(plan(&mut desk, &world, EDIT, child_args, now).is_err());

    for (offset, root) in [(0, ids[0]), (2, ids[2])] {
        let mut args = link_read(&mut desk, &world, root, now);
        args["action"] = json!("delete");
        args["client_request_id"] = json!(format!("delete-refused-{offset}"));
        let (request, answer) = call(EDIT, args.clone());
        desk.take(request, &ctx(&world), now);
        let question = desk.question(now).expect("delete confirmation");
        assert!(question.summary.to_lowercase().contains("delete"));
        desk.decide(question.number, false);
        assert!(run(&mut desk, &world, now).is_none());
        assert!(answered(&answer).is_err());
        assert!(world.objects.index_of_uuid(&root).is_some());

        args["client_request_id"] = json!(format!("delete-approved-{offset}"));
        let previous_trash = world.inventory.folders[&trash].items.len();
        let (request, answer) = call(EDIT, args.clone());
        desk.take(request, &ctx(&world), now);
        let question = desk.question(now).expect("delete confirmation");
        desk.decide(question.number, true);
        let command = sent(run(&mut desk, &world, now)).command;
        assert!(matches!(&command, BuildCmd::DeRez { destination, destination_id, local_ids, .. }
            if *destination == aurora_net::build::derez::TRASH && *destination_id == trash && local_ids.len() == 1));
        assert!(answer.try_recv().is_err(), "no success before the delete is observed");
        for event in sim.reply(&world, &command) {
            let _ = world.apply(event);
        }
        desk.tick_reads(&world, now);
        let result = answered(&answer).expect("delete observed");
        assert_eq!(result["done"], true);
        assert_eq!(result["trash_folder_id"], json!(trash));
        assert_eq!(world.inventory.folders[&trash].items.len(), previous_trash + 1);
        assert!(world.objects.index_of_uuid(&root).is_none());
        assert!(world.objects.index_of_uuid(&ids[3]).is_some(), "neighbor remains");
        if offset == 0 {
            assert!(world.objects.index_of_uuid(&ids[1]).is_none(), "whole linkset removed");
            assert!(world.objects.index_of_uuid(&ids[2]).is_some());
        }
        let (duplicate, answer) = call(EDIT, args);
        desk.take(duplicate, &ctx(&world), now);
        assert_eq!(answered(&answer).expect("receipt")["duplicate"], true);
        assert!(run(&mut desk, &world, now).is_none());
    }
}

#[test]
fn native_demo_delete_of_other_owned_object_does_not_add_to_our_trash() {
    let mut world = plaza();
    object_mut(&mut world).owner_id = STRANGER;
    let trash = actions::system(&world.inventory, 14).expect("Trash");
    let before = world.inventory.folders[&trash].items.len();
    let handle = world.objects.get(index(&world)).expect("demo object").key.region;
    let command = BuildCmd::DeRez {
        handle,
        local_ids: vec![BOX_LOCAL],
        destination: aurora_net::build::derez::TRASH,
        destination_id: trash,
        group_id: world.groups.active,
    };
    let mut sim = crate::build::demo_sim::DemoSim::default();
    for event in sim.reply(&world, &command) {
        let _ = world.apply(event);
    }
    assert!(world.objects.index_of_uuid(&the_box()).is_none());
    assert_eq!(world.inventory.folders[&trash].items.len(), before);
}
