//! Native numeric primitive shape edits: one exact permitted prim.
use super::*;
use crate::build::shape_edit;
use crate::world::objects::Object;

pub(super) fn supported(o: &Object) -> bool {
    o.pcode == aurora_prim::params::LL_PCODE_VOLUME && !o.has_flexible_path() && shape_edit::normal_prim(&o.volume)
}

pub(super) fn native_editable(o: &Object) -> bool {
    supported(o)
        || o.pcode == aurora_prim::params::LL_PCODE_VOLUME && !o.has_flexible_path() && o.volume.sculpt.is_some() && !o.volume.is_mesh()
}

impl Building {
    pub(super) fn plan_shape(&self, args: &Value, objects: &Objects, cx: &Ctx, now: Instant, at_send: bool) -> Result<Planned, ToolError> {
        let world = world(cx)?;
        let args = known(args, &["object_id", "revision", "changes"])?;
        let t = self.editable(objects, cx, args, now, at_send, EditAuthority::Modify)?;
        let props = objects
            .permissions(t.object)
            .ok_or_else(|| stale("read build_object_get with permissions=true first"))?;
        let revision = text(args, "revision")?;
        if !self
            .revisions
            .iter()
            .any(|r| r.id == revision && r.permissions == Some(PermissionStamp::from_props(props)))
        {
            return Err(stale("object permission context changed; read with permissions=true again"));
        }
        let o = world.objects.get(t.idx).ok_or_else(|| stale("object left the region"))?;
        let changes = args
            .get("changes")
            .ok_or_else(|| invalid("give changes in native Build controls"))?;
        if changes.get("base_type").is_some_and(|v| v == "sculpt") || o.volume.sculpt.is_some() {
            return self.plan_sculpt_shape(cx, world, &t, o, changes, objects);
        }
        if !supported(o) {
            return Err(not_allowed("shape edits require a standard non-flexible parametric prim"));
        }
        let volume = shape_edit::reshape(&o.volume, changes).map_err(invalid)?;
        let shape = volume.to_raw();
        let command = BuildCmd::SetShape {
            handle: t.handle,
            local_ids: vec![t.local_id],
            shape,
        };
        if !world.rlva_allows_build(&command) {
            return Err(not_allowed("RLVa refuses this object shape edit"));
        }
        let name = objects.prim_name(&cx.objects, t.object);
        let summary = aurora_i18n::tr!("fs-mcp-ask-build-shape", object = label(world, &name));
        let reply = json!({
            "object_id": t.object,
            "geometry_controls": shape_edit::geometry(&volume),
            "previous_face_count": face_count(world, t.idx),
            "expected_geometry_face_count": aurora_prim::volume::num_faces(&volume),
            "next": "Reinspect the prim and every affected face before applying surface edits; face indices may change."
        });
        Ok(build_work(
            Send {
                tool: SHAPE,
                object: t.object,
                command,
                followups: Vec::new(),
                expect: Expect::Shape {
                    expected: shape,
                    previous_serial: o.full_update_serial,
                },
            },
            summary.to_string(),
            reply,
        ))
    }
}

impl Building {
    fn plan_sculpt_shape(
        &self,
        cx: &Ctx,
        world: &World,
        target: &Target,
        object: &Object,
        changes: &Value,
        objects: &Objects,
    ) -> Result<Planned, ToolError> {
        use aurora_prim::extra::{PARAMS_SCULPT, pack_sculpt};
        use aurora_prim::params::{LL_SCULPT_FLAG_INVERT, LL_SCULPT_FLAG_MIRROR, LL_SCULPT_TYPE_MASK};
        if object.pcode != aurora_prim::params::LL_PCODE_VOLUME
            || object.volume.is_mesh()
            || object.has_flexible_path()
            || object.full_update_serial == 0
        {
            return Err(not_allowed(
                "native sculpt controls require a received non-flexible non-mesh volume",
            ));
        }
        let patch = known(changes, &["base_type", "sculpt_texture_item", "sculpt_type", "mirror", "invert"])?;
        let existing = object.extra.sculpt;
        let sculpt;
        let mut shape = object.volume.to_raw();
        if let Some(base) = patch.get("base_type") {
            if patch.len() != 1 {
                return Err(invalid("set the base type alone then reinspect"));
            }
            let base = base.as_str().ok_or_else(|| invalid("give a native base type"))?;
            if existing.is_none() && !supported(object) {
                return Err(not_allowed("unsupported current parametric geometry"));
            }
            shape = shape_edit::convert_sculpt_base(&object.volume, base).map_err(invalid)?.to_raw();
            sculpt = if base == "sculpt" {
                Some(crate::build::edits::SCULPT_DEFAULT)
            } else {
                None
            };
        } else {
            let mut value = existing.ok_or_else(|| not_allowed("convert to a sculpted prim first"))?;
            if patch.is_empty() {
                return Err(invalid("give at least one sculpt setting"));
            }
            if patch.contains_key("sculpt_texture_item") {
                value.texture = asset_item(cx, world, uuid(patch, "sculpt_texture_item")?, AT_TEXTURE, "sculpt texture")?;
            }
            if let Some(kind) = patch.get("sculpt_type") {
                let kind =
                    kind.as_u64()
                        .filter(|kind| (1..=4).contains(kind))
                        .ok_or_else(|| invalid("sculpt type must be sphere, torus, plane or cylinder code 1-4"))? as u8;
                value.sculpt_type = (value.sculpt_type & !LL_SCULPT_TYPE_MASK) | kind;
            }
            for (key, bit) in [("mirror", LL_SCULPT_FLAG_MIRROR), ("invert", LL_SCULPT_FLAG_INVERT)] {
                if let Some(flag) = patch.get(key) {
                    if flag.as_bool().ok_or_else(|| invalid("sculpt flag must be boolean"))? {
                        value.sculpt_type |= bit;
                    } else {
                        value.sculpt_type &= !bit;
                    }
                }
            }
            sculpt = Some(value);
        }
        if shape == object.volume.to_raw() && sculpt == existing {
            return Err(invalid("no measurable sculpt change"));
        }
        let data = pack_sculpt(&sculpt.or(existing).unwrap_or(crate::build::edits::SCULPT_DEFAULT));
        let command = BuildCmd::SetExtraParam {
            handle: target.handle,
            local_id: target.local_id,
            param_type: PARAMS_SCULPT,
            in_use: sculpt.is_some(),
            data,
        };
        let followups = if shape != object.volume.to_raw() {
            vec![BuildCmd::SetShape {
                handle: target.handle,
                local_ids: vec![target.local_id],
                shape,
            }]
        } else {
            Vec::new()
        };
        if !world.rlva_allows_build(&command) || followups.iter().any(|command| !world.rlva_allows_build(command)) {
            return Err(not_allowed("RLVa refuses sculpt edit"));
        }
        let name = objects.prim_name(&cx.objects, target.object);
        let summary = aurora_i18n::tr!("fs-mcp-ask-build-shape", object = label(world, &name));
        Ok(build_work(
            Send {
                tool: SHAPE,
                object: target.object,
                command,
                followups,
                expect: Expect::SculptShape {
                    expected: shape,
                    sculpt,
                    previous_serial: object.full_update_serial,
                },
            },
            summary.to_string(),
            json!({"object_id":target.object,"sculpt_type":sculpt.map(|s|s.kind()),"mirror":sculpt.map(|s|s.sculpt_type & LL_SCULPT_FLAG_MIRROR!=0),"invert":sculpt.map(|s|s.sculpt_type & LL_SCULPT_FLAG_INVERT!=0),"next":"Reinspect the shape and affected faces."}),
        ))
    }
}
