//! A pending web click uses the desktop's nonblocking depth and posed
//! surface passes. Requests are ordered by the private control socket.
//! A batch does not replay earlier keys or drags while the GPU is busy.
use super::{App, click_pick::Picked, host_controls::number, plate_click};
use glam::Vec3;
use serde_json::Value;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use uuid::Uuid;

/// Browser coordinates cover the displayed world frame, excluding the
/// letterbox. Both endpoints must land on a pixel inside the render target.
pub(super) fn frame_pixel((u, v): (f32, f32), (width, height): (u32, u32)) -> (f32, f32) {
    (u * width.saturating_sub(1) as f32, v * height.saturating_sub(1) as f32)
}

struct Pick {
    ticket: u64,
    depth: Option<u64>,
    through_ignored: bool,
    answer: Option<aurora_render::Drawn>,
    point: Option<Vec3>,
    ray: Option<(Vec3, Vec3)>,
    tags: Vec<(Uuid, Vec3)>,
}

pub(super) struct Batch {
    owner: Uuid,
    region: Option<u64>,
    size: (u32, u32),
    at: Instant,
    queries: Vec<Pick>,
}

impl App {
    pub(super) fn cancel_hosted_pick(&mut self) {
        if let Some(batch) = self.host_pick.take()
            && let Some(g) = self.gfx.as_mut()
        {
            for p in batch.queries {
                if let Some(ticket) = p.depth {
                    g.renderer.forget_pick(ticket);
                }
                if p.answer.is_none() {
                    g.renderer.forget_drawn(p.ticket);
                }
            }
        }
    }

    pub(super) fn expire_hosted_pick(&mut self) {
        if self.host_pick.as_ref().is_some_and(|p| {
            self.settings.rlva_enabled || self.hosted_scope() != Some(p.owner) || self.world.main_region != p.region || !self.in_world()
        }) {
            self.cancel_hosted_pick();
        }
    }

    pub(super) fn camera_picks(&mut self, ops: &[Value]) -> Result<Option<VecDeque<Picked>>, &'static str> {
        if self.host_pick.is_none() {
            let mut requests = Vec::new();
            for op in ops.iter().filter(|op| op["action"] == "focus" || op["action"] == "pointer_begin") {
                if requests.len() >= 4 {
                    return Err("too many picks in one frame");
                }
                requests.push((
                    number(op, "x", 0., 1.)?,
                    number(op, "y", 0., 1.)?,
                    op["action"] == "focus",
                    op["button"] == 2,
                ));
            }
            if requests.is_empty() {
                return Ok(Some(VecDeque::new()));
            }
            let owner = self.hosted_scope().ok_or("not connected")?;
            let size = self.gfx.as_ref().ok_or("camera unavailable")?.renderer.size();
            let mut queries = Vec::with_capacity(requests.len());
            for (u, v, focus, right) in requests {
                let g = self.gfx.as_mut().ok_or("camera unavailable")?;
                let (x, y) = frame_pixel((u, v), size);
                let ray = g.renderer.cursor_ray(x, y);
                let through_ignored = !right && !self.build.open && ray.is_some_and(|r| self.scene.may_pick_ignored(r));
                let mode = if through_ignored {
                    aurora_render::DrawnMode::WorldPress { camera: focus }
                } else if focus {
                    aurora_render::DrawnMode::LeftVisible
                } else if right {
                    aurora_render::DrawnMode::Interaction
                } else {
                    aurora_render::DrawnMode::Left
                };
                self.hover_drawn.cancel(&mut g.renderer);
                let ticket = g.renderer.request_drawn(x, y, mode);
                let depth = (!through_ignored).then(|| g.renderer.request_pick(x, y));
                let cursor = std::mem::replace(&mut self.cursor_pos, (x, y));
                let tags = self.name_tag_candidates(ray);
                self.cursor_pos = cursor;
                queries.push(Pick {
                    ticket,
                    depth,
                    through_ignored,
                    answer: None,
                    point: None,
                    ray,
                    tags,
                });
            }
            self.host_pick = Some(Batch {
                owner,
                region: self.world.main_region,
                size,
                at: Instant::now(),
                queries,
            });
            return Ok(None);
        }
        let batch = self.host_pick.as_mut().ok_or("no pending camera pick")?;
        if batch.at.elapsed() >= Duration::from_secs(2) {
            self.cancel_hosted_pick();
            return Err("Camera pick timed out.");
        }
        let Some(g) = self.gfx.as_mut() else { return Ok(None) };
        if batch.size != g.renderer.size() {
            self.cancel_hosted_pick();
            return Err("Viewport resized during pick.");
        }
        for p in &mut batch.queries {
            if let Some(t) = p.depth
                && let Some(point) = g.renderer.take_pick(t)
            {
                p.depth = None;
                p.point = point;
            }
            if p.answer.is_none() {
                p.answer = g.renderer.take_drawn(p.ticket);
            }
        }
        if batch.queries.iter().any(|p| p.depth.is_some() || p.answer.is_none()) {
            return Ok(None);
        }
        let batch = self.host_pick.take().ok_or("camera pick expired")?;
        let mut hits = VecDeque::new();
        for p in batch.queries {
            let drawn = p.answer.ok_or("missing surface")?;
            let depth = if p.through_ignored {
                drawn.opaque.map(|hit| hit.point)
            } else {
                p.point
            };
            let tag = plate_click::visible_tag(&p.tags, depth, p.ray);
            let pick = Picked {
                depth,
                drawn,
                tag,
                through_ignored: p.through_ignored,
                ray: p.ray,
                particles: None,
            };
            hits.push_back(self.rlva_filter_pick(pick).ok_or("Pick unavailable.")?);
        }
        Ok(Some(hits))
    }
}

#[cfg(test)]
mod tests {
    use super::frame_pixel;

    #[test]
    fn frame_coordinates_use_pixel_centres_at_both_edges() {
        assert_eq!(frame_pixel((0., 0.), (1920, 1080)), (0., 0.));
        assert_eq!(frame_pixel((1., 1.), (1080, 1920)), (1079., 1919.));
        assert_eq!(frame_pixel((0.5, 0.25), (801, 601)), (400., 150.));
        assert_eq!(frame_pixel((1., 1.), (0, 1)), (0., 0.));
    }
}
