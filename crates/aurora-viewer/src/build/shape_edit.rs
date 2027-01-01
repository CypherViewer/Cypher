//! Shared numeric Build shape conversion for browser and MCP callers.
use super::ui::object::{types, ui_from_volume, volume_from_ui};
use aurora_prim::VolumeParams;
use serde_json::{Value, json};

const LOCKED: &str = "This object cannot be edited.";
const INVALID: &str = "Invalid build values.";

pub(crate) fn normal_prim(v: &VolumeParams) -> bool {
    if v.sculpt.is_some() {
        return false;
    }
    let ui = ui_from_volume(v);
    ui.ty <= 6 && volume_from_ui(&ui, ui.ty, false).to_raw() == v.to_raw()
}

pub(crate) fn geometry(v: &VolumeParams) -> Value {
    let u = ui_from_volume(v);
    json!({"name":types()[u.ty].0,"type":u.ty,"angle":if u.ty<3 {180} else {360},
        "cut":u.cut,"hollow":[u.hollow],"twist":u.twist,"slice":u.adv_cut,"hole":[u.hole],
        "top":u.top_size,"shear":u.shear,"skew":[u.skew],"taper":u.taper,
        "radius":[u.radius],"turns":[u.revolutions]})
}

/// Native Object panel base-type transition. The caller handles the separate
/// sculpt parameter block; mesh and flexible conversions are refused there.
pub(crate) fn convert_sculpt_base(volume: &VolumeParams, base: &str) -> Result<VolumeParams, &'static str> {
    let mut ui = ui_from_volume(volume);
    let previous = ui.ty;
    ui.ty = match base {
        "box" => 0,
        "cylinder" => 1,
        "prism" => 2,
        "sphere" => 3,
        "torus" => 4,
        "tube" => 5,
        "ring" => 6,
        "sculpt" => 7,
        _ => return Err(INVALID),
    };
    if previous == ui.ty {
        return Err("No measurable change.");
    }
    let mut result = volume_from_ui(&ui, previous, false).to_raw().to_params();
    result.constrain();
    Ok(result)
}

pub(crate) fn reshape(volume: &VolumeParams, changes: &Value) -> Result<VolumeParams, &'static str> {
    if !normal_prim(volume) {
        return Err(LOCKED);
    }
    let mut u = ui_from_volume(volume);
    if let Some(base) = changes.get("base_type") {
        if changes.as_object().is_none_or(|fields| fields.len() != 1) {
            return Err("Reinspect the new base type before editing numeric controls.");
        }
        let previous = u.ty;
        u.ty = match base.as_str() {
            Some("box") => 0,
            Some("cylinder") => 1,
            Some("prism") => 2,
            Some("sphere") => 3,
            Some("torus") => 4,
            Some("tube") => 5,
            Some("ring") => 6,
            _ => return Err(INVALID),
        };
        if previous == u.ty {
            return Err("No measurable change.");
        }
        let raw = volume_from_ui(&u, previous, false).to_raw();
        let mut result = raw.to_params();
        result.constrain();
        if !normal_prim(&result) || result.to_raw() != raw || ui_from_volume(&result).ty != u.ty {
            return Err(INVALID);
        }
        return Ok(result);
    }
    let angle = if u.ty < 3 { 180.0 } else { 360.0 };
    for (k, v) in changes.as_object().ok_or(INVALID)? {
        if k == "hole" {
            use aurora_prim::params::{LL_PCODE_HOLE_CIRCLE, LL_PCODE_HOLE_SAME, LL_PCODE_HOLE_SQUARE, LL_PCODE_HOLE_TRIANGLE};
            let [code]: [u8; 1] = serde_json::from_value(v.clone()).map_err(|_| INVALID)?;
            if !matches!(
                code,
                LL_PCODE_HOLE_SAME | LL_PCODE_HOLE_CIRCLE | LL_PCODE_HOLE_SQUARE | LL_PCODE_HOLE_TRIANGLE
            ) {
                return Err(INVALID);
            }
            u.hole = code;
            continue;
        }
        // Bounds and shape-specific labels follow build::ui::object's
        // numeric controls. Conversion and quantization still happen there.
        if matches!(k.as_str(), "hollow" | "skew" | "radius" | "turns") {
            let [p]: [f32; 1] = serde_json::from_value(v.clone()).map_err(|_| INVALID)?;
            match k.as_str() {
                "hollow" if (0.0..=95.0).contains(&p) => u.hollow = p,
                "skew" if p.abs() <= 0.95 => u.skew = p,
                "radius" if p.abs() <= 1.0 => u.radius = p,
                "turns" if (1.0..=4.0).contains(&p) => u.revolutions = p,
                _ => return Err(INVALID),
            }
            continue;
        }
        let [a, b]: [f32; 2] = serde_json::from_value(v.clone()).map_err(|_| INVALID)?;
        if !a.is_finite() || !b.is_finite() {
            return Err(INVALID);
        }
        match k.as_str() {
            "twist" if a.abs() <= angle && b.abs() <= angle => u.twist = (a, b),
            "shear" if a.abs() <= 0.5 && b.abs() <= 0.5 => u.shear = [a, b],
            "taper" if u.ty != 0 && a.abs() <= 1.0 && b.abs() <= 1.0 => u.taper = [a, b],
            "top"
                if match u.ty {
                    0..=2 => a.abs() <= 1.0 && b.abs() <= 1.0,
                    3 => (0.0..=1.0).contains(&a) && (0.0..=1.0).contains(&b),
                    4..=6 => (0.05..=1.0).contains(&a) && (0.05..=0.5).contains(&b),
                    _ => false,
                } =>
            {
                u.top_size = [a, b]
            }
            "slice" | "cut" if a >= 0.0 && b <= 1.0 && b - a >= 0.019999 => {
                if k == "cut" {
                    u.cut = (a, b)
                } else {
                    u.adv_cut = (a, b)
                }
            }
            _ => return Err(INVALID),
        }
    }
    if changes.get("hole").is_some() && u.hollow <= 0.0 {
        return Err(INVALID);
    }
    let raw = volume_from_ui(&u, u.ty, false).to_raw();
    if raw == volume.to_raw() {
        return Err("No measurable change.");
    }
    // The simulation stores a packed shape. Preview what that shape
    // actually means, including quantized angles and constrained hollow.
    let mut result = raw.to_params();
    result.constrain();
    if !normal_prim(&result) || result.to_raw() != raw || ui_from_volume(&result).ty != u.ty {
        return Err(INVALID);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_sculpt_base_transitions_use_the_object_panel_shape_conversion() {
        let cube = crate::build::shapes::shapes()[0].raw().to_params();
        let mut sculpt = convert_sculpt_base(&cube, "sculpt").expect("sculpt native shape");
        sculpt.sculpt = Some(crate::build::edits::SCULPT_DEFAULT);
        assert_eq!(ui_from_volume(&sculpt).ty, 7);
        let cylinder = convert_sculpt_base(&sculpt, "cylinder").expect("parametric conversion");
        assert!(cylinder.sculpt.is_none());
        assert_eq!(ui_from_volume(&cylinder).ty, 1);
    }
}
