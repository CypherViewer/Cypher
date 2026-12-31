//! Bounded observer-side rays against received terrain/water and explicitly
//! selected, currently authorized viewer triangle geometry. These are not solver contacts.
use super::*;
use folderstorm_mcp_bridge::object_properties::{Availability, Frame, Freshness, Observation, Source};
use folderstorm_mcp_bridge::recording::{ProbeConfig, ProbeFrame, ProbeSource};
use glam::DVec3;

use super::terrain_probes::region_at;

#[derive(Clone, Copy)]
struct Ray {
    origin: DVec3,
    direction: Vec3,
    range: f32,
}

impl Ray {
    fn at(self, distance: f32) -> DVec3 {
        self.origin + self.direction.as_dvec3() * f64::from(distance)
    }
}

fn terrain_at(world: &World, region: u64, point: DVec3) -> Option<(f64, Vec3, u64)> {
    let (region, (x, y)) = region_at(world, region, point.x, point.y)?;
    let (height, normal) = region.heightmap.received_surface(x, y)?;
    Some((point.z - f64::from(height), normal, region.handle))
}

fn terrain_hit(ray: Ray, t: f32, normal: Vec3, handle: u64, initial: f64) -> Value {
    json!({"source":"received_terrain_bilinear","availability":"available","status":"hit",
        "distance_m":t,"position_global_m":ray.at(t).to_array(),"normal_global":normal.to_array(),
        "terrain_region_handle":handle,"initial_signed_clearance_m":initial,
        "slope_degrees":normal.z.clamp(0.0,1.0).acos().to_degrees(),"method":if ray.direction.x.abs()<1e-6 && ray.direction.y.abs()<1e-6 {"vertical_bilinear"} else {"sampled_bilinear_bisection"}})
}

fn terrain_ray(world: &World, region: u64, ray: Ray) -> Value {
    let unknown = |reason: &str| json!({"source":"received_terrain_bilinear","availability":"unknown","reason":reason});
    let Some((initial, normal, handle)) = terrain_at(world, region, ray.origin) else {
        return unknown("terrain_origin_unavailable");
    };
    if initial.abs() < 1e-6 {
        return terrain_hit(ray, 0.0, normal, handle, initial);
    }
    // A vertical ray through a received bilinear sample is exact within that height model.
    if ray.direction.x.abs() < 1e-6 && ray.direction.y.abs() < 1e-6 {
        let distance = -initial / f64::from(ray.direction.z);
        if distance >= 0.0 && distance <= f64::from(ray.range) {
            return terrain_hit(ray, distance as f32, normal, handle, initial);
        }
        return json!({"source":"received_terrain_bilinear","availability":"available","status":"no_crossing","initial_signed_clearance_m":initial});
    }
    // At most 256 samples for an oblique ray. A tangential crossing between
    // finite samples can be missed; explicitly report the sampled method.
    let steps = (ray.range / 0.25).ceil().max(1.0) as u32;
    let mut low = 0.0;
    let sign = initial.is_sign_positive();
    for step in 1..=steps {
        let high = ray.range * step as f32 / steps as f32;
        let Some((value, normal, handle)) = terrain_at(world, region, ray.at(high)) else {
            return unknown("terrain_path_not_loaded");
        };
        if value.abs() < 1e-6 {
            return terrain_hit(ray, high, normal, handle, initial);
        }
        if value.is_sign_positive() != sign {
            let mut high = high;
            let mut surface = (normal, handle);
            for _ in 0..10 {
                let mid = (low + high) * 0.5;
                let Some((value, normal, handle)) = terrain_at(world, region, ray.at(mid)) else {
                    return unknown("terrain_path_not_loaded");
                };
                if value.is_sign_positive() == sign {
                    low = mid;
                } else {
                    high = mid;
                    surface = (normal, handle);
                }
            }
            return terrain_hit(ray, high, surface.0, surface.1, initial);
        }
        low = high;
    }
    json!({"source":"received_terrain_bilinear","availability":"available","status":"no_sampled_crossing",
        "initial_signed_clearance_m":initial,"step_max_m":0.25})
}

fn water_ray(world: &World, region: u64, ray: Ray) -> Value {
    let unknown = |reason: &str| json!({"source":"received_region_water_plane","availability":"unknown","reason":reason});
    let Some((here, _)) = region_at(world, region, ray.origin.x, ray.origin.y) else {
        return unknown("water_region_not_loaded");
    };
    let Some(height) = here.info.as_ref().map(|info| info.water_height).filter(|height| height.is_finite()) else {
        return unknown("water_height_not_received");
    };
    let clearance = ray.origin.z - f64::from(height);
    if ray.direction.z.abs() < 1e-6 {
        return unknown("parallel_or_coplanar_with_water_plane");
    }
    let distance = -clearance / f64::from(ray.direction.z);
    let end = ray.at(distance.clamp(0.0, f64::from(ray.range)) as f32);
    if region_at(world, region, end.x, end.y).is_none_or(|(r, _)| r.handle != here.handle) {
        return unknown("water_ray_crosses_region_boundary");
    }
    if distance < 0.0 || distance > f64::from(ray.range) {
        return json!({"source":"received_region_water_plane","availability":"available","status":"no_crossing","initial_signed_clearance_m":clearance});
    }
    json!({"source":"received_region_water_plane","availability":"available","status":"hit","distance_m":distance,
        "position_global_m":end.to_array(),"normal_global":[0.0,0.0,1.0],"initial_signed_clearance_m":clearance})
}

fn relative_speed(world: &World, subject: &Target, candidate: &Target) -> Option<f32> {
    let a = world.objects.get(subject.idx)?;
    let b = world.objects.get(candidate.idx)?;
    if a.parent_id != 0 || b.parent_id != 0 || a.key.region != b.key.region || a.report_timing.is_none() || b.report_timing.is_none() {
        return None;
    }
    let speed = (a.velocity - b.velocity).length();
    speed.is_finite().then_some(speed)
}

fn viewer_ray(
    world: &World,
    renderer: Option<&crate::scene::Scene>,
    subject: &Target,
    candidate: Option<&Target>,
    index: usize,
    ray: Ray,
    now: Instant,
) -> Value {
    let unknown = |reason: &str| json!({"source":"viewer_triangle_geometry","target_index":index,"availability":"unknown","reason":reason});
    let Some(candidate) = candidate else {
        return unknown("target_unavailable_or_not_authorized");
    };
    if subject.root == candidate.root {
        return json!({"source":"viewer_triangle_geometry","target_index":index,"availability":"available","status":"self_excluded"});
    }
    let (Some(renderer), Some((x, y))) = (renderer, world.main_origin()) else {
        return unknown("viewer_geometry_not_available");
    };
    let origin = (ray.origin - DVec3::new(f64::from(x), f64::from(y), 0.0)).as_vec3();
    let Some((lod, stand_in, hit)) = renderer.diagnostic_geometry_ray(world, candidate.idx, (origin, ray.direction), now) else {
        return unknown("viewer_geometry_not_loaded_or_hidden");
    };
    let mut result = json!({"source":"viewer_triangle_geometry","target_index":index,"availability":"available",
        "status":"miss","lod":lod,"stand_in":stand_in,"alpha_tested":false});
    if let Some(hit) = hit.filter(|hit| hit.t.is_finite() && (0.0..=ray.range).contains(&hit.t) && hit.normal.is_finite()) {
        result["status"] = json!("hit");
        result["distance_m"] = json!(hit.t);
        result["position_global_m"] = json!(ray.at(hit.t).to_array());
        result["normal_global"] = json!(hit.normal.to_array());
        result["face"] = json!(hit.face);
        if let Some(o) = world.objects.get(candidate.idx) {
            result["reported_material_code"] = json!(o.prim_material);
        }
        result["relative_speed_m_s"] = json!(relative_speed(world, subject, candidate));
        result["relative_speed_source"] = json!("last_received_same_region_root_velocities");
    }
    result
}

fn probe_rays(config: &ProbeConfig, subject_global: DVec3, rotation: Quat) -> Option<Vec<Ray>> {
    let origin = DVec3::from_array(config.origin_mm.map(|value| value as f64 / 1000.0));
    let direction = Vec3::from_array(config.direction.map(|value| value as f32)).try_normalize()?;
    let (origin, direction) = match config.frame {
        ProbeFrame::PrimLocal => (subject_global + (rotation * origin.as_vec3()).as_dvec3(), rotation * direction),
        ProbeFrame::Global => (origin, direction),
    };
    if origin.distance(subject_global) > 64.0 || !origin.is_finite() || !direction.is_finite() {
        return None;
    }
    let ray = Ray {
        origin,
        direction,
        range: config.range_mm as f32 / 1000.0,
    };
    let mut rays = vec![ray];
    if config.sweep_radius_mm != 0 {
        let radius = config.sweep_radius_mm as f32 / 1000.0;
        let reference = if direction.z.abs() > 0.9 { Vec3::X } else { Vec3::Z };
        let side = direction.cross(reference).normalize();
        let up = direction.cross(side).normalize();
        for offset in [side, -side, up, -up] {
            rays.push(Ray {
                origin: origin + (offset * radius).as_dvec3(),
                ..ray
            });
        }
    }
    Some(rays)
}

pub(super) fn resolve_targets(objects: &mut Objects, world: &World, probe: &ProbeConfig) -> Vec<Option<Target>> {
    let view = super::super::objects::Scene {
        world: Some(world),
        props: &[],
    };
    probe
        .targets
        .iter()
        .map(|id| {
            Uuid::parse_str(id)
                .ok()
                .and_then(|id| objects.prim_or_ask(&view, world, id).ok().flatten())
        })
        .collect()
}

pub(super) fn sample(
    objects: &mut Objects,
    world: &World,
    renderer: Option<&crate::scene::Scene>,
    subject: &Target,
    probes: &[ProbeConfig],
    now: Instant,
) -> Observation {
    if world.rlva.has("showloc") {
        return Observation::unavailable(Availability::PermissionDenied);
    }
    let Some((position, rotation)) = crate::build::replace::region_transform(world, subject.idx) else {
        return Observation::unavailable(Availability::Unknown);
    };
    let Some(root) = world.objects.get(subject.root_idx) else {
        return Observation::unavailable(Availability::Unknown);
    };
    if !rotation.is_normalized() || !position.is_finite() {
        return Observation::unavailable(Availability::Unknown);
    }
    let region = root.key.region;
    let (x, y) = aurora_net::handle_to_origin(region);
    let global = position.as_dvec3() + DVec3::new(f64::from(x), f64::from(y), 0.0);
    // Sample motion first, then limit optional probe work. A single native
    // triangle query cannot be preempted; all subsequent sources report drops.
    let deadline = Instant::now() + Duration::from_millis(2);
    let mut results = Vec::with_capacity(probes.len());
    for probe in probes {
        let targets = resolve_targets(objects, world, probe);
        let Some(rays) = probe_rays(probe, global, rotation) else {
            results.push(json!({"probe_id":probe.probe_id,"availability":"unknown","reason":"origin_outside_subject_reach_or_invalid"}));
            continue;
        };
        let mut observations = Vec::with_capacity(rays.len());
        for ray in rays {
            let mut surfaces = Vec::new();
            for source in &probe.sources {
                match source {
                    ProbeSource::Terrain | ProbeSource::Water if Instant::now() >= deadline => {
                        surfaces.push(json!({"source":source,"availability":"unknown","reason":"probe_cpu_budget"}));
                    }
                    ProbeSource::Terrain => surfaces.push(terrain_ray(world, region, ray)),
                    ProbeSource::Water => surfaces.push(water_ray(world, region, ray)),
                    ProbeSource::ViewerGeometry => {
                        for (index, candidate) in targets.iter().enumerate() {
                            if Instant::now() >= deadline {
                                surfaces.push(json!({"source":"viewer_triangle_geometry","target_index":index,"availability":"unknown","reason":"probe_cpu_budget"}));
                            } else {
                                surfaces.push(viewer_ray(world, renderer, subject, candidate.as_ref(), index, ray, now));
                            }
                        }
                    }
                }
            }
            observations.push(json!({"origin_global_m":ray.origin.to_array(),"direction_global":ray.direction.to_array(),"range_m":ray.range,"surfaces":surfaces}));
        }
        let method = if probe.sweep_radius_mm == 0 {
            "ray"
        } else {
            "sampled_parallel_rays"
        };
        results.push(json!({"probe_id":probe.probe_id,"availability":"available","method":method,"rays":observations}));
    }
    Observation::available(
        json!({"subject_pose":"viewer_stored_composed_region_pose","probes":results}),
        Source::Calculated,
        Freshness::Cached,
        Some(Frame::Global),
    )
}
