//! Native alignment and grid snap over explicit guarded root selections.
use super::*;
use crate::build::align::{Aabb, align_boxes, linkset_box};

impl Building {
    pub(super) fn plan_arrangement(
        &self,
        call: &Pending,
        objects: &Objects,
        cx: &Ctx,
        now: Instant,
        at_send: bool,
    ) -> Result<Planned, ToolError> {
        let world = world(cx)?;
        let align = call.tool == ALIGN;
        let args = if align {
            known(&call.arguments, &["targets", "axis", "direction", "force"])?
        } else {
            known(&call.arguments, &["targets", "grid_resolution"])?
        };
        let selected = args
            .get("targets")
            .and_then(Value::as_array)
            .filter(|targets| ((if align { 2 } else { 1 })..=16).contains(&targets.len()))
            .ok_or_else(|| invalid("provide one to sixteen roots, or two to sixteen for alignment"))?;
        let mut roots = Vec::new();
        let mut seen = HashSet::new();
        let handle = world.main_region.ok_or_else(|| err(ErrorCode::NotReady, "region unavailable"))?;
        for target in selected {
            let target = known(target, &["object_id", "revision"])?;
            let t = self.editable(objects, cx, target, now, at_send, EditAuthority::Transform)?;
            if t.idx != t.root_idx || t.handle != handle || !seen.insert(t.object) {
                return Err(not_allowed("arrangement requires distinct roots in the current region"));
            }
            let props = objects
                .permissions(t.object)
                .ok_or_else(|| stale("read each target with permissions=true"))?;
            let rev = text(target, "revision")?;
            if !self
                .revisions
                .iter()
                .any(|r| r.id == rev && r.permissions == Some(PermissionStamp::from_props(props)))
            {
                return Err(stale("refresh each root's permission revision"));
            }
            roots.push(t);
        }
        let positions = if align {
            let axis = match text(args, "axis")? {
                "x" => 0,
                "y" => 1,
                "z" => 2,
                _ => return Err(invalid("axis must be x, y or z")),
            };
            let direction = match text(args, "direction")? {
                "min" => 1.0,
                "max" => -1.0,
                _ => return Err(invalid("direction must be min or max")),
            };
            let force = boolean(args, "force")?;
            let boxes = roots
                .iter()
                .map(|root| linkset_box(world, root.idx, now).ok_or_else(|| stale("linkset bounds unavailable")))
                .collect::<Result<Vec<_>, _>>()?;
            let selection = boxes.iter().fold(
                Aabb {
                    min: Vec3::splat(f32::MAX),
                    max: Vec3::splat(f32::MIN),
                },
                |sum, b| Aabb {
                    min: sum.min.min(b.min),
                    max: sum.max.max(b.max),
                },
            );
            align_boxes(&boxes, &selection, axis, direction, force)
                .iter()
                .zip(&boxes)
                .zip(&roots)
                .map(|((new, old), target)| {
                    world
                        .objects
                        .get(target.idx)
                        .map(|o| o.position + new.center() - old.center())
                        .ok_or_else(|| stale("missing arrangement root"))
                })
                .collect::<Result<Vec<_>, _>>()?
        } else {
            let unit = number(args, "grid_resolution", 0.001, 64.0)?.ok_or_else(|| invalid("grid_resolution required"))?;
            let offset = world.region_offset(handle).ok_or_else(|| stale("region offset unavailable"))?;
            roots
                .iter()
                .map(|target| {
                    world
                        .objects
                        .get(target.idx)
                        .map(|o| crate::build::ui::snap_xy_position(o.position, offset, unit))
                        .ok_or_else(|| stale("missing arrangement root"))
                })
                .collect::<Result<Vec<_>, _>>()?
        };
        let mut expected = Vec::new();
        let mut updates = Vec::new();
        for (target, position) in roots.iter().zip(positions) {
            let object = world.objects.get(target.idx).ok_or_else(|| stale("missing arrangement root"))?;
            let mut coordinates = Map::new();
            coordinates.insert("position".into(), vec3(position));
            place(world, &coordinates)?;
            expected.push((target.object, position));
            if position.distance_squared(object.position) > 1e-10 {
                updates.push(TransformUpdate {
                    local_id: target.local_id,
                    position: Some(position),
                    rotation: None,
                    scale: None,
                    linked: true,
                    uniform: false,
                });
            }
        }
        let operation = if align { "align" } else { "snap" };
        let summary = aurora_i18n::tr!("fs-mcp-ask-build-arrange", count = roots.len().to_string(), operation = operation).to_string();
        let mut reply = json!({"operation":operation,"positions":expected.iter().map(|(id,position)|json!({"object_id":id,"position":vec3(*position)})).collect::<Vec<_>>()});
        if updates.is_empty() {
            reply["done"] = json!(true);
            return Ok(Planned {
                work: Work::Nothing,
                summary,
                reply,
                created: None,
            });
        }
        let command = BuildCmd::Transform { handle, updates };
        if !world.rlva_allows_build(&command) {
            return Err(not_allowed("RLVa refuses arrangement"));
        }
        Ok(build_work(
            Send {
                tool: if align { ALIGN } else { SNAP },
                object: roots[0].object,
                command,
                followups: Vec::new(),
                expect: Expect::TransformSet {
                    handle,
                    positions: expected,
                },
            },
            summary,
            reply,
        ))
    }
}
