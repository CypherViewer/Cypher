//! Geometry-only monitor for one region. No textures, names, asset identifiers
//! or shared cache entries cross the worker boundary. Updates stay bounded
//! even when no browser is attached.
use aurora_net::{
    objects::{ObjectUpdate, TerseUpdate},
    terrain::TerrainPatch,
};
use glam::{Quat, Vec2, Vec3};

#[path = "avoidance.rs"]
mod avoidance;
use serde_json::{Value, json};
use std::collections::HashMap;
use uuid::Uuid;

const MAX_ROOTS: usize = 32768;
const MAX_VISIBLE: usize = 384;
const GRID: usize = 256;
const SIDE: i32 = 33;
const STEP: i32 = 2;

struct Body {
    pos: Vec3,
    size: Vec3,
    rotation: Quat,
    avatar: bool,
    solid: bool,
    object: Uuid,
    touch: Option<Uuid>,
    seat: Option<Uuid>,
    // First face only. No texture or material asset identifiers leave the worker.
    surface: Option<[u8; 7]>,
}

#[derive(Default)]
pub struct Scene {
    roots: HashMap<u32, Body>,
    heights: Vec<f32>,
}

impl Scene {
    pub fn update(&mut self, obj: &ObjectUpdate) {
        if obj.parent_id != 0 || !obj.scale.is_finite() || !obj.position.is_finite() || !obj.rotation.is_finite() {
            self.roots.remove(&obj.local_id);
            return;
        }
        if self.roots.len() >= MAX_ROOTS && !self.roots.contains_key(&obj.local_id) {
            return;
        }
        // Same HANDLE_TOUCH flag as ui::context::flags. Limit the coarse
        // browser picker to nearby, visible, regular touch-only root prims.
        let surface = obj.texture_entry.as_ref().map(|te| {
            let face = te.face(0);
            let rgba = face.color.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
            [
                rgba[0],
                rgba[1],
                rgba[2],
                rgba[3],
                face.shiny(),
                u8::from(face.fullbright()),
                (face.glow.clamp(0., 1.) * 255.) as u8,
            ]
        });
        let touch = if obj.pcode == 9
            && !obj.full_id.is_nil()
            && obj.update_flags & (1 << 7) != 0
            && obj.click_action == 0
            && surface.is_some_and(|face| face[3] > 0)
        {
            Some(
                self.roots
                    .get(&obj.local_id)
                    .filter(|b| b.object == obj.full_id)
                    .and_then(|b| b.touch)
                    .unwrap_or_else(Uuid::new_v4),
            )
        } else {
            None
        };
        // Separate opaque handles so a seat never grants touch. Limit to
        // ordinary visible roots and recheck distance at action time.
        let seat =
            (obj.pcode == 9 && !obj.full_id.is_nil() && matches!(obj.click_action, 0 | 1) && surface.is_some_and(|face| face[3] > 0)).then(
                || {
                    self.roots
                        .get(&obj.local_id)
                        .filter(|b| b.object == obj.full_id)
                        .and_then(|b| b.seat)
                        .unwrap_or_else(Uuid::new_v4)
                },
            );
        self.roots.insert(
            obj.local_id,
            Body {
                pos: obj.position,
                size: obj.scale.clamp(Vec3::splat(0.04), Vec3::splat(64.0)),
                rotation: obj.rotation,
                avatar: obj.is_avatar(),
                // Same PHANTOM bit as the native build/edits.rs.
                solid: obj.pcode == 9 && obj.update_flags & (1 << 10) == 0,
                object: obj.full_id,
                touch,
                seat,
                surface,
            },
        );
    }
    pub fn move_body(&mut self, obj: &TerseUpdate) {
        if let Some(body) = self.roots.get_mut(&obj.local_id)
            && obj.position.is_finite()
            && obj.rotation.is_finite()
        {
            body.pos = obj.position;
            body.rotation = obj.rotation;
        }
    }
    pub(crate) fn steer(&self, position: Vec3, goal: Vec2) -> Option<Vec2> {
        let from = position.truncate();
        let mut nearby = Vec::new();
        for b in self.roots.values() {
            if !b.solid || b.avatar || (b.pos - position).abs().max_element() > 48. || !b.rotation.is_normalized() {
                continue;
            }
            let half = (b.rotation.mul_vec3(Vec3::X).abs() * b.size.x
                + b.rotation.mul_vec3(Vec3::Y).abs() * b.size.y
                + b.rotation.mul_vec3(Vec3::Z).abs() * b.size.z)
                * 0.5;
            // Ignore floors below the waist and ceilings above the head.
            if b.pos.z + half.z < position.z - 0.4 || b.pos.z - half.z > position.z + 0.7 {
                continue;
            }
            let center = b.pos.truncate();
            let extent = half.truncate() + Vec2::splat(0.4);
            let min = center - extent;
            let max = center + extent;
            let distance = from.distance_squared(from.clamp(min, max));
            // Enclosing mesh bounds (such as the building itself) do not
            // describe walkable interiors. Trust simulator progress there.
            if distance > 0. && distance <= 100. {
                nearby.push(avoidance::Bounds { min, max });
            }
        }
        avoidance::steer(from, goal, nearby)
    }

    pub fn kill(&mut self, ids: &[u32]) {
        for id in ids {
            self.roots.remove(id);
        }
    }
    pub fn land(&mut self, patches: &[TerrainPatch]) {
        for patch in patches {
            let n = patch.size as usize;
            if !(1..=GRID).contains(&n) || patch.heights.len() != n * n || patch.x as usize >= GRID / n || patch.y as usize >= GRID / n {
                continue;
            }
            if self.heights.is_empty() {
                self.heights.resize(GRID * GRID, f32::NAN);
            }
            let offset = (patch.y as usize * GRID + patch.x as usize) * n;
            for (y, line) in patch.heights.chunks_exact(n).enumerate() {
                let start = offset + y * GRID;
                self.heights[start..start + n].copy_from_slice(line);
            }
        }
    }
    pub fn target(&self, origin: Vec3, token: Uuid) -> Option<u32> {
        self.roots
            .iter()
            .find_map(|(&id, b)| (b.touch == Some(token) && b.pos.distance_squared(origin) <= 100.0).then_some(id))
    }
    pub fn seat(&self, origin: Vec3, token: Uuid) -> Option<Uuid> {
        self.roots
            .values()
            .find_map(|b| (b.seat == Some(token) && b.pos.distance_squared(origin) <= 100.).then_some(b.object))
    }
    fn describe(body: &Body, origin: Vec3) -> Value {
        json!([
            body.pos.to_array(),
            body.size.to_array(),
            body.rotation.to_array(),
            body.avatar,
            body.surface,
            body.touch
                .filter(|_| body.pos.distance_squared(origin) <= 100.)
                .map(|token| token.to_string()),
            body.seat
                .filter(|_| body.pos.distance_squared(origin) <= 100.)
                .map(|token| token.to_string())
        ])
    }

    pub fn snapshot(&self, origin: Vec3, own: Option<u32>) -> Value {
        let mut nearest = Vec::new();
        for (&id, body) in &self.roots {
            if Some(id) == own {
                continue;
            }
            let dist = body.pos.distance_squared(origin);
            if dist < 80.0 * 80.0 {
                nearest.push((dist, id, body));
            }
        }
        let count = nearest.len();
        let order = |a: &(f32, u32, &Body), b: &(f32, u32, &Body)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
        if count > MAX_VISIBLE {
            nearest.select_nth_unstable_by(MAX_VISIBLE, order);
            nearest.truncate(MAX_VISIBLE);
        }
        nearest.sort_unstable_by(order);
        let mut bodies = Vec::with_capacity(nearest.len());
        for (_, _, body) in nearest {
            bodies.push(Self::describe(body, origin));
        }
        let x0 = origin.x.clamp(0., 255.) as i32 - SIDE / 2 * STEP;
        let y0 = origin.y.clamp(0., 255.) as i32 - SIDE / 2 * STEP;
        let mut land = Vec::with_capacity((SIDE * SIDE) as usize);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let (x, y) = (x0 + x * STEP, y0 + y * STEP);
                let height = if (0..GRID as i32).contains(&x) && (0..GRID as i32).contains(&y) {
                    self.heights
                        .get(y as usize * GRID + x as usize)
                        .filter(|h| h.is_finite())
                        .map(|h| (h * 100.0).round() as i32)
                } else {
                    None
                };
                land.push(height);
            }
        }
        json!({"origin":origin.to_array(),"objects":bodies,"nearby":count,
            "land":{"x":x0,"y":y0,"side":SIDE,"step":STEP,"cm":land}})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_bounds_redaction_and_removal() {
        let mut scene = Scene::default();
        for id in 1..=500 {
            scene.roots.insert(
                id,
                Body {
                    pos: Vec3::new(20., 20., id as f32 / 100.),
                    size: Vec3::ONE,
                    rotation: Quat::IDENTITY,
                    avatar: id == 1,
                    solid: true,
                    object: Uuid::new_v4(),
                    seat: (id == 2).then(Uuid::new_v4),
                    touch: (id == 2).then(Uuid::new_v4),
                    surface: None,
                },
            );
        }
        let token = scene.roots[&2].touch.expect("touchable");
        assert_eq!(scene.target(Vec3::new(20., 20., 0.), token), Some(2));
        assert_eq!(scene.target(Vec3::ZERO, token), None);
        let seat = scene.roots[&2].seat.expect("seat");
        let here = Vec3::new(20., 20., 0.);
        assert_eq!(scene.seat(here, seat), Some(scene.roots[&2].object));
        assert_eq!(scene.seat(Vec3::ZERO, seat), None);
        assert_eq!(scene.target(here, seat), None);
        assert_eq!(scene.seat(here, token), None);
        scene.kill(&[2]);
        assert_eq!(scene.seat(here, seat), None);
        assert_eq!(scene.target(Vec3::new(20., 20., 0.), token), None);
        scene.land(&[
            TerrainPatch {
                x: 1,
                y: 1,
                size: 16,
                heights: vec![2.25; 256],
            },
            TerrainPatch {
                x: u32::MAX,
                y: 0,
                size: 16,
                heights: vec![],
            },
        ]);
        let s = scene.snapshot(Vec3::new(20., 20., 1.), Some(1));
        assert_eq!(s["nearby"], 498);
        assert_eq!(s["objects"].as_array().expect("bodies").len(), MAX_VISIBLE);
        assert_eq!(s["objects"][0].as_array().expect("tuple").len(), 7);
        assert_eq!(s["land"]["cm"][16 * 33 + 16], 225);
        assert!(s["land"]["cm"][0].is_null());
        assert!(
            scene.snapshot(Vec3::splat(200.), None)["objects"]
                .as_array()
                .expect("empty")
                .is_empty()
        );
    }
}
