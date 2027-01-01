//! Folderstorm: the local assistant's navigation (folderstorm/plans/mcp.md,
//! "Phase 3, part 4: navigation"), after Folderstorm (C++)'s
//! `doc/plans/mcp-navigation.md`. Two halves:
//!
//! - **The rules** ([`plan`]): a move, a take-off or landing, a teleport,
//!   checked as the viewer checks the same action of the user (the double
//!   click on the ground and its RLVa rule, the Fly button's
//!   `autopilot::can_takeoff`, the teleport's `rlva_allows_command`), with
//!   the assistant's own bounds on top (same region, 64 m, sitting, a walk of
//!   the viewer's own never interrupted). Nothing here sends anything: the
//!   app starts the autopilot, flies or teleports (`app/local_assistant.rs`).
//! - **The navigator** ([`Navigator`]), held by the desk: the assistant's
//!   move or teleport under way, followed once per frame from what the frame
//!   shows ([`Frame`]), just before the autopilot runs. It ends a move when
//!   it arrives, or stops it, saying why ([`Reason`]): its timeout, the
//!   user's input, another walk, a teleport, the permissions, the login. It
//!   only ever stops the autopilot it started ([`PilotId`]). A teleport is
//!   submitted once and never sent again; its end is observed, not assumed.

use super::changes::{Planned, Work as ChangeWork};
use super::tools::{Ctx, Session, err};
use crate::world::World;
use folderstorm_mcp_bridge::protocol::navigation::{
    CONTROL, FLYING_SET, HEIGHT_MAX, MESSAGE, MOVE_DISTANCE_MAX, MOVE_TIMEOUT_DEFAULT, MOVE_TIMEOUT_MAX, MOVE_TO, PERMISSION,
    STOP_DISTANCE, STOP_DISTANCE_DEFAULT, TELEPORT, TELEPORT_INTERVAL, TELEPORT_WAIT,
};
use folderstorm_mcp_bridge::receipts::{Receipt, State};
use folderstorm_mcp_bridge::server::Pending;
use folderstorm_mcp_bridge::{ErrorCode, ToolError};
use glam::{DVec3, Vec3};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// A move that stopped this close to its target (beyond its stop distance)
/// counts as arrived: the avatar coasts a little once the autopilot stops.
const ARRIVAL_MARGIN: f32 = 0.5;
/// A flight's arrival also needs the height within this (the autopilot's
/// hover rule, `AutoPilot::reached`), plus the margin.
const HOVER_HEIGHT: f32 = 0.2;
/// A teleport that lands this close to its target (flat) is at the target;
/// farther, a landing point or a telehub moved it.
pub const AT_TARGET: f64 = 5.0;

/// What the viewer itself is doing with the avatar, for the rules.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Native {
    /// An autopilot runs: a double-click walk, Go to, follow, or the
    /// assistant's own move.
    pub pilot: bool,
    pub mouselook: bool,
    /// The viewer holds the avatar where it is (a seat or the movelock's
    /// anchor, `movelock::blocks_walk`).
    pub blocks_walk: bool,
    pub focused: bool,
    pub background_input_available: bool,
    pub pointer: Option<Pointer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pointer {
    pub pixels: [i32; 2],
    pub viewport: [u32; 2],
    pub over_ui: bool,
    pub assistant_buttons: [bool; 2],
    pub right_orbit: bool,
    pub mouselook_zoom: bool,
}

/// What the navigation rules read, gathered by the app each frame.
#[derive(Clone, Copy, Default)]
pub struct Stage<'a> {
    pub world: Option<&'a World>,
    /// The world is on screen (not the login screen).
    pub in_world: bool,
    pub native: Native,
}

/// How a move goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Walk,
    Fly,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Walk => "walk",
            Mode::Fly => "fly",
        }
    }
}

/// A move, planned.
#[derive(Debug, Clone, PartialEq)]
pub struct Move {
    /// Region metres, the avatar's centre there (as `world_location`'s
    /// position).
    pub target: Vec3,
    pub region: u64,
    pub mode: Mode,
    pub stop_distance: f32,
    pub timeout: Duration,
}

/// A teleport, planned: the `TeleportTo` the double-click teleport sends.
#[derive(Debug, Clone, PartialEq)]
pub struct Teleport {
    pub handle: u64,
    pub local: Vec3,
    pub global: DVec3,
    pub look_at: Vec3,
    /// What the teleport screen says while it goes.
    pub label: String,
}

impl Teleport {
    pub fn command(&self) -> aurora_net::NetCommand {
        aurora_net::NetCommand::TeleportTo {
            handle: self.handle,
            position: self.local,
            look_at: self.look_at,
        }
    }
}

/// What the app runs for a planned navigation.
#[derive(Debug, Clone, PartialEq)]
pub enum Work {
    Move(Move),
    /// Take off (true) or land.
    Flying(bool),
    Teleport(Teleport),
    Control(Control),
}

fn invalid(message: impl Into<String>) -> ToolError {
    err(ErrorCode::InvalidArguments, message)
}

fn not_allowed(message: impl Into<String>) -> ToolError {
    err(ErrorCode::NotAllowed, message)
}

fn known(args: &Value, keys: &[&str]) -> Result<(), ToolError> {
    match args.as_object() {
        Some(a) if a.keys().all(|k| keys.contains(&k.as_str())) => Ok(()),
        _ => Err(invalid("unknown argument")),
    }
}

/// `[x, y, z]`, finite.
fn vector(args: &Value, key: &str) -> Result<Option<DVec3>, ToolError> {
    let value = &args[key];
    if value.is_null() {
        return Ok(None);
    }
    let bad = || invalid(format!("`{key}` must be three finite numbers [x, y, z]"));
    let list = value.as_array().filter(|l| l.len() == 3).ok_or_else(bad)?;
    let mut v = [0.0; 3];
    for (slot, item) in v.iter_mut().zip(list) {
        *slot = item.as_f64().filter(|n| n.is_finite()).ok_or_else(bad)?;
    }
    Ok(Some(DVec3::from_array(v)))
}

fn number(args: &Value, key: &str, (min, max): (f64, f64), default: f64) -> Result<f64, ToolError> {
    match &args[key] {
        Value::Null => Ok(default),
        v => v
            .as_f64()
            .filter(|n| (min..=max).contains(n))
            .ok_or_else(|| invalid(format!("`{key}` must be {min} to {max}"))),
    }
}

/// Where the avatar is, or why the tools cannot move it now.
fn place<'a>(cx: &Ctx<'a>) -> Result<&'a World, ToolError> {
    if cx.session == Session::LoggedOut {
        return Err(err(ErrorCode::NotReady, "not logged in"));
    }
    let world = cx.nav.world.ok_or_else(|| err(ErrorCode::NotReady, "the world is not loaded"))?;
    if !cx.nav.in_world || world.main_region.is_none() {
        return Err(err(ErrorCode::NotReady, "not in a region yet"));
    }
    if world.teleporting {
        return Err(err(ErrorCode::NotReady, "a teleport is under way: try again once it ends"));
    }
    Ok(world)
}

/// The avatar's region: its handle, origin and size in metres.
fn region(world: &World) -> Option<(u64, (u32, u32), (f32, f32))> {
    let handle = world.main_region?;
    let size = world
        .main()
        .map_or((256.0, 256.0), |r| (r.heightmap.size_x as f32, r.heightmap.size_y as f32));
    Some((handle, aurora_net::handle_to_origin(handle), size))
}

/// "(x, y, z) in “Region”", as the dialog names a place.
fn place_label(region: Option<&str>, at: DVec3) -> String {
    let (x, y, z) = (format!("{:.0}", at.x), format!("{:.0}", at.y), format!("{:.0}", at.z));
    match region.filter(|r| !r.is_empty()) {
        Some(region) => aurora_i18n::tr!("fs-mcp-nav-place", x = x, y = y, z = z, region = region.to_owned()),
        None => aurora_i18n::tr!("fs-mcp-nav-place-global", x = x, y = y, z = z),
    }
}

/// Plan one navigation change, checking it as the viewer would.
pub fn plan(tool: &str, args: &Value, cx: &Ctx) -> Result<Planned, ToolError> {
    match tool {
        CONTROL | MESSAGE | PERMISSION => plan_control(tool, args, cx),
        MOVE_TO => plan_move(args, cx),
        FLYING_SET => plan_flying(args, cx),
        TELEPORT => plan_teleport(args, cx),
        _ => Err(err(ErrorCode::UnknownTool, "unknown tool")),
    }
}

fn planned(work: Work, summary: String, reply: Value) -> Planned {
    Planned {
        work: ChangeWork::Navigate(work),
        summary,
        reply,
        created: None,
    }
}

fn nothing(reply: Value) -> Planned {
    Planned {
        work: ChangeWork::Nothing,
        summary: String::new(),
        reply,
        created: None,
    }
}

/// A walk of the viewer's own (double click, Go to, follow) is never
/// interrupted by the assistant.
fn native_busy() -> ToolError {
    err(
        ErrorCode::Busy,
        "the avatar is already walking or following (the viewer's own autopilot): it is not interrupted; try again once it stops",
    )
}

/// The distance a move covers: flat for a walk (the autopilot's ground
/// rule), in 3D for a flight.
pub fn distance(mode: Mode, from: Vec3, to: Vec3) -> f32 {
    match mode {
        Mode::Walk => (to - from).truncate().length(),
        Mode::Fly => to.distance(from),
    }
}

/// Whether a move stopped at `position` arrived at its target.
pub fn reached(mode: Mode, stop_distance: f32, target: Vec3, position: Vec3) -> bool {
    let flat = (target - position).truncate().length() <= stop_distance + ARRIVAL_MARGIN;
    match mode {
        Mode::Walk => flat,
        Mode::Fly => flat && (target.z - position.z).abs() <= HOVER_HEIGHT.max(stop_distance) + ARRIVAL_MARGIN,
    }
}

/// `navigation_move_to`: a point of the avatar's region, 64 m at most,
/// where the viewer would walk or fly the avatar itself.
fn plan_move(args: &Value, cx: &Ctx) -> Result<Planned, ToolError> {
    known(args, &["position", "global_position", "mode", "stop_distance", "timeout_seconds"])?;
    let world = place(cx)?;
    let Some((handle, origin, size)) = region(world) else {
        return Err(err(ErrorCode::NotReady, "not in a region yet"));
    };
    let origin = DVec3::new(origin.0 as f64, origin.1 as f64, 0.0);
    let local = match (vector(args, "position")?, vector(args, "global_position")?) {
        (Some(_), Some(_)) => return Err(invalid("give `position` or `global_position`, not both")),
        (Some(local), None) => local,
        (None, Some(global)) => global - origin,
        (None, None) => return Err(invalid("give the point as `position` (region metres) or `global_position`")),
    };
    if !(0.0..size.0 as f64).contains(&local.x) || !(0.0..size.1 as f64).contains(&local.y) {
        return Err(not_allowed(
            "the point is not in the avatar's region: a move stays in its region (use navigation_teleport to go farther)",
        ));
    }
    if !(0.0..=HEIGHT_MAX).contains(&local.z) {
        return Err(invalid(format!("the height must be 0 to {HEIGHT_MAX} m")));
    }
    let mode = match args["mode"].as_str() {
        None if args["mode"].is_null() => Mode::Walk,
        Some("walk") => Mode::Walk,
        Some("fly") => Mode::Fly,
        _ => return Err(invalid("`mode` is walk or fly")),
    };
    let stop_distance = number(args, "stop_distance", STOP_DISTANCE, STOP_DISTANCE_DEFAULT)? as f32;
    let timeout = match &args["timeout_seconds"] {
        Value::Null => MOVE_TIMEOUT_DEFAULT,
        v => v
            .as_u64()
            .filter(|n| (1..=MOVE_TIMEOUT_MAX).contains(n))
            .ok_or_else(|| invalid(format!("`timeout_seconds` must be 1 to {MOVE_TIMEOUT_MAX}")))?,
    };
    let agent = &world.agent;
    let target = local.as_vec3();
    let away = distance(mode, agent.position, target);
    if f64::from(away) > MOVE_DISTANCE_MAX {
        return Err(not_allowed(format!(
            "the point is {away:.0} m away: a move goes {MOVE_DISTANCE_MAX:.0} m at most (use navigation_teleport to go farther)"
        )));
    }
    if agent.is_sitting() || cx.nav.native.blocks_walk {
        return Err(not_allowed("the avatar is sitting: it stays seated (stand up first)"));
    }
    if cx.nav.native.pilot {
        return Err(native_busy());
    }
    match mode {
        Mode::Walk if agent.flying => {
            return Err(not_allowed(
                "the avatar is flying: walk only on the ground (land first with navigation_flying_set, or use mode fly)",
            ));
        }
        Mode::Fly if !agent.flying && !crate::autopilot::can_takeoff(world) => {
            return Err(not_allowed(
                "taking off is not allowed here (no-fly land, or an RLV @fly restriction)",
            ));
        }
        _ => {}
    }
    // LLToolPie::walkToClickedLocation under RLVa: where a local teleport
    // may not go (@tplocal, @sittp, @unsit while seated), no walk either
    if !world.rlva_can_teleport_local(origin + local) {
        return Err(not_allowed(
            "an RLV restriction (@tplocal, @sittp or @unsit) does not let the avatar go there, as for a double click on the ground",
        ));
    }
    let reply = json!({
        "mode": mode.name(),
        "target": [target.x, target.y, target.z],
        "distance": away,
    });
    if away <= stop_distance {
        return Ok(nothing(json!({
            "arrived": true,
            "moved": false,
            "distance_left": away,
            "mode": mode.name(),
        })));
    }
    let label = place_label(Some(&world.region_name()), local);
    let distance = format!("{away:.0}");
    let summary = match mode {
        Mode::Walk => aurora_i18n::tr!("fs-mcp-ask-nav-walk", place = label, distance = distance),
        Mode::Fly => aurora_i18n::tr!("fs-mcp-ask-nav-fly", place = label, distance = distance),
    };
    Ok(planned(
        Work::Move(Move {
            target,
            region: handle,
            mode,
            stop_distance,
            timeout: Duration::from_secs(timeout),
        }),
        summary,
        reply,
    ))
}

/// `navigation_flying_set`: the Fly button (LLAgent::setFlying's rules).
fn plan_flying(args: &Value, cx: &Ctx) -> Result<Planned, ToolError> {
    known(args, &["flying"])?;
    let flying = args["flying"]
        .as_bool()
        .ok_or_else(|| invalid("`flying` is required: true to take off, false to land"))?;
    let world = place(cx)?;
    if flying == world.agent.flying {
        return Ok(nothing(json!({"flying": flying, "changed": false})));
    }
    if cx.nav.native.pilot {
        return Err(native_busy());
    }
    if flying && !crate::autopilot::can_takeoff(world) {
        return Err(not_allowed(if world.agent.is_sitting() {
            "the avatar is sitting: it cannot take off"
        } else {
            "taking off is not allowed here (no-fly land, or an RLV @fly restriction)"
        }));
    }
    let summary = if flying {
        aurora_i18n::tr!("fs-mcp-ask-nav-takeoff").to_owned()
    } else {
        aurora_i18n::tr!("fs-mcp-ask-nav-land").to_owned()
    };
    Ok(planned(Work::Flying(flying), summary, json!({"flying": flying})))
}

/// The region a global point lies in, as far as the viewer knows it: a
/// region it holds (variable sizes included), then the world map's, else
/// the 256 m slot under it, which a variable region's simulator accepts
/// as its own (`autopilot::teleport_destination`). Its handle, the point in
/// it, and its name when known.
pub fn teleport_target(world: &World, global: DVec3) -> (u64, Vec3, Option<String>) {
    let inside = |origin: (u32, u32), size: (f64, f64)| {
        let (x, y) = (global.x - origin.0 as f64, global.y - origin.1 as f64);
        ((0.0..size.0).contains(&x) && (0.0..size.1).contains(&y)).then(|| Vec3::new(x as f32, y as f32, global.z as f32))
    };
    for r in world.regions.values() {
        let origin = aurora_net::handle_to_origin(r.handle);
        let size = (r.heightmap.size_x as f64, r.heightmap.size_y as f64);
        if let Some(local) = inside(origin, size) {
            let name = Some(r.name.clone()).filter(|n| !n.is_empty());
            let name = name.or_else(|| (Some(r.handle) == world.main_region).then(|| world.region_name()));
            return (r.handle, local, name);
        }
    }
    for (&(gx, gy), sim) in &world.map.sims {
        let origin = (gx.saturating_mul(256), gy.saturating_mul(256));
        let size = (sim.size_x.max(256) as f64, sim.size_y.max(256) as f64);
        if let Some(local) = inside(origin, size) {
            return (
                aurora_net::origin_to_handle(origin.0, origin.1),
                local,
                Some(sim.name.clone()).filter(|n| !n.is_empty()),
            );
        }
    }
    let slot = (
        ((global.x / 256.0).floor() as u32).saturating_mul(256),
        ((global.y / 256.0).floor() as u32).saturating_mul(256),
    );
    let local = Vec3::new(
        (global.x - slot.0 as f64) as f32,
        (global.y - slot.1 as f64) as f32,
        global.z as f32,
    );
    (aurora_net::origin_to_handle(slot.0, slot.1), local, None)
}

/// `navigation_teleport`: one `TeleportTo` to a global position, refused
/// where the viewer's own teleport is (RLVa at the send boundary).
fn plan_teleport(args: &Value, cx: &Ctx) -> Result<Planned, ToolError> {
    known(args, &["global_position"])?;
    let global = vector(args, "global_position")?.ok_or_else(|| invalid("`global_position` is required: [x, y, z]"))?;
    if global.x < 0.0 || global.y < 0.0 || global.x > f64::from(u32::MAX) || global.y > f64::from(u32::MAX) {
        return Err(invalid("`global_position` x and y must be 0 or more, within the grid"));
    }
    if !(0.0..=HEIGHT_MAX).contains(&global.z) {
        return Err(invalid(format!("the height must be 0 to {HEIGHT_MAX} m")));
    }
    let world = place(cx)?;
    let (handle, local, name) = teleport_target(world, global);
    let yaw = world.agent.yaw;
    let teleport = Teleport {
        handle,
        local,
        global,
        look_at: Vec3::new(yaw.cos(), yaw.sin(), 0.0),
        label: match &name {
            Some(region) => format!("{region} ({:.0}, {:.0}, {:.0})", local.x, local.y, local.z),
            None => format!("({:.0}, {:.0}, {:.0})", global.x, global.y, global.z),
        },
    };
    // the send boundary's own rule: @tploc, @tplocal, @sittp, @unsit
    if !world.rlva_allows_command(&teleport.command(), Uuid::nil()) {
        return Err(not_allowed(
            "an RLV restriction (@tploc, @tplocal, @sittp or @unsit) refuses this teleport",
        ));
    }
    let place = match &name {
        Some(region) => place_label(Some(region), local.as_dvec3()),
        None => place_label(None, global),
    };
    let summary = aurora_i18n::tr!("fs-mcp-ask-nav-teleport", place = place);
    let mut reply = json!({
        "global_position": [global.x, global.y, global.z],
        "region_position": [local.x, local.y, local.z],
    });
    if let Some(region) = name {
        reply["region"] = json!(region);
    }
    Ok(planned(Work::Teleport(teleport), summary, reply))
}

/// The user moves the avatar: the keys, the joystick, Stop and mouse
/// steering, as `update_autopilot` reads them to stop a walk (LLAgent::
/// moveAt & co → stopAutoPilot).
pub fn manual_input(i: &crate::agent::MoveInput, steering: bool) -> bool {
    i.forward
        || i.back
        || i.turn_left
        || i.turn_right
        || i.strafe_left
        || i.strafe_right
        || i.up
        || i.down
        || i.stop
        || i.joystick_yaw.abs() > 0.001
        || i.joystick_pitch.abs() > 0.001
        || steering
}

/// The autopilot the assistant started, by the instant it started: a walk
/// the user starts later is another one, never stopped by the assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PilotId(pub Instant);

/// What a frame shows, just before the autopilot runs.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub pilot: Option<PilotId>,
    /// Region metres.
    pub position: Vec3,
    pub region: Option<u64>,
    pub global: Option<DVec3>,
    pub flying: bool,
    pub sitting: bool,
    pub teleporting: bool,
    /// The last teleport failed or was cancelled (`World::tp_failed`).
    pub teleport_failed: bool,
    /// The user moves the avatar this frame ([`manual_input`]).
    pub manual: bool,
    pub in_world: bool,
    /// RLVa `@showloc`: positions are left out of the answers.
    pub location_hidden: bool,
}

/// What the navigator asks of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Stop this autopilot, if it still runs (`stop_autopilot`).
    StopPilot(PilotId),
    /// Cancel the teleport under way, as the teleport screen's Cancel.
    CancelTeleport,
}

/// Why an assistant's move or teleport ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    Arrived,
    UserInput,
    Replaced,
    Timeout,
    AssistantStop,
    UserStop,
    PermissionsChanged,
    AccessOff,
    LoginChanged,
    Teleported,
    RegionChanged,
    SatDown,
    FlightChanged,
    StoppedShort,
    LeftWorld,
    /// A teleport: the simulator refused it (its reason when known).
    TeleportFailed(Option<String>),
    /// A teleport cancelled on request.
    TeleportCancelled,
    /// A teleport with no end in its time.
    Unconfirmed,
}

impl Reason {
    pub fn code(&self) -> &'static str {
        match self {
            Reason::Arrived => "arrived",
            Reason::UserInput => "user_input",
            Reason::Replaced => "replaced",
            Reason::Timeout => "timeout",
            Reason::AssistantStop => "assistant_stop",
            Reason::UserStop => "user_stop",
            Reason::PermissionsChanged => "permissions_changed",
            Reason::AccessOff => "access_off",
            Reason::LoginChanged => "login_changed",
            Reason::Teleported => "teleported",
            Reason::RegionChanged => "region_changed",
            Reason::SatDown => "sat_down",
            Reason::FlightChanged => "flight_changed",
            Reason::StoppedShort => "stopped_short",
            Reason::LeftWorld => "left_world",
            Reason::TeleportFailed(_) => "teleport_failed",
            Reason::TeleportCancelled => "teleport_cancelled",
            Reason::Unconfirmed => "unconfirmed",
        }
    }

    /// In plain words, for the assistant.
    pub fn message(&self) -> String {
        match self {
            Reason::Arrived => "it arrived".into(),
            Reason::UserInput => "the user took control of the avatar (a movement key, the joystick or mouse steering)".into(),
            Reason::Replaced => "the user started another walk or follow, which goes on".into(),
            Reason::Timeout => "its timeout_seconds ran out before it arrived".into(),
            Reason::AssistantStop => "stopped by the assistant".into(),
            Reason::UserStop => "stopped by the user".into(),
            Reason::PermissionsChanged => "the user no longer allows the assistant to move the avatar".into(),
            Reason::AccessOff => "local assistant access was turned off".into(),
            Reason::LoginChanged => "the viewer's login changed (logout, another login or character)".into(),
            Reason::Teleported => "the avatar teleported".into(),
            Reason::RegionChanged => "the avatar is in another region now".into(),
            Reason::SatDown => "the avatar sat down".into(),
            Reason::FlightChanged => "the avatar took off or landed".into(),
            Reason::StoppedShort => {
                "the walk ended before the target: an obstacle or a target out of reach (the autopilot came no nearer), or the viewer stopped it (Escape, a camera reset)".into()
            }
            Reason::LeftWorld => "the viewer left the world".into(),
            Reason::TeleportFailed(Some(why)) => format!("the teleport failed: {why}"),
            Reason::TeleportFailed(None) => "the teleport failed or was cancelled".into(),
            Reason::TeleportCancelled => "the teleport was cancelled on request; the avatar stayed".into(),
            Reason::Unconfirmed => format!(
                "the teleport did not end within {} seconds; it may still complete",
                TELEPORT_WAIT.as_secs()
            ),
        }
    }

    /// The error the move's or teleport's own call ends with (None: done).
    /// Something was sent, so its receipt says `stopped` (a cancel) or
    /// `failed` or `unconfirmed`, never `cancelled`.
    fn error(&self) -> Option<ToolError> {
        let code = match self {
            Reason::Arrived => return None,
            Reason::TeleportFailed(_) => ErrorCode::Failed,
            Reason::Unconfirmed => ErrorCode::Timeout,
            _ => ErrorCode::Cancelled,
        };
        Some(ToolError::new(code, format!("stopped: {}", self.message())))
    }
}

/// The assistant's move under way.
struct Moving {
    call: Pending,
    operation_id: String,
    mv: Move,
    pilot: PilotId,
    started: Instant,
    deadline: Instant,
}

/// The assistant's teleport, submitted.
struct Teleporting {
    call: Pending,
    operation_id: String,
    teleport: Teleport,
    started: Instant,
    deadline: Instant,
    cancel_requested: bool,
    failure: Option<String>,
}

/// How the last move or teleport of the assistant ended, for
/// `navigation_status`.
#[derive(Debug, Clone)]
pub struct Last {
    pub operation_id: String,
    pub kind: &'static str,
    pub reason: Reason,
    /// Region metres for a move, global for a teleport.
    pub target: DVec3,
    /// Where the avatar was when it ended (region metres for a move,
    /// global for a teleport), when known.
    pub position: Option<DVec3>,
    pub distance_left: Option<f64>,
    pub started: Instant,
    pub ended: Instant,
    /// `@showloc` when it ended: no positions.
    pub hidden: bool,
}

impl Last {
    fn to_json(&self, now: Instant, hidden: bool) -> Value {
        let mut out = json!({
            "operation_id": self.operation_id,
            "kind": self.kind,
            "outcome": if self.reason == Reason::Arrived { "arrived" } else if matches!(self.reason, Reason::TeleportFailed(_)) { "failed" } else if self.reason == Reason::Unconfirmed { "unconfirmed" } else { "stopped" },
            "reason": self.reason.code(),
            "message": self.reason.message(),
            "took_seconds": round(self.ended.saturating_duration_since(self.started).as_secs_f64()),
            "ended_seconds_ago": round(now.saturating_duration_since(self.ended).as_secs_f64()),
        });
        if hidden || self.hidden {
            out["positions_hidden_by_rlv"] = json!(true);
        } else {
            out["target"] = json!(self.target.to_array().map(round));
            if let Some(at) = self.position {
                out["position"] = json!(at.to_array().map(round));
            }
            if let Some(left) = self.distance_left {
                out["distance_left"] = json!(round(left));
            }
        }
        out
    }
}

fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// One submitted native sit or stand whose actual simulator seating state is pending.
struct SeatWait {
    call: Pending,
    operation_id: String,
    action: SeatControl,
    region: u64,
    started: Instant,
    deadline: Instant,
}
impl SeatWait {
    fn matched(&self, world: &World) -> bool {
        match self.action {
            SeatControl::Sit(target) => current_seat(world).is_some_and(|(prim, root)| target == prim || target == root),
            SeatControl::Stand(_) => !world.agent.is_sitting(),
        }
    }
    fn observation(&self, world: &World, now: Instant) -> Value {
        let seat = current_seat(world);
        json!({"operation_id":self.operation_id,"submitted":true,"done":self.matched(world),"elapsed_ms":now.saturating_duration_since(self.started).as_millis() as u64,"seat_object_id":seat.map(|(prim,_)|prim),"seat_root_id":seat.map(|(_,root)|root),"sitting":world.agent.is_sitting()})
    }
}

/// The assistant's moves and teleports under way, held by the desk.
#[derive(Default)]
pub struct Navigator {
    seat: Option<SeatWait>,
    last_seat: Option<Value>,
    moving: Option<Moving>,
    teleport: Option<Teleporting>,
    last: Option<Last>,
    /// When the assistant last submitted a teleport (the rate limit).
    last_teleport: Option<Instant>,
    /// What the app does next frame.
    acts: Vec<Act>,
}

impl Navigator {
    pub fn seat_busy(&self) -> bool {
        self.seat.is_some()
    }
    pub fn start_seat(&mut self, call: Pending, action: SeatControl, region: u64, now: Instant) {
        call.receipt(Receipt::mark_sent);
        let operation_id = call.operation_id.clone().unwrap_or_default();
        self.seat = Some(SeatWait {
            call,
            operation_id,
            action,
            region,
            started: now,
            deadline: now + Duration::from_secs(10),
        });
    }
    pub fn poll_seat(&mut self, world: &World, allowed: bool, now: Instant) {
        let Some(wait) = self.seat.as_ref() else { return };
        let invalid = !allowed || world.teleporting || world.main_region != Some(wait.region);
        if !invalid && !wait.matched(world) && now < wait.deadline {
            return;
        }
        let Some(wait) = self.seat.take() else { return };
        let mut result = wait.observation(world, now);
        result["done"] = json!(!invalid && wait.matched(world));
        if result["done"] == true {
            self.last_seat = Some(result.clone());
            wait.call.answer(Ok(result));
        } else {
            result["reason"] = json!(if invalid { "region_or_permission_changed" } else { "timeout" });
            self.last_seat = Some(result);
            wait.call.answer(Err(err(
                ErrorCode::Timeout,
                "seat request submitted but actual simulator transition was not confirmed; inspect navigation_status before retrying",
            )));
        }
    }
    fn end_seat(&mut self, reason: &str) {
        if let Some(wait) = self.seat.take() {
            self.last_seat = Some(json!({"operation_id":wait.operation_id,"submitted":true,"done":false,"reason":reason}));
            wait.call.answer(Err(err(
                ErrorCode::Timeout,
                "seat request was already submitted; observation stopped, inspect navigation status before retrying",
            )));
        }
    }

    /// A move started: the autopilot `pilot` walks or flies to `mv`'s target.
    pub fn start_move(&mut self, call: Pending, mv: Move, pilot: PilotId, now: Instant) {
        call.receipt(Receipt::mark_sent);
        let operation_id = call.operation_id.clone().unwrap_or_default();
        self.moving = Some(Moving {
            call,
            operation_id,
            deadline: now + mv.timeout,
            mv,
            pilot,
            started: now,
        });
    }

    /// A teleport was submitted (it is never sent again).
    pub fn start_teleport(&mut self, call: Pending, teleport: Teleport, now: Instant) {
        call.receipt(Receipt::mark_sent);
        let operation_id = call.operation_id.clone().unwrap_or_default();
        self.last_teleport = Some(now);
        self.teleport = Some(Teleporting {
            call,
            operation_id,
            teleport,
            started: now,
            deadline: now + TELEPORT_WAIT,
            cancel_requested: false,
            failure: None,
        });
    }

    /// How long before the assistant may submit another teleport (zero:
    /// now). A teleport under way waits for its end.
    pub fn teleport_wait(&self, now: Instant) -> Option<Duration> {
        if self.teleport.is_some() {
            return None;
        }
        Some(
            self.last_teleport
                .map_or(Duration::ZERO, |at| (at + TELEPORT_INTERVAL).saturating_duration_since(now)),
        )
    }

    /// One at a time on each lane, as the windows do: a move or a take-off
    /// while another move of the assistant is live (`live` names the other
    /// live navigation operations of this login and their tools); a
    /// teleport while another is live, under way, or too soon after the
    /// last one.
    pub fn lane(&self, tool: &str, live: &[(String, String)], now: Instant) -> Result<(), ToolError> {
        let busy = |m: String| Err(err(ErrorCode::Busy, m));
        if tool == TELEPORT {
            if live.iter().any(|(_, t)| t == TELEPORT) {
                return busy("another teleport of yours is waiting or under way: one at a time".into());
            }
            return match self.teleport_wait(now) {
                None => busy("another teleport of yours is under way: one at a time".into()),
                Some(wait) if !wait.is_zero() => busy(format!(
                    "teleports are at least {} seconds apart: try again in {} s",
                    TELEPORT_INTERVAL.as_secs(),
                    wait.as_secs_f32().ceil()
                )),
                Some(_) => Ok(()),
            };
        }
        if self.moving.is_some() || live.iter().any(|(_, t)| t == MOVE_TO || t == FLYING_SET) {
            return busy("another move of yours is waiting or under way: navigation_stop it first, or wait for its end".into());
        }
        Ok(())
    }

    /// Stop the move `operation_id` (the assistant's stop or cancel, or the
    /// user's Stop), or ask the viewer to cancel the teleport. None: neither
    /// is under way.
    pub fn stop(&mut self, operation_id: &str, by_user: bool, now: Instant) -> Option<Value> {
        if self.seat.as_ref().is_some_and(|wait| wait.operation_id == operation_id) {
            self.end_seat("cancelled_observation");
            return Some(
                json!({"operation_id":operation_id,"stopped":true,"cancelled":false,"submitted":true,"message":"Seat request may still complete"}),
            );
        }
        if self.moving.as_ref().is_some_and(|m| m.operation_id == operation_id) {
            let reason = if by_user { Reason::UserStop } else { Reason::AssistantStop };
            self.end_move(reason, None, now);
            return Some(json!({"operation_id": operation_id, "stopped": true, "cancelled": false, "state": State::Stopped}));
        }
        let teleport = self.teleport.as_mut().filter(|t| t.operation_id == operation_id)?;
        if !teleport.cancel_requested {
            teleport.cancel_requested = true;
            self.acts.push(Act::CancelTeleport);
        }
        Some(json!({
            "operation_id": operation_id,
            "stopped": false,
            "cancelled": false,
            "cancel_requested": true,
            "state": State::Running,
            "message": "a teleport already submitted cannot be recalled: the viewer was asked to cancel it as its teleport screen's Cancel would, and it may still complete. navigation_status says where the avatar ended up",
        }))
    }

    /// The login changed: what was under way belongs to the old one.
    pub fn login_changed(&mut self, now: Instant) {
        self.end_seat("login_changed");
        self.last_seat = None;
        self.end_move(Reason::LoginChanged, None, now);
        self.end_teleport(Reason::LoginChanged, None, now);
        self.last = None;
        self.last_teleport = None;
    }

    pub fn automation_in_progress(&self) -> bool {
        self.moving.is_some() || self.teleport.is_some() || self.seat.is_some()
    }

    /// Cancel only assistant-owned navigation, including asking the native
    /// teleport flow to cancel a teleport which was already submitted.
    pub fn cancel_activity(&mut self, now: Instant) {
        self.end_seat("user_stop");
        self.end_move(Reason::UserStop, None, now);
        if let Some(teleport) = &mut self.teleport
            && !teleport.cancel_requested
        {
            teleport.cancel_requested = true;
            self.acts.push(Act::CancelTeleport);
        }
    }

    /// Access turned off: the move stops (nothing more is sent), a teleport
    /// already submitted is followed no more.
    pub fn close(&mut self, now: Instant) {
        self.end_seat("access_off");
        self.end_move(Reason::AccessOff, None, now);
        if let Some(t) = self.teleport.take() {
            t.call.answer(Err(ToolError::new(
                ErrorCode::Timeout,
                "local assistant access was turned off: the teleport was submitted and may still complete",
            )));
        }
    }

    /// The permissions no longer allow the move under way: it stops.
    pub fn refuse_move(&mut self, reason: Reason, now: Instant) {
        self.end_move(reason, None, now);
    }

    /// The tool of the move under way, if any (for the permission review).
    pub fn moving_tool(&self) -> Option<&str> {
        self.moving.as_ref().map(|m| m.call.tool.as_str())
    }

    /// The simulator refused the teleport (`TeleportFailed`).
    pub fn teleport_failed(&mut self, reason: &str) {
        if let Some(t) = &mut self.teleport {
            t.failure = Some(folderstorm_mcp_bridge::receipts::clean(reason, 200));
        }
    }

    /// Once per frame, just before the autopilot runs: follow the move and
    /// the teleport under way; returns what the app does now.
    pub fn tick(&mut self, frame: &Frame, now: Instant) -> Vec<Act> {
        if let Some(m) = &self.moving {
            let ours = frame.pilot == Some(m.pilot);
            let reason = if !ours {
                Some(self.gone(m, frame))
            } else if frame.manual {
                Some(Reason::UserInput)
            } else if !frame.in_world {
                Some(Reason::LeftWorld)
            } else if frame.region != Some(m.mv.region) {
                Some(Reason::RegionChanged)
            } else if frame.teleporting {
                Some(Reason::Teleported)
            } else if frame.sitting {
                Some(Reason::SatDown)
            } else if now >= m.deadline {
                Some(Reason::Timeout)
            } else {
                None
            };
            if let Some(reason) = reason {
                self.end_move(reason, Some(frame), now);
            }
        }
        if let Some(t) = &mut self.teleport {
            let reason = if let Some(why) = t.failure.take() {
                Some(Reason::TeleportFailed(Some(why)))
            } else if frame.teleporting {
                (now >= t.deadline).then_some(Reason::Unconfirmed)
            } else if frame.teleport_failed {
                Some(if t.cancel_requested {
                    Reason::TeleportCancelled
                } else {
                    Reason::TeleportFailed(None)
                })
            } else {
                Some(Reason::Arrived)
            };
            if let Some(reason) = reason {
                self.end_teleport(reason, Some(frame), now);
            }
        }
        std::mem::take(&mut self.acts)
    }

    /// Why the move ended when its autopilot is gone (or another one runs).
    fn gone(&self, m: &Moving, frame: &Frame) -> Reason {
        if frame.region == Some(m.mv.region) && reached(m.mv.mode, m.mv.stop_distance, m.mv.target, frame.position) {
            Reason::Arrived
        } else if frame.teleporting || self.teleport.is_some() {
            Reason::Teleported
        } else if !frame.in_world {
            Reason::LeftWorld
        } else if frame.region != Some(m.mv.region) {
            Reason::RegionChanged
        } else if frame.sitting {
            Reason::SatDown
        } else if frame.manual {
            Reason::UserInput
        } else if frame.pilot.is_some() {
            Reason::Replaced
        } else if (m.mv.mode == Mode::Walk) == frame.flying {
            Reason::FlightChanged
        } else {
            Reason::StoppedShort
        }
    }

    /// The move ends: its call answers, its autopilot stops if it still
    /// runs (never another one), and `last` keeps how it ended.
    fn end_move(&mut self, reason: Reason, frame: Option<&Frame>, now: Instant) {
        let Some(m) = self.moving.take() else { return };
        if reason != Reason::Arrived {
            self.acts.push(Act::StopPilot(m.pilot));
        }
        let same_region = frame.is_some_and(|f| f.region == Some(m.mv.region));
        let position = frame.filter(|_| same_region).map(|f| f.position);
        let left = position.map(|p| distance(m.mv.mode, p, m.mv.target));
        let hidden = frame.is_some_and(|f| f.location_hidden);
        self.last = Some(Last {
            operation_id: m.operation_id.clone(),
            kind: m.mv.mode.name(),
            reason: reason.clone(),
            target: m.mv.target.as_dvec3(),
            position: position.map(Vec3::as_dvec3),
            distance_left: left.map(f64::from),
            started: m.started,
            ended: now,
            hidden,
        });
        match reason.error() {
            None => {
                let mut reply = json!({"arrived": true, "mode": m.mv.mode.name()});
                if !hidden {
                    if let Some(p) = position {
                        reply["position"] = json!([p.x, p.y, p.z]);
                    }
                    if let Some(left) = left {
                        reply["distance_left"] = json!(left);
                    }
                }
                m.call.answer(Ok(reply));
            }
            Some(e) => m.call.answer(Err(e)),
        }
    }

    /// The teleport ends (arrived, failed, cancelled, unconfirmed, or
    /// followed no more).
    fn end_teleport(&mut self, reason: Reason, frame: Option<&Frame>, now: Instant) {
        let Some(t) = self.teleport.take() else { return };
        let position = frame.and_then(|f| f.global);
        let left = position.map(|p| (p - t.teleport.global).truncate().length());
        let hidden = frame.is_some_and(|f| f.location_hidden);
        self.last = Some(Last {
            operation_id: t.operation_id.clone(),
            kind: "teleport",
            reason: reason.clone(),
            target: t.teleport.global,
            position,
            distance_left: left,
            started: t.started,
            ended: now,
            hidden,
        });
        match reason.error() {
            None => {
                let mut reply = json!({"arrived": true, "at_target": left.is_some_and(|d| d <= AT_TARGET)});
                if !hidden {
                    if let Some(p) = position {
                        reply["global_position"] = json!(p.to_array().map(round));
                    }
                    if let Some(left) = left {
                        reply["distance_from_target"] = json!(round(left));
                    }
                }
                t.call.answer(Ok(reply));
            }
            Some(e) => t.call.answer(Err(e)),
        }
    }

    /// `navigation_status`'s own part: what is under way, how the last one
    /// ended, and when the next teleport may go.
    pub fn status(&self, world: Option<&World>, now: Instant) -> Value {
        let hidden = world.is_some_and(|w| w.rlva.has("showloc"));
        let mut active = Vec::new();
        if let Some(m) = &self.moving {
            let mut entry = json!({
                "operation_id": m.operation_id,
                "kind": m.mv.mode.name(),
                "state": State::Running,
                "seconds_left": round(m.deadline.saturating_duration_since(now).as_secs_f64()),
            });
            if hidden {
                entry["positions_hidden_by_rlv"] = json!(true);
            } else {
                entry["target"] = json!([m.mv.target.x, m.mv.target.y, m.mv.target.z]);
                if let Some(world) = world.filter(|w| w.main_region == Some(m.mv.region)) {
                    entry["distance_left"] = json!(round(f64::from(distance(m.mv.mode, world.agent.position, m.mv.target))));
                }
            }
            active.push(entry);
        }
        if let Some(t) = &self.teleport {
            let mut entry = json!({
                "operation_id": t.operation_id,
                "kind": "teleport",
                "state": State::Running,
                "submitted_seconds_ago": round(now.saturating_duration_since(t.started).as_secs_f64()),
                "cancel_requested": t.cancel_requested,
            });
            if !hidden {
                entry["target"] = json!(t.teleport.global.to_array().map(round));
            }
            active.push(entry);
        }
        json!({
            "active": active,
            "last": self.last.as_ref().map(|l| l.to_json(now, hidden)),
            "teleport_wait_seconds": self.teleport_wait(now).map(|w| w.as_secs_f32().ceil()),
        })
    }

    #[cfg(test)]
    pub fn last(&self) -> Option<&Last> {
        self.last.as_ref()
    }
}

/// `navigation_status`: the location as `world_location` gives it, what the
/// avatar does, and the navigator's part.
pub fn status(cx: &Ctx, nav: &Navigator, ours: bool, now: Instant) -> Result<Value, ToolError> {
    if cx.session == Session::LoggedOut {
        return Err(err(ErrorCode::NotReady, "not logged in"));
    }
    let world = cx.nav.world;
    let mut out = nav.status(world, now);
    let Some(world) = world else {
        return Err(err(ErrorCode::NotReady, "the world is not loaded"));
    };
    let observation = super::world::Observation {
        world,
        demo: cx.session == Session::Demo,
        object_props: &[],
        sounds: None,
    };
    out["location"] = match super::world::answer("world_location", &json!({}), &observation) {
        Ok(location) => location,
        Err(e) => json!({"error": e.code, "message": e.message}),
    };
    out["teleporting"] = json!(world.teleporting);
    out["observed_ms"] = json!(millis(std::time::SystemTime::now()));
    out["health"] = json!(world.health);
    out["mouselook"] = json!(cx.nav.native.mouselook);
    out["focused"] = json!(cx.nav.native.focused);
    out["pointer"] = json!(
        cx.nav
            .native
            .pointer
            .map(|pointer| json!({"pixels":pointer.pixels,"viewport":pointer.viewport,"over_ui":pointer.over_ui,"assistant_buttons":{"left":pointer.assistant_buttons[0],"right":pointer.assistant_buttons[1]},"right_orbit":pointer.right_orbit,"mouselook_zoom":pointer.mouselook_zoom}))
    );
    out["script_buttons"] = json!({
        "left":{"captured":world.script_controls.left_button_grabbed(false),"exclusive":world.script_controls.is_grabbed(aurora_net::control::LBUTTON_DOWN)},
        "mouselook_left":{"captured":world.script_controls.left_button_grabbed(true),"exclusive":world.script_controls.is_grabbed(aurora_net::control::ML_LBUTTON_DOWN)}
    });
    out["yaw_degrees"] = json!(world.agent.yaw.to_degrees());
    out["pitch_degrees"] = json!(world.agent.pitch.to_degrees());
    out["flying"] = json!(world.agent.flying);
    out["sitting"] = json!(world.agent.is_sitting());
    out["pending_seat"] = json!(nav.seat.as_ref().map(|wait| wait.observation(world, now)));
    out["last_seat"] = json!(nav.last_seat);
    let seat = current_seat(world);
    out["seat_object_id"] = json!(seat.map(|(prim, _)| prim));
    out["seat_root_id"] = json!(seat.map(|(_, root)| root));
    out["can_take_off"] = json!(world.agent.flying || crate::autopilot::can_takeoff(world));
    out["native_movement"] = json!(cx.nav.native.pilot && !ours);
    Ok(out)
}
/// Match the avatar's confirmed parent, never a pending SitResponse or a
/// nearby selection. As in the context menu, the root represents its
/// linkset. A different child is not the seat. Reject incomplete links,
/// attachments and samples held by photo mode.
pub(super) fn current_seat(world: &World) -> Option<(Uuid, Uuid)> {
    if !world.agent.seated || world.agent.ground_sit || world.teleporting || world.objects.holds_poses() {
        return None;
    }
    let objects = &world.objects;
    let avatar = objects.get(objects.index_of_uuid(&world.agent_id)?)?;
    if !avatar.is_avatar() || Some(avatar.key.region) != world.main_region {
        return None;
    }
    let parent = objects.parent_of(avatar)?;
    let (root, false) = crate::build::contents_drop::linkset(world, parent)? else {
        return None;
    };
    let prim = objects.get(parent)?;
    let root = objects.get(root)?;
    if [prim, root]
        .iter()
        .any(|o| o.full_id.is_nil() || o.pcode != aurora_prim::params::LL_PCODE_VOLUME || o.key.region != avatar.key.region)
    {
        return None;
    }
    Some((prim.full_id, root.full_id))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SeatControl {
    Sit(Uuid),
    Stand(Option<Uuid>),
}

impl SeatControl {
    /// Re-evaluate the guard when dispatching. STAND_UP has no target on
    /// the wire, so the last viewer-side observation must still match.
    pub fn command(self, world: &World) -> Result<aurora_net::NetCommand, ToolError> {
        use aurora_net::NetCommand;
        if world.teleporting || world.main_region.is_none() {
            return Err(err(ErrorCode::NotReady, "wait for the region to load"));
        }
        if self != Self::Stand(None) && (world.frozen || world.objects.holds_poses()) {
            return Err(not_allowed("cannot target a seat while frozen"));
        }
        match self {
            Self::Sit(target) => {
                let idx = world
                    .objects
                    .index_of_uuid(&target)
                    .ok_or_else(|| err(ErrorCode::NotFound, "seat not in view"))?;
                let seat = world.objects.get(idx).ok_or_else(|| err(ErrorCode::NotFound, "seat unavailable"))?;
                if Some(seat.key.region) != world.main_region
                    || seat.pcode != aurora_prim::params::LL_PCODE_VOLUME
                    || !matches!(crate::build::contents_drop::linkset(world, idx), Some((_, false)))
                    || !crate::scene::Scene::object_transform_unshifted(world, idx, Instant::now())
                        .is_some_and(|(p, _, _)| p.distance(world.agent.position) <= MOVE_DISTANCE_MAX as f32)
                {
                    return Err(not_allowed("expected an in-region seat within 64 metres"));
                }
                Ok(NetCommand::RequestSit {
                    handle: seat.key.region,
                    target,
                    offset: Vec3::ZERO,
                })
            }
            Self::Stand(target) => {
                if let Some(id) = target
                    && !current_seat(world).is_some_and(|(prim, root)| id == prim || id == root)
                {
                    return Err(not_allowed("object_id does not match the confirmed seat or its linkset root"));
                }
                Ok(NetCommand::OneShotControl(aurora_net::control::STAND_UP))
            }
        }
    }
}

/// Commands submitted through the viewer's ordinary input and network paths.
#[derive(Debug, Clone, PartialEq)]
pub enum Control {
    Seat(SeatControl),
    Face(f32, Option<f32>),
    Mouselook(bool),
    Fire,
    Held(Vec<super::held_input::Request>),
    AutomationMode {
        background_inputs: Option<bool>,
        foreground_rendering: Option<bool>,
    },
    Aim(f32, f32),
    Pointer(f32, f32),
    Message(Option<Uuid>, String),
    Permission {
        id: u64,
        object: Uuid,
        questions: i32,
        allow: bool,
    },
}

fn id(args: &Value, key: &str) -> Result<Uuid, ToolError> {
    args[key]
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
        .filter(|v| !v.is_nil())
        .ok_or_else(|| invalid(format!("expected a nonzero UUID for {key}")))
}

fn permission_target(world: &World, object: Uuid) -> bool {
    let Some(idx) = world.objects.index_of_uuid(&object) else {
        return false;
    };
    let Some((root, _)) = crate::build::contents_drop::linkset(world, idx) else {
        return false;
    };
    world
        .objects
        .get(root)
        .is_some_and(|o| Some(o.key.region) == world.main_region && o.update_flags & crate::ui::context::flags::OBJECT_YOU_OWNER != 0)
}

// Only ordinary avatar-control, animation and camera bits. Never infer
// approval from the absence of a caution prompt (which is configurable).
pub(super) fn grantable(questions: i32) -> bool {
    questions > 0 && questions & !0x8c1c == 0
}

pub fn check_permission(world: &World, id: u64, object: Uuid, questions: i32, allow: bool) -> Result<(), ToolError> {
    use crate::world::notifications::Data;
    let prompt = world.notifications.list.iter().find(|n| n.id == id);
    if let Some(Data::Permissions {
        task,
        questions: mask,
        region,
        caution,
        experience,
        ..
    }) = prompt.map(|n| &n.data)
        && *task == object
        && *mask == questions
        && Some(*region) == world.main_region
        && permission_target(world, object)
        && (!allow || (grantable(questions) && caution.is_none() && experience.is_none()))
    {
        return Ok(());
    }
    Err(not_allowed("missing, changed, foreign or sensitive permission request"))
}

fn plan_control(tool: &str, args: &Value, cx: &Ctx) -> Result<Planned, ToolError> {
    let world = place(cx)?;
    let action = match tool {
        MESSAGE => {
            known(args, &["message", "avatar_id"])?;
            let to = args.get("avatar_id").map(|_| id(args, "avatar_id")).transpose()?;
            let message = args["message"]
                .as_str()
                .filter(|s| !s.trim().is_empty() && s.len() <= 1023 && !s.trim_start().starts_with('/') && !s.chars().any(char::is_control))
                .ok_or_else(|| invalid("expected a literal chat line, 1 to 1023 UTF-8 bytes"))?;
            if to.is_some_and(|v| v == world.agent_id || world.is_group_session(&v) || world.mutes.is_muted_id(&v)) {
                return Err(not_allowed("expected another unblocked resident"));
            }
            Control::Message(to, message.to_owned())
        }
        PERMISSION => {
            known(args, &["notification_id", "object_id", "questions", "allow"])?;
            let object = id(args, "object_id")?;
            let id = args["notification_id"]
                .as_u64()
                .ok_or_else(|| invalid("expected notification_id"))?;
            let questions = args["questions"]
                .as_i64()
                .and_then(|v| i32::try_from(v).ok())
                .filter(|v| *v > 0)
                .ok_or_else(|| invalid("expected positive questions"))?;
            let allow = args["allow"].as_bool().ok_or_else(|| invalid("expected allow boolean"))?;
            check_permission(world, id, object, questions, allow)?;
            Control::Permission {
                id,
                object,
                questions,
                allow,
            }
        }
        _ => match args["action"].as_str() {
            Some(action @ ("sit" | "stand" | "unsit")) => {
                known(args, &["action", "object_id"])?;
                let seat = match action {
                    "sit" => SeatControl::Sit(id(args, "object_id")?),
                    "stand" if args.get("object_id").is_none() => SeatControl::Stand(None),
                    _ => SeatControl::Stand(Some(id(args, "object_id")?)),
                };
                if !world.rlva_allows_command(&seat.command(world)?, Uuid::nil()) {
                    return Err(not_allowed("seat control restricted"));
                }
                Control::Seat(seat)
            }
            Some("face") => {
                known(args, &["action", "yaw_degrees", "pitch_degrees"])?;
                let angle = |key: &str, limit: f64| {
                    args[key]
                        .as_f64()
                        .filter(|v| (-limit..=limit).contains(v))
                        .map(|v| v.to_radians() as f32)
                        .ok_or_else(|| invalid(format!("invalid {key}")))
                };
                Control::Face(
                    angle("yaw_degrees", 360.0)?,
                    args.get("pitch_degrees").map(|_| angle("pitch_degrees", 89.0)).transpose()?,
                )
            }
            Some("mouselook") => {
                known(args, &["action", "enabled"])?;
                Control::Mouselook(args["enabled"].as_bool().ok_or_else(|| invalid("expected enabled boolean"))?)
            }
            Some("automation_mode") => {
                known(args, &["action", "background_inputs", "foreground_rendering"])?;
                let flag = |key: &str| -> Result<Option<bool>, ToolError> {
                    args.get(key)
                        .map(|value| value.as_bool().ok_or_else(|| invalid(format!("expected boolean {key}"))))
                        .transpose()
                };
                let background_inputs = flag("background_inputs")?;
                let foreground_rendering = flag("foreground_rendering")?;
                if background_inputs.is_none() && foreground_rendering.is_none() {
                    return Err(invalid("give at least one automation mode setting"));
                }
                Control::AutomationMode {
                    background_inputs,
                    foreground_rendering,
                }
            }
            Some("held_input") => {
                known(args, &["action", "keys", "duration_ms"])?;
                Control::Held(vec![super::held_input::Request::parse(args)?])
            }
            Some("input_sequence") => {
                known(args, &["action", "steps"])?;
                Control::Held(super::held_input::parse_sequence(args)?)
            }
            Some("pointer_move") => {
                known(args, &["action", "x", "y"])?;
                let coordinate = |key: &str| {
                    args[key]
                        .as_f64()
                        .filter(|value| (0.0..=32768.0).contains(value))
                        .map(|value| value as f32)
                        .ok_or_else(|| invalid(format!("invalid pixel coordinate {key}")))
                };
                if cx.nav.native.mouselook {
                    return Err(not_allowed("viewport pointer requires ordinary camera mode"));
                }
                Control::Pointer(coordinate("x")?, coordinate("y")?)
            }
            Some("mouse_delta") => {
                known(args, &["action", "dx", "dy"])?;
                let delta = |key: &str| {
                    args[key]
                        .as_f64()
                        .filter(|v| (-500.0..=500.0).contains(v))
                        .map(|v| v as f32)
                        .ok_or_else(|| invalid(format!("invalid {key}")))
                };
                if !cx.nav.native.mouselook {
                    return Err(not_allowed("relative mouse input requires mouselook"));
                }
                Control::Aim(delta("dx")?, delta("dy")?)
            }
            Some("fire") => {
                known(args, &["action"])?;
                if !world.script_controls.left_button_grabbed(cx.nav.native.mouselook) {
                    return Err(not_allowed("requires a script capturing the active left button"));
                }
                Control::Fire
            }
            _ => return Err(invalid("unknown navigation action")),
        },
    };
    if matches!(
        action,
        Control::Face(..) | Control::Mouselook(_) | Control::Fire | Control::Aim(..) | Control::Pointer(..)
    ) && super::camera::rlva_locked(&world.rlva)
    {
        return Err(not_allowed("camera restricted"));
    }
    let summary = match &action {
        Control::Seat(SeatControl::Sit(id)) => format!("Sit on object {id}"),
        Control::Seat(SeatControl::Stand(Some(id))) => format!("Stand up from object {id}"),
        Control::Seat(SeatControl::Stand(None)) => "Stand up".to_owned(),
        _ => tool.to_owned(),
    };
    Ok(planned(Work::Control(action), summary, json!({"submitted":true})))
}

fn millis(time: std::time::SystemTime) -> u64 {
    time.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

pub fn events(cx: &Ctx, args: &Value) -> Result<Value, ToolError> {
    use crate::world::{ChatKind, Origin, notifications::Data};
    known(args, &["source_id", "since_ms"])?;
    let world = place(cx)?;
    let since = args
        .get("since_ms")
        .map(|v| v.as_u64().ok_or_else(|| invalid("expected since_ms")))
        .transpose()?
        .unwrap_or(0);
    let mut messages = Vec::new();
    if args.get("source_id").is_some() {
        let source = id(args, "source_id")?;
        if world.rlva.has("shownames")
            || world.rlva.has("shownearby")
            || world.rlva.has("shownametags")
            || world.mutes.is_muted_id(&source)
            || world.is_group_session(&source)
        {
            return Err(not_allowed("source unavailable"));
        }
        let direct = world
            .social
            .ims
            .iter()
            .filter(|im| im.other == source)
            .flat_map(|im| im.lines.iter());
        for line in world.chat.iter().chain(direct) {
            if line.source != source
                || line.blocked
                || line.anonymous()
                || !matches!(line.origin, Origin::Live)
                || millis(line.time) < since
            {
                continue;
            }
            let kind = match line.kind {
                ChatKind::Local(_) => "local",
                ChatKind::Object(_) => "object",
                ChatKind::Im => "im",
                ChatKind::ObjectIm => "object_im",
                _ => continue,
            };
            messages.push(json!({"time_ms":millis(line.time),"kind":kind,"text":world.rlva_privacy.apply(&line.text).to_string()}));
        }
        messages.sort_by_key(|v| v["time_ms"].as_u64());
        if messages.len() > 100 {
            messages.drain(..messages.len() - 100);
        }
    }
    let health: Vec<_> = world
        .health_history
        .iter()
        .filter(|(t, _, _)| millis(*t) >= since)
        .map(|(t, before, after)| json!({"time_ms":millis(*t),"before":before,"after":after}))
        .collect();
    let permissions: Vec<_> = world
        .notifications
        .list
        .iter()
        .filter_map(|n| {
            if let Data::Permissions {
                task,
                questions,
                region,
                experience,
                caution,
                ..
            } = &n.data
                && Some(*region) == world.main_region
                && permission_target(world, *task)
            {
                Some(
                    json!({"notification_id":n.id,"time_ms":millis(n.time),"object_id":task,"questions":questions,
                "can_grant":grantable(*questions) && caution.is_none() && experience.is_none()}),
                )
            } else {
                None
            }
        })
        .collect();
    Ok(
        json!({"observed_ms":millis(std::time::SystemTime::now()),"health":world.health,"health_changes":health,"messages":messages,"permissions":permissions}),
    )
}
