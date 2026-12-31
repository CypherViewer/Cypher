//! Dispatch authenticated, session-bound browser input to the desktop's
//! camera and radar. No arbitrary network commands or settings pass through.
use super::App;
use crate::camera::{DRAG_RATE, ToolMode};
use glam::Vec3;
use serde_json::{Value, json};

type Reply = Result<Value, &'static str>;

pub(super) fn number(args: &Value, key: &str, min: f32, max: f32) -> Result<f32, &'static str> {
    args[key]
        .as_f64()
        .map(|v| v as f32)
        .filter(|v| (min..=max).contains(v))
        .ok_or("invalid camera input")
}

impl App {
    pub(super) fn hosted_people(&self) -> Reply {
        let w = &self.world;
        let here = w.main_region.ok_or("not in a region")?;
        let position = w.agent.position;
        // Use the same aliases and privacy filtering as the native radar
        // and friends list. The cached label stays available on a cache miss.
        let names = |scope, id: &uuid::Uuid| {
            w.social.avatar_names.get_in(scope, id).map(|n| {
                json!({
                    "username":n.username, "display_name":n.display_name,
                    "legacy_first":n.legacy_first, "legacy_last":n.legacy_last, "is_default":n.is_default
                })
            })
        };
        let nearby: Vec<_> = crate::world::radar::sightings(w)
            .into_iter()
            .filter(|a| a.region == here && a.position.is_finite())
            .take(512)
            .map(|a| {
                json!({"id":a.id.to_string(),"names":names(crate::world::names::NameScope::World, &a.id),"name":w.person_name(&a.id).unwrap_or_default(),
            "position":a.position.to_array(),"distance":a.altitude_known.then(||position.distance(a.position)),
            "altitude_known":a.altitude_known,"typing":a.typing,"sitting":a.sitting,"loaded":a.loaded})
            })
            .collect();
        let friends: Vec<_> = w
            .social
            .friends
            .iter()
            .take(5000)
            .map(|f| {
                let name = w.person_name_in(crate::world::names::NameScope::Roster, &f.id).unwrap_or_default();
                json!({"id":f.id.to_string(),"names":names(crate::world::names::NameScope::Roster, &f.id),"name":name,"online":f.online})
            })
            .collect();
        Ok(
            json!({"friends":friends,"nearby":nearby,"position":position.to_array(),"region":w.region_name(),"grid":[here>>40,(here&0xffff_ffff)>>8]}),
        )
    }

    fn hosted_focus(&mut self, hit: super::click_pick::Picked) {
        let Some(ray) = hit.ray else { return };
        let now = std::time::Instant::now();
        // Alt must follow the actually posed face. Terrain never binds to
        // the bounding box of an invisible object surrounding that pixel.
        let (point, idx) = if let Some((id, point)) = hit.tag {
            (point, self.world.objects.index_of_uuid(&id))
        } else if let Some(face) = hit.drawn.blend.or(hit.drawn.opaque) {
            (face.point, self.scene.record_object(face.record).map(|(i, _)| i))
        } else if let Some(point) = hit.depth {
            (point, None)
        } else {
            return;
        };
        let object = idx.and_then(|i| crate::camera::pick_focus_object(&self.world, i, now));
        let (settings, joint) = self.own_follow_joint();
        self.camera
            .alt_focus_posed(point, object, ray, joint, &mut self.world.agent, &settings);
    }

    // Share only the semantic cursor. Never send an object identifier,
    // asset or sale data, and never use a hover to authorize a click.
    fn hosted_cursor(&self) -> Option<&'static str> {
        use crate::interaction::Action;
        self.host_hover?;
        if self.settings.rlva_enabled
            || self.world.teleporting
            || !self.in_world()
            || self.camera.mouselook()
            || self.host_gesture.is_some()
            || self.build.open
        {
            return None;
        }
        if self.plate_cursor() || self.beacon_hover() {
            return Some("touch");
        }
        let (idx, point) = self.look_hover?;
        let ray = self.gfx.as_ref()?.renderer.cursor_ray(self.cursor_pos.0, self.cursor_pos.1);
        match self.hover_cursor_action(idx?, Some(point), ray)? {
            Action::Touch => Some("touch"),
            Action::Grab => Some("grab"),
            Action::Sit => Some("sit"),
            Action::Zoom => Some("zoom"),
            Action::Buy => Some("buy"),
            Action::Pay => Some("pay"),
            Action::Open => Some("open"),
            Action::Play if self.media.parcel_status_playing() => Some("pause"),
            Action::Play => Some("play"),
            Action::OpenMedia => Some("media"),
            Action::Disabled => None,
        }
    }

    pub(super) fn hosted_camera(&mut self, args: &Value) -> Reply {
        let ops = args["input"]
            .as_array()
            .filter(|a| !a.is_empty() && a.len() <= 32)
            .ok_or("missing camera input")?;
        // Value::Null is private to Hosted::turn, which keeps the caller
        // attached until the native depth/face requests complete.
        let Some(mut picks) = self.camera_picks(ops)? else {
            return Ok(Value::Null);
        };
        let mut pointers = Vec::new();
        for op in ops {
            let action = op["action"].as_str().ok_or("invalid camera action")?;
            let x = |limit: f32| number(op, "x", -limit, limit);
            let y = |limit: f32| number(op, "y", -limit, limit);
            if matches!(action, "reset" | "restore" | "above" | "preset" | "begin" | "mouselook") {
                self.end_hosted_gesture();
            }
            match action {
                "pointer_begin" | "pointer_move" | "pointer_chord" | "pointer_keep" | "pointer_end" => {
                    if let Some(reply) =
                        self.hosted_pointer(op, action, if action == "pointer_begin" { picks.pop_front() } else { None })?
                    {
                        pointers.push(reply);
                    }
                }
                "state" => {}
                "focus_site" | "zoom_site" => self.focus_scene_pick(&op["target"], action == "zoom_site")?,
                "focus_selection" | "zoom_selection" => self.focus_hosted_selection(&op["target"], action == "zoom_selection")?,
                // Only a position in the visible frame enters the native
                // gaze system. No browser drag is an OS input event.
                "hover" if op["away"] == true => {
                    self.host_hover = None;
                    self.look_hover = None;
                    self.plate_hover = None;
                    self.cursor_pos = (-1., -1.);
                }
                "hover" if !self.camera.mouselook() && self.host_gesture.is_none() => {
                    let (width, height) = self.gfx.as_ref().ok_or("camera unavailable")?.renderer.size();
                    let x = number(op, "x", 0., 1.)?;
                    let y = number(op, "y", 0., 1.)?;
                    if self.host_hover != Some([x, y]) {
                        self.look_hover = None;
                        self.plate_hover = None;
                    }
                    self.host_hover = Some([x, y]);
                    self.cursor_pos = (x * width.saturating_sub(1) as f32, y * height.saturating_sub(1) as f32);
                }
                "hover" => {}
                "roll" => self.camera.roll = number(op, "angle", -1000., 1000.)?,
                "mouselook" => {
                    if op["active"].as_bool() != Some(self.camera.mouselook()) {
                        self.camera.toggle_mouselook(&mut self.world.agent, &self.settings.camera);
                    }
                }
                "look" if self.camera.mouselook() => {
                    self.camera
                        .look(x(8192.)?, y(8192.)?, number(op, "sensitivity", 0.01, 20.)?, &mut self.world.agent);
                }
                // A final coalesced mouse sample can arrive after Escape.
                "look" => {}
                "keys" => {
                    // A batch contains only finite, elapsed key time. Losing a
                    // browser or a key-up cannot leave a camera action held.
                    let rate = serde_json::from_value::<[f32; 12]>(op["rates"].clone()).map_err(|_| "invalid camera keys")?;
                    if !rate.iter().all(|v| (0.0..=1.0).contains(v)) {
                        return Err("invalid camera rate");
                    }
                    let keys = crate::camera::CameraKeys {
                        orbit_right: rate[0],
                        orbit_left: rate[1],
                        orbit_up: rate[2],
                        orbit_down: rate[3],
                        zoom_in: rate[4],
                        zoom_out: rate[5],
                        pan_left: rate[6],
                        pan_right: rate[7],
                        pan_up: rate[8],
                        pan_down: rate[9],
                        roll_left: rate[10],
                        roll_right: rate[11],
                    };
                    self.camera.apply_keys(
                        keys,
                        true,
                        &mut self.world.agent,
                        &self.settings.camera,
                        number(op, "dt", 0.001, 0.25)?,
                    );
                }
                "focus" => self.hosted_focus(picks.pop_front().ok_or("Focus unavailable.")?),
                "begin" => self.camera.begin_drag(false),
                "end" => self.camera.end_drag(),
                "drag" => {
                    let mode = ToolMode::from_mods(op["ctrl"] == true, op["shift"] == true);
                    self.camera.drag(
                        mode,
                        x(8192.)?,
                        y(8192.)?,
                        number(op, "width", 1., 16384.)?,
                        number(op, "sensitivity", 0.01, 20.)?,
                        &mut self.world.agent,
                    );
                }
                "orbit" => self
                    .camera
                    .orbit_drag(x(12.)? / DRAG_RATE, y(12.)? / DRAG_RATE, 1., &mut self.world.agent),
                "pan" => {
                    let (right, up) = self
                        .gfx
                        .as_ref()
                        .map(|g| {
                            let (_, r, u) = g.renderer.particle_view();
                            (r, u)
                        })
                        .ok_or("camera unavailable")?;
                    self.camera
                        .pan_edit(right * x(50.)? + up * y(50.)?, &mut self.world.agent, &self.settings.camera);
                }
                "wheel" => {
                    let clicks = number(op, "clicks", -20., 20.)?;
                    if self.camera.scroll_mouselook_zoom(clicks, self.view_aspect()) {
                        continue;
                    }
                    if self.camera.scroll(
                        clicks,
                        op["ctrl"] == true,
                        op["shift"] == true,
                        &mut self.world.agent,
                        &mut self.settings.camera,
                    ) && !self.demo
                    {
                        self.settings.save();
                    }
                }
                "distance" => {
                    let d = number(op, "distance", 0.1, 512.)?;
                    let f = (self.camera.position - self.camera.target).normalize_or(Vec3::X);
                    self.camera.set_view(
                        self.camera.target + f * d,
                        self.camera.target,
                        &mut self.world.agent,
                        &self.settings.camera,
                    );
                }
                "reset" => self.camera.handle_reset_view(&mut self.world.agent, &self.settings.camera),
                "preset" => self.camera.show_preset(&mut self.world.agent, &self.settings.camera),
                "restore" | "above" => {
                    let yaw = number(op, "yaw", -10000., 10000.)?;
                    let pitch = number(op, "pitch", -std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2)?;
                    let d = number(op, "distance", 0.1, 512.)?;
                    let f = Vec3::new(yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), -pitch.sin());
                    let right = Vec3::new(yaw.cos(), -yaw.sin(), 0.);
                    let target = if let Some(offset) = op.get("offset") {
                        // Keep a saved focus relative to the avatar after an Alt pick,
                        // including depth, which screen-space pan cannot represent.
                        let delta = serde_json::from_value::<[f32; 3]>(offset.clone()).map_err(|_| "invalid focus offset")?;
                        if !delta.iter().all(|v| v.abs() <= 4096.) {
                            return Err("invalid focus offset");
                        }
                        let roll = number(op, "roll", -1000., 1000.)?;
                        if self.camera.mouselook() {
                            self.camera.toggle_mouselook(&mut self.world.agent, &self.settings.camera);
                        }
                        self.camera.roll = roll;
                        self.world.agent.position + Vec3::from_array(delta)
                    } else {
                        self.world.agent.position + Vec3::Z + right * x(128.)? + right.cross(f) * y(128.)?
                    };
                    self.camera
                        .set_view(target - f * d, target, &mut self.world.agent, &self.settings.camera);
                }
                _ => return Err("unsupported camera action"),
            }
        }
        let direction = self.camera.target - self.camera.position;
        let pose = json!({"offset": (self.camera.target-self.world.agent.position).to_array(),
            "yaw": direction.x.atan2(direction.y), "pitch": (-direction.z).atan2(direction.x.hypot(direction.y)),
            "distance": direction.length(), "roll": self.camera.roll});
        Ok(
            json!({"pose":pose,"roll":self.camera.roll,"distance":direction.length(),"preset":self.settings.camera.preset,
            "pointers":pointers,"plateExtent":self.demo.then(||self.hosted_plate_extent()).flatten(),"plate":self.demo.then(||self.hosted_plate(true)).flatten(),
            "otherPlate":self.demo.then(||self.hosted_plate(false)).flatten(),
            "movement":self.demo.then(||json!({"always":self.always_run,"temporary":self.host_running,"running":self.running()})),
            "hoveredPlate":self.demo.then(|| self.plate_hover == Some(self.world.agent_id)),
            "cursorAt":self.host_hover,"worldCursor":self.hosted_cursor(),"holding":self.hosted_holding().is_some(),
            "focused":!self.camera.focus_on_avatar(),"mouselook":self.camera.mouselook()}),
        )
    }
}
