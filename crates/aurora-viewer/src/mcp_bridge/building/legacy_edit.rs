//! Blinn-Phong edits use the same RenderMaterials PUT body as native Build.
use super::*;
use crate::scene::legacy_mat::{self, LegacyMaterial, alpha_mode};

fn mode_name(mode: u8) -> Option<&'static str> {
    Some(match mode {
        alpha_mode::NONE => "opaque",
        alpha_mode::BLEND => "blend",
        alpha_mode::MASK => "mask",
        alpha_mode::EMISSIVE => "emissive",
        _ => return None,
    })
}

/// Read only non-identifying channels from a currently authorized face.
pub(super) fn describe(world: &World, material_id: Uuid) -> Map<String, Value> {
    let material = world.legacy_materials.peek(&material_id);
    let inherited = material_id.is_nil();
    let fallback = LegacyMaterial::default();
    let Some(material) = material.as_deref().or(inherited.then_some(&fallback)) else {
        return Map::new();
    };
    let mut values = Map::new();
    values.insert(
        "legacy_alpha_mode".into(),
        json!(if inherited {
            Some("inherited")
        } else {
            mode_name(material.diffuse_alpha_mode)
        }),
    );
    values.insert("legacy_alpha_cutoff".into(), json!(material.alpha_cutoff));
    values.insert("legacy_normal_present".into(), json!(!material.normal_map.is_nil()));
    values.insert("legacy_normal_scale".into(), json!(&material.normal_st[..2]));
    values.insert("legacy_normal_offset".into(), json!(&material.normal_st[2..]));
    values.insert("legacy_normal_rotation".into(), json!(material.normal_rot));
    values.insert("legacy_specular_present".into(), json!(!material.specular_map.is_nil()));
    values.insert("legacy_specular_scale".into(), json!(&material.specular_st[..2]));
    values.insert("legacy_specular_offset".into(), json!(&material.specular_st[2..]));
    values.insert("legacy_specular_rotation".into(), json!(material.specular_rot));
    values.insert(
        "legacy_specular_color".into(),
        json!(material.specular_color.map(|channel| f32::from(channel) / 255.0)),
    );
    values.insert("legacy_glossiness".into(), json!(material.specular_exp));
    values.insert("legacy_environment".into(), json!(material.env_intensity));
    values
}

fn map_item(cx: &Ctx, world: &World, patch: &Map<String, Value>, key: &str) -> Result<Option<Uuid>, ToolError> {
    match patch.get(key) {
        None => Ok(None),
        Some(value) if value.is_null() => Ok(Some(Uuid::nil())),
        Some(_) => Ok(Some(asset_item(cx, world, uuid(patch, key)?, AT_TEXTURE, "texture")?)),
    }
}

fn byte(patch: &Map<String, Value>, key: &str) -> Result<Option<u8>, ToolError> {
    patch
        .get(key)
        .map(|value| {
            value
                .as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .ok_or_else(|| invalid(format!("{key} must be a byte (0 to 255)")))
        })
        .transpose()
}

fn transform(patch: &Map<String, Value>, prefix: &str, st: &mut [f32; 4], rotation: &mut f32) -> Result<(), ToolError> {
    if let Some(scale) = numbers::<2>(patch, &format!("{prefix}_scale"), -100.0, 100.0)? {
        st[..2].copy_from_slice(&scale);
    }
    if let Some(offset) = numbers::<2>(patch, &format!("{prefix}_offset"), -1.0, 1.0)? {
        st[2..].copy_from_slice(&offset);
    }
    if let Some(value) = number(patch, &format!("{prefix}_rotation"), -std::f32::consts::TAU, std::f32::consts::TAU)? {
        *rotation = value;
    }
    Ok(())
}

fn patch(cx: &Ctx, world: &World, value: &Value, mut material: LegacyMaterial) -> Result<LegacyMaterial, ToolError> {
    let patch = known(
        value,
        &[
            "normal_item",
            "normal_scale",
            "normal_offset",
            "normal_rotation",
            "specular_item",
            "specular_scale",
            "specular_offset",
            "specular_rotation",
            "specular_color",
            "glossiness",
            "environment",
            "alpha_mode",
            "alpha_cutoff",
        ],
    )?;
    if patch.is_empty() {
        return Err(invalid("give at least one legacy material field"));
    }
    if let Some(id) = map_item(cx, world, patch, "normal_item")? {
        material.normal_map = id;
    }
    if let Some(id) = map_item(cx, world, patch, "specular_item")? {
        material.specular_map = id;
    }
    transform(patch, "normal", &mut material.normal_st, &mut material.normal_rot)?;
    transform(patch, "specular", &mut material.specular_st, &mut material.specular_rot)?;
    if let Some(color) = numbers::<4>(patch, "specular_color", 0.0, 1.0)? {
        material.specular_color = color.map(|value| (value * 255.0).round() as u8);
    }
    if let Some(n) = byte(patch, "glossiness")? {
        material.specular_exp = n;
    }
    if let Some(n) = byte(patch, "environment")? {
        material.env_intensity = n;
    }
    if let Some(n) = byte(patch, "alpha_cutoff")? {
        material.alpha_cutoff = n;
    }
    if let Some(mode) = patch.get("alpha_mode") {
        material.diffuse_alpha_mode = match mode.as_str() {
            Some("opaque") => alpha_mode::NONE,
            Some("blend") => alpha_mode::BLEND,
            Some("mask") => alpha_mode::MASK,
            Some("emissive") => alpha_mode::EMISSIVE,
            _ => return Err(invalid("invalid legacy alpha_mode")),
        };
    }
    // Normalize to the actual fixed point/byte wire representation.
    Ok(LegacyMaterial::from_llsd(&material.to_llsd()))
}

pub(super) fn seen(world: &World, object: &crate::world::objects::Object, faces: &[(u8, Option<LegacyMaterial>)]) -> bool {
    object.te.as_deref().is_some_and(|te| {
        faces.iter().all(|(face, expected)| {
            te.faces.get(usize::from(*face)).is_some_and(|value| match expected {
                None => value.material_id.is_nil(),
                Some(material) => world
                    .legacy_materials
                    .peek(&value.material_id)
                    .is_some_and(|actual| actual.to_llsd() == material.to_llsd()),
            })
        })
    })
}

pub(super) fn plan(
    building: &Building,
    args: &Map<String, Value>,
    objects: &Objects,
    cx: &Ctx,
    now: Instant,
    at_send: bool,
) -> Result<Planned, ToolError> {
    let world = world(cx)?;
    let target = building.editable(objects, cx, args, now, at_send, EditAuthority::Modify)?;
    let (faces, entry) = Building::surface_faces(world, &target, args)?;
    let maximum = world
        .regions
        .get(&target.handle)
        .map_or(50, |region| region.materials_limits.max_per_request);
    if faces.len() > maximum {
        return Err(invalid(format!(
            "region RenderMaterials limit is {maximum} faces per request; use explicit face batches"
        )));
    }

    let object = world.objects.get(target.idx).ok_or_else(|| stale("missing prim"))?;
    if args.contains_key("reset_legacy") && args["reset_legacy"] != true {
        return Err(invalid("reset_legacy must be true"));
    }
    let mut expected = Vec::new();
    let mut puts = Vec::new();
    for &face in &faces {
        if pbr(world, target.idx, face).is_some() {
            return Err(not_allowed("selected PBR face uses a different material editor"));
        }
        let texture = entry.faces.get(usize::from(face)).ok_or_else(|| stale("face topology changed"))?;
        let material = if let Some(value) = args.get("legacy") {
            let diffuse = object.visual_texture_face(usize::from(face)).texture;
            let default = LegacyMaterial {
                diffuse_alpha_mode: cx
                    .legacy_textures
                    .map_or(alpha_mode::NONE, |textures| textures.default_alpha_mode(&diffuse)),
                ..Default::default()
            };
            let baseline = if texture.material_id.is_nil() {
                default.clone()
            } else {
                world
                    .legacy_materials
                    .peek(&texture.material_id)
                    .map(|material| (*material).clone())
                    .ok_or_else(|| err(ErrorCode::NotReady, "wait for received RenderMaterials definition"))?
            };
            let material = patch(cx, world, value, baseline)?;
            let local_diffuse = object
                .local_texture(usize::from(face), crate::world::objects::LocalTextureSlot::Diffuse)
                .is_some();
            (material != default || local_diffuse).then_some(material)
        } else {
            None
        };
        puts.push((face, target.local_id, material.clone()));
        expected.push((face, material));
    }
    let name = objects.prim_name(&cx.objects, target.object);
    let face_label = faces.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
    Ok(build_work(
        Send {
            tool: MATERIAL,
            object: target.object,
            command: BuildCmd::Cap {
                handle: target.handle,
                cap: "RenderMaterials".into(),
                put: true,
                body: legacy_mat::put_body(&puts),
                tag: MATERIAL_TAG + building.tags,
            },
            followups: Vec::new(),
            expect: Expect::LegacyMaterial { faces: expected },
        },
        aurora_i18n::tr!(
            "fs-mcp-ask-build-legacy-material",
            object = label(world, &name),
            face = face_label.as_str()
        )
        .to_string(),
        json!({"object_id":target.object,"faces":faces,"legacy_material":true}),
    ))
}
