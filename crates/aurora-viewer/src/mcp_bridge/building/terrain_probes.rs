//! Diagnostic terrain-only signed clearance at a prim's scale-box bottom.
use super::*;
use crate::world::Region;
use folderstorm_mcp_bridge::object_properties::{Availability, Frame, Freshness, Observation, Source};

pub(super) fn region_coordinates(region: &Region, x: f64, y: f64) -> Option<(f32, f32)> {
    let (base_x, base_y) = aurora_net::handle_to_origin(region.handle);
    let (x, y) = (x - f64::from(base_x), y - f64::from(base_y));
    (x >= 0.0 && y >= 0.0 && x < f64::from(region.heightmap.size_x) && y < f64::from(region.heightmap.size_y))
        .then_some((x as f32, y as f32))
}

pub(super) fn region_at(world: &World, root_region: u64, x: f64, y: f64) -> Option<(&Region, (f32, f32))> {
    world
        .regions
        .get(&root_region)
        .and_then(|region| region_coordinates(region, x, y).map(|local| (region, local)))
        .or_else(|| {
            world
                .regions
                .values()
                .filter_map(|region| region_coordinates(region, x, y).map(|local| (region, local)))
                .min_by_key(|(region, _)| region.handle)
        })
}

fn probe(world: &World, root_region: u64, label: &str, offset: Vec3, global: [f64; 3]) -> Value {
    let [x, y, z] = global;
    let region = region_at(world, root_region, x, y);
    let mut result = json!({"label":label,"local_offset_m":offset.to_array(),"origin_global_m":global,"availability":"unknown"});
    let Some((region, (lx, ly))) = region else {
        result["reason"] = json!("terrain_region_not_loaded");
        return result;
    };
    result["terrain_region_handle"] = json!(region.handle);
    if let Some(water) = region
        .info
        .as_ref()
        .map(|info| info.water_height)
        .filter(|height| height.is_finite())
    {
        result["water_height_m"] = json!(water);
        result["water_clearance_m"] = json!(z - f64::from(water));
    }
    let Some((height, normal)) = region.heightmap.received_surface(lx, ly) else {
        result["reason"] = json!("terrain_patch_or_border_incomplete");
        return result;
    };
    let clearance = z - f64::from(height);
    result["availability"] = json!("available");
    result["terrain_global_m"] = json!([x, y, f64::from(height)]);
    result["terrain_normal_global"] = json!(normal.to_array());
    result["terrain_slope_degrees"] = json!(normal.z.clamp(0.0, 1.0).acos().to_degrees());
    result["signed_clearance_m"] = json!(clearance);
    result["classification"] = json!(if clearance < 0.0 {
        "below_observed_surface"
    } else {
        "at_or_above_observed_surface"
    });
    result
}

pub(super) fn sample(world: &World, target: &Target, region_pose: Option<(Vec3, Quat)>) -> Observation {
    if world.rlva.has("showloc") {
        return Observation::unavailable(Availability::PermissionDenied);
    }
    let (Some((position, rotation)), Some(prim), Some(root)) =
        (region_pose, world.objects.get(target.idx), world.objects.get(target.root_idx))
    else {
        return Observation::unavailable(Availability::Unknown);
    };
    if !rotation.is_normalized() || !prim.scale.is_finite() {
        return Observation::unavailable(Availability::Unknown);
    }
    let half = prim.scale.abs() * 0.5;
    let (ox, oy) = aurora_net::handle_to_origin(root.key.region);
    let corners = [
        ("positive_x_positive_y", Vec3::new(half.x, half.y, -half.z)),
        ("positive_x_negative_y", Vec3::new(half.x, -half.y, -half.z)),
        ("negative_x_positive_y", Vec3::new(-half.x, half.y, -half.z)),
        ("negative_x_negative_y", Vec3::new(-half.x, -half.y, -half.z)),
        ("bottom_center", Vec3::new(0.0, 0.0, -half.z)),
    ];
    let probes: Vec<_> = corners
        .into_iter()
        .map(|(label, offset)| {
            let point = position + rotation * offset;
            let global = [
                f64::from(ox) + f64::from(point.x),
                f64::from(oy) + f64::from(point.y),
                f64::from(point.z),
            ];
            probe(world, root.key.region, label, offset, global)
        })
        .collect();
    Observation::available(
        json!({
            "source_geometry":"received_terrain_bilinear",
            "probe_geometry":"prim_scale_box_bottom",
            "pose":"viewer_stored_composed_region_pose",
            "direction_global":[0,0,-1],
            "probes":probes
        }),
        Source::Calculated,
        Freshness::Cached,
        Some(Frame::Global),
    )
}

/// Derive a numeric triggerable field only when the entire five-point
/// observation is known, so missing terrain cannot look like a clearance.
pub(super) fn minimum_clearance(observation: &Observation) -> Observation {
    if observation.availability != Availability::Available {
        return Observation::unavailable(observation.availability);
    }
    let minimum = observation.value.as_ref().and_then(|data| {
        let probes = data["probes"].as_array().filter(|probes| probes.len() == 5)?;
        probes.iter().try_fold(f64::INFINITY, |minimum, probe| {
            let clearance = probe["signed_clearance_m"].as_f64().filter(|value| value.is_finite())?;
            (probe["availability"] == "available").then_some(minimum.min(clearance))
        })
    });
    minimum.map_or_else(
        || Observation::unavailable(Availability::Unknown),
        |clearance| Observation::available(json!(clearance), Source::Calculated, Freshness::Cached, Some(Frame::Global)),
    )
}
