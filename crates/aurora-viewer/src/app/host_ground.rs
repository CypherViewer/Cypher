//! Ground clicks use the same walk, run, sit and point teleport paths as
//! app/double_click. Never take world coordinates or a region from the page.
use super::App;
use crate::{
    autopilot,
    world::{rlva::DoubleClickRlva, terrain::Heightmap},
};
use aurora_net::{NetCommand, NetEvent};
use glam::Vec3;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use uuid::Uuid;

const GROUND: &str = "Choose visible, loaded terrain in the current region.";
const STALE: &str = "The destination changed. Select it again.";
const WAIT: Duration = Duration::from_secs(45);
type Reply = Result<Value, &'static str>;

struct Target {
    key: Uuid,
    region: u64,
    owner: Uuid,
    point: Vec3,
    at: Instant,
}

/// Keep the press ray and native terrain or avatar point. Menu actions
/// can arrive many frames later, after the camera or follower has moved.
pub(super) struct ScenePick {
    key: Uuid,
    session: Uuid,
    region: u64,
    at: Instant,
    ray: (Vec3, Vec3),
    cursor: (f32, f32),
    point: Vec3,
    avatar: Option<Uuid>,
}

struct ResidentPick {
    token: Uuid,
    session: Uuid,
    region: u64,
    resident: Uuid,
    recovery: bool,
    picked: Instant,
}

struct Follow {
    token: Uuid,
    session: Uuid,
    resident: Uuid,
    seen: Instant,
}

struct Receipt {
    key: Uuid,
    region: u64,
    owner: Uuid,
    sent: Instant,
    arriving: bool,
    confirmed: Option<bool>,
}

#[derive(Default)]
pub(super) struct State {
    pilot: Option<Instant>,
    moving: bool,
    target: Option<Target>,
    receipt: Option<Receipt>,
    sites: std::collections::VecDeque<ScenePick>,
    people: std::collections::VecDeque<ResidentPick>,
    follow: Option<Follow>,
}

impl State {
    pub(super) fn observe(&mut self, event: &NetEvent) {
        match event {
            NetEvent::LoggedIn(_) | NetEvent::LoggedOut | NetEvent::Disconnected { .. } | NetEvent::LoginCanceled => {
                *self = Self::default();
                return;
            }
            NetEvent::TeleportFinished { .. } | NetEvent::TeleportLocal { .. } => {
                self.target = None;
                self.sites.clear();
                self.people.clear();
            }
            _ => (),
        }
        let Some(r) = self.receipt.as_mut().filter(|r| r.confirmed.is_none() && r.sent.elapsed() < WAIT) else {
            return;
        };
        match event {
            NetEvent::TeleportLocal { .. } => r.arriving = true,
            NetEvent::TeleportFinished { handle, .. } if *handle == r.region => r.arriving = true,
            NetEvent::AgentMovementComplete { handle, .. } if r.arriving && *handle == r.region => r.confirmed = Some(true),
            NetEvent::TeleportFailed { .. } => r.confirmed = Some(false),
            _ => (),
        }
    }
}

fn point_args(input: &Value) -> Result<(f32, f32), &'static str> {
    let read = |v: &Value| v.as_f64().filter(|x| (0.0..=1.0).contains(x)).map(|v| v as f32).ok_or(GROUND);
    Ok((read(&input["x"])?, read(&input["y"])?))
}

fn loaded(map: &Heightmap, p: Vec3) -> bool {
    if !p.is_finite() || p.x < 0.0 || p.y < 0.0 || p.x >= map.size_x as f32 || p.y >= map.size_y as f32 {
        return false;
    }
    let x = p.x as u32;
    let y = p.y as u32;
    [x, (x + 1).min(map.size_x - 1)].into_iter().all(|u| {
        [y, (y + 1).min(map.size_y - 1)]
            .into_iter()
            .all(|v| map.received_height(u, v).is_some_and(f32::is_finite))
    }) && (map.sample(p.x, p.y) - p.z).abs() <= 0.25
}

impl App {
    /// Keyboard input from the remote worker lives outside App::input.
    /// Stop only the exact pilot this page started, never a later Follow.
    pub(super) fn hosted_ground_tick(&mut self, moving: bool) {
        self.host_ground.moving = moving;
        if let Some(active) = &self.host_ground.follow {
            if self.hosted_scope() != Some(active.session) || self.world.following_avatar != Some(active.resident) {
                self.host_ground.follow = None;
            } else if moving
                || self.settings.rlva_enabled
                || self.world.is_avatar_blocked(&active.resident)
                || active.seen.elapsed() > Duration::from_secs(12)
            {
                self.host_ground.follow = None;
                self.stop_autopilot(true);
            }
        }
        let Some(start) = self.host_ground.pilot else { return };
        if self.autopilot.as_ref().is_none_or(|pilot| pilot.started != start) {
            self.host_ground.pilot = None;
        } else if moving || self.settings.rlva_enabled || self.world.teleporting || !self.in_world() {
            self.host_ground.pilot = None;
            self.stop_autopilot(true);
        }
    }

    pub(super) fn scene_pick(&self, op: &Value, pick: &super::click_pick::Picked, avatar: Option<Uuid>) -> Option<ScenePick> {
        let (w, h) = self.gfx.as_ref()?.renderer.size();
        let (u, v) = point_args(op).ok()?;
        let cursor = (u * w.saturating_sub(1) as f32, v * h.saturating_sub(1) as f32);
        let point = if let Some(id) = avatar {
            let idx = self.world.objects.index_of_uuid(&id)?;
            let (_, object) =
                crate::camera::pick_focus_object(&self.world, idx, Instant::now()).filter(|(who, o)| *who == id && o.avatar)?;
            // The native camera follows a moving resident at the same
            // offset, even if they step away before the menu opens.
            pick.tag.filter(|(who, _)| *who == id).map(|(_, p)| p).or(pick.depth)? - object.position
        } else {
            if pick.tag.is_some()
                || pick.through_ignored
                || self.scene.hud_menu_pick(&self.world, cursor, self.build.open).is_some()
                || self.scene.hud_edit_pick(&self.world, cursor).is_some()
            {
                return None;
            }
            let depth = pick.depth?;
            if !loaded(&self.world.main()?.heightmap, depth) {
                return None;
            }
            depth
        };
        if !point.is_finite() {
            return None;
        }
        Some(ScenePick {
            key: Uuid::new_v4(),
            session: self.hosted_scope()?,
            region: self.world.main_region?,
            at: Instant::now(),
            ray: pick.ray?,
            cursor,
            point,
            avatar,
        })
    }

    pub(super) fn remember_scene_pick(&mut self, pick: ScenePick) -> Uuid {
        let key = pick.key;
        let sites = &mut self.host_ground.sites;
        sites.retain(|p| p.at.elapsed() < Duration::from_secs(30));
        if sites.len() >= 24 {
            sites.pop_front();
        }
        sites.push_back(pick);
        key
    }

    fn saved_scene_pick(&self, key: &Value) -> Result<&ScenePick, &'static str> {
        let key = key.as_str().and_then(|s| Uuid::parse_str(s).ok()).ok_or(STALE)?;
        self.host_ground
            .sites
            .iter()
            .find(|p| {
                p.key == key
                    && p.at.elapsed() < Duration::from_secs(30)
                    && self.hosted_scope() == Some(p.session)
                    && self.world.main_region == Some(p.region)
                    && self.in_world()
                    && !self.world.teleporting
                    && !self.settings.rlva_enabled
            })
            .ok_or(STALE)
    }

    pub(super) fn picked_terrain(&self, key: &Value) -> Result<(Vec3, (f32, f32)), &'static str> {
        let p = self.saved_scene_pick(key)?;
        if p.avatar.is_some() {
            return Err(STALE);
        }
        let point = self.validate_terrain(p.ray, p.point)?;
        Ok((point, p.cursor))
    }

    pub(super) fn focus_scene_pick(&mut self, key: &Value, zoom: bool) -> Result<(), &'static str> {
        let p = self.saved_scene_pick(key)?;
        let ray = p.ray;
        let (point, object) = if let Some(id) = p.avatar {
            if id != self.world.agent_id && (!self.world.rlva_can_name(id) || self.world.is_avatar_blocked(&id)) {
                return Err(STALE);
            }
            let idx = self.world.objects.index_of_uuid(&id).ok_or(STALE)?;
            let avatar = crate::camera::pick_focus_object(&self.world, idx, Instant::now())
                .filter(|(who, o)| *who == id && o.avatar)
                .ok_or(STALE)?;
            if zoom {
                self.on_ctx_action(crate::ui::context::CtxAction::ZoomAvatar(id));
                return Ok(());
            }
            (avatar.1.position + p.point, Some(avatar))
        } else {
            (self.validate_terrain(ray, p.point)?, None)
        };
        if zoom {
            self.camera.zoom_to(point, object, &mut self.world.agent, &self.settings.camera);
        } else {
            let (settings, joint) = self.own_follow_joint();
            self.camera
                .alt_focus_posed(point, object, ray, joint, &mut self.world.agent, &settings);
        }
        Ok(())
    }

    fn hosted_ground_point(&mut self, input: &Value) -> Result<Vec3, &'static str> {
        if let Some(key) = input.get("site") {
            return self.picked_terrain(key).map(|(p, _)| p);
        }
        let (u, v) = point_args(input)?;
        let (w, h) = self.gfx.as_ref().ok_or(GROUND)?.renderer.size();
        let cursor = (u * w.saturating_sub(1) as f32, v * h.saturating_sub(1) as f32);
        if self.scene.hud_menu_pick(&self.world, cursor, self.build.open).is_some() {
            return Err(GROUND);
        }
        let old = self.cursor_pos;
        self.cursor_pos = cursor;
        let pick = self.click_pick();
        self.cursor_pos = old;
        let pick = pick.ok_or(GROUND)?;
        let ray = pick.ray.ok_or(GROUND)?;
        // The synchronous host path supplies a depth sample, with no queued
        // drawn-face pass. Check the scene ray too so an occluding object
        // or a missing terrain patch can never become a travel destination.
        let depth = pick.depth.filter(|p| p.is_finite()).ok_or(GROUND)?;
        if pick.tag.is_some() {
            return Err(GROUND);
        }
        self.validate_terrain(ray, depth)
    }

    fn validate_terrain(&self, ray: (Vec3, Vec3), depth: Vec3) -> Result<Vec3, &'static str> {
        let (point, None) = self
            .scene
            .creation_surface(&self.world, ray, self.settings.draw_distance, &mut Vec::new())
            .ok_or(GROUND)?
        else {
            return Err(GROUND);
        };
        if depth.distance(point) > 0.25
            || !loaded(&self.world.main().ok_or(GROUND)?.heightmap, point)
            || self.scene.left_interaction_at_ray(&self.world, point, ray, true).is_some()
        {
            return Err(GROUND);
        }
        let (x, y) = self.world.main_origin().ok_or(GROUND)?;
        let global = glam::DVec3::new(x as f64, y as f64, 0.0) + point.as_dvec3();
        if !matches!(self.world.rlva_double_click(Some(global)), DoubleClickRlva::Go) {
            return Err(GROUND);
        }
        Ok(point)
    }

    // app/context_menu.rs gates Go To Avatar and Follow on a loaded
    // avatar and an unlocked agent. A directory ID or old profile cannot
    // stand in for a hit on a resident visible to this viewer.
    fn can_approach(&self, id: Uuid) -> bool {
        !self.settings.rlva_enabled
            && !self.world.teleporting
            && self.in_world()
            && !self.world.is_avatar_blocked(&id)
            && self.world.rlva_can_name(id)
            && !self.native_anchor.blocks_walk(self.world.agent.seated, self.world.agent.ground_sit)
            && autopilot::avatar_position(&self.world, id).is_some()
    }

    pub(super) fn resident_travel_pick(&mut self, id: Uuid) -> Option<Value> {
        if !self.can_approach(id) {
            return None;
        }
        let token = Uuid::new_v4();
        let pick = ResidentPick {
            token,
            session: self.hosted_scope()?,
            region: self.world.main_region?,
            resident: id,
            recovery: self.settings.follow.teleport_if_stuck,
            picked: Instant::now(),
        };
        let people = &mut self.host_ground.people;
        people.retain(|p| p.picked.elapsed() < Duration::from_secs(30));
        if people.len() >= 16 {
            people.pop_front();
        }
        people.push_back(pick);
        Some(json!({"target":token,"recovery":self.settings.follow.teleport_if_stuck}))
    }

    pub(super) fn renew_host_follow(&mut self, key: &Value) -> bool {
        let token = key.as_str().and_then(|s| Uuid::parse_str(s).ok());
        let Some(f) = self.host_ground.follow.as_ref() else { return false };
        if token != Some(f.token)
            || self.hosted_scope() != Some(f.session)
            || self.world.following_avatar != Some(f.resident)
            || self.settings.rlva_enabled
            || self.world.is_avatar_blocked(&f.resident)
            || f.seen.elapsed() > Duration::from_secs(12)
        {
            return false;
        }
        if let Some(f) = self.host_ground.follow.as_mut() {
            f.seen = Instant::now();
        }
        true
    }

    fn hosted_travel(&mut self, action: &str, args: &Value) -> Reply {
        if action == "end_follow" {
            if self.renew_host_follow(&args["target"]) {
                self.host_ground.follow = None;
                self.stop_autopilot(true);
            }
            return Ok(json!({"active":false}));
        }
        if self.host_ground.moving || args["enabled"] != true || (!self.demo && !self.world.movement_complete) {
            return Err("Stop moving and confirm the action.");
        }
        let token = args["target"].as_str().and_then(|s| Uuid::parse_str(s).ok()).ok_or(STALE)?;
        let picks = &mut self.host_ground.people;
        let index = picks.iter().position(|p| p.token == token).ok_or(STALE)?;
        let p = picks.remove(index).ok_or(STALE)?;
        let follow = action == "follow";
        if self.hosted_scope() != Some(p.session)
            || self.world.main_region != Some(p.region)
            || p.picked.elapsed() >= Duration::from_secs(30)
            || !self.can_approach(p.resident)
            || (follow && (self.settings.follow.teleport_if_stuck != p.recovery || args["input"]["recovery"] != p.recovery))
        {
            return Err(STALE);
        }
        let start = Instant::now();
        self.travel_to_avatar(p.resident, follow);
        let ap = self
            .autopilot
            .as_ref()
            .filter(|ap| ap.started >= start && ap.subject == Some(p.resident))
            .ok_or(STALE)?;
        self.host_ground.pilot = (!follow).then_some(ap.started);
        self.host_ground.follow = None;
        if !follow {
            return Ok(json!({"active":true}));
        }
        // Closing the desktop Follow floater stops following. A remote
        // browser can also disappear without delivering its close event.
        let key = Uuid::new_v4();
        self.host_ground.follow = Some(Follow {
            token: key,
            session: p.session,
            resident: p.resident,
            seen: Instant::now(),
        });
        self.follow_ui.open = false;
        Ok(json!({"active":true,"follow":key}))
    }

    pub(super) fn hosted_ground(&mut self, args: &Value) -> Reply {
        let action = args["action"].as_str().unwrap_or_default();
        if matches!(action, "go_to_avatar" | "follow" | "end_follow") {
            return self.hosted_travel(action, args);
        }

        let owner = self.world.agent_id;
        if self.demo || self.settings.rlva_enabled || owner.is_nil() {
            return Err("Ground actions unavailable.");
        }
        let token = || args["target"].as_str().and_then(|value| Uuid::parse_str(value).ok()).ok_or(STALE);
        if action == "status" {
            let key = token()?;
            let r = self
                .host_ground
                .receipt
                .as_ref()
                .filter(|r| r.key == key && r.owner == owner)
                .ok_or(STALE)?;
            return match r.confirmed {
                Some(ok) => Ok(json!({"pending":false,"confirmed":ok})),
                None if r.sent.elapsed() < WAIT => Ok(json!({"pending":true})),
                None => Err("No teleport confirmation from the simulator."),
            };
        }
        if action == "stop" {
            self.host_ground.target = None;
            if let Some(start) = self.host_ground.pilot.take()
                && self.autopilot.as_ref().is_some_and(|p| p.started == start)
            {
                self.stop_autopilot(true)
            }
            return Ok(json!({"active":false}));
        }
        if !self.in_world()
            || self.world.teleporting
            || !self.world.movement_complete
            || self.host_ground.moving
            || self
                .host_ground
                .receipt
                .as_ref()
                .is_some_and(|r| r.confirmed.is_none() && r.sent.elapsed() < WAIT)
        {
            return Err("Wait for movement or teleport to finish.");
        }
        if !matches!(action, "walk" | "run" | "sit" | "destination" | "teleport") {
            return Err(GROUND);
        }
        let region = self.world.main_region.ok_or(GROUND)?;
        let point = self.hosted_ground_point(&args["input"])?;
        if action == "teleport" {
            let key = token()?;
            if args["enabled"] != true {
                return Err("Confirm teleport first.");
            }
            let t = self
                .host_ground
                .target
                .take()
                .filter(|t| {
                    t.key == key
                        && t.owner == owner
                        && t.region == region
                        && t.at.elapsed() < Duration::from_secs(30)
                        && t.point.distance(point) < 0.25
                })
                .ok_or(STALE)?;
            let origin = self.world.main_origin().ok_or(GROUND)?;
            let map = &self.world.main().ok_or(GROUND)?.heightmap;
            let (slot, position) =
                autopilot::teleport_destination(origin, (map.size_x as f32, map.size_y as f32), t.point, self.pelvis_to_foot());
            if slot != origin || !position.is_finite() {
                return Err(GROUND);
            }
            self.stop_autopilot(true);
            self.host_ground.pilot = None;
            let label = format!(
                "{} ({:.0}, {:.0}, {:.0})",
                self.world.region_name(),
                position.x,
                position.y,
                position.z
            );
            if !self.request_user_teleport(
                NetCommand::TeleportTo {
                    handle: region,
                    position,
                    look_at: self.camera.forward(),
                },
                label,
                false,
            ) {
                return Err("Teleport unavailable.");
            }
            let ticket = Uuid::new_v4();
            self.host_ground.receipt = Some(Receipt {
                key: ticket,
                owner,
                region,
                sent: Instant::now(),
                arriving: false,
                confirmed: None,
            });
            return Ok(json!({"pending":true,"ticket":ticket}));
        }
        self.host_ground.target = None;
        if action == "destination" {
            let key = Uuid::new_v4();
            self.host_ground.target = Some(Target {
                key,
                owner,
                region,
                point,
                at: Instant::now(),
            });
            return Ok(json!({"target":key,"region":self.world.region_name(),"position":point.to_array()}));
        }
        let before = self.autopilot.as_ref().map(|p| p.started);
        if action == "sit" {
            self.sit_at(point)
        } else {
            self.walk_to(point, action == "run")
        }
        let Some(pilot) = self.autopilot.as_ref().filter(|p| Some(p.started) != before) else {
            return Err("Stand up and stop flying before using ground movement.");
        };
        self.host_ground.pilot = Some(pilot.started);
        Ok(json!({"active":true,"position":point.to_array()}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ground_requires_received_patches_and_matching_depth() {
        let mut map = Heightmap::new(32, 32);
        let p = Vec3::new(15.9, 2.0, 0.0);
        assert!(!loaded(&map, p));
        map.patch_received[0] = true;
        assert!(!loaded(&map, p));
        map.patch_received[1] = true;
        assert!(loaded(&map, p));
        assert!(!loaded(&map, p + Vec3::Z));
        assert!(!loaded(&map, Vec3::new(-0.01, 2.0, 0.0)));
        assert!(point_args(&json!({"x":0.5,"y":1.2})).is_err());
        assert!(point_args(&json!({"x":1.0,"y":0.0})).is_ok());
    }
    #[test]
    fn local_teleport_requires_matching_arrival() {
        let mut s = State {
            receipt: Some(Receipt {
                key: Uuid::new_v4(),
                owner: Uuid::new_v4(),
                region: 7,
                sent: Instant::now(),
                arriving: false,
                confirmed: None,
            }),
            ..Default::default()
        };
        let arrived = |handle| NetEvent::AgentMovementComplete {
            handle,
            position: Vec3::ZERO,
            look_at: Vec3::X,
        };
        s.observe(&arrived(7));
        assert_eq!(s.receipt.as_ref().expect("waiting").confirmed, None);
        s.observe(&NetEvent::TeleportLocal { flying: false });
        s.observe(&arrived(6));
        assert_eq!(s.receipt.as_ref().expect("other").confirmed, None);
        s.observe(&arrived(7));
        assert_eq!(s.receipt.as_ref().expect("confirmed").confirmed, Some(true));
        s.observe(&NetEvent::LoggedOut);
        assert!(s.receipt.is_none());
    }
}
