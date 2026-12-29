//! Short ground detours around visible solid roots. The grid owns physics.
//! No collision, navmesh, or parcel permissions are inferred from asset data.
use glam::Vec2;

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub min: Vec2,
    pub max: Vec2,
}

impl Bounds {
    fn blocks(self, start: Vec2, end: Vec2) -> bool {
        let mut near = 0.0_f32;
        let mut far = 1.0_f32;
        for axis in 0..2 {
            let delta = end[axis] - start[axis];
            if delta.abs() < 1e-5 {
                if !(self.min[axis]..=self.max[axis]).contains(&start[axis]) {
                    return false;
                }
            } else {
                let a = (self.min[axis] - start[axis]) / delta;
                let b = (self.max[axis] - start[axis]) / delta;
                near = near.max(a.min(b));
                far = far.min(a.max(b));
            }
        }
        near <= far
    }

    fn corners(self) -> [Vec2; 4] {
        // Leave a margin for the 200 ms pulse interval and the turning radius.
        let lo = self.min - Vec2::splat(0.85);
        let hi = self.max + Vec2::splat(0.85);
        [lo, Vec2::new(lo.x, hi.y), hi, Vec2::new(hi.x, lo.y)]
    }
}

/// Find the first corner of the shortest clear local polyline. Bound the
/// visibility graph independently of the number of objects in a busy scene.
pub(super) fn steer(from: Vec2, goal: Vec2, mut obstacles: Vec<Bounds>) -> Option<Vec2> {
    if !obstacles.iter().any(|b| b.blocks(from, goal)) {
        return Some(goal);
    }
    if obstacles.len() > 64 {
        return None;
    }
    obstacles.sort_by(|a, b| {
        let distance = |r: &Bounds| from.distance_squared(from.clamp(r.min, r.max));
        distance(a)
            .total_cmp(&distance(b))
            .then_with(|| a.min.x.total_cmp(&b.min.x))
            .then_with(|| a.min.y.total_cmp(&b.min.y))
    });
    let mut nodes = vec![from, goal];
    for rect in obstacles.iter().filter(|r| r.blocks(from, goal)).take(8) {
        nodes.extend(
            rect.corners()
                .into_iter()
                .filter(|p| p.min_element() >= 0.6 && p.max_element() <= 255.4 && from.distance_squared(*p) > 0.25),
        );
    }
    let mut cost = vec![f32::INFINITY; nodes.len()];
    let mut first = vec![0; nodes.len()];
    let mut visited = vec![false; nodes.len()];
    cost[0] = 0.;
    loop {
        let u = (0..nodes.len())
            .filter(|&i| !visited[i] && cost[i].is_finite())
            .min_by(|&a, &b| cost[a].total_cmp(&cost[b]))?;
        if u == 1 {
            return Some(nodes[first[u]]);
        }
        visited[u] = true;
        for v in 1..nodes.len() {
            if visited[v] {
                continue;
            }
            let next = cost[u] + nodes[u].distance(nodes[v]);
            if next < cost[v] && !obstacles.iter().any(|r| r.blocks(nodes[u], nodes[v])) {
                first[v] = if u == 0 { v } else { first[u] };
                cost[v] = next;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detours_around_a_box_and_refuses_a_blocked_target() {
        let start = Vec2::new(10., 12.);
        let end = Vec2::new(20., 12.);
        let wall = Bounds {
            min: Vec2::new(12., 10.),
            max: Vec2::new(15., 14.),
        };
        let corner = steer(start, end, vec![wall]).expect("clear corner");
        assert!(!wall.blocks(start, corner));
        assert_ne!(corner, end);
        let next = steer(corner, end, vec![wall]).expect("clear second leg");
        assert!(!wall.blocks(corner, next));
        assert_eq!(steer(next, end, vec![wall]), Some(end));
        assert_eq!(steer(start, Vec2::new(13., 12.), vec![wall]), None);
        assert_eq!(steer(start, end, vec![wall; 65]), None);
        assert_eq!(steer(start, end, vec![]), Some(end));
    }
}
