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
    linkset: Option<LinksetRequest>,
    physics_tag: Option<u64>,
}

struct LinksetRequest {
    object: Uuid,
    offset: usize,
    limit: usize,
    expected: Option<String>,
    page: Option<LinksetPage>,
}

struct LinksetPage {
    root: Uuid,
    revision: String,
    total: usize,
    seated_avatars: Option<usize>,
    offset: usize,
    members: Vec<Uuid>,
}

impl LinksetPage {
    fn metadata(&self) -> Value {
        let end = self.offset + self.members.len();
        json!({
            "root_id":self.root, "topology_revision":self.revision,
            "loaded_prim_count":self.total, "seated_avatar_count":self.seated_avatars, "offset":self.offset,
            "next_offset":(end < self.total).then_some(end),
            "order":"root_then_uuid", "completeness":"viewer_loaded_only",
            "server_link_numbers":"unknown"
        })
    }
}

fn linkset_request(args: &Value) -> Result<(Vec<String>, bool, LinksetRequest), ToolError> {
    let a = known(
        args,
        &[
            "object_id",
            "fields",
            "refresh",
            "schema_version",
            "offset",
            "limit",
            "topology_revision",
        ],
    )?;
    let object = uuid(a, "object_id")?;
    let bounded = |key: &str, default, lo, hi| match a.get(key) {
        None => Ok(default),
        Some(value) => value
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|&n| (lo..=hi).contains(&n))
            .ok_or_else(|| invalid(format!("invalid {key}"))),
    };
    let offset = bounded("offset", 0, 0, 4096)?;
    let limit = bounded("limit", MAX_TARGETS, 1, MAX_TARGETS)?;
    let expected = a
        .get("topology_revision")
        .map(|v| {
            v.as_str()
                .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(str::to_owned)
                .ok_or_else(|| invalid("invalid topology_revision"))
        })
        .transpose()?;
    if offset != 0 && expected.is_none() {
        return Err(invalid("topology_revision is required on subsequent pages"));
    }
    let mut normalized = json!({"targets":[{"object_id":object}],"fields":args["fields"]});
    for key in ["refresh", "schema_version"] {
        if let Some(value) = a.get(key) {
            normalized[key] = value.clone();
        }
    }
    let (_, fields, refresh) = selections(&normalized)?;
    Ok((
        fields,
        refresh,
        LinksetRequest {
            object,
            offset,
            limit,
            expected,
            page: None,
        },
    ))
}

fn linkset_page(world: &World, target: &Target, request: &LinksetRequest, groups: u64) -> Result<LinksetPage, ToolError> {
    let authority = authority(world, target.object, groups).ok_or_else(|| stale("linkset root changed"))?;
    let mut prims: Vec<_> = crate::build::family(world, target.root_idx)
        .into_iter()
        .filter_map(|idx| world.objects.get(idx))
        .filter(|o| !o.is_avatar())
        .collect();
    prims.sort_unstable_by_key(|o| (o.full_id != target.root, o.full_id));
    prims.dedup_by_key(|o| o.full_id);
    let mut hash = Sha256::new();
    hash.update(authority.root.as_bytes());
    hash.update(authority.owner.as_bytes());
    hash.update(authority.region.to_le_bytes());
    hash.update(authority.flags.to_le_bytes());
    hash.update(authority.group_context.to_le_bytes());
    for p in &prims {
        hash.update(p.full_id.as_bytes());
        hash.update(p.key.region.to_le_bytes());
        hash.update(p.key.local_id.to_le_bytes());
        hash.update(p.parent_region.to_le_bytes());
        hash.update(p.parent_id.to_le_bytes());
    }
    let revision: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    if request.expected.as_ref().is_some_and(|prior| prior != &revision)
        || request.page.as_ref().is_some_and(|prior| prior.revision != revision)
    {
        return Err(err(
            ErrorCode::Stale,
            "linkset topology or permission context changed; read the first page again",
        ));
    }
    if request.offset > prims.len() {
        return Err(invalid("offset exceeds loaded prim count"));
    }
    let total = prims.len();
    let seated_avatars = prims
        .iter()
        .flat_map(|p| world.objects.children_of(&p.key))
        .filter_map(|&child| world.objects.get(child))
        .filter(|o| o.is_avatar())
        .map(|o| o.full_id)
        .collect::<HashSet<_>>()
        .len();
    let members = prims
        .into_iter()
        .skip(request.offset)
        .take(request.limit)
        .map(|o| o.full_id)
        .collect();
    Ok(LinksetPage {
        root: target.root,
        revision,
        total,
        seated_avatars: (!world.rlva.has("shownearby")).then_some(seated_avatars),
        offset: request.offset,
        members,
    })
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
        "object.click_action" => "click_action",
        "object.sale_type" => "sale_type",
        "object.sale_price" => "sale_price",
        "flags.include_in_search" => "include_in_search",
        "permissions.group_share" => "group_share",
        "permissions.everyone_move" => "everyone_move",
        "permissions.everyone_copy" => "everyone_copy",
        "object.root_id" => "root_id",
        "object.creator_id" => "creator_id",
        "object.owner_id" => "owner_id",
        "object.group_id" => "group_id",
        "object.attachment_point" => "attachment_point",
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
    if matches!(
        spec.path,
        "permissions.base"
            | "permissions.owner"
            | "permissions.next_owner"
            | "permissions.group_share"
            | "permissions.everyone_move"
            | "permissions.everyone_copy"
    ) && legacy["effective_rights"]["personal_owner"] == false
    {
        return Observation::unavailable(Availability::PermissionDenied);
    }
    let freshness = if refreshed
        && matches!(
            spec.path,
            "object.name"
                | "object.description"
                | "object.creator_id"
                | "object.owner_id"
                | "object.group_id"
                | "permissions.base"
                | "permissions.owner"
                | "permissions.next_owner"
                | "permissions.group_share"
                | "permissions.everyone_move"
                | "permissions.everyone_copy"
                | "object.sale_type"
                | "object.sale_price"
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

fn shape_value(object: &crate::world::objects::Object, path: &str) -> Option<Value> {
    if object.pcode != aurora_prim::params::LL_PCODE_VOLUME {
        return None;
    }
    let volume = &object.volume;
    if path == "geometry.kind" {
        return Some(json!(match volume.sculpt {
            Some(s) if s.is_mesh() => "mesh",
            Some(_) => "sculpt",
            None => "parametric",
        }));
    }
    if path == "geometry.native_controls" {
        return super::shape::supported(object).then(|| crate::build::shape_edit::geometry(volume));
    }
    if path == "geometry.sculpt_kind" {
        return volume.sculpt.map(|s| json!(s.kind()));
    }
    if path == "geometry.sculpt_mirror" {
        return volume
            .sculpt
            .map(|s| json!(s.sculpt_type & aurora_prim::params::LL_SCULPT_FLAG_MIRROR != 0));
    }
    if path == "geometry.sculpt_invert" {
        return volume
            .sculpt
            .map(|s| json!(s.sculpt_type & aurora_prim::params::LL_SCULPT_FLAG_INVERT != 0));
    }
    if volume.sculpt.is_some() {
        // These parameters do not describe the mesh/sculpt geometry.
        return None;
    }
    let profile = volume.profile;
    let path_params = volume.path;
    Some(match path {
        "geometry.profile_curve" => json!(profile.curve_type),
        "geometry.path_curve" => json!(path_params.curve_type),
        "geometry.profile_cut" => json!([profile.begin, profile.end]),
        "geometry.path_cut" => json!([path_params.begin, path_params.end]),
        "geometry.hollow" => json!(profile.hollow),
        "geometry.path_scale" => json!(path_params.scale),
        "geometry.shear" => json!(path_params.shear),
        "geometry.twist" => json!([path_params.twist_begin, path_params.twist_end]),
        "geometry.taper" => json!(path_params.taper),
        "geometry.radius_offset" => json!(path_params.radius_offset),
        "geometry.revolutions" => json!(path_params.revolutions),
        "geometry.skew" => json!(path_params.skew),
        _ => return None,
    })
}

#[derive(Clone, Copy)]
struct SampleMoment {
    now: Instant,
    unix_ms: u64,
}

fn motion_value(
    world: &World,
    object: &crate::world::objects::Object,
    path: &str,
    frame: Frame,
    predicted: Option<(Vec3, Quat)>,
) -> Option<(Value, Option<Frame>)> {
    let vector = |v: Vec3, frame| v.is_finite().then(|| (vec3(v), frame));
    let rotation = |q: Quat| q.is_finite().then(|| (quat(q), Some(frame)));
    let number = |v: f32| v.is_finite().then(|| (json!(v), None));
    match path {
        "motion.velocity" => vector(object.velocity, None),
        "motion.acceleration" => vector(object.acceleration, None),
        "motion.angular_velocity" => vector(object.angular_velocity, None),
        "motion.reported_position" => vector(object.position, Some(frame)),
        "motion.reported_rotation" => rotation(object.rotation),
        "motion.predicted_position" => vector(predicted?.0, Some(frame)),
        "motion.predicted_rotation" => rotation(predicted?.1),
        "motion.prediction_offset" => vector(predicted?.0 - object.position, Some(frame)),
        "motion.correction_position" => vector(object.report_timing?.correction?.position, Some(frame)),
        "motion.correction_rotation" => number(object.report_timing?.correction?.rotation_radians),
        "motion.correction_smoothed" => Some((json!(object.report_timing?.correction?.smoothing_active), None)),
        "motion.speed" => number(object.velocity.length()),
        "motion.angular_speed" => number(object.angular_velocity.length()),
        "motion.full_update_serial" => Some((json!(object.full_update_serial), None)),
        "motion.report_age" => object
            .motion_report_age(world.objects.motion_time(object.key.region))
            .map(|age| (json!(age), None)),
        _ => None,
    }
}

fn timing_observation(world: &World, object: &crate::world::objects::Object, spec: &FieldSpec, now: Instant) -> Observation {
    use aurora_net::estate::sim_stat;
    let unknown = || Observation::unavailable(Availability::Unknown);
    if spec.path.starts_with("timing.viewer_")
        || spec.path.starts_with("timing.session_")
        || spec.path.starts_with("timing.main_ping")
        || spec.path.starts_with("timing.main_region_handoff_")
    {
        return viewer_timing_observation(world, object, spec, now);
    }
    let value = match spec.path {
        "timing.update_kind"
        | "timing.update_age"
        | "timing.queue_delay"
        | "timing.arrival_interval"
        | "timing.update_serial"
        | "timing.packet_sequence"
        | "timing.packet_kind" => {
            let Some(timing) = object.report_timing else { return unknown() };
            match spec.path {
                "timing.update_kind" => Some(json!(if timing.full { "full" } else { "terse" })),
                "timing.update_serial" => Some(json!(timing.serial)),
                "timing.packet_sequence" => timing.packet.map(|packet| json!(packet.sequence)),
                "timing.packet_kind" => timing.packet.map(|packet| json!(packet.kind.as_str())),
                "timing.update_age" => now.checked_duration_since(timing.received).map(|d| json!(d.as_secs_f64())),
                "timing.queue_delay" => timing
                    .applied
                    .checked_duration_since(timing.received)
                    .map(|d| json!(d.as_secs_f64())),
                _ => timing.interval.map(|d| json!(d.as_secs_f64())),
            }
        }
        _ => {
            // The native network path publishes estate statistics for the
            // main simulator only. Never attach a different region's data.
            if world.main_region != Some(object.key.region) {
                return unknown();
            }
            let Some(stats) = world.estate.stats_of(object.key.region) else {
                return unknown();
            };
            let Some(age) = world
                .estate
                .stats_received
                .and_then(|received| now.checked_duration_since(received))
            else {
                return unknown();
            };
            if spec.path == "timing.sim_stats_age" {
                Some(json!(age.as_secs_f64()))
            } else {
                // The usual message cadence is about one second.
                if age.as_secs_f64() > 3.0 {
                    return Observation::unavailable(Availability::Stale);
                }
                let id = match spec.path {
                    "timing.sim_fps" => sim_stat::FPS,
                    "timing.physics_fps" => sim_stat::PHYSFPS,
                    "timing.time_dilation" => sim_stat::TIME_DILATION,
                    "timing.sim_frame_time" => sim_stat::FRAMEMS,
                    "timing.script_time" => sim_stat::SCRIPTMS,
                    "timing.physics_time" => sim_stat::SIMPHYSICSMS,
                    "timing.main_agents" => sim_stat::NUMAGENTMAIN,
                    "timing.child_agents" => sim_stat::NUMAGENTCHILD,
                    "timing.total_objects" => sim_stat::NUMTASKS,
                    "timing.active_objects" => sim_stat::NUMTASKSACTIVE,
                    "timing.active_scripts" => sim_stat::NUMSCRIPTSACTIVE,
                    "timing.sim_spare_time" => sim_stat::SIMSPARETIME,
                    _ => return unknown(),
                };
                stats.get(id).map(|value| json!(value))
            }
        }
    };
    value.map_or_else(unknown, |value| Observation::available(value, spec.source, Freshness::Cached, None))
}

fn viewer_timing_observation(world: &World, object: &crate::world::objects::Object, spec: &FieldSpec, now: Instant) -> Observation {
    let timing = &world.mcp_timing;
    let unknown = || Observation::unavailable(Availability::Unknown);
    let answer = |value| Observation::available(value, spec.source, Freshness::Cached, None);
    if spec.path.starts_with("timing.main_region_handoff_") {
        let Some(at) = timing.handoff_at else { return unknown() };
        return match spec.path {
            "timing.main_region_handoff_serial" => answer(json!(timing.handoff_count)),
            "timing.main_region_handoff_age" => now
                .checked_duration_since(at)
                .map_or_else(unknown, |age| answer(json!(age.as_secs_f64()))),
            _ => unknown(),
        };
    }
    let Some(frame) = timing.last else { return unknown() };
    let Some(age) = now.checked_duration_since(frame.at) else {
        return unknown();
    };
    if spec.path == "timing.viewer_frame_age" {
        return answer(json!(age.as_secs_f64()));
    }
    if age.as_secs_f64() > 3.0 {
        return Observation::unavailable(Availability::Stale);
    }
    let value = match spec.path {
        "timing.viewer_frame_serial" => Some(json!(frame.serial)),
        "timing.viewer_frame_time" => Some(json!(frame.period_ms)),
        "timing.viewer_fps" => (frame.period_ms > 0.0).then(|| json!(1000.0 / frame.period_ms)),
        "timing.viewer_work_time" => frame.wall_work_ms.map(|value| json!(value)),
        "timing.viewer_cpu_encode_time" => frame.cpu_encode_ms.map(|value| json!(value)),
        "timing.viewer_gpu_latest_time" | "timing.viewer_gpu_frame_index" | "timing.viewer_gpu_result_age" => {
            let Some(gpu) = frame.gpu_latest else { return unknown() };
            let Some(age) = now.checked_duration_since(gpu.harvested_at) else {
                return unknown();
            };
            if spec.path == "timing.viewer_gpu_result_age" {
                Some(json!(age.as_secs_f64()))
            } else if age.as_secs_f64() > 3.0 {
                return Observation::unavailable(Availability::Stale);
            } else if spec.path == "timing.viewer_gpu_frame_index" {
                Some(json!(gpu.frame_index))
            } else {
                Some(json!(gpu.milliseconds))
            }
        }
        _ => {
            let Some(transport) = frame.transport else { return unknown() };
            let counters = transport.counters;
            match spec.path {
                "timing.session_packets_in" => Some(json!(counters.packets_in)),
                "timing.session_packets_out" => Some(json!(counters.packets_out)),
                "timing.session_bytes_in" => Some(json!(counters.bytes_in)),
                "timing.session_bytes_out" => Some(json!(counters.bytes_out)),
                "timing.session_confirmed_lost" => Some(json!(counters.packets_lost)),
                "timing.session_sequence_gaps" => Some(json!(counters.seq_gaps)),
                "timing.session_sequence_late" => Some(json!(counters.seq_late)),
                "timing.session_unacked" => Some(json!(counters.unacked)),
                "timing.session_http_queued" => Some(json!(counters.http_queued)),
                "timing.session_events_queued" => Some(json!(transport.pending_events)),
                "timing.session_rate_interval" => transport.rates.map(|rates| json!(rates.interval_seconds)),
                "timing.session_in_kbps" => transport.rates.map(|rates| json!(rates.in_kbps)),
                "timing.session_out_kbps" => transport.rates.map(|rates| json!(rates.out_kbps)),
                "timing.session_confirmed_loss_percent" => transport
                    .rates
                    .and_then(|rates| rates.confirmed_loss_percent)
                    .map(|value| json!(value)),
                "timing.main_ping" | "timing.main_ping_age" => {
                    let Some(ping) = transport
                        .main_ping
                        .filter(|ping| Some(ping.region) == world.main_region && ping.region == object.key.region)
                    else {
                        return unknown();
                    };
                    let Some(age) = now.checked_duration_since(ping.received_at) else {
                        return unknown();
                    };
                    if spec.path == "timing.main_ping_age" {
                        Some(json!(age.as_secs_f64()))
                    } else if age.as_secs_f64() > 10.0 {
                        return Observation::unavailable(Availability::Stale);
                    } else {
                        Some(json!(ping.milliseconds))
                    }
                }
                _ => None,
            }
        }
    };
    value.map_or_else(unknown, answer)
}

fn environment_observation(world: &World, region_handle: u64, position: Option<glam::Vec3>, spec: &FieldSpec, now: Instant) -> Observation {
    if world.rlva.has("showloc") {
        return Observation::unavailable(Availability::PermissionDenied);
    }
    let unknown = || Observation::unavailable(Availability::Unknown);
    let Some(region) = world.regions.get(&region_handle) else {
        return unknown();
    };
    let in_region = position.filter(|p| {
        p.is_finite() && p.x >= 0.0 && p.y >= 0.0 && p.x < region.heightmap.size_x as f32 && p.y < region.heightmap.size_y as f32
    });
    let (value, frame) = match spec.path {
        "environment.wind_age" => {
            let Some(received) = region.wind_received else { return unknown() };
            (json!(now.saturating_duration_since(received).as_secs_f64()), None)
        }
        "environment.wind_velocity" => {
            let Some(position) = in_region.filter(|_| region.wind_received.is_some()) else {
                return unknown();
            };
            let velocity = region.wind.velocity(position, region.heightmap.size_x as f32);
            if !velocity.is_finite() {
                return unknown();
            }
            (json!(velocity.to_array()), Some(Frame::Region))
        }
        "environment.parcel_local_id" | "environment.parcel_flags" => {
            let Some(parcel) = in_region.and_then(|position| world.known_parcel_at(region_handle, position, None)) else {
                return unknown();
            };
            (
                if spec.path == "environment.parcel_local_id" {
                    json!(parcel.local_id)
                } else {
                    json!(parcel.flags)
                },
                None,
            )
        }
        "environment.viewer_sun_direction" | "environment.viewer_moon_direction" => {
            if world.main_region != Some(region_handle) || world.eep.shown_source().is_none() {
                return unknown();
            }
            let direction = if spec.path == "environment.viewer_sun_direction" {
                world.sky_directions.0
            } else {
                world.sky_directions.1
            };
            if !direction.is_finite() || direction.length_squared() < 0.5 {
                return unknown();
            }
            (json!(direction.to_array()), Some(Frame::Region))
        }
        _ => return unknown(),
    };
    Observation::available(value, spec.source, Freshness::Cached, frame)
}

fn contents_observations(
    objects: &Objects,
    scene: &super::super::objects::Scene,
    world: &World,
    target: &Target,
    fields: &[String],
    now: Instant,
) -> Value {
    if !fields.iter().any(|field| field.starts_with("contents.")) {
        return Value::Null;
    }
    let metadata = objects.recording_contents_metadata(scene, world, target.object, now);
    let mut result = Map::new();
    for name in fields.iter().filter(|field| field.starts_with("contents.")) {
        let observation = match metadata {
            Ok((count, scripts, age, serial)) => {
                let value = match name.as_str() {
                    "contents.item_count" => Some(json!(count)),
                    "contents.script_count" => Some(json!(scripts)),
                    "contents.snapshot_age" => Some(json!(age)),
                    "contents.inventory_serial" => serial.map(|serial| json!(serial)),
                    _ => None,
                };
                value.map_or_else(
                    || Observation::unavailable(Availability::Unknown),
                    |value| {
                        Observation::available(
                            value,
                            field_spec(name).map_or(Source::ViewerState, |spec| spec.source),
                            Freshness::Cached,
                            None,
                        )
                    },
                )
            }
            Err(availability) => Observation::unavailable(availability),
        };
        result.insert(name.clone(), json!(observation));
    }
    Value::Object(result)
}

fn geometry_lod(key: crate::scene::GeomKey) -> Option<u8> {
    use crate::scene::GeomKey;
    match key {
        GeomKey::Prim { lod, .. }
        | GeomKey::Flexible { lod, .. }
        | GeomKey::Sculpt { lod, .. }
        | GeomKey::SculptPlaceholder { lod, .. }
        | GeomKey::Mesh { lod, .. }
        | GeomKey::Tree { lod, .. } => Some(lod),
        _ => None,
    }
}

fn sample(
    world: &World,
    target: &Target,
    legacy: &Value,
    fields: &[String],
    selected_faces: &[u8],
    refreshed: bool,
    moment: SampleMoment,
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
    let region_pose = fields
        .iter()
        .any(|path| {
            path.starts_with("transform.region_")
                || path == "transform.global_position"
                || path.starts_with("bounds.region_")
                || path.starts_with("environment.")
                || matches!(path.as_str(), "spatial.terrain_probes" | "spatial.minimum_terrain_clearance")
        })
        .then(|| crate::build::replace::region_transform(world, target.idx))
        .flatten()
        .filter(|(position, rotation)| position.is_finite() && rotation.is_finite());
    let terrain = fields
        .iter()
        .any(|path| matches!(path.as_str(), "spatial.terrain_probes" | "spatial.minimum_terrain_clearance"))
        .then(|| super::terrain_probes::sample(world, target, region_pose));
    let predicted = fields
        .iter()
        .any(|p| p.starts_with("motion.predicted_") || p == "motion.prediction_offset")
        .then(|| world.objects.predicted(o, moment.now));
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
                Some(_) if path == "object.seated_avatar_count" && world.rlva.has("shownearby") => {
                    Observation::unavailable(Availability::PermissionDenied)
                }
                Some(_) if path == "object.seated_avatar_count" => Observation::available(
                    json!(
                        world
                            .objects
                            .children_of(&o.key)
                            .iter()
                            .filter(|&&child| world.objects.get(child).is_some_and(|child| child.is_avatar()))
                            .count()
                    ),
                    Source::Calculated,
                    Freshness::Cached,
                    None,
                ),
                Some(_) if path.starts_with("contents.") => serde_json::from_value(legacy["contents_fields"][path].clone())
                    .unwrap_or_else(|_| Observation::unavailable(Availability::Unknown)),
                Some(spec)
                    if matches!(
                        path.as_str(),
                        "geometry.bound_lod" | "geometry.pending_lod" | "geometry.render_placeholder"
                    ) =>
                {
                    let value = match path.as_str() {
                        "geometry.bound_lod" => o.render.geom.and_then(geometry_lod).map(|lod| json!(lod)),
                        "geometry.pending_lod" => o.render.pending_geom.and_then(geometry_lod).map(|lod| json!(lod)),
                        _ => o
                            .render
                            .geom
                            .map(|key| json!(matches!(key, crate::scene::GeomKey::SculptPlaceholder { .. }))),
                    };
                    value.map_or_else(
                        || Observation::unavailable(Availability::Unknown),
                        |value| Observation::available(value, spec.source, Freshness::Cached, None),
                    )
                }
                Some(_) if matches!(path.as_str(), "physics.center_of_mass" | "physics.inertia") => {
                    Observation::unavailable(Availability::Unsupported)
                }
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
                Some(_) if o.full_update_serial == 0 && (path.starts_with("geometry.") || path.starts_with("motion.")) => {
                    Observation::unavailable(Availability::Unknown)
                }
                Some(_) if path.starts_with("physics.") => serde_json::from_value(legacy["physics_fields"][path].clone())
                    .unwrap_or_else(|_| Observation::unavailable(Availability::Unknown)),
                Some(spec) if path.starts_with("feature.") => {
                    if o.full_update_serial == 0 {
                        Observation::unavailable(Availability::Unknown)
                    } else {
                        super::features::value(o, path).map_or_else(
                            || Observation::unavailable(Availability::Unknown),
                            |value| Observation::available(value, spec.source, Freshness::Cached, None),
                        )
                    }
                }
                Some(spec) if path.starts_with("geometry.") && path != "geometry.face_count" => shape_value(o, path).map_or_else(
                    || Observation::unavailable(Availability::Unsupported),
                    |value| Observation::available(value, spec.source, Freshness::Cached, Some(Frame::PrimLocal)),
                ),
                Some(_) if path == "spatial.terrain_probes" => {
                    terrain.clone().unwrap_or_else(|| Observation::unavailable(Availability::Unknown))
                }
                Some(_) if path == "spatial.minimum_terrain_clearance" => terrain.as_ref().map_or_else(
                    || Observation::unavailable(Availability::Unknown),
                    super::terrain_probes::minimum_clearance,
                ),
                Some(_) if path == "spatial.configured_probes" => Observation::unavailable(Availability::Unsupported),
                Some(spec) if path.starts_with("environment.") => {
                    environment_observation(world, o.key.region, region_pose.map(|pose| pose.0), spec, moment.now)
                }
                Some(spec) if path.starts_with("timing.") => timing_observation(world, o, spec, moment.now),
                Some(spec) if path.starts_with("motion.") => motion_value(world, o, path, frame, predicted).map_or_else(
                    || Observation::unavailable(Availability::Unknown),
                    |(value, frame)| Observation::available(value, spec.source, Freshness::Cached, frame),
                ),
                Some(_) if path.starts_with("bounds.") && !o.scale.is_finite() => Observation::unavailable(Availability::Unknown),
                Some(spec) if path == "bounds.oriented_half_extents" => {
                    Observation::available(vec3(o.scale.abs() * 0.5), spec.source, Freshness::Cached, Some(Frame::PrimLocal))
                }
                Some(spec)
                    if path.starts_with("transform.region_")
                        || path == "transform.global_position"
                        || path.starts_with("bounds.region_") =>
                {
                    let value = region_pose.and_then(|(position, rotation)| {
                        let value = match path.as_str() {
                            "transform.region_position" => vec3(position),
                            "transform.region_rotation" => quat(rotation),
                            "transform.global_position" => {
                                let root = world.objects.get(target.root_idx)?;
                                let origin = aurora_net::handle_to_origin(root.key.region);
                                json!([
                                    f64::from(origin.0) + f64::from(position.x),
                                    f64::from(origin.1) + f64::from(position.y),
                                    f64::from(position.z)
                                ])
                            }
                            "bounds.region_min" | "bounds.region_max" => {
                                let half = glam::Mat3::from_quat(rotation).abs() * (o.scale.abs() * 0.5);
                                vec3(if path == "bounds.region_min" {
                                    position - half
                                } else {
                                    position + half
                                })
                            }
                            _ => return None,
                        };
                        Some(value)
                    });
                    let frame = if path == "transform.global_position" {
                        Frame::Global
                    } else {
                        Frame::Region
                    };
                    value.map_or_else(
                        || Observation::unavailable(Availability::Unknown),
                        |value| Observation::available(value, spec.source, Freshness::Cached, Some(frame)),
                    )
                }
                Some(_)
                    if matches!(path.as_str(), "object.creator_id" | "object.owner_id" | "object.group_id")
                        && (world.rlva.has("shownames") || world.rlva.has("shownametags")) =>
                {
                    Observation::unavailable(Availability::PermissionDenied)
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
        sampled_at_unix_ms: moment.unix_ms,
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

enum RecordingRead<'a> {
    Authorization,
    Capture(Option<&'a crate::scene::Scene>),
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
        now: Instant,
    ) -> Result<Snapshot, Availability> {
        Self::recording_snapshot_inner(objects, world, RecordingRead::Authorization, track, revision, sampled_at_ms, now)
    }

    pub(crate) fn recording_snapshot_with_scene(
        objects: &mut Objects,
        world: &World,
        renderer: Option<&crate::scene::Scene>,
        track: &folderstorm_mcp_bridge::recording::TrackConfig,
        revision: &str,
        sampled_at_ms: u64,
        now: Instant,
    ) -> Result<Snapshot, Availability> {
        Self::recording_snapshot_inner(
            objects,
            world,
            RecordingRead::Capture(renderer),
            track,
            revision,
            sampled_at_ms,
            now,
        )
    }

    pub(crate) fn recording_probe_targets_authorized(
        objects: &mut Objects,
        world: &World,
        track: &folderstorm_mcp_bridge::recording::TrackConfig,
    ) -> bool {
        track.probes.iter().all(|probe| {
            super::configured_probes::resolve_targets(objects, world, probe)
                .iter()
                .all(Option::is_some)
        })
    }

    fn recording_snapshot_inner(
        objects: &mut Objects,
        world: &World,
        read: RecordingRead<'_>,
        track: &folderstorm_mcp_bridge::recording::TrackConfig,
        revision: &str,
        sampled_at_ms: u64,
        now: Instant,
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
        let mut legacy = describe_target(
            objects,
            &scene,
            world,
            &target,
            objects.permissions(target.object),
            revision,
            Some(&track.fields),
        );
        if track.fields.iter().any(|path| path.starts_with("contents.")) {
            legacy["contents_fields"] = contents_observations(objects, &scene, world, &target, &track.fields, now);
        }
        if track.fields.iter().any(|path| path.starts_with("physics.")) {
            legacy["physics_fields"] = json!(objects.physics_fields(world, &target, None, now));
        }
        let mut snapshot = sample(
            world,
            &target,
            &legacy,
            &track.fields,
            &track.faces,
            false,
            SampleMoment {
                now,
                unix_ms: sampled_at_ms,
            },
        )
        .map_err(|_| Availability::Unknown)?;
        if let RecordingRead::Capture(renderer) = read
            && !track.probes.is_empty()
        {
            let observation = super::configured_probes::sample(objects, world, renderer, &target, &track.probes, now);
            snapshot.fields.insert("spatial.configured_probes".into(), observation);
        }
        Ok(snapshot)
    }
}

impl Building {
    pub fn start_inspection(&mut self, call: Pending, objects: &mut Objects, cx: &Ctx, now: Instant) {
        let (targets, fields, refresh, linkset) = if call.tool == folderstorm_mcp_bridge::protocol::building::LINKSET_INSPECT {
            match linkset_request(&call.arguments) {
                Ok((fields, refresh, request)) => (Vec::new(), fields, refresh, Some(request)),
                Err(e) => return call.answer(Err(e)),
            }
        } else {
            match selections(&call.arguments) {
                Ok((targets, fields, refresh)) => (targets, fields, refresh, None),
                Err(e) => return call.answer(Err(e)),
            }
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
            linkset,
            physics_tag: None,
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
            if let Some(linkset) = &mut request.linkset {
                let target = match objects.prim_or_ask(scene, world, linkset.object) {
                    Ok(Some(t)) => t,
                    Ok(None) if now < request.deadline => {
                        self.inspection.pending.push(request);
                        continue;
                    }
                    Ok(None) => {
                        request.call.answer(Err(err(ErrorCode::Timeout, "linkset permissions unavailable")));
                        continue;
                    }
                    Err(e) => {
                        request.call.answer(Err(e));
                        continue;
                    }
                };
                let page = match linkset_page(world, &target, linkset, groups) {
                    Ok(page) => page,
                    Err(e) => {
                        request.call.answer(Err(e));
                        continue;
                    }
                };
                if linkset.page.is_none() {
                    request.targets = page
                        .members
                        .iter()
                        .map(|&object| Selection {
                            object,
                            faces: Vec::new(),
                            since: None,
                            asked: false,
                        })
                        .collect();
                }
                linkset.page = Some(page);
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
            let refresh_physics = request.refresh && request.fields.iter().any(|path| super::super::objects::physics_cap_field(path));
            if refresh_physics && now < request.deadline {
                if request.physics_tag.is_none() {
                    let targets: Vec<_> = states
                        .iter()
                        .filter_map(|state| match state {
                            TargetState::Ready(target) => Some(target.clone()),
                            _ => None,
                        })
                        .collect();
                    if !targets.is_empty() {
                        request.physics_tag = objects.request_physics(&targets, now);
                        if request.physics_tag.is_none() {
                            self.inspection.pending.push(request);
                            continue;
                        }
                    }
                }
                if request.physics_tag.is_some_and(|tag| objects.physics_pending(tag, now)) {
                    self.inspection.pending.push(request);
                    continue;
                }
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
                let result = self
                    .read(objects, scene, world, &target, now, request.refresh)
                    .and_then(|mut legacy| {
                        let physics_tag = refresh_physics.then_some(request.physics_tag.unwrap_or(u64::MAX));
                        legacy["physics_fields"] = json!(objects.physics_fields(world, &target, physics_tag, now));
                        if request.fields.iter().any(|path| path.starts_with("contents.")) {
                            legacy["contents_fields"] = contents_observations(objects, scene, world, &target, &request.fields, now);
                        }
                        sample(
                            world,
                            &target,
                            &legacy,
                            &request.fields,
                            &selection.faces,
                            request.refresh,
                            SampleMoment { now, unix_ms: sampled_at },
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
            let mut response = json!({"schema_version":VERSION,"sampled_at_unix_ms":sampled_at,"targets":rows});
            if let Some(page) = request.linkset.and_then(|request| request.page) {
                response["linkset"] = page.metadata();
            }
            request.call.answer(Ok(response));
        }
    }

    pub(super) fn refuse_inspections(&mut self, refusal: &ToolError) {
        for request in std::mem::take(&mut self.inspection.pending) {
            request.call.answer(Err(refusal.clone()));
        }
        self.inspection.history.clear();
    }
}
