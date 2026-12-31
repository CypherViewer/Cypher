//! Read-only property snapshots using the same owner gate, revision, and
//! protected texture classification as the existing Build MCP read.
use super::*;
use folderstorm_mcp_bridge::object_properties::{
    Availability, FieldSpec, Frame, Freshness, MAX_FIELDS, MAX_TARGETS, Observation, Snapshot, Source, VERSION, field_spec,
};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

const HISTORY_MAX: usize = 64;

#[derive(Debug, Clone)]
struct Selection {
    object: Uuid,
    faces: Vec<u8>,
    since: Option<String>,
    asked: bool,
}

struct Request {
    call: Pending,
    targets: Vec<Selection>,
    fields: Vec<String>,
    refresh: bool,
    region: u64,
    deadline: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct AuthorityStamp {
    root: Uuid,
    owner: Uuid,
    region: u64,
    flags: u32,
    group_context: u64,
}

fn authority(world: &World, object: Uuid, group_context: u64) -> Option<AuthorityStamp> {
    let idx = world.objects.index_of_uuid(&object)?;
    let root = world.objects.get(crate::build::root_of(world, idx))?;
    const PERMISSION_FLAGS: u32 = flags::OBJECT_YOU_OWNER
        | flags::OBJECT_GROUP_OWNED
        | flags::OBJECT_MOVE
        | flags::OBJECT_MODIFY
        | flags::OBJECT_COPY
        | flags::OBJECT_TRANSFER;
    Some(AuthorityStamp {
        root: root.full_id,
        owner: root.owner_id,
        region: root.key.region,
        flags: root.update_flags & PERMISSION_FLAGS,
        group_context,
    })
}

struct Saved {
    object: Uuid,
    authority: AuthorityStamp,
    properties: Option<PermissionStamp>,
    fields: Vec<String>,
    faces: Vec<u8>,
    snapshot: Snapshot,
    time: Instant,
}

#[derive(Default)]
pub(super) struct Inspection {
    pending: Vec<Request>,
    history: VecDeque<Saved>,
}

#[derive(Debug)]
enum TargetState {
    Ready(Target),
    Waiting,
    Refused(ToolError),
}

fn selections(args: &Value) -> Result<(Vec<Selection>, Vec<String>, bool), ToolError> {
    let a = known(args, &["targets", "fields", "refresh", "schema_version"])?;
    if a.get("schema_version").is_some_and(|v| v.as_u64() != Some(u64::from(VERSION))) {
        return Err(invalid("unsupported property schema version; call build_property_catalogue"));
    }
    let targets = a
        .get("targets")
        .and_then(Value::as_array)
        .filter(|v| !v.is_empty() && v.len() <= MAX_TARGETS)
        .ok_or_else(|| invalid("targets must contain 1 to 16 objects"))?;
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for target in targets {
        let target = known(target, &["object_id", "faces", "since_revision"])?;
        let object = uuid(target, "object_id")?;
        if !seen.insert(object) {
            return Err(invalid("object targets must be distinct"));
        }
        let faces = target
            .get("faces")
            .map(|v| {
                let values = v
                    .as_array()
                    .filter(|v| v.len() <= FACES_MAX)
                    .ok_or_else(|| invalid("faces must be an array of at most 64 indices"))?;
                let mut indices = values
                    .iter()
                    .map(|v| {
                        v.as_u64()
                            .filter(|n| *n < FACES_MAX as u64)
                            .map(|n| n as u8)
                            .ok_or_else(|| invalid("face index must be between 0 and 63"))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                indices.sort_unstable();
                if indices.windows(2).any(|w| w[0] == w[1]) {
                    return Err(invalid("face indices must be distinct"));
                }
                Ok(indices)
            })
            .transpose()?
            .unwrap_or_default();
        let since = target
            .get("since_revision")
            .map(|v| {
                v.as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 64)
                    .map(str::to_owned)
                    .ok_or_else(|| invalid("since_revision must be a bounded revision string"))
            })
            .transpose()?;
        result.push(Selection {
            object,
            faces,
            since,
            asked: false,
        });
    }
    let fields = a
        .get("fields")
        .and_then(Value::as_array)
        .filter(|v| !v.is_empty() && v.len() <= MAX_FIELDS)
        .ok_or_else(|| invalid("fields must contain 1 to 64 paths"))?;
    let mut paths = fields
        .iter()
        .map(|v| {
            v.as_str()
                .filter(|s| !s.is_empty() && s.len() <= 128)
                .map(str::to_owned)
                .ok_or_else(|| invalid("field paths must be bounded strings"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    paths.sort_unstable();
    paths.dedup();
    let refresh = a.contains_key("refresh") && boolean(a, "refresh")?;
    Ok((result, paths, refresh))
}

fn sample_value(spec: &FieldSpec, legacy: &Value, frame: Option<Frame>, refreshed: bool) -> Observation {
    let key = match spec.path {
        "object.name" => "name",
        "object.description" => "description",
        "object.root_id" => "root_id",
        "object.prim_ids" => "prim_ids",
        "transform.position" => "position",
        "transform.rotation" => "rotation",
        "transform.scale" => "scale",
        "flags.physical" => "physical",
        "flags.phantom" => "phantom",
        "flags.temporary" => "temporary",
        "permissions.may_move" => "may_move",
        "permissions.may_copy" => "may_copy",
        "permissions.effective" => "effective_rights",
        "permissions.actions" => "action_permissions",
        "permissions.base" => "base",
        "permissions.owner" => "owner",
        "permissions.next_owner" => "next_owner",
        "geometry.face_count" => "face_count",
        "face.texture_kind" => "texture",
        "face.pbr_present" => "pbr_material",
        path if spec.face => path.strip_prefix("face.").unwrap_or(path),
        _ => return Observation::unavailable(Availability::Unsupported),
    };
    if matches!(spec.path, "permissions.base" | "permissions.owner" | "permissions.next_owner")
        && legacy["effective_rights"]["personal_owner"] == false
    {
        return Observation::unavailable(Availability::PermissionDenied);
    }
    let freshness = if refreshed
        && matches!(
            spec.path,
            "object.name" | "object.description" | "permissions.base" | "permissions.owner" | "permissions.next_owner"
        ) {
        Freshness::Refreshed
    } else {
        Freshness::Cached
    };
    legacy
        .get(key)
        .filter(|v| !(v.is_null() || (spec.path == "object.name" && !refreshed && v.as_str() == Some(""))))
        .map_or_else(
            || Observation::unavailable(Availability::Unknown),
            |v| Observation::available(v.clone(), spec.source, freshness, frame),
        )
}

fn sample(
    world: &World,
    target: &Target,
    legacy: &Value,
    fields: &[String],
    selected_faces: &[u8],
    refreshed: bool,
    now_ms: u64,
) -> Result<Snapshot, ToolError> {
    let o = world
        .objects
        .get(target.idx)
        .ok_or_else(|| err(ErrorCode::NotFound, "object left the region"))?;
    let frame = if o.parent_id == 0 { Frame::Region } else { Frame::Parent };
    let parent = (o.parent_id != 0)
        .then(|| {
            world
                .objects
                .index_of(&crate::world::objects::ObjKey {
                    region: o.parent_region,
                    local_id: o.parent_id,
                })
                .and_then(|i| world.objects.get(i))
                .map(|parent| parent.full_id)
        })
        .flatten();
    let mut values = BTreeMap::new();
    let mut faces: BTreeMap<u8, BTreeMap<String, Observation>> = BTreeMap::new();
    let default_faces: Vec<u8> = legacy["faces"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v["face"].as_u64().and_then(|n| u8::try_from(n).ok()))
                .collect()
        })
        .unwrap_or_default();
    let face_indices = if selected_faces.is_empty() {
        &default_faces
    } else {
        selected_faces
    };
    for path in fields {
        let spec = field_spec(path);
        if path.starts_with("face.") {
            for &face in face_indices {
                let row = legacy["faces"]
                    .as_array()
                    .and_then(|rows| rows.iter().find(|r| r["face"].as_u64() == Some(u64::from(face))));
                let observation = match (spec, row) {
                    (Some(spec), Some(row)) => sample_value(spec, row, path.starts_with("face.uv_").then_some(Frame::TextureUv), false),
                    (None, _) => Observation::unavailable(Availability::Unsupported),
                    _ => Observation::unavailable(Availability::Unknown),
                };
                let observation = if let Some(spec) = spec {
                    observation.with_spec(spec)
                } else {
                    observation
                };
                faces.entry(face).or_default().insert(path.clone(), observation);
            }
            // An absent texture entry must never look like an empty, known set of faces.
            if face_indices.is_empty() {
                values.insert(
                    path.clone(),
                    Observation::unavailable(if spec.is_some() {
                        Availability::Unknown
                    } else {
                        Availability::Unsupported
                    }),
                );
            }
        } else {
            let observation = match spec {
                None => Observation::unavailable(Availability::Unsupported),
                Some(_) if path == "object.parent_id" => {
                    if o.parent_id == 0 {
                        // Explicitly distinguish no parent from an unresolved parent.
                        Observation::available(json!(Uuid::nil()), Source::Calculated, Freshness::Cached, None)
                    } else {
                        parent.map_or_else(
                            || Observation::unavailable(Availability::Unknown),
                            |id| Observation::available(json!(id), Source::Calculated, Freshness::Cached, None),
                        )
                    }
                }
                Some(spec) => {
                    let coordinates = match path.as_str() {
                        "transform.position" | "transform.rotation" => Some(frame),
                        "transform.scale" => Some(Frame::PrimLocal),
                        _ => None,
                    };
                    sample_value(spec, legacy, coordinates, refreshed)
                }
            };
            let observation = if let Some(spec) = spec {
                observation.with_spec(spec)
            } else {
                observation
            };
            values.insert(path.clone(), observation);
        }
    }
    Ok(Snapshot {
        schema_version: VERSION,
        object_id: o.full_id.to_string(),
        region_handle: o.key.region,
        sampled_at_unix_ms: now_ms,
        revision: legacy["revision"]
            .as_str()
            .ok_or_else(|| err(ErrorCode::Internal, "missing object revision"))?
            .to_owned(),
        fields: values,
        faces,
        extra: BTreeMap::new(),
    })
}

fn sample_time() -> u64 {
    u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis()).unwrap_or(u64::MAX)
}

impl Building {
    /// Sample a recording track without inserting an edit revision or
    /// refreshing properties for every frame. Permission and region checks
    /// are identical to a selective MCP read.
    pub(crate) fn recording_snapshot(
        objects: &mut Objects,
        world: &World,
        track: &folderstorm_mcp_bridge::recording::TrackConfig,
        revision: &str,
        sampled_at_ms: u64,
    ) -> Result<Snapshot, Availability> {
        let object = Uuid::parse_str(&track.object_id).map_err(|_| Availability::Unknown)?;
        let scene = super::super::objects::Scene {
            world: Some(world),
            props: &[],
        };
        let target = match objects.prim_or_ask(&scene, world, object) {
            Ok(Some(target)) => target,
            Ok(None) => return Err(Availability::Pending),
            Err(e) if matches!(e.code, ErrorCode::NotAllowed | ErrorCode::PermissionDenied) => return Err(Availability::PermissionDenied),
            Err(_) => return Err(Availability::Unknown),
        };
        let legacy = describe_target(
            objects,
            &scene,
            world,
            &target,
            objects.permissions(target.object),
            revision,
            track.fields.iter().any(|path| path.starts_with("face.")),
        );
        sample(world, &target, &legacy, &track.fields, &track.faces, false, sampled_at_ms).map_err(|_| Availability::Unknown)
    }
}

impl Building {
    pub fn start_inspection(&mut self, call: Pending, objects: &mut Objects, cx: &Ctx, now: Instant) {
        let (targets, fields, refresh) = match selections(&call.arguments) {
            Ok(parsed) => parsed,
            Err(e) => return call.answer(Err(e)),
        };
        let world = match world(cx) {
            Ok(world) => world,
            Err(e) => return call.answer(Err(e)),
        };
        let Some(region) = world.main_region else {
            return call.answer(Err(err(ErrorCode::NotReady, "not in a region")));
        };
        if self.inspection.pending.len() >= GETS_MAX {
            return call.answer(Err(err(ErrorCode::Busy, "too many property reads are waiting")));
        }
        self.inspection.pending.push(Request {
            call,
            targets,
            fields,
            refresh,
            region,
            deadline: now + GET_WAIT,
        });
        self.tick_inspection(objects, world, &cx.objects, now);
    }

    pub(super) fn tick_inspection(&mut self, objects: &mut Objects, world: &World, scene: &super::super::objects::Scene, now: Instant) {
        if self.inspection.history.is_empty() && self.inspection.pending.is_empty() {
            return;
        }
        // One group fingerprint per active frame. Drop history as soon as
        // the object changes ownership or its observed effective grant is
        // revoked, even if the grant returns before the next MCP read.
        let groups = group_permissions_stamp(world);
        self.inspection.history.retain(|saved| {
            now.saturating_duration_since(saved.time) < Duration::from_secs(REVISION_SECONDS)
                && world.main_region == Some(saved.authority.region)
                && authority(world, saved.object, groups) == Some(saved.authority)
                && objects
                    .permissions(saved.object)
                    .is_none_or(|p| saved.properties.is_none_or(|prior| prior == PermissionStamp::from_props(p)))
        });
        for mut request in std::mem::take(&mut self.inspection.pending) {
            if world.main_region != Some(request.region) {
                request
                    .call
                    .answer(Err(err(ErrorCode::Stale, "region changed while inspecting objects")));
                continue;
            }
            let mut states = Vec::new();
            for selection in &mut request.targets {
                let state = match objects.prim_or_ask(scene, world, selection.object) {
                    Err(e) => TargetState::Refused(e),
                    Ok(None) => TargetState::Waiting,
                    Ok(Some(t)) if request.refresh => {
                        if !selection.asked {
                            objects.request_permissions(t.object, t.handle, t.local_id);
                            selection.asked = true;
                        }
                        if objects.permissions(t.object).is_some() {
                            TargetState::Ready(t)
                        } else {
                            TargetState::Waiting
                        }
                    }
                    Ok(Some(t)) => TargetState::Ready(t),
                };
                states.push(state);
            }
            if now < request.deadline && states.iter().any(|s| matches!(s, TargetState::Waiting)) {
                self.inspection.pending.push(request);
                continue;
            }
            let sampled_at = sample_time();
            let mut rows = Vec::new();
            for (selection, state) in request.targets.into_iter().zip(states) {
                let target = match state {
                    TargetState::Ready(target) => target,
                    TargetState::Refused(e) => {
                        self.inspection.history.retain(|s| s.object != selection.object);
                        let availability = if matches!(e.code, ErrorCode::NotAllowed | ErrorCode::PermissionDenied) {
                            "permission_denied"
                        } else {
                            "unknown"
                        };
                        rows.push(json!({"object_id":selection.object,"availability":availability,"error":e.code}));
                        continue;
                    }
                    TargetState::Waiting => {
                        rows.push(json!({"object_id":selection.object,"availability":"pending","error":"timeout"}));
                        continue;
                    }
                };
                let result = self.read(objects, scene, world, &target, now, request.refresh).and_then(|legacy| {
                    sample(
                        world,
                        &target,
                        &legacy,
                        &request.fields,
                        &selection.faces,
                        request.refresh,
                        sampled_at,
                    )
                });
                match result {
                    Err(e) => {
                        self.inspection.history.retain(|s| s.object != selection.object);
                        let availability = if matches!(e.code, ErrorCode::NotAllowed | ErrorCode::PermissionDenied) {
                            "permission_denied"
                        } else {
                            "unknown"
                        };
                        rows.push(json!({"object_id":selection.object,"availability":availability,"error":e.code}));
                    }
                    Ok(snapshot) => {
                        let mut row = json!({"object_id":selection.object,"availability":"available","snapshot":snapshot});
                        if let Some(since) = selection.since {
                            let changes = self
                                .inspection
                                .history
                                .iter()
                                .find(|saved| {
                                    saved.snapshot.revision == since && saved.fields == request.fields && saved.faces == selection.faces
                                })
                                .and_then(|saved| snapshot.changes_since(&saved.snapshot));
                            if let Some(changes) = changes {
                                row["changes"] = json!(changes);
                                row["delta_status"] = json!("available");
                            } else {
                                row["delta_status"] = json!("stale");
                            }
                        }
                        if let Some(stamp) = authority(world, selection.object, groups) {
                            if self.inspection.history.len() >= HISTORY_MAX {
                                self.inspection.history.pop_front();
                            }
                            self.inspection.history.push_back(Saved {
                                object: selection.object,
                                authority: stamp,
                                properties: objects.permissions(selection.object).map(PermissionStamp::from_props),
                                fields: request.fields.clone(),
                                faces: selection.faces,
                                snapshot,
                                time: now,
                            });
                        }
                        rows.push(row);
                    }
                }
            }
            request
                .call
                .answer(Ok(json!({"schema_version":VERSION,"sampled_at_unix_ms":sampled_at,"targets":rows})));
        }
    }

    pub(super) fn refuse_inspections(&mut self, refusal: &ToolError) {
        for request in std::mem::take(&mut self.inspection.pending) {
            request.call.answer(Err(refusal.clone()));
        }
        self.inspection.history.clear();
    }
}
