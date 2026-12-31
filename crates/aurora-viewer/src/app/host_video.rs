//! Live browser video reuses Cypher Director's pre-interface film readback.
//! Pair rays with the submitted frame. Never hand a client a stale frame
//! across a resize, zoom change, teleport, profile switch or restriction.
use aurora_render::{FilmRequest, Renderer};
use cypher_headless::Hosted;
use glam::Vec3;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

type Rays = [[f32; 3]; 4];
type View = (uuid::Uuid, [u32; 2], u32, u8);

// Director's offline renders use the top bit. The live recorder allocates
// tags upwards from zero. Reserve a separate range for the browser.
const VIDEO: u64 = 1 << 62;
const MAX_LAG: Duration = Duration::from_millis(500);
const PREFETCH: Duration = Duration::from_millis(140);

#[derive(Default)]
pub(super) struct Stream {
    serial: u64,
    active: Option<(View, u32, Instant)>,
    last_ask: Option<Instant>,
    queue: VecDeque<(u64, Instant, Rays)>,
    submitted: Option<u64>,
    retry: Option<Instant>,
}

fn rays(renderer: &Renderer) -> Option<Rays> {
    let (width, height) = renderer.size();
    let w = width as f32;
    let h = height as f32;
    let (_, center) = renderer.cursor_ray(w * 0.5, h * 0.5)?;
    let (_, right) = renderer.cursor_ray(w, h * 0.5)?;
    let (_, up) = renderer.cursor_ray(w * 0.5, 0.)?;
    let (eye, _, _) = renderer.particle_view();
    let axis = |ray: Vec3| ray / ray.dot(center).max(0.01) - center;
    Some([eye, center, axis(right), axis(up)].map(|v| v.to_array()))
}

impl Stream {
    pub(super) fn invalidate(&mut self) {
        self.active = None;
        self.last_ask = None;
        self.queue.clear();
        self.submitted = None;
    }

    /// Return true for a one-shot request, or as a fallback if a graphics
    /// backend failed to map a film frame. Preserve the Director's own work.
    pub(super) fn begin(&mut self, renderer: &mut Renderer, host: &Hosted, allowed: bool, ready: bool, zoom: f32) -> bool {
        self.submitted = None;
        let now = Instant::now();
        if !allowed {
            self.invalidate();
            return false;
        }
        let free = !renderer.capture_scene
            && !renderer.capture_request
            && renderer.captured.is_none()
            && renderer.film_request.is_none()
            && renderer.snapshot_request.is_none();
        if self.queue.front().is_some_and(|(_, asked, _)| asked.elapsed() >= MAX_LAG) {
            self.retry = Some(now + Duration::from_secs(4));
        }
        if self.retry.is_some_and(|until| now < until) {
            self.invalidate();
            return ready && free;
        }
        if let Some(spec) = host.frame_request() {
            if !ready || spec.3 == 0 {
                self.invalidate();
                return ready && free;
            }
            if self.active.is_none_or(|(last, scale, _)| last != spec || scale != zoom.to_bits()) {
                self.invalidate();
            }
            self.active = Some((spec, zoom.to_bits(), now));
        }
        let Some((spec, scale, last)) = self.active else { return false };
        let [w, h] = spec.1;
        if last.elapsed() > PREFETCH || renderer.size() != (w, h) || zoom.to_bits() != scale {
            self.invalidate();
            return false;
        }
        // Avoid perpetual prefetch on a slow link. At low requested rates
        // each capture is driven by demand. No wall-clock wait on the GPU.
        if !free || renderer.films_in_flight() >= 3 || self.queue.len() >= 3 || (!ready && spec.3 < 15) {
            return false;
        }
        let step = Duration::from_secs_f64(0.85 / f64::from(spec.3));
        if self
            .last_ask
            .is_some_and(|t| t.elapsed() < step && (!ready || !self.queue.is_empty()))
        {
            return false;
        }
        self.serial = (self.serial.wrapping_add(1)) & (VIDEO - 1);
        let tag = VIDEO | self.serial;
        renderer.film_request = Some(FilmRequest {
            tag,
            size: None,
            huds: false,
            shutter: None,
        });
        self.submitted = Some(tag);
        self.last_ask = Some(now);
        false
    }

    pub(super) fn finish(&mut self, renderer: &mut Renderer, host: &mut Hosted, still: bool) {
        if still
            && let Some((w, h, pixels)) = renderer.captured.take()
            && let Some(camera) = rays(renderer)
        {
            host.deliver(w, h, pixels, camera);
        }
        if let Some(tag) = self.submitted.take()
            && let Some(camera) = rays(renderer)
        {
            self.queue.push_back((tag, Instant::now(), camera));
        }
        let mut latest = None;
        renderer.films.retain_mut(|frame| {
            if frame.tag & (VIDEO | crate::director_render::RENDER_TAG) != VIDEO {
                return true;
            }
            if let Some(index) = self.queue.iter().position(|(tag, _, _)| *tag == frame.tag)
                && let Some((_, when, camera)) = self.queue.remove(index)
                && when.elapsed() < MAX_LAG
            {
                if let Some((width, height, pixels)) = frame.pixels.take() {
                    latest = Some((width, height, pixels, camera));
                } else {
                    self.retry = Some(Instant::now() + Duration::from_secs(4));
                }
            }
            false
        });
        if let Some((width, height, pixels, camera)) = latest
            && self.active.is_some_and(|(spec, _, _)| Some(spec) == host.frame_request())
        {
            host.deliver(width, height, pixels, camera);
        }
    }
}
