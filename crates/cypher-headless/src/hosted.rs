//! Optional Unix socket adapter for the desktop viewer. The application
//! processes every network event exactly once. The web controller observes
//! borrowed events and shares that same NetClient. It never drains the asset
//! queue or opens a second simulator connection.
use crate::{control, worker::Worker};
use aurora_net::{AgentControls, NetClient, NetEvent};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufReader, Write},
    os::unix::{fs::PermissionsExt, net::UnixListener},
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

struct Frame {
    instance: uuid::Uuid,
    camera: [f32; 3],
    size: [u32; 2],
    display_height: u32,
    rate: u8,
    expires: Instant,
    tx: mpsc::SyncSender<([[f32; 3]; 4], Vec<u8>)>,
}

pub struct Hosted {
    _guard: fs::File,
    worker: Worker,
    commands: control::Incoming,
    // Camera requests can span several GPU frames. Retain the reply until
    // the native pick resolves, without blocking the viewer's render loop.
    camera_reply: Option<(Value, mpsc::SyncSender<Value>)>,
    frames: mpsc::Receiver<Frame>,
    pending: Option<Frame>,
    last_view: Option<Instant>,
    interactive: bool,
    // Forward/back, strafe, vertical, and left/right keys. The viewer
    // interprets these like its own key levels before updating its camera.
    movement: Option<([i8; 4], Instant)>,
}

impl Hosted {
    pub fn attach(net: Arc<NetClient>, demo: bool) -> io::Result<Option<Self>> {
        let Ok(profile) = env::var("CYPHER_DESKTOP_PROFILE") else {
            return Ok(None);
        };
        let dir = control::profile_dir(&profile)?;
        let (guard, commands) = control::listen(&dir, 4)?;
        let path = dir.join("desktop.sock");
        if path.exists() {
            fs::remove_file(&path)?;
        }
        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        let (tx, frames) = mpsc::sync_channel(1);
        thread::Builder::new().name("world-frame".into()).spawn(move || {
            for mut conn in listener.incoming().flatten() {
                let timeout = Some(Duration::from_secs(4));
                if conn.set_read_timeout(timeout).is_err() || conn.set_write_timeout(timeout).is_err() {
                    continue;
                }
                let Ok(Some(req)) = control::read_line(&mut BufReader::new(&conn), 2048) else {
                    continue;
                };
                let Some(instance) = req["instance"].as_str().and_then(|x| uuid::Uuid::parse_str(x).ok()) else {
                    continue;
                };
                let Ok(size) = serde_json::from_value::<[u32; 2]>(req["size"].clone()) else {
                    continue;
                };
                if !matches!(
                    size,
                    [640, 360] | [960, 540] | [1280, 720] | [1920, 1080] | [1024, 1024] | [480, 480] | [640, 640] | [768, 768]
                ) {
                    continue;
                }
                let camera = ["yaw", "pitch", "distance"].map(|k| req[k].as_f64().unwrap_or_default() as f32);
                if !camera.iter().all(|v| v.is_finite())
                    || camera[0].abs() > 10000.
                    || !(0.0..=1.58).contains(&camera[1])
                    || !(3.0..=75.).contains(&camera[2])
                {
                    continue;
                }
                let (reply, rx) = mpsc::sync_channel(1);
                if tx
                    .try_send(Frame {
                        instance,
                        camera,
                        size,
                        rate: req["streamFps"].as_u64().filter(|fps| (1..=60).contains(fps)).unwrap_or_default() as u8,
                        display_height: req["displayHeight"]
                            .as_u64()
                            .filter(|n| (1..=16384).contains(n))
                            .unwrap_or(size[1] as u64) as u32,
                        expires: Instant::now() + Duration::from_secs(5),
                        tx: reply,
                    })
                    .is_ok()
                    && let Ok((camera, data)) = rx.recv_timeout(Duration::from_secs(6))
                    && serde_json::to_writer(&conn, &camera).is_ok()
                    && conn.write_all(b"\n").is_ok()
                {
                    let _ = conn.write_all(&data);
                }
            }
        })?;
        Ok(Some(Self {
            _guard: guard,
            worker: Worker::with_network(demo, net),
            commands,
            camera_reply: None,
            frames,
            pending: None,
            last_view: None,
            interactive: false,
            movement: None,
        }))
    }
    pub fn set_inventory_guards(&mut self, blocked: std::collections::HashSet<uuid::Uuid>) {
        self.worker.set_inventory_guards(blocked);
    }

    pub fn observe<'a>(&mut self, event: &'a NetEvent) -> Option<&'a aurora_net::inventory::FolderContents> {
        if matches!(
            event,
            NetEvent::LoggedIn(_)
                | NetEvent::TeleportStarted { .. }
                | NetEvent::TeleportFinished { .. }
                | NetEvent::TeleportLocal { .. }
                | NetEvent::MainRegionChanged { .. }
        ) {
            self.movement = None;
            self.pending = None;
            self.last_view = None;
            if let Some((_, tx)) = self.camera_reply.take() {
                let _ = tx.send(json!({"error":"Camera session changed."}));
            }
        }
        self.worker.observe(event)
    }
    pub fn turn(&mut self, restricted: bool, dispatch: &mut dyn FnMut(&str, &Value) -> crate::worker::ResultValue) {
        if restricted {
            self.worker.stop_route("Remote control disabled");
            self.worker.cancel_edit();
        }
        self.worker.advance();
        if restricted || self.motion().is_none() {
            self.movement = None;
        }
        for _ in 0..8 {
            let Some((req, tx)) = self.camera_reply.take().or_else(|| self.commands.try_recv().ok()) else {
                break;
            };
            let method = req["op"].as_str().unwrap_or_default();
            let result = if method == "native" || (restricted && !matches!(method, "status" | "logout" | "stop" | "authorization")) {
                Err("operation not available in this viewer session")
            } else if matches!(method, "touch" | "seat") && req["args"]["target"].as_str().is_some_and(|t| t.starts_with("surface:")) {
                if req["args"]["instance"] != json!(self.worker.instance()) || !self.worker.ready() {
                    Err("worker changed")
                } else if method == "seat" && self.moving() {
                    Err("Stop moving before sitting.")
                } else {
                    dispatch(method, &req["args"])
                }
            } else if method == "motion" {
                self.keyboard(&req["args"])
            } else if method == "route" && self.motion().is_some() {
                Err("Stop moving first")
            } else if matches!(
                method,
                "graphics"
                    | "people"
                    | "chat"
                    | "messages"
                    | "im"
                    | "camera"
                    | "avatar"
                    | "calculate"
                    | "items"
                    | "ground"
                    | "audio"
                    | "build"
                    | "director"
                    | "notifications"
                    | "viewer"
                    | "social"
                    | "panel"
                    | "places"
            ) {
                if req["args"]["instance"] != json!(self.worker.instance()) {
                    Err("worker changed")
                } else {
                    if method != "graphics" && !self.worker.ready() {
                        Err("not connected")
                    } else if method == "im" {
                        self.worker.reserve_hosted_im().and_then(|()| dispatch(method, &req["args"]))
                    } else if method == "build" && req["args"]["action"] == "area" {
                        self.worker.viewer_area(&req["args"]).and_then(|selection| {
                            let zoom = req["args"]["input"]["zoom"] == true;
                            dispatch("build", &json!({"action":"area","selection":selection,"zoom":zoom}))
                        })
                    } else if method == "items" && req["args"]["action"] == "catalog" {
                        // Never expose the viewer's private IDs. Consume the
                        // response in Browser and issue current-page handles.
                        dispatch("items", &json!({"action":"catalog","input":req["args"]["input"]}))
                            .and_then(|page| self.worker.viewer_catalog(page))
                    } else if method == "items" {
                        // Only the resolved current page handle can designate an
                        // item. Never forward a selection supplied by a browser.
                        let args = &req["args"];
                        self.worker.viewer_item(args).and_then(|selection| {
                            dispatch(
                                "items",
                                &json!({
                                    "selection":selection,"action":args["action"], "enabled":args["enabled"],"input":args["input"]
                                }),
                            )
                        })
                    } else {
                        let answer = dispatch(method, &req["args"]);
                        if method == "camera" && answer.is_ok() {
                            self.interactive = true;
                        }
                        answer
                    }
                }
            } else {
                self.worker.call(method, &req["args"])
            };
            if method == "camera" && matches!(result, Ok(Value::Null)) {
                self.camera_reply = Some((req, tx));
                break;
            }
            let _ = tx.send(match result {
                Ok(mut v) => {
                    if matches!(
                        method,
                        "stop" | "walk" | "jump" | "crouch" | "logout" | "home" | "teleport" | "seat" | "sit" | "stand"
                    ) {
                        self.movement = None;
                    }
                    if method == "map"
                        && let Ok(overlay) = dispatch("map_sky", &Value::Null)
                    {
                        v["sky"] = overlay["sky"].clone();
                        v["agni"] = overlay["agni"].clone();
                    }
                    if method == "status" {
                        if !restricted
                            && self.worker.ready()
                            && let Ok(offer) = dispatch("window_offer", &Value::Null)
                            && offer.is_object()
                        {
                            v["window_offer"] = offer;
                        }
                        v["desktop"] = true.into();
                        v["camera_input"] = true.into();
                        v["camera_keys"] = true.into();
                        v["camera_gestures"] = true.into();
                        v["camera_surface"] = true.into();
                        v["camera_hover_leave"] = true.into();
                        v["camera_contacts"] = true.into();
                        v["camera_editor"] = true.into();
                        v["camera_cursor"] = true.into();
                        v["moving"] = self.moving().into();
                    }
                    json!({"result":v})
                }
                Err(reason) => json!({"error":reason}),
            });
        }
    }
    fn keyboard(&mut self, args: &Value) -> crate::worker::ResultValue {
        if args["instance"] != json!(self.worker.instance()) {
            return Err("worker changed");
        }
        if !self.worker.ready() {
            return Err("not connected");
        }
        let axes = serde_json::from_value::<[i8; 4]>(args["input"].clone()).map_err(|_| "invalid movement")?;
        if axes.iter().any(|v| !(-1..=1).contains(v)) {
            return Err("invalid movement");
        }
        self.movement = None;
        if axes == [0; 4] {
            return Ok(json!({"moving":false}));
        }
        if !self.worker.allow_keys(axes) {
            return Err("movement held by script");
        }
        self.worker.take_keyboard();
        self.interactive = true;
        self.movement = Some((axes, Instant::now() + Duration::from_millis(650)));
        Ok(json!({"moving":true}))
    }
    pub fn motion(&self) -> Option<[i8; 4]> {
        let (axes, expires) = self.movement?;
        (Instant::now() < expires && self.worker.ready() && self.worker.allow_keys(axes)).then_some(axes)
    }
    pub fn moving(&self) -> bool {
        self.worker.moving() || self.motion().is_some()
    }
    pub fn interactive(&self) -> bool {
        self.interactive
    }
    pub fn input(&self, c: &mut AgentControls) {
        if self.worker.moving() {
            let held = *self.worker.net.controls.lock();
            c.control_flags = held.control_flags;
            c.body_rotation = held.body_rotation;
            c.head_rotation = held.head_rotation;
        }
    }
    /// A virtual X11 window need not have OS focus. Pace active browser
    /// viewers like foreground windows and let them idle again after a pause.
    pub fn watching(&self) -> bool {
        self.last_view.is_some_and(|last| last.elapsed() < Duration::from_secs(1))
    }
    /// Identity and fitted resolution of a waiting request. The returned
    /// rate is zero for a standalone frame or an older absolute camera.
    pub fn frame_request(&self) -> Option<(uuid::Uuid, [u32; 2], u32, u8)> {
        self.pending
            .as_ref()
            .filter(|f| f.expires > Instant::now() && f.instance == self.worker.instance() && self.worker.ready())
            .map(|f| (f.instance, f.size, f.display_height, if self.interactive { f.rate } else { 0 }))
    }
    pub fn next_frame(&mut self) -> Option<([f32; 3], [u32; 2], u32)> {
        if self
            .pending
            .as_ref()
            .is_some_and(|f| f.expires < Instant::now() || f.instance != self.worker.instance() || !self.worker.ready())
        {
            self.pending = None;
        }
        if self.pending.is_none()
            && let Ok(f) = self.frames.try_recv()
            && f.instance == self.worker.instance()
            && self.worker.ready()
            && f.expires > Instant::now()
        {
            self.last_view = Some(Instant::now());
            self.pending = Some(f);
        }
        self.pending.as_ref().map(|f| (f.camera, f.size, f.display_height))
    }
    pub fn deliver(&mut self, w: u32, h: u32, rgba: Vec<u8>, camera: [[f32; 3]; 4]) {
        if self.pending.as_ref().is_some_and(|f| f.size == [w, h])
            && let Some(f) = self.pending.take()
            && f.expires > Instant::now()
            && f.instance == self.worker.instance()
            && self.worker.ready()
            && rgba.len() == w as usize * h as usize * 4
        {
            let _ = f.tx.try_send((camera, rgba));
        }
    }
}
