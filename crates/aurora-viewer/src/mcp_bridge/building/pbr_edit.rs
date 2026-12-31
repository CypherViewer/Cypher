//! Scoped PBR overrides. Asset identities remain internal to the native edit.
use super::*;
use aurora_assets::material::{AlphaMode, OVERRIDE_NULL_UUID, PbrOverride};

const SLOTS: [&str; 4] = ["base_color", "normal", "metallic_roughness", "emissive"];

pub(super) fn describe(over: &PbrOverride) -> Value {
    let textures: Map<String, Value> = SLOTS
        .into_iter()
        .zip(over.textures)
        .map(|(slot, id)| {
            (
                slot.into(),
                json!(if id.is_nil() {
                    "inherited"
                } else if id == OVERRIDE_NULL_UUID {
                    "removed"
                } else {
                    "overridden"
                }),
            )
        })
        .collect();
    let transforms: Map<String, Value> = SLOTS
        .into_iter()
        .zip(over.transforms)
        .map(|(slot, t)| (slot.into(), json!({"scale":t.scale,"offset":t.offset,"rotation":t.rotation})))
        .collect();
    json!({"base_color":over.base_color_factor,"emissive":over.emissive_factor,
        "metallic":over.metallic_factor,"roughness":over.roughness_factor,"alpha_cutoff":over.alpha_cutoff,
        "alpha_mode":over.alpha_mode.map(|m| match m {AlphaMode::Opaque=>"opaque",AlphaMode::Blend=>"blend",AlphaMode::Mask=>"mask"}),
        "double_sided":over.double_sided,"textures":textures,"transforms":transforms})
}

pub(super) fn patch(cx: &Ctx, world: &World, mut over: PbrOverride, value: &Value) -> Result<PbrOverride, ToolError> {
    let args = known(
        value,
        &[
            "base_color",
            "emissive",
            "metallic",
            "roughness",
            "alpha_cutoff",
            "alpha_mode",
            "double_sided",
            "textures",
            "transforms",
        ],
    )?;
    if args.is_empty() {
        return Err(invalid("give at least one PBR override"));
    }
    macro_rules! scalar {
        ($key:literal, $field:ident) => {
            if let Some(value) = args.get($key) {
                over.$field = if value.is_null() {
                    None
                } else {
                    number(args, $key, 0.0, 1.0)?
                };
            }
        };
    }
    macro_rules! color {
        ($key:literal, $field:ident, $n:literal) => {
            if let Some(value) = args.get($key) {
                over.$field = if value.is_null() {
                    None
                } else {
                    numbers::<$n>(args, $key, 0.0, 1.0)?
                };
            }
        };
    }
    color!("base_color", base_color_factor, 4);
    color!("emissive", emissive_factor, 3);
    scalar!("metallic", metallic_factor);
    scalar!("roughness", roughness_factor);
    scalar!("alpha_cutoff", alpha_cutoff);
    if let Some(value) = args.get("alpha_mode") {
        over.alpha_mode = if value.is_null() {
            None
        } else {
            Some(match value.as_str() {
                Some("opaque") => AlphaMode::Opaque,
                Some("blend") => AlphaMode::Blend,
                Some("mask") => AlphaMode::Mask,
                _ => return Err(invalid("alpha_mode must be opaque, blend, mask or null")),
            })
        };
    }
    if let Some(value) = args.get("double_sided") {
        over.double_sided = if value.is_null() {
            None
        } else {
            Some(value.as_bool().ok_or_else(|| invalid("double_sided must be boolean or null"))?)
        };
    }
    if let Some(value) = args.get("textures") {
        let textures = known(value, &SLOTS)?;
        for (index, slot) in SLOTS.into_iter().enumerate() {
            if let Some(value) = textures.get(slot) {
                over.textures[index] = if value.is_null() {
                    Uuid::nil()
                } else if value.as_str() == Some("remove") {
                    OVERRIDE_NULL_UUID
                } else {
                    let item = uuid(textures, slot)?;
                    asset_item(cx, world, item, AT_TEXTURE, "texture")?
                };
            }
        }
    }
    if let Some(value) = args.get("transforms") {
        let transforms = known(value, &SLOTS)?;
        for (index, slot) in SLOTS.into_iter().enumerate() {
            if let Some(value) = transforms.get(slot) {
                if value.is_null() {
                    over.transforms[index] = Default::default();
                    continue;
                }
                let patch = known(value, &["scale", "offset", "rotation"])?;
                let transform = &mut over.transforms[index];
                if let Some(scale) = numbers::<2>(patch, "scale", -100.0, 100.0)? {
                    transform.scale = scale;
                }
                if let Some(offset) = numbers::<2>(patch, "offset", -1.0, 1.0)? {
                    transform.offset = offset;
                }
                if let Some(rotation) = number(patch, "rotation", -std::f32::consts::TAU, std::f32::consts::TAU)? {
                    transform.rotation = rotation;
                }
            }
        }
    }
    Ok(over)
}

/// LL's override transport nudges default-valued explicit overrides by epsilon.
/// Preserve the distinction between inherited and explicit values while allowing
/// that wire-level quantization and small transform differences.
pub(super) fn seen(wanted: &PbrOverride, observed: &PbrOverride) -> bool {
    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() <= 1e-5
    }
    fn optional<T>(a: Option<T>, b: Option<T>, matches: impl FnOnce(T, T) -> bool) -> bool {
        match (a, b) {
            (None, None) => true,
            (Some(a), Some(b)) => matches(a, b),
            _ => false,
        }
    }
    wanted.textures == observed.textures
        && optional(wanted.base_color_factor, observed.base_color_factor, |a, b| {
            a.into_iter().zip(b).all(|(a, b)| near(a, b))
        })
        && optional(wanted.emissive_factor, observed.emissive_factor, |a, b| {
            a.into_iter().zip(b).all(|(a, b)| near(a, b))
        })
        && optional(wanted.metallic_factor, observed.metallic_factor, near)
        && optional(wanted.roughness_factor, observed.roughness_factor, near)
        && optional(wanted.alpha_cutoff, observed.alpha_cutoff, near)
        && wanted.alpha_mode == observed.alpha_mode
        && wanted.double_sided == observed.double_sided
        && wanted.transforms.iter().zip(&observed.transforms).all(|(a, b)| {
            a.scale
                .into_iter()
                .zip(b.scale)
                .chain(a.offset.into_iter().zip(b.offset))
                .all(|(a, b)| near(a, b))
                && near(a.rotation, b.rotation)
        })
}
