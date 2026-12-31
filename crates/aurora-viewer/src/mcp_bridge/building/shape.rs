//! Native numeric primitive shape edits: one exact permitted prim.
use super::*;
use crate::build::shape_edit;
use crate::world::objects::Object;

pub(super) fn supported(o: &Object) -> bool {
    o.pcode == aurora_prim::params::LL_PCODE_VOLUME && !o.has_flexible_path() && shape_edit::normal_prim(&o.volume)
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
        if !supported(o) {
            return Err(not_allowed("shape edits require a standard non-flexible parametric prim"));
        }
        let changes = args
            .get("changes")
            .ok_or_else(|| invalid("give changes in native Build controls"))?;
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
