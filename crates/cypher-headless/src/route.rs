//! One explicitly started, one-pass walk. The worker owns this plan, not
//! the browser or a timer task. Only a fresh instance's controls can move
//! an avatar. There is no persistence across sessions, flight or teleport.
use glam::{Vec2, Vec3};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

// As in aurora-viewer/src/autopilot.rs (AutoPilot::distance, step_moving),
// judge ground progress in XY. Use a fixed arrival radius for marked turns
// so long approaches do not skip the end of a leg. Never plan a recovery.
const ARRIVAL: f32 = 1.0;
const STALLED: Duration = Duration::from_millis(1500);
const RENEW: Duration = Duration::from_millis(200);
const MAX_DURATION: Duration = Duration::from_secs(600);
const MAX_POINTS: usize = 32;

#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    Idle,
    Walk(Vec3),
    Stop,
}

struct Plan {
    handle: u64,
    targets: Vec<(u64, Vec2)>,
    crossing: Option<Instant>,
    turn: Option<Vec2>,
    turns: u8,
    started: Instant,
    last_tick: Instant,
    last_walk: Option<Instant>,
    last_progress: Instant,
    best: f32,
}

#[derive(Default)]
pub(crate) struct Route {
    plan: Option<Plan>,
    reached: usize,
    total: usize,
    reason: &'static str,
}

fn local(position: Vec3) -> bool {
    position.is_finite() && (0.0..256.0).contains(&position.x) && (0.0..256.0).contains(&position.y)
}

fn coordinates(handle: u64) -> Option<[u16; 2]> {
    let (x, y) = aurora_net::handle_to_origin(handle);
    Some([u16::try_from(x / 256).ok()?, u16::try_from(y / 256).ok()?])
}

impl Route {
    pub(crate) fn active(&self) -> bool {
        self.plan.is_some()
    }

    pub(crate) fn status(&self) -> Value {
        json!({
            "active": self.active(),
            "current": (self.reached + 1).min(self.total),
            "total": self.total,
            "crossing": self.plan.as_ref().is_some_and(|p| p.crossing.is_some()),
            "detour": self.plan.as_ref().is_some_and(|p| p.turn.is_some()),
            "reason": self.reason
        })
    }

    pub(crate) fn start(
        &mut self,
        args: &Value,
        handle: Option<u64>,
        region_name: &str,
        position: Vec3,
        now: Instant,
        controller: &crate::controller::Controller,
    ) -> Result<(), &'static str> {
        if self.active() {
            return Err("Stop the current walk first");
        }
        let handle = handle
            .filter(|_| local(position) && !region_name.trim().is_empty())
            .ok_or("Current region unavailable")?;
        let grid = coordinates(handle).ok_or("Invalid region coordinates")?;
        let mut previous = grid;
        let crossing = args["cross_regions"] == true;
        let name = region_name.trim().to_lowercase();
        let points = args["points"]
            .as_array()
            .filter(|p| (1..=MAX_POINTS).contains(&p.len()))
            .ok_or("Choose 1 to 32 waypoints")?;
        // Validate the entire set before taking over movement. Old device-local
        // sets may have a name only. If the saved grid is present it must agree.
        let mut targets = Vec::with_capacity(points.len());
        for p in points {
            let region = p["region"].as_str().ok_or("Missing waypoint region")?.trim().to_lowercase();
            let next = if region == name {
                if p.get("grid").is_some_and(|g| *g != json!(grid)) {
                    return Err("Waypoint grid changed");
                }
                grid
            } else {
                if !crossing {
                    return Err("Every waypoint must be in the current region");
                }
                let next = serde_json::from_value::<[u16; 2]>(p["grid"].clone()).map_err(|_| "Resolve the destination on the map")?;
                if next == grid || !controller.route_region(next, &region) {
                    return Err("Region unavailable or outside the account rating. Refresh the map.");
                }
                next
            };
            if u32::from(previous[0].abs_diff(next[0])) + u32::from(previous[1].abs_diff(next[1])) > 1 {
                return Err("Add a waypoint in each adjoining region");
            }
            previous = next;
            let xyz = serde_json::from_value::<[f32; 3]>(p["position"].clone()).map_err(|_| "Invalid waypoint")?;
            let target = Vec3::from_array(xyz);
            if !local(target) || !(0.0..=4096.0).contains(&target.z) {
                return Err("Invalid waypoint");
            }
            targets.push((
                aurora_net::origin_to_handle(u32::from(next[0]) * 256, u32::from(next[1]) * 256),
                target.truncate(),
            ));
        }
        self.reached = 0;
        self.total = targets.len();
        self.reason = "";
        self.plan = Some(Plan {
            handle,
            targets,
            crossing: None,
            turn: None,
            turns: 0,
            started: now,
            last_tick: now,
            last_walk: None,
            last_progress: now,
            best: f32::INFINITY,
        });
        Ok(())
    }

    pub(crate) fn cancel(&mut self, reason: &'static str) {
        if self.plan.take().is_some() {
            self.reason = reason;
        }
    }

    fn finish(&mut self, reason: &'static str) -> Step {
        self.cancel(reason);
        Step::Stop
    }

    /// The main circuit can switch before the new avatar object arrives.
    /// Only accept the boundary we were walking toward, once.
    pub(crate) fn enter_region(&mut self, handle: u64, now: Instant) -> bool {
        let Some(plan) = self.plan.as_mut() else { return false };
        if plan.crossing.is_some() && plan.handle == handle {
            return true;
        }
        if handle == plan.handle || plan.last_walk.is_none() || !plan.targets.get(self.reached).is_some_and(|t| t.0 == handle) {
            self.cancel("Unexpected region change");
            return false;
        }
        plan.handle = handle;
        plan.crossing = Some(now);
        plan.turn = None;
        plan.last_walk = None;
        true
    }

    #[cfg(test)]
    fn advance(&mut self, handle: Option<u64>, position: Vec3, now: Instant) -> Step {
        self.step(handle, position, now, &crate::scene::Scene::default(), true)
    }

    pub(crate) fn step(&mut self, handle: Option<u64>, position: Vec3, now: Instant, scene: &crate::scene::Scene, ready: bool) -> Step {
        let Some(plan) = self.plan.as_mut() else { return Step::Idle };
        if handle != Some(plan.handle) {
            return self.finish("Region changed");
        }
        if now.saturating_duration_since(plan.started) >= MAX_DURATION {
            return self.finish("Walk timed out");
        }
        if let Some(crossed) = plan.crossing {
            if now.saturating_duration_since(crossed) >= Duration::from_secs(10) {
                return self.finish("Region crossing timed out");
            }
            if !ready {
                return Step::Idle;
            }
            plan.crossing = None;
            plan.last_progress = now;
            plan.last_tick = now;
            plan.best = f32::INFINITY;
        }
        if !ready || !position.is_finite() {
            return self.finish("Position unavailable");
        }
        if now.saturating_duration_since(plan.last_tick) >= STALLED {
            return self.finish("Movement interrupted");
        }
        plan.last_tick = now;
        let here = position.truncate();
        while let Some(&(region, point)) = plan.targets.get(self.reached) {
            let mut goal = point;
            if region != plan.handle {
                // Subtract integer origins before conversion to keep sub-metre
                // precision. Aim through the boundary even for edge points.
                let (x, y) = aurora_net::handle_to_origin(plan.handle);
                let (tx, ty) = aurora_net::handle_to_origin(region);
                let offset = Vec2::new((tx as i64 - x as i64) as f32, (ty as i64 - y as i64) as f32);
                goal = point.clamp(Vec2::splat(2.), Vec2::splat(254.)) + offset;
                // During a simulator handoff the previous circuit can briefly
                // report an out-of-bounds position. Never reverse back into it.
                if !local(position) {
                    let crossed = here - offset;
                    if crossed.min_element() >= 0. && crossed.max_element() < 256. {
                        return Step::Idle;
                    }
                    return self.finish("Position unavailable");
                }
            } else if !local(position) {
                return self.finish("Position unavailable");
            } else if goal.distance(here) <= ARRIVAL {
                self.reached += 1;
                plan.best = f32::INFINITY;
                plan.last_progress = now;
                plan.turn = None;
                plan.turns = 0;
                continue;
            }
            if plan.last_walk.is_some_and(|t| now.saturating_duration_since(t) < RENEW) {
                return Step::Idle;
            }
            let Some(next) = scene.steer(position, goal) else {
                return self.finish("Path blocked");
            };
            let turn = (next != goal).then_some(next);
            if turn != plan.turn {
                if turn.is_some() {
                    plan.turns += 1;
                    if plan.turns > 16 {
                        return self.finish("Too many detours");
                    }
                }
                plan.best = f32::INFINITY;
                plan.last_progress = now;
                plan.turn = turn;
            }
            let delta = next - here;
            let distance = delta.length();
            // A jittering stationary position must not keep the route alive.
            if distance < plan.best - 0.001 {
                plan.best = distance;
                plan.last_progress = now;
            }
            if now.saturating_duration_since(plan.last_progress) >= STALLED {
                return self.finish("No progress toward waypoint");
            }
            plan.last_walk = Some(now);
            return Step::Walk((delta / distance).extend(0.0));
        }
        self.finish("Walk completed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGION: Option<u64> = Some((12 << 40) | (13 << 8));

    fn point(x: f32, y: f32) -> Value {
        json!({"region":"Demo","grid":[12,13],"position":[x,y,20]})
    }

    fn walking(now: Instant) -> Route {
        let mut route = Route::default();
        let args = json!({"points":[point(0.,0.),point(10.,0.),point(10.,20.)]});
        route
            .start(&args, REGION, "demo", Vec3::ZERO, now, &Default::default())
            .expect("valid set");
        route
    }

    #[test]
    fn invalid_tail_never_starts_a_walk() {
        let mut route = Route::default();
        for invalid in [
            point(256., 0.),
            point(0., -0.1),
            json!({"region":"Demo","grid":[12,14],"position":[1,2,3]}),
            json!({"region":"Other","position":[1,2,3]}),
            json!({"region":"Demo","position":[1,2,4097]}),
            json!({"region":"Demo","position":[1,2]}),
        ] {
            let args = json!({"points":[point(10.,0.),invalid]});
            assert!(
                route
                    .start(&args, REGION, "Demo", Vec3::ZERO, Instant::now(), &Default::default())
                    .is_err()
            );
            assert!(!route.active());
        }
        for bad in [Vec::new(), vec![point(0., 0.); MAX_POINTS + 1]] {
            let args = json!({"points":bad});
            assert!(
                route
                    .start(&args, REGION, "Demo", Vec3::ZERO, Instant::now(), &Default::default())
                    .is_err()
            );
        }
    }

    #[test]
    fn ground_walk_turns_renews_then_stops_once() {
        let t = Instant::now();
        let mut route = walking(t);
        assert_eq!(route.advance(REGION, Vec3::ZERO, t), Step::Walk(Vec3::X));
        assert_eq!(route.status()["current"], 2);
        assert_eq!(route.advance(REGION, Vec3::X, t + RENEW / 2), Step::Idle);
        assert_eq!(route.advance(REGION, Vec3::X * 10., t + RENEW), Step::Walk(Vec3::Y));
        assert_eq!(route.advance(REGION, Vec3::new(10., 19.5, 3.), t + RENEW * 2), Step::Stop);
        assert_eq!(route.advance(REGION, Vec3::ZERO, t + RENEW * 3), Step::Idle);
        assert!(!route.active());
        assert_eq!(route.status()["reason"], "Walk completed");
    }

    #[test]
    fn stale_cancelled_or_stuck_routes_do_not_restart() {
        let t = Instant::now();
        for (region, position, delay) in [
            (None, Vec3::ZERO, RENEW),
            (Some(1), Vec3::ZERO, RENEW),
            (REGION, Vec3::NAN, RENEW),
            (REGION, Vec3::ZERO, STALLED),
            (REGION, Vec3::ZERO, MAX_DURATION),
        ] {
            let mut route = walking(t);
            assert_eq!(route.advance(region, position, t + delay), Step::Stop);
            assert!(!route.active());
        }
        let mut route = walking(t);
        for i in 0..8 {
            assert_eq!(route.advance(REGION, Vec3::ZERO, t + RENEW * i), Step::Walk(Vec3::X));
        }
        assert_eq!(route.advance(REGION, Vec3::ZERO, t + RENEW * 8), Step::Stop);
        assert_eq!(route.status()["reason"], "No progress toward waypoint");
        let mut route = walking(t);
        route.cancel("Stopped");
        assert_eq!(route.advance(REGION, Vec3::ZERO, t), Step::Idle);
    }
}
