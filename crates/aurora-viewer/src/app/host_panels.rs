//! Coordinated browser sessions with an egui context per native surface.
//! Only registered window bodies run here. The desktop, login UI, user textures, OS clipboard, links,
//! file drops and native platform output never cross the transport.
mod inventory;
mod preferences;
use super::App;
use crate::keybinds::Action;
use crate::ui;
use crate::ui::controls::ControlAction;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use egui::{Event, Modifiers, PointerButton, RawInput, TextureId};
use serde_json::{Value, json};
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    io::Write,
    time::{Duration, Instant},
};
use uuid::Uuid;

type Result<T> = std::result::Result<T, &'static str>;
const INVALID: &str = "invalid panel input";
const RESET: &str = "panel expired";
const LIMIT: &str = "panel too large";
const MAX: usize = 20;
const TTL: Duration = Duration::from_secs(120);

#[derive(Default)]
pub(super) struct Panels(Vec<Window>);

impl Panels {
    // Run independently of panel polling so the final disconnected browser
    // cannot retain its search indexes and texture atlases indefinitely.
    pub(super) fn expire(&mut self) {
        if let Some(first) = self.0.first()
            && first.seen.elapsed() >= TTL
        {
            let now = Instant::now();
            self.0.retain(|w| now.duration_since(w.seen) < TTL);
        }
    }

    // Do not send an automatic recalculation during a manual slider
    // drag. A vanished browser must never suspend automatic hover.
    pub(super) fn previewing_hover(&self) -> bool {
        self.0
            .iter()
            .any(|w| w.hover.previewing_offset() && w.seen.elapsed() < Duration::from_secs(2))
    }
}

struct Window {
    owner: Uuid,
    client: Uuid,
    key: Uuid,
    tool: &'static str,
    seen: Instant,
    generation: u64,
    ctx: egui::Context,
    digest: Option<u64>,
    open: bool,
    env: ui::environment::EnvironmentUi,
    avatar: ui::avatar_render_settings::AvatarRenderSettings,
    sound: ui::sound_explorer::SoundExplorer,
    blacklist: ui::blacklist::BlacklistUi,
    tracker: ui::region_tracker::RegionTrackerUi,
    controls: ui::controls::ControlsUi,
    pad: Option<(bool, ui::controls::Output)>,
    position: ui::camera_position::CameraPositionUi,
    bumps: ui::bumps::BumpsUi,
    stream: ui::stream_title::StreamTitleUi,
    titles: ui::group_titles::GroupTitlesUi,
    hover: ui::hover_height::HoverHeightUi,
    follow: ui::follow::FollowUi,
    omni: ui::omnifilter::OmnifilterUi,
    inventory: Option<Box<inventory::State>>,
    preferences: Option<Box<preferences::State>>,
}

// A new registration must supply a native body in the exhaustive dispatch below.
// The Web shell metadata is consumed by scripts/web_panels.py.
macro_rules! register_panels {
    ($($variant:ident => $id:expr, [$key:literal, $($metadata:tt)*];)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        enum Panel { $($variant,)* }

        impl Panel {
            fn parse(key: &str) -> Result<Self> {
                match key {
                    $($key => Ok(Self::$variant),)*
                    _ => Err("unknown panel"),
                }
            }

            fn identity(self) -> &'static str {
                match self {
                    $(Self::$variant => $id,)*
                }
            }
        }
    };
}

include!("host_panels/catalogue.rs");

// Pre-catalogue browsers have a single random id per surface.
fn browser_id(request: &Value, key: Uuid) -> Result<Uuid> {
    let Some(value) = request.get("client") else { return Ok(key) };
    value
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
        .filter(|id| !id.is_nil())
        .ok_or(INVALID)
}

fn modifiers(bits: u64) -> Modifiers {
    Modifiers {
        shift: bits & 1 != 0,
        ctrl: bits & 2 != 0,
        alt: bits & 4 != 0,
        mac_cmd: bits & 8 != 0,
        command: bits & 10 != 0,
    }
}

fn number(v: &Value, limit: f32) -> Result<f32> {
    v.as_f64().map(|n| n as f32).filter(|n| n.abs() <= limit).ok_or(INVALID)
}

fn input(v: &Value, tool: &str) -> Result<RawInput> {
    let w = number(&v["width"], 1800.)?;
    let h = number(&v["height"], 1400.)?;
    let min_height = if tool == "move" { 32. } else { 100. };
    if w < 140. || h < min_height {
        return Err(INVALID);
    }
    let mut raw = RawInput {
        focused: v["focused"].as_bool().unwrap_or(true),
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h))),
        events: vec![Event::ModifiersChanged(modifiers(v["mods"].as_u64().unwrap_or_default()))],
        ..Default::default()
    };
    let events = v["events"].as_array().filter(|a| a.len() <= 64).ok_or(INVALID)?;
    for ev in events {
        let m = modifiers(ev["m"].as_u64().unwrap_or_default());
        let xy = || -> Result<egui::Pos2> { Ok(egui::pos2(number(&ev["x"], 8192.)?, number(&ev["y"], 8192.)?)) };
        let pressed = || ev["down"].as_bool().ok_or(INVALID);
        let text = || ev["value"].as_str().filter(|v| v.len() <= 2048 && !v.contains('\0')).ok_or(INVALID);
        let event = match ev["t"].as_str() {
            Some("move") => Event::PointerMoved(xy()?),
            Some("button") => Event::PointerButton {
                pos: xy()?,
                button: match ev["button"].as_u64() {
                    Some(0) => PointerButton::Primary,
                    Some(1) => PointerButton::Middle,
                    Some(2) => PointerButton::Secondary,
                    _ => return Err(INVALID),
                },
                pressed: pressed()?,
                modifiers: m,
            },
            Some("leave") => Event::PointerGone,
            Some("wheel") => Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: xy()?.to_vec2(),
                modifiers: m,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
            Some("key") => {
                let Some(key) = egui::Key::from_name(text()?) else { continue };
                Event::Key {
                    key,
                    physical_key: None,
                    pressed: pressed()?,
                    repeat: ev["repeat"].as_bool().unwrap_or(false),
                    modifiers: m,
                }
            }
            Some("text") => Event::Text(text()?.to_owned()),
            Some("paste") => Event::Paste(text()?.to_owned()),
            _ => return Err(INVALID),
        };
        raw.events.push(event);
    }
    Ok(raw)
}

// Little-endian packet. The client draws the same clipped triangles and
// premultiplied sRGBA atlas as the viewer, even with the world disabled.
fn packed(ctx: &egui::Context, output: egui::FullOutput, previous: &mut Option<u64>) -> Result<Option<String>> {
    use egui::epaint::{ImageData, Primitive};
    let egui::FullOutput {
        textures_delta,
        shapes,
        pixels_per_point,
        ..
    } = output;
    let primitives = ctx.tessellate(shapes, pixels_per_point);
    let mut data = Vec::with_capacity(16384);
    fn word(data: &mut Vec<u8>, n: usize) {
        data.extend_from_slice(&(n as u32).to_le_bytes())
    }
    fn id(texture: TextureId) -> Result<usize> {
        match texture {
            TextureId::Managed(n) if n <= u32::MAX as u64 => Ok(n as usize),
            _ => Err("external textures unavailable"),
        }
    }
    data.extend_from_slice(b"CUI1");
    word(&mut data, textures_delta.set.values().map(|d| d.len()).sum());
    for (texture, delta) in textures_delta
        .set
        .iter()
        .flat_map(|(id, patches)| patches.iter().map(move |d| (id, d)))
    {
        word(&mut data, id(*texture)?);
        let ImageData::Color(image) = &delta.image;
        let [w, h] = image.size;
        if w > 4096 || h > 4096 || image.pixels.len() > 4 * 1024 * 1024 {
            return Err(LIMIT);
        }
        let [x, y] = delta.pos.unwrap_or([0, 0]);
        for n in [usize::from(delta.pos.is_some()), x, y, w, h] {
            word(&mut data, n)
        }
        if data.len() + 4 * image.pixels.len() > 16 * 1024 * 1024 {
            return Err(LIMIT);
        }
        data.reserve(image.pixels.len() * 4);
        for c in &image.pixels {
            data.extend_from_slice(&c.to_array());
        }
    }
    word(&mut data, textures_delta.free.len());
    for t in &textures_delta.free {
        word(&mut data, id(*t)?)
    }
    let start = data.len();
    word(&mut data, primitives.len());
    for p in primitives {
        let Primitive::Mesh(mesh) = p.primitive else {
            return Err("native callback unavailable");
        };
        word(&mut data, id(mesh.texture_id)?);
        for n in [p.clip_rect.left(), p.clip_rect.top(), p.clip_rect.right(), p.clip_rect.bottom()] {
            data.extend_from_slice(&n.to_le_bytes());
        }
        word(&mut data, mesh.vertices.len());
        word(&mut data, mesh.indices.len());
        if data.len() + mesh.vertices.len() * 20 + mesh.indices.len() * 4 > 16 * 1024 * 1024 {
            return Err(LIMIT);
        }
        for v in mesh.vertices {
            for n in [v.pos.x, v.pos.y, v.uv.x, v.uv.y] {
                data.extend_from_slice(&n.to_le_bytes());
            }
            data.extend_from_slice(&v.color.to_array());
        }
        for n in mesh.indices {
            data.extend_from_slice(&n.to_le_bytes());
        }
    }
    let mut hash = DefaultHasher::new();
    data[start..].hash(&mut hash);
    let signature = hash.finish();
    if *previous == Some(signature) && textures_delta.set.is_empty() && textures_delta.free.is_empty() {
        return Ok(None);
    }
    *previous = Some(signature);
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(&data).map_err(|_| LIMIT)?;
    let bytes = encoder.finish().map_err(|_| LIMIT)?;
    if bytes.len() > 1_300_000 {
        return Err(LIMIT);
    }
    Ok(Some(STANDARD.encode(bytes)))
}

impl App {
    // Sample through the desktop rate ramp. A disconnected panel cannot
    // keep a joystick down or turn free-camera rise into avatar movement.
    pub(super) fn read_hosted_camera_pad(&mut self) {
        self.controls_held.clear();
        self.controls_free = Default::default();
        let Some(owner) = self.hosted_scope() else { return };
        if self.settings.rlva_enabled || !self.in_world() || self.world.teleporting {
            return;
        }
        let latest = self
            .host_panels
            .0
            .iter()
            .rev()
            .find(|w| w.owner == owner && w.tool == ui::controls::WINDOW && w.seen.elapsed() < Duration::from_millis(250));
        if let Some((free, pad)) = latest.and_then(|w| w.pad.as_ref())
            && *free == self.camera.free().is_some()
        {
            self.controls_held.clone_from(&pad.held);
            self.controls_free = (pad.free_move, pad.free_look);
        }
    }

    pub(super) fn hosted_panel(&mut self, args: &Value) -> Result<Value> {
        let owner = self.hosted_scope().ok_or("not connected")?;
        let name = args["target"].as_str().ok_or(INVALID)?;
        let panel = Panel::parse(name)?;
        let tool = panel.identity();
        let request = &args["input"];
        let key = request["id"]
            .as_str()
            .and_then(|s| Uuid::parse_str(s).ok())
            .filter(|k| !k.is_nil())
            .ok_or(INVALID)?;
        let generation = request["generation"].as_u64().ok_or(INVALID)?;
        let client = browser_id(request, key)?;
        if request["close"] == true {
            let windows = &mut self.host_panels.0;
            let index = windows
                .iter()
                .position(|w| w.owner == owner && w.client == client && w.key == key && w.tool == tool && w.generation == generation)
                .ok_or(RESET)?;
            windows.remove(index);
            return Ok(json!({"generation":generation.saturating_add(1),"open":false}));
        }
        let mut raw = input(request, tool)?;
        if name == "follow" && !self.renew_host_follow(&request["lease"]) {
            return Ok(json!({"generation":generation.saturating_add(1),"open":false}));
        }
        if name == "nativeInventory" && !inventory::available(self) {
            return Err("Inventory unavailable.");
        }
        let windows = &mut self.host_panels.0;
        windows.retain(|w| w.owner == owner && w.seen.elapsed() < TTL);
        let mut win = if let Some(i) = windows.iter().position(|w| w.key == key) {
            if windows[i].client != client || windows[i].tool != tool || windows[i].generation != generation {
                return Err(RESET);
            }
            windows.remove(i)
        } else {
            if generation != 0 || !request["events"].as_array().is_some_and(Vec::is_empty) {
                return Err(RESET);
            }
            // The desktop search index can be large. Bound concurrent copies
            // without two browsers repeatedly evicting each other's panel.
            if name == "nativeInventory" {
                windows.retain(|w| w.inventory.is_none() || w.seen.elapsed() < Duration::from_secs(3));
                if windows.iter().filter(|w| w.inventory.is_some()).count() >= 2 {
                    return Err("Inventory is busy. Close another inventory window and retry.");
                }
            }
            if windows.len() >= MAX {
                if windows[0].seen.elapsed() < Duration::from_secs(3) {
                    return Err("Too many open panels.");
                }
                windows.remove(0);
            }
            let ctx = egui::Context::default();
            self.skin.theme.apply(&ctx, super::text_scale(&self.settings));
            ui::fonts::apply(&ctx, &super::ui_font(&self.settings));
            crate::theme::apply_motion(&ctx, self.settings.reduce_motion);
            // Only divert this window. Popups inside its body continue to use
            // egui's normal layers, focus, clip and dismissal behavior.
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("cypher_tool_body"), egui::Id::unique(tool)));
            Window {
                ctx,
                owner,
                client,
                key,
                tool,
                seen: Instant::now(),
                generation: 0,
                digest: None,
                open: true,
                env: Default::default(),
                avatar: Default::default(),
                sound: Default::default(),
                blacklist: Default::default(),
                tracker: Default::default(),
                controls: Default::default(),
                pad: None,
                position: Default::default(),
                bumps: Default::default(),
                stream: Default::default(),
                titles: Default::default(),
                hover: Default::default(),
                follow: Default::default(),
                omni: Default::default(),
                inventory: None,
                preferences: None,
            }
        };
        let ctx = win.ctx.clone();
        crate::theme::apply_motion(&ctx, self.settings.reduce_motion);
        let p = self.palette;
        let mut launch = None;
        raw.predicted_dt = win.seen.elapsed().as_secs_f32().clamp(0.008, 0.1);
        win.seen = Instant::now();
        let mut tracked = None;
        let mut group = None;
        let mut destination = None;
        let mut adjusted = false;
        let mut reveal = None;
        let mut camera_output = ui::controls::Output::default();
        let mut lens = None;
        let mut preferences_changed = false;
        if name == "ownedLand" && (self.world.rlva.has("showloc") || self.world.rlva.has("shownames")) {
            return Err("Land information unavailable.");
        }
        let output = ui::icons::tool_icons(&ctx, || {
            ctx.run_pass(raw, |ctx| match panel {
                Panel::CameraControls => {
                    let mut view = self.controls_view(&self.settings);
                    view.object_view = request["objectView"] == true;
                    ctx.root_ui(|root| {
                        egui::CentralPanel::default().show(root, |ui| {
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                // The classic small body fills all available space.
                                // Bound it to the viewport inside the scroll area.
                                ui.set_max_height(ui.clip_rect().height());
                                win.controls.hosted_camera_body(
                                    ui,
                                    &p,
                                    &view,
                                    self.settings.classic_controls,
                                    self.settings.compact_controls,
                                    &mut camera_output,
                                );
                                ui.horizontal_wrapped(|ui| {
                                    for (action, label) in [
                                        (Action::LensZoomIn, aurora_i18n::tr!("keybinds-lens-zoom-in")),
                                        (Action::LensZoomOut, aurora_i18n::tr!("keybinds-lens-zoom-out")),
                                        (Action::LensZoomDefault, aurora_i18n::tr!("keybinds-lens-zoom-default")),
                                        (Action::ResetCameraAngles, aurora_i18n::tr!("keybinds-reset-camera-angles")),
                                    ] {
                                        if ui
                                            .add_enabled(!self.rlva_refuses_shortcut(action), egui::Button::new(label))
                                            .clicked()
                                        {
                                            lens = Some(action);
                                        }
                                    }
                                });
                            });
                        });
                    });
                }
                Panel::Move => {
                    let view = self.controls_view(&self.settings);
                    let mut out = ui::controls::Output::default();
                    ctx.root_ui(|root| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(9, 2)))
                            .show(root, |ui| ui::controls::modes(ui, &p, &view, &mut out));
                    });
                    for action in out.actions {
                        self.control_action(action);
                    }
                }
                Panel::NativeInventory => {
                    let state = win.inventory.get_or_insert_with(Default::default);
                    if let Some(token) = state.draw(ctx, self) {
                        reveal = Some(token);
                    }
                }
                Panel::NativePreferences => {
                    let state = win.preferences.get_or_insert_with(Default::default);
                    preferences_changed = state.draw(ctx, self);
                }
                Panel::Follow => {
                    std::mem::swap(&mut self.follow_ui, &mut win.follow);
                    self.follow_ui.open = true;
                    self.follow_window(ctx, &p);
                    std::mem::swap(&mut self.follow_ui, &mut win.follow);
                    win.open = win.follow.open && self.world.following_avatar.is_some();
                    self.follow_ui.open = false;
                }
                Panel::HoverHeight => {
                    let enabled = self.world.hover_height_available();
                    let automatic_base = self.scene.automatic_hover_base(&self.world);
                    let before = self.world.hover_height.value();
                    win.hover.open = win.open;
                    let changed = win.hover.show(
                        ctx,
                        &p,
                        &mut self.world.hover_height,
                        enabled,
                        ui::hover_height::HoverHeightOptions {
                            camera: &mut self.settings.camera.hover_affects_camera,
                            automatic: &mut self.settings.auto_hover_height,
                            offset: &mut self.settings.auto_hover_offset,
                            crouch_glide: &mut self.settings.crouch_hover_glide,
                            automatic_base,
                            neutral_pose_test: &mut self.scene.neutral_pose_test,
                        },
                    );
                    win.open = win.hover.open;
                    if changed && !self.demo {
                        self.settings.save();
                    }
                    adjusted = changed || self.world.hover_height.value() != before;
                }
                Panel::Bumps => win.bumps.show(ctx, &p, &self.world, &mut win.open),
                Panel::OmniFilter => win
                    .omni
                    .show(ctx, &p, &mut self.world.omnifilter, &mut self.settings, &mut win.open),
                Panel::GroupTitles => {
                    // Populate through the native, deduplicated title request queue.
                    let groups = self.world.groups.groups.iter().map(|g| g.id);
                    self.world.region_titles.request_titles(groups);
                    let previous = std::mem::replace(&mut self.panels.group_titles, true);
                    std::mem::swap(&mut self.group_titles_ui, &mut win.titles);
                    self.group_titles_window(ctx, &p);
                    std::mem::swap(&mut self.group_titles_ui, &mut win.titles);
                    win.open = std::mem::replace(&mut self.panels.group_titles, previous);
                    if let Some(id) = ui::group_profile::take_open_request(ctx)
                        && self.world.groups.groups.iter().any(|g| g.id == id)
                    {
                        group = Some(super::host_social::Scope(owner).token("group", id));
                    }
                }
                Panel::StreamTitle => {
                    // The hosted window always has browser chrome. Render the
                    // framed ticker without changing the user's desktop mode.
                    if win.stream.hosted_title(ctx, &p, &self.stream_titles, &mut win.open) {
                        launch = Some("streamHistory");
                    }
                }
                Panel::StreamHistory => {
                    if win
                        .stream
                        .history(ctx, &p, &mut self.stream_titles, &mut self.settings.audio, &mut win.open)
                        && !self.demo
                    {
                        self.settings.save();
                    }
                }
                Panel::CameraPosition => {
                    let previous = std::mem::replace(&mut self.panels.camera_position, true);
                    std::mem::swap(&mut self.camera_position_ui, &mut win.position);
                    adjusted = self.camera_position_window(ctx, &p);
                    std::mem::swap(&mut self.camera_position_ui, &mut win.position);
                    win.open = std::mem::replace(&mut self.panels.camera_position, previous);
                }
                Panel::OwnedLand => {
                    if win.generation == 0 {
                        self.world.group_money.request_owned_land();
                    }
                    ui::owned_land::show(ctx, &p, &mut self.world, &mut win.open);
                    if let Some(id) = ui::group_profile::take_open_request(ctx)
                        && self.world.groups.sorted().into_iter().any(|g| g.id == id)
                    {
                        group = Some(super::host_social::Scope(owner).token("group", id));
                    }
                    if let Some((region, grid, position, teleport)) =
                        ctx.data_mut(|d| d.remove_temp::<ui::owned_land::HostedPlace>(egui::Id::unique("cypher_land_position")))
                    {
                        destination = Some(json!({"region":region,"grid":grid,"position":position,"teleport":teleport}));
                    }
                }
                Panel::AvatarRender => {
                    let previous = std::mem::replace(&mut self.panels.avatar_render_settings, true);
                    std::mem::swap(&mut self.avatar_render_settings_ui, &mut win.avatar);
                    self.avatar_render_settings_window(ctx, &p);
                    std::mem::swap(&mut self.avatar_render_settings_ui, &mut win.avatar);
                    win.open = std::mem::replace(&mut self.panels.avatar_render_settings, previous);
                }
                Panel::SoundExplorer => {
                    let previous = std::mem::replace(&mut self.panels.sound_explorer, true);
                    let blacklist = std::mem::take(&mut self.panels.asset_blacklist);
                    std::mem::swap(&mut self.sound_explorer_ui, &mut win.sound);
                    self.sound_explorer_window(ctx, &p);
                    std::mem::swap(&mut self.sound_explorer_ui, &mut win.sound);
                    if std::mem::replace(&mut self.panels.asset_blacklist, blacklist) {
                        launch = Some("assetBlacklist");
                    }
                    win.open = std::mem::replace(&mut self.panels.sound_explorer, previous);
                }
                Panel::AssetBlacklist => {
                    use ui::blacklist::BlacklistAction;
                    let ids = crate::world::inventory::asset_ids::AssetIds::per_frame(&self.world);
                    match win.blacklist.show(ctx, &p, &self.world.derender, &ids, &mut win.open) {
                        Some(BlacklistAction::OpenIgnored) => launch = Some("blocked"),
                        Some(BlacklistAction::Remove(rows)) => self.world.remove_blacklist_rows(&rows),
                        Some(BlacklistAction::ClearTemporary) => self.world.clear_temporary_derenders(),
                        None => {}
                    }
                }
                Panel::RegionTracker => {
                    let mut map = false;
                    let sort = self.settings.region_tracker_sort;
                    win.tracker.show(
                        ctx,
                        &p,
                        &mut self.world,
                        &mut win.open,
                        &mut map,
                        &mut self.settings.region_tracker_sort,
                    );
                    if map {
                        launch = Some("map");
                        tracked = ctx.data_mut(|d| d.remove_temp::<String>(egui::Id::unique("cypher_tracked_region")));
                    }
                    if !self.demo && sort != self.settings.region_tracker_sort {
                        self.settings.save();
                    }
                }
                Panel::Beacons => ui::beacons::show(ctx, &p, &mut win.open, &mut self.settings),
                Panel::Lighting => {
                    let previous = (self.panels.personal_lighting, self.lighting_was_open);
                    std::mem::swap(&mut self.env_ui, &mut win.env);
                    self.lighting_was_open = win.generation != 0;
                    let action = self.personal_lighting(ctx, &p, win.open);
                    win.open = self.panels.personal_lighting;
                    (self.panels.personal_lighting, self.lighting_was_open) = previous;
                    std::mem::swap(&mut self.env_ui, &mut win.env);
                    if action.is_some() {
                        win.open = false;
                    }
                    self.env_actions(action);
                }
                Panel::Environment => {
                    win.env.refresh(ctx, &self.world.inventory);
                    win.env.rlva_locked = self.world.eep.rlva_locked;
                    win.env.parcel_choice = self.env_ui.parcel_choice;
                    let mut light = false;
                    let mut weather = false;
                    let mut actions = Vec::new();
                    ctx.root_ui(|root| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE.inner_margin(root.spacing().window_margin))
                            .show(root, |ui| {
                                win.env.selector_body(
                                    ui,
                                    &p,
                                    self.world.eep.local_view(),
                                    self.world.eep.local_loading(),
                                    Some(self.panels.time_of_day),
                                    74.,
                                    &mut light,
                                    Some(&mut weather),
                                    &mut actions,
                                );
                            })
                    });
                    if light {
                        launch = Some("lighting")
                    }
                    if weather {
                        launch = Some("weather")
                    }
                    self.env_actions(actions);
                }
                Panel::Weather => {
                    let water = self.settings.water_effects.clone();
                    win.env.show_weather(
                        ctx,
                        &p,
                        &mut self.settings.weather,
                        &mut self.settings.sea,
                        &mut self.settings.water_effects,
                        &self.scene.lists.water_sea,
                        &mut win.open,
                    );
                    self.env_ui.weather_clean |= std::mem::take(&mut win.env.weather_clean);
                    self.env_ui.weather_fill |= std::mem::take(&mut win.env.weather_fill);
                    self.folders.settings_changed |= water != self.settings.water_effects;
                }
            })
        });
        let cursor = format!("{:?}", output.platform_output.cursor_icon);
        let keyboard = ctx.egui_wants_keyboard_input();
        let packet = packed(&ctx, output, &mut win.digest)?;
        if name == "cameraControls" {
            win.pad = None;
        }
        if name == "cameraControls" && self.in_world() && !self.world.teleporting {
            let free = self.camera.free().is_some();
            for action in camera_output.actions.drain(..) {
                match action {
                    ControlAction::Position => launch = Some("cameraPosition"),
                    // Browser owns pointer capture and the lifetime of Object view.
                    ControlAction::ObjectView => launch = Some("objectView"),
                    ControlAction::Mouselook => launch = Some("mouselook"),
                    _ => {
                        self.control_action(action);
                        adjusted = true;
                    }
                }
            }
            if let Some(action) = lens {
                self.end_hosted_gesture();
                if action == Action::ResetCameraAngles {
                    self.reset_camera_angles();
                } else {
                    self.zoom_camera_lens(action);
                }
                adjusted = true;
            }
            win.pad = (request["held"] == true && request["focused"] != false).then_some((free, camera_output));
        }
        if preferences_changed && let Some(state) = win.preferences.as_ref() {
            adjusted = state.apply(self)?;
        }
        win.generation += 1;
        let reply = json!({"reveal":reveal,"group":group,"destination":destination,"adjusted":adjusted,"generation":win.generation,"open":win.open,"launch":launch,"tracked":tracked,"cursor":cursor,"keyboard":keyboard,"packet":packet});
        if win.open {
            self.host_panels.0.push(win)
        }
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(name: &str) -> Result<&'static str> {
        Panel::parse(name).map(Panel::identity)
    }

    #[test]
    fn browser_identity_is_explicit_or_legacy_window_scoped() {
        let key = Uuid::new_v4();
        let client = Uuid::new_v4();
        assert_eq!(browser_id(&json!({}), key), Ok(key));
        assert_eq!(browser_id(&json!({"client":client.to_string()}), key), Ok(client));
        for bad in [json!(null), json!(false), json!("bad"), json!(Uuid::nil().to_string())] {
            assert_eq!(browser_id(&json!({"client":bad}), key), Err(INVALID));
        }
    }

    #[test]
    fn rejects_platform_access_and_unknown_panels() {
        let strip = json!({"width":300,"height":32,"events":[]});
        assert!(input(&strip, identity("move").unwrap()).is_ok());
        assert!(input(&strip, "beacons").is_err());
        assert_eq!(identity("cameraControls"), Ok(ui::controls::WINDOW));
        assert_ne!(identity("cameraControls"), identity("cameraPosition"));
        assert!(identity("login").is_err());
        assert!(identity("beacons").is_ok());
        assert_eq!(identity("nativePreferences"), Ok(ui::options::WINDOW));
        let mut v = json!({"width":400,"height":550,"events":[{"t":"text","value":"x"}]});
        assert_eq!(input(&v, "beacons").expect("text").events.len(), 2);
        v["events"] = json!([{"t":"file"}]);
        assert!(input(&v, "beacons").is_err());
        v["events"] = json!([{"t":"button","x":0,"y":0,"down":true,"button":9}]);
        assert!(input(&v, "beacons").is_err());
        v["events"] = json!([]);
        v["width"] = json!(10_000);
        assert!(input(&v, "beacons").is_err());
    }
}
