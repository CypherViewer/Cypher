//! Mirror a browser pointer into the same avatar, nameplate and steering
//! paths as the desktop. Input identifies a screen position, never an object
//! or resident. Lost releases time out, including when a tab disappears.
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use uuid::Uuid;

use super::{App, MouseMode, host_controls::number, plate_click};
use crate::settings::PlateClick;

const TIMEOUT: Duration = Duration::from_millis(1700);

pub(super) struct Gesture {
    owner: Uuid,
    token: u64,
    last: Instant,
    kind: &'static str,
    plate: Option<(Uuid, PlateClick)>,
    right: bool,
    moved: bool,
    point: Option<glam::Vec3>,
    site: Option<super::host_ground::ScenePick>,
    object: Option<super::host_contacts::Hit>,
    blocked: bool,
    walk: bool,
    hold_origin: Option<[f32; 2]>,
    vertical: bool,
}

impl Gesture {
    pub(super) fn held_axis(&self) -> Option<bool> {
        (self.kind == "hold").then_some(self.vertical)
    }
}

// Bound extreme combinations of a tiny viewport and a 1080p encoder.
// Never persist this device-specific multiplier in user preferences.
pub(super) fn stream_zoom(scale: f32, height: u32, display: u32, dpi: f32) -> f32 {
    // A 360p stream can fill a 4K monitor. A 1080p stream can be
    // fitted into a landscape phone with 270 CSS pixels of height.
    // Bound the final zoom, not the ratio, to preserve the slider across
    // those displays while protecting the atlas from a one-pixel window.
    let ratio = height as f32 / display.max(1) as f32;
    (scale.clamp(0.75, 2.0) * ratio / dpi.max(0.5)).clamp(0.125, 8.0)
}

fn drag_point(op: &Value) -> Result<Option<[f32; 2]>, &'static str> {
    if op["at"].is_null() {
        return Ok(None);
    }
    if let Some([x, y]) = op["at"].as_array().map(Vec::as_slice)
        && let (Some(x), Some(y)) = (x.as_f64(), y.as_f64())
        && (0.0..=1.).contains(&x)
        && (0.0..=1.).contains(&y)
    {
        return Ok(Some([x as f32, y as f32]));
    }
    Err("invalid drag position")
}

impl App {
    pub(super) fn hosted_plate_extent(&self) -> Option<[f32; 2]> {
        let (w, h) = self.gfx.as_ref()?.renderer.size();
        let size = self.name_tags.iter().find(|tag| tag.id == self.world.agent_id)?.rect.size() * self.egui_ctx.pixels_per_point();
        Some([size.x / w.max(1) as f32, size.y / h.max(1) as f32])
    }
    pub(super) fn hosted_plate(&self, own: bool) -> Option<[f32; 2]> {
        let (w, h) = self.gfx.as_ref()?.renderer.size();
        let point = self
            .name_tags
            .iter()
            .find(|tag| (tag.id == self.world.agent_id) == own && (own || self.world.rlva_can_name(tag.id)))?
            .rect
            .center();
        let scale = self.egui_ctx.pixels_per_point();
        Some([point.x * scale / w.max(1) as f32, point.y * scale / h.max(1) as f32])
    }

    pub(super) fn hosted_holding(&self) -> Option<bool> {
        self.host_gesture.as_ref().and_then(Gesture::held_axis)
    }

    pub(super) fn end_hosted_gesture(&mut self) {
        if self.host_gesture.is_some() {
            if self.hosted_holding().is_some() {
                self.release_object_hold();
            }
            if self.host_gesture.as_ref().is_some_and(|g| g.kind == "zoom") {
                self.end_mouselook_zoom();
            }
            if matches!(self.mouse_mode, MouseMode::AvatarKeepOrbit | MouseMode::Steer | MouseMode::Orbit) {
                self.end_mouse_drag();
            }
            self.host_gesture = None;
        }
    }

    pub(super) fn expire_hosted_gesture(&mut self) {
        if self.host_gesture.as_ref().is_some_and(|g| {
            g.last.elapsed() > TIMEOUT || self.settings.rlva_enabled || self.hosted_scope() != Some(g.owner) || !self.in_world()
        }) {
            self.end_hosted_gesture();
        }
    }

    pub(super) fn hosted_pointer(
        &mut self,
        op: &Value,
        action: &str,
        pick: Option<super::click_pick::Picked>,
    ) -> Result<Option<Value>, &'static str> {
        let token = op["token"].as_u64().filter(|n| *n > 0).ok_or("invalid gesture")?;
        if action == "pointer_begin" {
            let right = match op["button"].as_u64() {
                Some(0) => false,
                Some(2) => true,
                _ => return Err("invalid button"),
            };
            let owner = self.hosted_scope().ok_or("not connected")?;
            self.end_hosted_gesture();
            if right && self.camera.mouselook() {
                self.host_gesture = Some(Gesture {
                    owner,
                    token,
                    last: Instant::now(),
                    kind: "zoom",
                    plate: None,
                    right,
                    moved: true,
                    point: None,
                    site: None,
                    object: None,
                    blocked: false,
                    walk: false,
                    hold_origin: None,
                    vertical: false,
                });
                self.camera.press_mouselook_zoom(&self.settings.camera, self.view_aspect());
                return Ok(None);
            }
            let pick = pick.ok_or("Camera unavailable.")?;
            let now = Instant::now();
            let found = if right {
                pick.depth
            } else if pick.through_ignored {
                pick.ray.and_then(|ray| {
                    self.scene
                        .drawn_action_point(&self.world, ray, pick.depth, self.settings.draw_distance)
                })
            } else {
                self.scene
                    .action_point(&self.world, pick.ray, pick.depth, false, self.settings.draw_distance)
            };
            let saved = self.scene.rigged_clicks;
            self.scene.rigged_clicks = if right {
                crate::scene::drawn::RiggedClicks::ALL
            } else if op["ctrl"] == true || op["shift"] == true {
                crate::scene::drawn::RiggedClicks::MODIFIER_CLICK
            } else {
                self.settings.rigged_clicks()
            };
            let what = if right {
                crate::scene::drawn::Gesture::Menu
            } else {
                crate::scene::drawn::Gesture::Touch
            };
            let shown = self.designate(what, &pick, found, None);
            let point = shown.map(|d| d.hit.point).or(found).or_else(|| pick.visible_point()).or(pick.depth);
            let idx = shown.map(|d| d.idx).or_else(|| {
                let p = point?;
                if !right && let Some(ray) = pick.ray {
                    return self.scene.left_interaction_at_ray(&self.world, p, ray, false);
                }
                self.scene.interaction_at(&self.world, p, now, false)
            });
            let object = idx.zip(point).and_then(|(idx, p)| self.hosted_hit(idx, p, shown, pick.ray, right));
            let body = pick.ray.filter(|_| shown.is_none_or(|d| !d.blend)).and_then(|ray| {
                self.scene
                    .own_avatar_surface(&self.world, &pick.drawn, ray, point.filter(|p| Some(*p) != pick.depth))
            });
            self.scene.rigged_clicks = saved;
            let me = self.world.agent_id;
            let tag = pick.tag.filter(|(id, _)| self.world.objects.index_of_uuid(id).is_some());
            let resident = if right && tag.is_none() {
                idx.and_then(|i| self.world.objects.get(i))
                    .filter(|o| o.is_avatar())
                    .map(|o| o.full_id)
            } else {
                None
            };
            let own = if !right && !self.camera.mouselook() && !self.build.open && self.camera.free().is_none() {
                tag.filter(|(id, _)| *id == me).map(|(_, p)| p).or(body)
            } else {
                None
            };
            let plate = tag.map(|(id, _)| id).or(resident).and_then(|id| {
                let choice = if right {
                    PlateClick::Menu
                } else if self.classic_name_tags() {
                    PlateClick::Nothing
                } else {
                    plate_click::plate_click_choice(&self.settings, [false, op["ctrl"] == true, op["shift"] == true])
                };
                (plate_click::plate_click_acts(choice, Some(id), me, |id| self.world.rlva_can_name(id))
                    && (id == me || self.world.rlva_can_name(id)))
                .then_some((id, choice))
            });
            let counted = !right
                && op["ctrl"] != true
                && op["shift"] != true
                && !self.settings.rlva_enabled
                && self.plate_combo_at(tag.map(|(id, _)| id));
            let kind = if plate.is_some() || counted || tag.is_some_and(|(id, _)| id == me) {
                "plate"
            } else if own.is_some() {
                "body"
            } else {
                "world"
            };
            let menu_id = plate.filter(|(_, choice)| *choice == PlateClick::Menu).map(|(id, _)| id);
            let site = if menu_id.is_some() || (kind == "world" && idx.is_none()) {
                self.scene_pick(op, &pick, menu_id)
            } else {
                None
            };
            self.host_gesture = Some(Gesture {
                owner,
                token,
                last: Instant::now(),
                kind,
                plate,
                right,
                moved: false,
                point,
                site,
                object,
                blocked: idx.is_some(),
                walk: false,
                // A touch-screen long press opens the menu. Older clients
                // and modifier gestures cannot accidentally start a hold.
                hold_origin: if op["hold"] == true
                    && !right
                    && op["ctrl"] != true
                    && op["shift"] != true
                    && kind == "world"
                    && tag.is_none()
                    && object.is_some()
                    && !self.camera.mouselook()
                {
                    Some([number(op, "x", 0., 1.)?, number(op, "y", 0., 1.)?])
                } else {
                    None
                },
                vertical: false,
            });
            if let (Some(p), Some(ray)) = (own, pick.ray) {
                self.press_own_avatar(p, ray);
            }
            let world_walk = self.settings.world_mouse_walk
                && !self.build.open
                && op["ctrl"] != true
                && op["shift"] != true
                && tag.is_none()
                && pick
                    .depth
                    .is_none_or(|p| self.scene.interaction_at(&self.world, p, Instant::now(), false).is_none());
            let walk = own.is_some() || (right && self.right_drag_steers()) || world_walk;
            if let Some(g) = &mut self.host_gesture {
                g.walk = walk;
            }
            return Ok(Some(json!({"token":token,"start":true,"walk":walk})));
        }
        let mut absolute = None;
        if matches!(action, "pointer_keep" | "pointer_move") {
            // Validate the movement sample before doing anything on a prim.
            if action == "pointer_move" {
                number(op, "x", -8192., 8192.)?;
                number(op, "y", -8192., 8192.)?;
                number(op, "width", 1., 16384.)?;
                absolute = drag_point(op)?;
            }
            let start = self
                .host_gesture
                .as_mut()
                .filter(|g| g.token == token && !g.moved && !g.right)
                .and_then(|g| g.hold_origin.take().zip(g.object));
            if let Some((at, h)) = start
                && self.start_hosted_hold(h, at)
                && let Some(g) = self.host_gesture.as_mut()
            {
                g.moved = true;
                g.walk = false;
                g.kind = "hold";
            }
        }
        let Some(g) = self.host_gesture.as_mut().filter(|g| g.token == token) else {
            // A late release after a lost connection may never click a
            // different target or end a different tab's newer gesture.
            return Ok(None);
        };
        g.last = Instant::now();
        if action == "pointer_end" {
            let click = op["click"] == true && !g.moved;
            let kind = g.kind;
            let plate = if click { g.plate } else { None };
            let point = g.point;
            let site = g.site.take();
            let object = g.object.take();
            let blocked = g.blocked;
            if click && !g.right && self.settings.dof.enabled && self.settings.dof.focus == crate::dof::FocusMode::Click && point.is_some()
            {
                self.dof_focus.point = point;
            }
            self.end_hosted_gesture();
            let plate = plate.filter(|(id, _)| *id == self.world.agent_id || self.world.rlva_can_name(*id));
            let id = plate.map(|(id, _)| id);
            let site = site
                .filter(|_| click && (kind == "world" || id.is_some()))
                .map(|p| self.remember_scene_pick(p));
            let body = object.filter(|_| click && kind == "world").map(|h| self.describe_hosted_hit(h));
            let seated = self.world.agent.is_sitting();
            let allowed = |flag| {
                self.world
                    .rlva_allows_command(&aurora_net::NetCommand::OneShotControl(flag), Uuid::nil())
            };
            let posture = id.filter(|id| *id == self.world.agent_id).and_then(|_| {
                if seated {
                    allowed(aurora_net::control::STAND_UP).then_some("stand")
                } else {
                    allowed(aurora_net::control::SIT_ON_GROUND).then_some("sit")
                }
            });
            let travel = plate
                .filter(|(_, action)| *action == PlateClick::Menu)
                .and_then(|(id, _)| self.resident_travel_pick(id));
            let friend = id.is_some_and(|id| self.world.social.is_friend(&id));
            let muted = id.is_some_and(|id| self.world.is_avatar_blocked(&id));
            let name = id.and_then(|id| self.world.person_name_in(crate::world::names::NameScope::Roster, &id));
            return Ok(Some(json!({"token":token,"kind":kind,"click":click,
                "point":point.map(|p|p.to_array()),"body":body,"blocked":blocked,
                "action":plate.map(|(_,action)|action),"id":id,"name":name,"self":id==Some(self.world.agent_id),
                "posture":posture,"site":site,"travel":travel,"friend":friend,"muted":muted})));
        }
        if action == "pointer_chord" && g.walk && op["active"] == true {
            g.moved = true;
            if self.mouse_mode == MouseMode::AvatarKeepOrbit {
                self.camera.fold_orbit(&mut self.world.agent);
            }
            if self.mouse_mode != MouseMode::Steer {
                if !self.settings.camera.click_avatar_keeps_camera {
                    self.camera
                        .set_focus_on_avatar(true, true, true, &mut self.world.agent, &self.settings.camera);
                }
                self.begin_mouse_steer();
            }
            return Ok(None);
        }
        if action == "pointer_move" {
            let dx = number(op, "x", -8192., 8192.)?;
            let dy = number(op, "y", -8192., 8192.)?;
            let width = number(op, "width", 1., 16384.)?;
            if g.kind == "hold" {
                if let Some(gfx) = &self.gfx {
                    let (w, h) = gfx.renderer.size();
                    let factor = w as f32 / width;
                    let [x, y] = match absolute {
                        Some([x, y]) => [x * w.saturating_sub(1) as f32, y * h.saturating_sub(1) as f32],
                        None => [self.cursor_pos.0 + dx * factor, self.cursor_pos.1 + dy * factor],
                    };
                    self.cursor_pos = (x.clamp(0., w.saturating_sub(1) as f32), y.clamp(0., h.saturating_sub(1) as f32));
                    g.vertical = op["ctrl"] == true && op["shift"] != true;
                }
                return Ok(None);
            }
            let s = self.settings.mouse_sensitivity;
            let start_right = g.right && !g.moved;
            g.moved = true;
            if start_right && self.right_drag_steers() {
                let settings = &self.settings.camera;
                if !settings.click_avatar_keeps_camera {
                    self.camera.set_focus_on_avatar(true, true, true, &mut self.world.agent, settings);
                }
                self.begin_mouse_steer();
            }
            match self.mouse_mode {
                MouseMode::AvatarKeepOrbit => self.camera.avatar_keep_orbit_drag(dx, dy, width, s, &mut self.world.agent),
                MouseMode::Steer => self
                    .camera
                    .drag(crate::camera::ToolMode::Zoom, dx, dy, width, s, &mut self.world.agent),
                _ => self.camera.orbit_drag(dx, dy, s, &mut self.world.agent),
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stream_ui_is_sized_in_viewing_points() {
        for h in [360, 540, 720, 1080] {
            for desired in [0.75, 1., 1.25, 2.] {
                for display in [270, 360, 720, 1080, 1440, 2160] {
                    let zoom = stream_zoom(desired, h, display, 1.);
                    assert!((zoom * display as f32 / h as f32 - desired).abs() < 0.001);
                }
            }
        }
        assert_eq!(stream_zoom(1., 1080, 540, 2.), 1.);
        assert!(stream_zoom(2., 1080, 0, 0.).is_finite());
    }

    #[test]
    fn validate_drag_before_grabbing() {
        assert_eq!(drag_point(&json!({})), Ok(None));
        assert_eq!(drag_point(&json!({"at":[0.5,1]})), Ok(Some([0.5, 1.])));
        for at in [json!(""), json!([0]), json!([0, 1, 2]), json!([-0.1, 1]), json!([0, 1.01])] {
            assert!(drag_point(&json!({"at":at})).is_err());
        }
    }
}
