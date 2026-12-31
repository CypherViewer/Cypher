//! Native surface selection for the web viewer. Keep hit identity, the
//! linkset, local IDs, texture coordinates and interaction rights in this
//! viewer. An opaque handle only refers back to one validated click.
use super::{App, object_actions::object_sit_offset};
use crate::{
    interaction::{self, Action, code},
    scene::{Scene, drawn::DrawnObject},
    ui::context::ObjectFacts,
    world::objects::ObjKey,
};
use aurora_net::{NetCommand, TouchSurface};
use glam::{Quat, Vec3};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use uuid::Uuid;

const EXPIRED: &str = "Selection expired. Pick the object again.";
const TTL: Duration = Duration::from_secs(30);

#[derive(Default)]
pub(super) struct State {
    // A second browser can open a menu while the first one is selecting.
    recent: std::collections::VecDeque<Contact>,
    last_touch: Option<Instant>,
}

#[derive(Clone, Copy)]
pub(super) struct Hit {
    key: ObjKey,
    id: Uuid,
    root: Uuid,
    owner: Uuid,
    position: Vec3,
    rotation: Quat,
    size: Vec3,
    point: Vec3,
    ray: Option<(Vec3, Vec3)>,
    surface: Option<TouchSurface>,
    avatar: bool,
    face: Option<usize>,
}

struct Contact {
    hit: Hit,
    time: Instant,
    touch: Option<Uuid>,
    seat: Option<Uuid>,
    selection: Option<Uuid>,
}

fn near(a: Vec3, b: Vec3) -> bool {
    a.distance_squared(b) <= 100.
}

impl App {
    pub(super) fn hosted_hit(
        &self,
        idx: usize,
        point: Vec3,
        shown: Option<DrawnObject>,
        ray: Option<(Vec3, Vec3)>,
        right: bool,
    ) -> Option<Hit> {
        let o = self.world.objects.get(idx)?;
        let root = self.world.objects.get(self.world.objects.linkset_root(idx))?;
        let (position, rotation, _) = Scene::object_transform(&self.world, idx, Instant::now(), 0)?;
        if !(point.is_finite() && position.is_finite() && rotation.is_finite() && o.scale.is_finite()) {
            return None;
        }
        // Same surface as App::activate_object_action_at and menu_touch.
        // GPU posed meshes may have no corresponding CPU triangle.
        let surface = shown.as_ref().and_then(|d| self.scene.drawn_surface(&self.world, d)).or_else(|| {
            ray.and_then(|r| {
                if right {
                    self.scene.touch_surface(&self.world, idx, r)
                } else {
                    self.scene.left_touch_surface(&self.world, idx, r)
                }
            })
        });
        Some(Hit {
            key: o.key,
            id: o.full_id,
            root: root.full_id,
            owner: self.hosted_scope()?,
            position,
            rotation,
            size: o.scale,
            point,
            ray,
            avatar: o.is_avatar(),
            face: shown
                .and_then(|d| d.face)
                .or_else(|| surface.as_ref().and_then(|s| usize::try_from(s.face).ok())),
            surface,
        })
    }

    /// Re-read both ends of a link and the actual menu flags at activation.
    /// The preview's visibility list and its coarser rights are independent.
    fn resolve_hit(&self, hit: &Hit) -> Option<usize> {
        let world = &self.world;
        if !self.in_world()
            || self.hosted_scope() != Some(hit.owner)
            || self.settings.rlva_enabled
            || hit.id.is_nil()
            || hit.root.is_nil()
            || Some(hit.key.region) != world.main_region
        {
            return None;
        }
        let idx = world.objects.index_of_uuid(&hit.id)?;
        let clicked = world.objects.get(idx)?;
        let (ri, attached) = interaction::root(world, idx)?;
        let root = world.objects.get(ri)?;
        if attached
            || clicked.key != hit.key
            || root.full_id != hit.root
            || root.key.region != hit.key.region
            || clicked.is_client_preview()
            || root.is_client_preview()
            || clicked.pcode != aurora_prim::params::LL_PCODE_VOLUME
            || root.pcode != aurora_prim::params::LL_PCODE_VOLUME
            || !clicked.scale.abs_diff_eq(hit.size, 0.002)
        {
            return None;
        }
        let (pos, rot, _) = Scene::object_transform(world, idx, Instant::now(), 0)?;
        if !pos.abs_diff_eq(hit.position, 0.03) || rot.dot(hit.rotation).abs() < 0.9999 {
            return None;
        }
        Some(idx)
    }

    fn contact_rights(&self, hit: &Hit) -> Option<(usize, bool, bool)> {
        let idx = self.resolve_hit(hit)?;
        self.nearby_rights(hit, idx)
    }

    fn nearby_rights(&self, hit: &Hit, idx: usize) -> Option<(usize, bool, bool)> {
        let world = &self.world;
        if !near(world.agent.position, hit.point) {
            return None;
        }
        let clicked = world.objects.get(idx)?;
        let root = world.objects.get(world.objects.linkset_root(idx))?;
        let parent = world
            .objects
            .parent_of(clicked)
            .and_then(|i| world.objects.get(i))
            .map_or(0, |o| o.update_flags);
        let menu = ObjectFacts::from_flags(
            clicked.update_flags,
            parent,
            root.update_flags,
            &[],
            world.agent.is_sitting(),
            false,
        );
        let action = interaction::final_action(world, idx)?;
        // Only visible picked geometry. The desktop checks its menu facts too.
        // Remote Touch cannot turn another action (buy, pay, media) into a grab.
        let touch = menu.touch && action == code::TOUCH && hit.surface.is_some();
        let seat = menu.sit
            && matches!(action, code::TOUCH | code::SIT)
            && object_sit_offset(world, &self.camera, idx, hit.point, hit.ray).is_some();
        Some((idx, touch, seat))
    }

    /// Mouse-only hold. A tap still uses the short, single-use contact.
    /// A physical grab requires the simulator's Move grant on the root.
    /// The native code rechecks the grab at its send boundary and samples
    /// the actual surface for each subsequent ObjectGrabUpdate.
    pub(super) fn start_hosted_hold(&mut self, h: Hit, at: [f32; 2]) -> bool {
        use crate::ui::context::flags;
        if self.interactions.held.is_some()
            || self.build.open
            || self.camera.mouselook()
            || self
                .host_contacts
                .last_touch
                .is_some_and(|t| t.elapsed() < Duration::from_millis(750))
        {
            return false;
        }
        let Some((idx, touch, _)) = self.contact_rights(&h) else {
            return false;
        };
        let Some(target) = interaction::target(&self.world, idx, &self.interactions.props) else {
            return false;
        };
        if interaction::final_action(&self.world, idx) != Some(code::TOUCH) || h.surface.is_none() {
            return false;
        }
        match target.action {
            Action::Touch if touch => {}
            Action::Grab => {
                let Some(root) = self.world.objects.get(self.world.objects.linkset_root(idx)) else {
                    return false;
                };
                if root.parent_id != 0 || root.update_flags & flags::OBJECT_MOVE == 0 {
                    return false;
                }
            }
            _ => return false,
        }
        let Some((w, height)) = self.gfx.as_ref().map(|g| g.renderer.size()) else {
            return false;
        };
        self.cursor_pos = (at[0] * w.saturating_sub(1) as f32, at[1] * height.saturating_sub(1) as f32);
        self.activate_object_action_at(target, idx, h.point, h.ray, h.surface);
        if self.interactions.held.is_none() {
            return false;
        }
        self.host_contacts.last_touch = Some(Instant::now());
        true
    }

    // The screen may have scrolled, moved or resized while a menu was
    // open. A second ray would target an entirely different object. Use
    // the original contact instead and fail closed if its pose has changed.
    fn selected_surface(&self, target: &Value) -> Result<(usize, usize, Hit), &'static str> {
        let token = target
            .as_str()
            .and_then(|s| s.strip_prefix("selection:"))
            .and_then(|s| Uuid::parse_str(s).ok())
            .ok_or(EXPIRED)?;
        let (i, c) = self
            .host_contacts
            .recent
            .iter()
            .enumerate()
            .find(|(_, c)| c.selection == Some(token) && c.time.elapsed() < TTL)
            .ok_or(EXPIRED)?;
        let idx = self.resolve_hit(&c.hit).ok_or(EXPIRED)?;
        Ok((i, idx, c.hit))
    }

    fn may_open_contents(&self, idx: usize) -> bool {
        use crate::ui::context::flags;
        let root = self.world.objects.linkset_root(idx);
        interaction::allow_open(&self.world, idx)
            && self
                .world
                .objects
                .get(root)
                .is_some_and(|o| o.update_flags & flags::OBJECT_YOU_OWNER != 0)
            && self.build.contents_editable(&self.world, root)
    }

    pub(super) fn take_hosted_selection(&mut self, target: &Value, open: bool) -> Result<usize, &'static str> {
        let (i, idx, _) = self.selected_surface(target)?;
        if open && !self.may_open_contents(idx) {
            return Err(EXPIRED);
        }
        self.host_contacts.recent.remove(i);
        Ok(idx)
    }

    pub(super) fn focus_hosted_selection(&mut self, target: &Value, zoom: bool) -> Result<(), &'static str> {
        let (_, idx, hit) = self.selected_surface(target)?;
        let object = crate::camera::pick_focus_object(&self.world, idx, Instant::now());
        if zoom {
            let (center, extent) = self.scene.click_bounds(&self.world, idx).ok_or(EXPIRED)?;
            let (w, h) = self.gfx.as_ref().ok_or(EXPIRED)?.renderer.size();
            self.camera.zoom_object(
                center,
                extent,
                object,
                w as f32 / h.max(1) as f32,
                &mut self.world.agent,
                &self.settings.camera,
            );
        } else {
            let (settings, joint) = self.own_follow_joint();
            self.camera
                .alt_focus_posed(hit.point, object, hit.ray.ok_or(EXPIRED)?, joint, &mut self.world.agent, &settings);
        }
        Ok(())
    }

    fn surface_facts(&self, hit: &Hit) -> Option<Value> {
        use super::host_social::plain;
        use crate::world::names::NameScope;
        let p = self.interactions.props.get(&hit.root)?;
        let person = |id: Uuid| {
            if id.is_nil() || self.world.is_avatar_blocked(&id) || !self.world.rlva_shows_name(NameScope::Roster, id) {
                return None;
            }
            self.world.person_name_in(NameScope::Roster, &id).map(|s| plain(&s, 128))
        };
        Some(json!({"name":plain(&p.name,128),"description":plain(&p.description,256),
            "creator":person(p.creator_id),"owner":person(p.owner_id),
            "touch":plain(&p.touch_name,31),"sit":plain(&p.sit_name,31)}))
    }

    pub(super) fn inspect_hosted_selection(&self, target: &Value) -> Result<Value, &'static str> {
        let (_, _, hit) = self.selected_surface(target)?;
        Ok(json!({"facts":self.surface_facts(&hit)}))
    }

    pub(super) fn describe_hosted_hit(&mut self, hit: Hit) -> Value {
        let resolved = self.resolve_hit(&hit);
        let rights = resolved.and_then(|idx| self.nearby_rights(&hit, idx));
        let selection = resolved.map(|_| Uuid::new_v4());
        let open = resolved.is_some_and(|idx| self.may_open_contents(idx));
        if resolved.is_some()
            && !self.demo
            && let Some(command) = self.interactions.tip_request(hit.key.region, hit.root)
        {
            self.send(command);
        }
        let facts = resolved.and_then(|_| self.surface_facts(&hit));
        let touch = rights.filter(|r| r.1).map(|_| Uuid::new_v4());
        let seat = rights.filter(|r| r.2).map(|_| Uuid::new_v4());
        let handle = |id: Uuid| format!("surface:{id}");
        let primary = resolved
            .and_then(|idx| interaction::target(&self.world, idx, &self.interactions.props))
            .and_then(|t| match t.action {
                Action::Touch if touch.is_some() => Some("touch"),
                Action::Sit if seat.is_some() && !self.settings.block_click_sit => Some("sit"),
                Action::Zoom => Some("zoom"),
                Action::Open if open => Some("open"),
                _ => None,
            });
        let body = json!([hit.position.to_array(),hit.size.to_array(),hit.rotation.to_array(),hit.avatar,null,
            touch.map(handle),seat.map(handle),{"face":hit.face,"primary":primary,
                "selection":selection.map(|id|format!("selection:{id}")),"open":open,"facts":facts}]);
        if selection.is_some() {
            let recent = &mut self.host_contacts.recent;
            recent.retain(|item| item.time.elapsed() < TTL);
            if recent.len() >= 24 {
                recent.pop_front();
            }
            recent.push_back(Contact {
                hit,
                time: Instant::now(),
                touch,
                seat,
                selection,
            });
        }
        body
    }

    pub(super) fn hosted_contact(&mut self, method: &str, args: &Value) -> Result<Value, &'static str> {
        let token = args["target"]
            .as_str()
            .and_then(|t| t.strip_prefix("surface:"))
            .and_then(|k| Uuid::parse_str(k).ok())
            .ok_or(EXPIRED)?;
        let q = &mut self.host_contacts.recent;
        let index = q
            .iter()
            .position(|c| match method {
                "touch" => c.touch == Some(token),
                "seat" => c.seat == Some(token),
                _ => false,
            })
            .ok_or(EXPIRED)?;
        let c = q.remove(index).ok_or(EXPIRED)?;
        if c.time.elapsed() >= TTL {
            return Err(EXPIRED);
        }
        let h = c.hit;
        let (idx, touch, seat) = self.contact_rights(&h).ok_or(EXPIRED)?;
        let handle = h.key.region;
        if method == "seat" && seat {
            let offset = object_sit_offset(&self.world, &self.camera, idx, h.point, h.ray).ok_or(EXPIRED)?;
            let cmd = NetCommand::RequestSit {
                handle,
                target: h.id,
                offset,
            };
            if !self.world.rlva_allows_command(&cmd, Uuid::nil()) {
                return Err(EXPIRED);
            }
            if !self.demo {
                self.send(cmd);
            }
        } else if method == "touch" && touch {
            if self
                .host_contacts
                .last_touch
                .is_some_and(|t| t.elapsed() < Duration::from_millis(750))
            {
                return Err("Touch rate limited.");
            }
            let surface = h.surface.ok_or(EXPIRED)?;
            let local_id = h.key.local_id;
            let grab = NetCommand::ObjectGrab {
                handle,
                local_id,
                offset: Vec3::ZERO,
                surface,
            };
            let release = NetCommand::ObjectRelease { handle, local_id, surface };
            if !self.world.rlva_allows_command(&grab, Uuid::nil()) || !self.world.rlva_allows_command(&release, Uuid::nil()) {
                return Err(EXPIRED);
            }
            self.host_contacts.last_touch = Some(Instant::now());
            if !self.demo {
                self.send(grab);
                self.send(release);
            }
        } else {
            return Err(EXPIRED);
        }
        Ok(json!({"queued":!self.demo,"demo":self.demo}))
    }
}
