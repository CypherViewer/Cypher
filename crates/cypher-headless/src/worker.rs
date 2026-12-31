//! A renderer-free session. Only the owner loop touches avatar state.
use aurora_net::{
    AgentControls, ChatType, LoginRequest, NetClient, NetCommand, NetEvent, StartLocation, control, login, script_controls::ScriptControls,
};
use glam::{Quat, Vec3};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use uuid::Uuid;

pub type ResultValue = Result<Value, &'static str>;

pub struct Worker {
    pub(crate) net: std::sync::Arc<NetClient>,
    demo: bool,
    phase: &'static str,
    started: Instant,
    tick: u64,
    agent: Option<Uuid>,
    region: Option<u64>,
    local: Option<u32>,
    position: Vec3,
    seated: bool,
    route: crate::route::Route,
    scene: crate::scene::Scene,
    pub(crate) native: crate::native::Feed,
    controller: crate::controller::Controller,
    folders: Vec<String>,
    chat: VecDeque<Value>,
    messages: VecDeque<Value>,
    message_seq: u64,
    region_name: String,
    avatar: String,
    mfa_receipt: Option<String>,
    instance: Uuid,
    account: Option<std::fs::File>,
    controls: ScriptControls,
    walk: Option<(Instant, Vec3)>,
    last_tick: Instant,
    last_chat: Option<Instant>,
    last_touch: Option<Instant>,
    facing: Quat,
}

impl Worker {
    pub fn new(demo: bool) -> std::io::Result<Self> {
        let net = NetClient::new(Default::default()).map_err(|_| std::io::Error::other("network runtime unavailable"))?;
        Ok(Self::with_network(demo, std::sync::Arc::new(net)))
    }

    pub(crate) fn with_network(demo: bool, net: std::sync::Arc<NetClient>) -> Self {
        let now = Instant::now();
        Self {
            net,
            demo,
            phase: if demo { "demo" } else { "idle" },
            started: now,
            tick: 0,
            agent: None,
            region: None,
            local: None,
            position: Vec3::ZERO,
            seated: false,
            route: Default::default(),
            scene: Default::default(),
            native: Default::default(),
            controller: Default::default(),
            folders: if demo { vec!["Demo".into()] } else { vec![] },
            chat: VecDeque::new(),
            messages: VecDeque::new(),
            message_seq: 0,
            region_name: String::new(),
            avatar: String::new(),
            mfa_receipt: None,
            instance: Uuid::new_v4(),
            account: None,
            controls: ScriptControls::default(),
            walk: None,
            last_tick: now,
            last_chat: None,
            last_touch: None,
            facing: Quat::IDENTITY,
        }
    }

    pub fn runtime(&self) -> &tokio::runtime::Handle {
        self.net.runtime()
    }

    fn now() -> f64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64()
    }
    fn remember_im(&mut self, peer: Uuid, from: &str, text: &str, outgoing: bool, timestamp: u32) {
        if self.messages.len() >= 50 {
            self.messages.pop_front();
        }
        self.message_seq += 1;
        let stamp = if timestamp == 0 { Self::now() } else { f64::from(timestamp) };
        self.messages.push_back(
            json!({"from":from,"id":peer.to_string(),"text":text.chars().take(1024).collect::<String>(),
            "timestamp":stamp,"seq":self.message_seq,"outgoing":outgoing}),
        );
    }

    fn remember(&mut self, name: &str, text: &str, kind: &str, volume: &str, id: Option<Uuid>) {
        if self.chat.len() >= 50 {
            self.chat.pop_front();
        }
        // ChatFromSimulator has no timestamp. Record receipt once so polling
        // and reopening the history cannot make an old message look new.
        let time = Self::now();
        let line = json!({"time":time,"name":name.chars().take(256).collect::<String>(),
           "text":text.chars().take(1024).collect::<String>(),"kind":kind,"volume":volume,"id":id});
        self.chat.push_back(line);
    }

    pub(crate) fn stop_route(&mut self, reason: &'static str) {
        if self.route.active() {
            self.route.cancel(reason);
            self.stop();
        }
    }

    fn route_region(&self) -> Option<u64> {
        if self.demo { Some(0) } else { self.region }
    }

    fn walk_pulse(&mut self, rotation: Quat, ms: u64, now: Instant) {
        self.facing = rotation;
        let dir = rotation * Vec3::X;
        self.last_tick = now;
        self.walk = Some((now + Duration::from_millis(ms), dir));
        if !self.demo {
            self.net.set_controls(AgentControls {
                body_rotation: rotation,
                head_rotation: rotation,
                camera_at: dir,
                camera_left: rotation * Vec3::Y,
                camera_center: self.position + Vec3::Z,
                control_flags: self.controller.flight_flag() | control::AT_POS,
                ..Default::default()
            });
        }
    }

    fn stop(&mut self) {
        self.route.cancel("Stopped");
        self.release_movement();
    }

    fn release_movement(&mut self) {
        self.walk = None;
        if !self.demo && self.agent.is_some() {
            self.net.set_controls(AgentControls {
                body_rotation: self.facing,
                head_rotation: self.facing,
                camera_at: self.facing * Vec3::X,
                camera_left: self.facing * Vec3::Y,
                camera_center: self.position + Vec3::Z,
                control_flags: self.controller.flight_flag(),
                ..Default::default()
            });
        }
    }

    fn clear(&mut self, phase: &'static str) {
        self.seated = false;
        self.controller = Default::default();
        self.stop();
        self.phase = phase;
        self.agent = None;
        self.facing = Quat::IDENTITY;
        self.region = None;
        self.native = Default::default();
        self.local = None;
        self.position = Vec3::ZERO;
        self.scene = Default::default();
        self.folders.clear();
        self.chat.clear();
        self.messages.clear();
        self.avatar.clear();
        self.region_name.clear();
        self.mfa_receipt = None;
        self.account = None;
        self.controls = Default::default();
    }

    pub(crate) fn set_inventory_guards(&mut self, blocked: std::collections::HashSet<uuid::Uuid>) {
        self.controller.set_inventory_guards(blocked);
    }

    pub(crate) fn observe<'a>(&mut self, e: &'a NetEvent) -> Option<&'a aurora_net::inventory::FolderContents> {
        let edited = self.controller.event(&self.net, e);
        match e {
            NetEvent::LoginFailed {
                mfa_required,
                tos_required,
                critical_required,
                bad_credentials,
                previous_session,
                next_server,
                unencrypted_server,
                ..
            } => {
                self.clear(if *mfa_required {
                    "mfa_required"
                } else if *bad_credentials {
                    "credentials_required"
                } else if *previous_session {
                    "already_online"
                } else if *tos_required || *critical_required || next_server.is_some() || unencrypted_server.is_some() {
                    "viewer_action_required"
                } else {
                    "login_failed"
                });
            }
            NetEvent::LoggedOut | NetEvent::LoginCanceled => self.clear("idle"),
            NetEvent::Disconnected { lost, .. } => self.clear(if self.phase == "logging_out" {
                "idle"
            } else if *lost {
                "connection_lost"
            } else {
                "disconnected"
            }),
            NetEvent::RegionHandshake(info) if info.is_main => {
                self.region_name = info.name.clone();
            }
            NetEvent::InstantMessage(im) if im.dialog == 0 && !im.from_group && !im.from_agent_id.is_nil() => {
                self.remember_im(im.from_agent_id, &im.from_name, &im.message, false, im.timestamp);
            }
            NetEvent::LoggedIn(r) => {
                self.agent = Some(r.agent_id);
                if self.phase == "logging_out" {
                    self.net.send(NetCommand::Logout);
                    return None;
                }
                self.avatar = format!("{} {}", r.first_name, r.last_name);
                self.mfa_receipt = r.mfa_hash.clone().filter(|h| !h.is_empty() && h.len() <= 16384);
                self.region = Some(r.region_handle());
                self.phase = "connecting";
                self.folders = aurora_net::inventory::parse_skeleton(&r.raw["inventory-skeleton"])
                    .into_iter()
                    .map(|f| f.name)
                    .collect();
            }
            NetEvent::TeleportStarted { .. } | NetEvent::TeleportProgress { .. } => self.stop_route("Teleport started"),
            NetEvent::TeleportFinished { .. } | NetEvent::TeleportLocal { .. } => self.stop_route("Teleport started"),
            NetEvent::MainRegionChanged { handle } if Some(*handle) != self.region => {
                self.route.enter_region(*handle, Instant::now());
                self.release_movement();
                self.local = None;
                self.scene = Default::default();
                self.region = Some(*handle);
                if self.phase == "in_world" {
                    self.phase = "connecting";
                }
            }
            NetEvent::AgentMovementComplete { handle, position, .. } if self.agent.is_some() && self.phase != "logging_out" => {
                if self.region != Some(*handle) {
                    self.local = None;
                    self.scene = Default::default();
                }
                self.region = Some(*handle);
                self.seated = false;
                self.position = *position;
                self.phase = "in_world";
                self.route.enter_region(*handle, Instant::now());
                self.release_movement();
            }
            NetEvent::ObjectUpdates { handle, objects } if self.region == Some(*handle) => {
                for obj in objects {
                    self.scene.update(obj);
                }
                if let Some(obj) = objects.iter().find(|o| Some(o.full_id) == self.agent) {
                    self.local = Some(obj.local_id);
                    self.seated = obj.parent_id != 0;
                    if self.seated {
                        self.stop_route("Avatar seated");
                    }
                    self.position = obj.position;
                    if obj.rotation.is_finite() && self.walk.is_none() {
                        self.facing = obj.rotation;
                    }
                }
            }
            NetEvent::TerseUpdates { handle, updates } if self.region == Some(*handle) => {
                for obj in updates {
                    self.scene.move_body(obj);
                }
                if let Some(obj) = updates.iter().find(|o| Some(o.local_id) == self.local) {
                    self.position = obj.position;
                    if obj.rotation.is_finite() && self.walk.is_none() {
                        self.facing = obj.rotation;
                    }
                }
            }
            NetEvent::Terrain { handle, patches } if self.region == Some(*handle) => self.scene.land(patches),
            NetEvent::ObjectsKilled { handle, local_ids } if self.region == Some(*handle) => {
                self.scene.kill(local_ids);
                if self.local.is_some_and(|id| local_ids.contains(&id)) {
                    self.stop_route("Avatar unavailable");
                    self.local = None;
                }
            }
            NetEvent::ScriptControlChange(changes) => {
                for &(take, mask, pass) in changes {
                    self.controls.apply(take, mask, pass);
                }
                if self.controls.forward_grabbed() || self.controls.up_grabbed() || self.controls.down_grabbed() {
                    self.stop();
                }
            }
            NetEvent::Chat(c) if matches!(c.chat_type, ChatType::Whisper | ChatType::Normal | ChatType::Shout) => {
                use aurora_net::ChatSourceType;
                let (kind, id) = match c.source_type {
                    ChatSourceType::Agent => (
                        if Some(c.source_id) == self.agent { "own" } else { "resident" },
                        (!c.source_id.is_nil()).then_some(c.source_id),
                    ),
                    ChatSourceType::Object => ("object", None),
                    ChatSourceType::System => ("system", None),
                };
                let volume = match c.chat_type {
                    ChatType::Whisper => "whisper",
                    ChatType::Shout => "shout",
                    _ => "normal",
                };
                self.remember(&c.from_name, &c.message, kind, volume, id);
            }
            _ => {}
        }
        edited
    }

    pub fn turn(&mut self) {
        for _ in 0..2048 {
            let Ok((_, event)) = self.net.events.try_recv() else { break };
            self.native.event(&event);
            self.observe(&event);
        }
        self.native.tick(&self.net);
        self.advance();
    }

    pub(crate) fn instance(&self) -> Uuid {
        self.instance
    }
    fn chat_throttled(&self) -> bool {
        self.last_chat.is_some_and(|t| t.elapsed() < Duration::from_secs(2))
    }
    // The native viewer sends its own IMs. Keep that route under the same
    // per-session throttle as nearby chat and the standalone worker.
    pub(crate) fn reserve_hosted_im(&mut self) -> Result<(), &'static str> {
        if self.chat_throttled() {
            return Err("chat rate limited");
        }
        self.last_chat = Some(Instant::now());
        Ok(())
    }

    pub(crate) fn viewer_area(&self, args: &Value) -> ResultValue {
        self.controller.viewer_area(args)
    }

    pub(crate) fn viewer_catalog(&mut self, page: Value) -> ResultValue {
        self.controller.viewer_catalog(page)
    }

    pub(crate) fn viewer_item(&self, args: &Value) -> ResultValue {
        self.controller.viewer_item(args)
    }

    pub(crate) fn ready(&self) -> bool {
        self.demo || self.phase == "in_world"
    }
    pub(crate) fn allow_keys(&self, [forward, side, up, turn]: [i8; 4]) -> bool {
        let left = side > 0 || turn > 0;
        let right = side < 0 || turn < 0;
        !(forward > 0 && self.controls.forward_grabbed()
            || forward < 0 && self.controls.backward_grabbed()
            || left && self.controls.is_grabbed(control::LEFT_POS)
            || right && self.controls.is_grabbed(control::LEFT_NEG)
            || turn != 0 && self.controls.rotate_grabbed()
            || up > 0 && self.controls.up_grabbed()
            || up < 0 && self.controls.down_grabbed())
    }
    pub(crate) fn take_keyboard(&mut self) {
        self.stop_route("Manual movement");
        if self.walk.is_some() {
            self.release_movement();
        }
    }
    pub(crate) fn moving(&self) -> bool {
        self.walk.is_some()
    }

    pub(crate) fn advance(&mut self) {
        let now = Instant::now();
        self.tick += 1;
        if let Some((deadline, dir)) = self.walk {
            if self.demo {
                let elapsed = now.min(deadline).saturating_duration_since(self.last_tick);
                self.position += dir * elapsed.as_secs_f32();
            }
            if now >= deadline {
                self.stop();
            }
        }
        self.last_tick = now;
        if self.route.active() {
            match self.route.step(
                self.route_region(),
                self.position,
                now,
                &self.scene,
                self.demo || (self.ready() && self.local.is_some()),
            ) {
                crate::route::Step::Walk(dir) => self.walk_pulse(Quat::from_rotation_z(dir.y.atan2(dir.x)), 600, now),
                crate::route::Step::Stop => self.stop(),
                crate::route::Step::Idle => {}
            }
        }
    }

    pub(crate) fn cancel_edit(&mut self) {
        self.controller.cancel_edit();
    }

    pub fn logout(&mut self) {
        self.cancel_edit();
        self.stop();
        if self.phase == "logging_in" {
            self.net.cancel_login();
        }
        if self.agent.is_some() {
            self.net.send(NetCommand::Logout);
        }
        if self.agent.is_some() || self.phase == "logging_in" {
            self.phase = "logging_out";
        }
    }

    pub fn draining(&self) -> bool {
        self.phase == "logging_out"
    }

    fn login(&mut self, args: &Value, login_uri: String) -> ResultValue {
        let username = args["username"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("username required")?;
        let password = args["password"].as_str().filter(|s| !s.is_empty()).ok_or("password required")?;
        if login_uri == login::SL_MAIN_GRID {
            let base = std::env::var_os("XDG_RUNTIME_DIR").ok_or("runtime unavailable")?;
            let mut parts = username.split([' ', '.']).filter(|s| !s.is_empty());
            let first = parts.next().ok_or("username required")?;
            let last = parts.next().unwrap_or("Resident");
            if parts.next().is_some() {
                return Err("invalid username");
            }
            let name = format!("{first} {last}").to_ascii_lowercase();
            let path = std::path::PathBuf::from(base).join(format!("cypher-account-{:x}.lock", md5::compute(name)));
            let file = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(false)
                .open(path)
                .map_err(|_| "account lock unavailable")?;
            file.try_lock().map_err(|_| "account already active")?;
            self.account = Some(file);
        }
        let ids = crate::machine_id::login_ids();
        let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
        self.net.login(LoginRequest {
            login_uri,
            username: username.into(),
            password: password.into(),
            start: StartLocation::Last,
            agree_to_tos: false,
            read_critical: false,
            mfa_token: args["mfa"].as_str().unwrap_or_default().into(),
            mfa_hash: args["authorization"].as_str().unwrap_or_default().into(),
            mac: ids.mac,
            id0: ids.id0,
            last_exec: Default::default(),
            platform: login::Platform::linux(release.trim()),
            accepted_next_servers: vec![],
            accepted_unencrypted: vec![],
        });
        self.instance = Uuid::new_v4();
        self.phase = "logging_in";
        Ok(json!({"queued":true}))
    }

    pub fn call(&mut self, op: &str, args: &Value) -> ResultValue {
        if op == "inventory" && !args["changes"].is_null() && args.get("instance").is_none() {
            return Err("worker changed");
        }
        if let Some(expected) = args.get("instance")
            && expected != &json!(self.instance.to_string())
        {
            return Err("worker changed");
        }
        match op {
            // Private local IPC only. Neither operation is an MCP tool.
            "prepare" if !self.demo => {
                let password = args["password"].as_str().filter(|s| !s.is_empty()).ok_or("password required")?;
                Ok(json!({"hash":login::login_hash(login::SL_MAIN_GRID,password)}))
            }
            "authorization" if self.phase == "in_world" => Ok(json!({"value":self.mfa_receipt.take()})),
            "status" => Ok(
                json!({"phase":self.phase,"instance":self.instance.to_string(),"avatar":self.avatar,"region":if self.demo {"Demo"} else {&self.region_name},"demo":self.demo,"uptime_s":self.started.elapsed().as_secs(),
                "ticks":self.tick,"moving":self.walk.is_some(),"route":self.route.status(),"position":self.position.to_array(),
                "grid":self.route_region().map(|h|[h>>40,(h&0xffff_ffff)>>8]),
                "flying":self.controller.flying,"can_fly":self.demo || self.controller.can_fly(),"travel":self.controller.travel_status(),
                "folder_count":self.folders.len(),"chat_count":self.chat.len(),"version":aurora_version::version()}),
            ),
            "login" if !self.demo && self.agent.is_none() && !matches!(self.phase, "logging_in" | "logging_out") => {
                self.login(args, login::SL_MAIN_GRID.into())
            }
            "logout" if !self.demo => {
                self.logout();
                Ok(json!({"phase":self.phase}))
            }
            "stop" => {
                self.stop();
                Ok(json!({"moving":false}))
            }
            _ if !matches!(self.phase, "demo" | "in_world") => Err("no active session"),
            // Private to the admin service. Never include this account key in
            // status, which is also returned to browsers and the SSH MCP.
            "route_owner" => {
                if args.get("instance").is_none() {
                    return Err("worker changed");
                }
                if self.demo {
                    return Ok(json!("demo"));
                }
                // Hosted and standalone logins above both use SL_MAIN_GRID.
                let agent = self.agent.filter(|id| !id.is_nil()).ok_or("avatar unavailable")?;
                Ok(json!(format!("agni:{agent}")))
            }
            "search" | "area" | "experiences" => self
                .controller
                .discovery(&self.net, self.region, self.position, op, args, self.demo),
            "route" => {
                if self.walk.is_some() || self.seated || self.controller.flying || (!self.demo && self.local.is_none()) {
                    return Err("Stand on the ground and stop moving first");
                }
                if self.controls.forward_grabbed() || self.controls.up_grabbed() || self.controls.down_grabbed() {
                    return Err("movement held by script");
                }
                if matches!(
                    self.controller.travel_status(),
                    "Teleport requested" | "Teleporting" | "Arriving" | "Teleport unconfirmed"
                ) {
                    return Err("Wait for travel to finish");
                }
                let name = if self.demo { "Demo" } else { &self.region_name };
                self.route
                    .start(args, self.route_region(), name, self.position, Instant::now(), &self.controller)?;
                Ok(json!({"route": self.route.status()}))
            }
            "map" => self.controller.map(&self.net, self.region, args, self.demo),
            "inventory" => self.controller.inventory(&self.net, args, self.demo),
            "teleport" | "home" => {
                let response = self.controller.travel(&self.net, op, args, self.demo)?;
                self.stop();
                Ok(response)
            }
            "sit" | "stand" | "fly" => {
                let response = self.controller.posture(&self.net, op, args, self.demo)?;
                self.stop();
                Ok(response)
            }
            "native" if self.position.is_finite() => self.native.snapshot(&self.scene, self.position, self.local, args),
            "scene" if self.position.is_finite() => Ok(self.scene.snapshot(self.position, self.local)),
            "folders" => Ok(
                json!({"source":"login_snapshot","folders":self.folders.iter().take(500).collect::<Vec<_>>(),"total":self.folders.len()}),
            ),
            "chat" => Ok(json!({"messages":self.chat.iter().map(|line| &line["text"]).collect::<Vec<_>>(),"lines":self.chat})),
            "messages" => Ok(json!({"messages":self.messages})),
            "say" | "im" => {
                let msg = args["message"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty() && s.len() <= 1023 && !s.contains('\0'))
                    .ok_or("invalid message")?;
                if self.chat_throttled() {
                    return Err("chat rate limited");
                }
                if op == "im" {
                    let to = args["to"]
                        .as_str()
                        .and_then(|s| Uuid::parse_str(s).ok())
                        .filter(|id| !id.is_nil())
                        .ok_or("avatar UUID required")?;
                    if !self.demo {
                        self.net.send(NetCommand::SendIm {
                            to,
                            message: msg.to_owned(),
                        });
                    }
                    self.remember_im(to, "You", msg, true, 0);
                    self.last_chat = Some(Instant::now());
                    return Ok(json!({"queued":true,"demo":self.demo}));
                }
                let (channel, msg, chat_type) = nearby_line(msg)?;
                self.last_chat = Some(Instant::now());
                if self.demo && channel == 0 {
                    let volume = match chat_type {
                        ChatType::Shout => "shout",
                        ChatType::Whisper => "whisper",
                        _ => "normal",
                    };
                    self.remember("Demo", msg, "own", volume, None);
                } else if !self.demo {
                    self.net.send(NetCommand::Chat {
                        message: msg.into(),
                        channel,
                        chat_type,
                    });
                }
                Ok(json!({"queued":true,"demo":self.demo}))
            }
            "seat" if !self.demo => {
                if self.controller.flying {
                    return Err("Land before sitting");
                }
                let handle = self.region.ok_or("no active region")?;
                let token = args["target"]
                    .as_str()
                    .and_then(|s| Uuid::parse_str(s).ok())
                    .ok_or("select an object")?;
                let target = self.scene.seat(self.position, token).ok_or("object changed or out of reach")?;
                if self.last_touch.is_some_and(|last| last.elapsed() < Duration::from_millis(750)) {
                    return Err("object action rate limited");
                }
                self.last_touch = Some(Instant::now());
                self.stop();
                // Same zero offset as the native Area Search object action.
                self.net.send(NetCommand::RequestSit {
                    handle,
                    target,
                    offset: Vec3::ZERO,
                });
                Ok(json!({"queued":true}))
            }
            "touch" if !self.demo => {
                let token = args["target"]
                    .as_str()
                    .and_then(|s| Uuid::parse_str(s).ok())
                    .ok_or("select an object")?;
                let local_id = self.scene.target(self.position, token).ok_or("object changed or out of reach")?;
                if self.last_touch.is_some_and(|last| last.elapsed() < Duration::from_millis(750)) {
                    return Err("touch rate limited");
                }
                self.last_touch = Some(Instant::now());
                self.net.send(NetCommand::Touch { local_id });
                Ok(json!({"queued":true}))
            }
            "jump" | "crouch" => {
                let up = op == "jump";
                if (up && self.controls.up_grabbed()) || (!up && self.controls.down_grabbed()) {
                    return Err("movement held by script");
                }
                // Same vertical control flags as the desktop agent. Never send FLY.
                self.route.cancel("Manual movement");
                let ms = if up { 250 } else { 700 };
                self.walk = Some((Instant::now() + Duration::from_millis(ms), Vec3::ZERO));
                if !self.demo {
                    self.net.set_controls(AgentControls {
                        body_rotation: self.facing,
                        head_rotation: self.facing,
                        camera_at: self.facing * Vec3::X,
                        camera_left: self.facing * Vec3::Y,
                        camera_center: self.position + Vec3::Z,
                        control_flags: self.controller.flight_flag()
                            | control::FAST_UP
                            | if up { control::UP_POS } else { control::UP_NEG },
                        ..Default::default()
                    });
                }
                Ok(json!({"queued":true,"ms":ms}))
            }
            "walk" => {
                if self.controls.forward_grabbed() {
                    return Err("movement held by script");
                }
                let ms = args["ms"]
                    .as_u64()
                    .filter(|n| (50..=5000).contains(n))
                    .ok_or("duration outside 50 to 5000 ms")?;
                let angle = args["degrees"]
                    .as_f64()
                    .filter(|n| n.abs() <= 360.)
                    .ok_or("direction outside -360 to 360 degrees")? as f32;
                let rotation = Quat::from_rotation_z(angle.to_radians());
                self.route.cancel("Manual movement");
                self.walk_pulse(rotation, ms, Instant::now());
                Ok(json!({"queued":true,"ms":ms}))
            }
            _ => Err("unsupported operation for this session"),
        }
    }
}

// Match Cypher ui/chat.rs volume triggers before parsing the channel.
// Reject overflowing or ambiguous repeat-channel commands instead of
// publishing their contents to everyone in range.
fn nearby_line(text: &str) -> Result<(i32, &str, ChatType), &'static str> {
    let mut msg = text.trim_start();
    let mut volume = ChatType::Normal;
    for (prefix, kind) in [("/whisper", ChatType::Whisper), ("/shout", ChatType::Shout)] {
        if msg.get(..prefix.len()).is_some_and(|head| head.eq_ignore_ascii_case(prefix)) {
            volume = kind;
            msg = msg[prefix.len()..].trim_start();
            break;
        }
    }
    let mut channel = 0;
    if let Some(rest) = msg.strip_prefix('/') {
        if rest.starts_with('/') {
            return Err("specify a chat channel");
        }
        let sign = usize::from(rest.starts_with('-'));
        let digits = rest[sign..].bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 {
            channel = rest[..sign + digits].parse::<i32>().map_err(|_| "invalid chat channel")?;
            msg = rest[sign + digits..].trim_start();
        }
    }
    if msg.is_empty() {
        return Err("empty chat message");
    }
    Ok((channel, msg, volume))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_and_volume_are_resolved_before_public_chat() {
        assert_eq!(nearby_line("/5cmd"), Ok((5, "cmd", ChatType::Normal)));
        assert_eq!(nearby_line(" /SHOUT  /-42 ping"), Ok((-42, "ping", ChatType::Shout)));
        assert_eq!(nearby_line("/whisper hello"), Ok((0, "hello", ChatType::Whisper)));
        assert_eq!(nearby_line("/me smiles"), Ok((0, "/me smiles", ChatType::Normal)));
        for line in ["/2147483648 private", "/-2147483649 private", "// private", "/7"] {
            assert!(nearby_line(line).is_err());
        }
    }

    #[test]
    fn vertical_inputs_expire_and_cannot_target_stale_sessions() {
        let mut w = Worker::new(true).expect("demo worker");
        for op in ["jump", "crouch"] {
            assert!(w.call(op, &json!({"instance":"old"})).is_err());
            assert!(w.call(op, &json!({})).is_ok());
            assert!(w.walk.is_some());
            w.walk = Some((Instant::now(), Vec3::ZERO));
            w.turn();
            assert!(w.walk.is_none());
        }
        assert!(w.call("touch", &json!({})).is_err());
    }

    #[test]
    fn hosted_and_standalone_chat_share_the_same_throttle() {
        let mut worker = Worker::new(true).expect("worker");
        assert!(worker.reserve_hosted_im().is_ok());
        assert_eq!(worker.reserve_hosted_im(), Err("chat rate limited"));
        assert_eq!(worker.call("say", &json!({"message":"fixture"})), Err("chat rate limited"));
    }

    #[test]
    fn idle_does_not_simulate_a_login() {
        let mut worker = Worker::new(false).expect("worker");
        let args = json!({"ms":100,"degrees":0,"message":"test"});
        for op in ["walk", "say", "chat", "folders", "login"] {
            assert!(worker.call(op, &args).is_err());
        }
        assert_eq!(worker.call("status", &Value::Null).expect("status")["phase"], "idle");
    }

    #[test]
    fn movement_expires_and_script_control_wins() {
        let mut worker = Worker::new(true).expect("worker");
        let args = json!({"ms":500,"degrees":90});
        assert!(worker.call("walk", &json!({"ms":5001,"degrees":0})).is_err());
        worker.call("walk", &args).expect("walk");
        let now = Instant::now();
        worker.last_tick = now - Duration::from_millis(500);
        worker.walk.as_mut().expect("walking").0 = now;
        worker.turn();
        assert!(worker.walk.is_none());
        assert!((worker.position.y - 0.5).abs() < 0.001);
        worker.call("walk", &args).expect("walk");
        worker.observe(&NetEvent::ScriptControlChange(vec![(true, control::AT_POS, false)]));
        assert!(worker.walk.is_none());
        assert!(worker.call("walk", &args).is_err());
    }

    #[test]
    fn private_route_store_requires_the_active_instance() {
        let mut worker = Worker::new(true).expect("worker");
        let status = worker.call("status", &Value::Null).expect("status");
        assert!(status.get("route_owner").is_none());
        assert!(worker.call("route_owner", &json!({})).is_err());
        assert!(worker.call("route_owner", &json!({"instance":"stale"})).is_err());
        let request = json!({"instance": status["instance"]});
        assert_eq!(worker.call("route_owner", &request), Ok(json!("demo")));
    }

    #[test]
    fn routes_survive_status_polls_but_never_take_back_manual_control() {
        let mut w = Worker::new(true).expect("demo worker");
        assert_eq!(w.call("inventory", &json!({"changes":{"action":"rename"}})), Err("worker changed"));
        let points = json!({"points":[{"region":"Demo","position":[10,0,0]}]});
        let mut stale = points.clone();
        stale["instance"] = json!("old");
        assert!(w.call("route", &stale).is_err());
        w.call("route", &points).expect("start");
        w.advance();
        assert!(w.moving());
        assert_eq!(w.call("status", &Value::Null).expect("status")["route"]["active"], true);
        w.call("walk", &json!({"degrees":90,"ms":100})).expect("manual input");
        w.advance();
        assert!(!w.route.active());
        assert!(w.walk.expect("manual walking").1.y > 0.99);
        w.stop();
        w.call("route", &points).expect("start");
        w.advance();
        w.observe(&NetEvent::ScriptControlChange(vec![(true, control::AT_POS, false)]));
        assert!(!w.route.active() && !w.moving());
        assert!(w.call("route", &points).is_err());
        w.clear("idle");
        assert!(w.call("route", &points).is_err());
    }

    #[test]
    fn chat_is_bounded_and_cleared_at_disconnect() {
        let mut worker = Worker::new(true).expect("worker");
        assert!(worker.call("login", &json!({})).is_err());
        for i in 0..60 {
            worker.remember("Example", &i.to_string(), "resident", "normal", None);
        }
        assert_eq!(worker.chat.len(), 50);
        let history = worker.call("chat", &json!({})).expect("demo history");
        assert_eq!(history["lines"][0]["name"], "Example");
        assert_eq!(history["messages"][0], "10");
        assert!(history["lines"][0]["time"].as_f64().is_some_and(|stamp| stamp > 0.));
        worker.observe(&NetEvent::Disconnected {
            reason: String::new(),
            lost: true,
        });
        assert!(worker.chat.is_empty() && worker.folders.is_empty());
    }

    #[test]
    fn local_login_challenge_reaches_the_worker_without_a_renderer() {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("test listener");
        let mut worker = Worker::new(false).expect("worker");
        let address = listener.local_addr().expect("local address");
        let responder = std::thread::spawn(move || {
            let (mut conn, _) = listener.accept().expect("test connection");
            conn.set_read_timeout(Some(Duration::from_secs(5))).expect("timeout");
            let mut reader = BufReader::new(&conn);
            let mut size = 0;
            loop {
                let mut header = String::new();
                assert!(reader.read_line(&mut header).expect("header") > 0);
                if header == "\r\n" {
                    break;
                }
                if let Some(length) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                    size = length.trim().parse::<usize>().expect("size");
                }
            }
            assert!((1..65536).contains(&size));
            let mut body = vec![0; size];
            reader.read_exact(&mut body).expect("body");
            assert!(String::from_utf8_lossy(&body).contains("login_to_simulator"));
            let xml = "<?xml version='1.0'?><methodResponse><params><param><value><struct>\
                <member><name>login</name><value><string>false</string></value></member>\
                <member><name>reason</name><value><string>mfa_challenge</string></value></member>\
                <member><name>message</name><value><string>test</string></value></member>\
                </struct></value></param></params></methodResponse>";
            write!(
                conn,
                "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                xml.len(),
                xml
            )
            .expect("local response");
        });
        worker
            .login(
                &json!({"username":"Demo Resident","password":Uuid::new_v4().to_string()}),
                format!("http://{address}/"),
            )
            .expect("login queued");
        let deadline = Instant::now() + Duration::from_secs(10);
        while worker.phase == "logging_in" && Instant::now() < deadline {
            worker.turn();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(worker.phase, "mfa_required");
        responder.join().expect("local login");
    }
}
