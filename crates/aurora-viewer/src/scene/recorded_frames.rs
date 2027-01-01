//! Rigid prim model observations from the CPU draw records that the
//! renderer is preparing for a native primary packet. These are local model
//! matrices, not evidence of GPU visibility, occlusion or display scanout.
use super::{GeomKey, Pass, Scene, anchors};
use crate::world::World;
use aurora_prim::params::LL_PCODE_VOLUME;
use aurora_render::{Renderer, flags};
use glam::{Mat4, Quat, Vec3};
use uuid::Uuid;

#[derive(Clone, Copy, Debug)]
pub(crate) struct RecordedRigidPose {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Scene {
    /// The packet's own selected rigid geometry records, keyed only to local
    /// recording ordinals. Raw record identifiers never leave the worker.
    pub(crate) fn diagnostic_record_map(&self, world: &World, renderer: &Renderer, objects: &[Uuid]) -> Vec<(u32, u8)> {
        let mut records = Vec::new();
        for (index, object) in objects.iter().copied().enumerate() {
            if self.recorded_rigid_pose(world, renderer, object).is_none() {
                continue;
            }
            let Some(idx) = world.objects.index_of_uuid(&object) else {
                continue;
            };
            let Some(gpu) = self.gpu.get(idx) else {
                continue;
            };
            for face in &gpu.faces {
                if face.pass == Pass::Hidden || face.first_person_hidden || face.fully_transparent() {
                    continue;
                }
                if let Some(record) = face.record.checked_add(1) {
                    records.push((record, (index + 1) as u8));
                }
            }
        }
        records.sort_unstable();
        records.dedup();
        records
    }
    /// The actual model of an authorized selected rigid prim in its region
    /// coordinates. Authorization of the specific target remains the caller's
    /// responsibility. The caller pairs the result with the submitted packet.
    pub(crate) fn recorded_rigid_pose(&self, world: &World, renderer: &Renderer, object: Uuid) -> Option<RecordedRigidPose> {
        if world.rlva.has("showloc") {
            return None;
        }
        let idx = world.objects.index_of_uuid(&object)?;
        let prim = world.objects.get(idx)?;
        let gpu = self.gpu.get(idx)?;
        let key = gpu.geom?;
        let root = world.objects.get(world.objects.linkset_root(idx))?;
        if prim.pcode != LL_PCODE_VOLUME
            || prim.is_avatar()
            || prim.is_attachment()
            || prim.is_flexible()
            || prim.extra.reflection_probe.is_some()
            || root.parent_id != 0
            || root.is_attachment()
            || gpu.is_avatar
            || gpu.hud
            || gpu.owner_avatar.is_some()
            || gpu.rigged
            || gpu.hidden
            || gpu.unseen
            || gpu.parcel_hidden
            || gpu.rlva_hidden
            || gpu.first_person_hidden
            || gpu.stand_in.is_some()
            || !gpu.geometry_built()
            || self.geom_ready(&key).is_none()
            || !world.regions.contains_key(&prim.key.region)
            || !world.parcel_object_visible(idx)
            || !world.rlva_object_visible(idx)
        {
            return None;
        }
        match key {
            GeomKey::Prim { .. } | GeomKey::Sculpt { .. } => {}
            // A mesh's optional bind-shape correction changes its geometry
            // matrix relative to its prim placement. Do not infer a prim pose.
            GeomKey::Mesh { id, .. } if self.meshes.unbind(&id).is_none() => {}
            _ => return None,
        }
        let anchor = self.anchors.of(idx);
        // Rigid scene movers (including their linked children) use the same
        // actual palette/model composition as the vertex shader. Skeleton or
        // attachment anchors are outside this contract.
        let placement = match anchor {
            Some(a) if a.slot == anchors::MOVER => Mat4::from_cols_array_2d(self.palettes.get(a.matrix as usize)?),
            Some(_) => return None,
            None => Mat4::IDENTITY,
        };
        let expected_slot = u32::try_from(idx).ok()?.checked_add(1)?;
        let mut agreed = None;
        for face in &gpu.faces {
            if face.pass == Pass::Hidden || face.fully_transparent() || face.first_person_hidden {
                continue;
            }
            if face.layer.is_some() || face.system.is_some() || face.cmd.index_count == 0 || face.cmd.record != face.record {
                return None;
            }
            let record = renderer.records.get(face.record)?;
            if record.identity[1] != expected_slot
                || record.identity[0] != aurora_render::oit_tie(*object.as_bytes(), u32::from(face.te_index))
                || record.flags[0] & flags::SKINNED != 0
                || record.anchor() != anchor.map(|a| a.matrix)
            {
                return None;
            }
            let model = placement * Mat4::from_cols_array_2d(&record.model);
            if agreed.is_some_and(|prior| prior != model) {
                return None;
            }
            agreed = Some(model);
        }
        pose_from_model(agreed?, world.region_offset(prim.key.region)?)
    }
}

/// Validate an affine, positively scaled rigid transform before decomposing.
/// Degenerate, mirrored, sheared or nonfinite matrices are unavailable.
fn pose_from_model(model: Mat4, region_offset: Vec3) -> Option<RecordedRigidPose> {
    if !model.is_finite()
        || !region_offset.is_finite()
        || model.x_axis.w.abs() > 1e-5
        || model.y_axis.w.abs() > 1e-5
        || model.z_axis.w.abs() > 1e-5
        || (model.w_axis.w - 1.0).abs() > 1e-5
    {
        return None;
    }
    let x = model.x_axis.truncate();
    let y = model.y_axis.truncate();
    let z = model.z_axis.truncate();
    let lengths = Vec3::new(x.length(), y.length(), z.length());
    if !lengths.is_finite() || lengths.min_element() <= 1e-6 {
        return None;
    }
    let (x, y, z) = (x / lengths.x, y / lengths.y, z / lengths.z);
    if x.dot(y).abs() > 1e-4 || x.dot(z).abs() > 1e-4 || y.dot(z).abs() > 1e-4 || x.cross(y).dot(z) < 0.9999 {
        return None;
    }
    let (scale, rotation, translation) = model.to_scale_rotation_translation();
    let position = translation - region_offset;
    if !scale.is_finite() || scale.min_element() <= 0.0 || !rotation.is_finite() || !position.is_finite() {
        return None;
    }
    Some(RecordedRigidPose {
        position,
        rotation: rotation.normalize(),
        scale,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_model_decomposes_rigid_mover_and_region_offset() {
        let region = Vec3::new(256.0, -512.0, 0.0);
        let rotation = Quat::from_rotation_z(0.7);
        let scale = Vec3::new(2.0, 0.5, 3.0);
        let local = Vec3::new(1.0, 3.0, -0.5);
        let anchor = Mat4::from_rotation_translation(rotation, region + Vec3::new(12.0, 45.0, 5.0));
        let model = anchor * Mat4::from_scale_rotation_translation(scale, Quat::IDENTITY, local);
        let pose = pose_from_model(model, region).expect("rigid pose");
        assert!(pose.position.abs_diff_eq(Vec3::new(12.0, 45.0, 5.0) + rotation * local, 1e-4));
        assert!(pose.scale.abs_diff_eq(scale, 1e-5));
        assert!(pose.rotation.dot(rotation).abs() > 0.99999);
    }

    #[test]
    fn recorded_model_refuses_degenerate_sheared_mirrored_and_nonfinite_matrices() {
        assert!(pose_from_model(Mat4::from_scale(Vec3::new(0.0, 1.0, 1.0)), Vec3::ZERO).is_none());
        assert!(pose_from_model(Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)), Vec3::ZERO).is_none());
        let mut shear = Mat4::IDENTITY;
        shear.y_axis.x = 0.3;
        assert!(pose_from_model(shear, Vec3::ZERO).is_none());
        let mut perspective = Mat4::IDENTITY;
        perspective.z_axis.w = 0.1;
        assert!(pose_from_model(perspective, Vec3::ZERO).is_none());
        let mut invalid = Mat4::IDENTITY;
        invalid.w_axis.x = f32::NAN;
        assert!(pose_from_model(invalid, Vec3::ZERO).is_none());
    }
}
