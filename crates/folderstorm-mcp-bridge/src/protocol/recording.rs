//! Viewer-owned, local asynchronous recording lifecycle. These calls are
//! bound to an exact login and require Read; they do not mutate world state.
use super::ToolSpec;
use crate::{binding, policy::Class, recording};
use serde_json::{Value, json};
use std::time::Duration;

pub const CAPABILITIES: &str = "recording_capabilities";
pub const CREATE: &str = "recording_create";
pub const START: &str = "recording_start";
pub const UPDATE: &str = "recording_update";
pub const STATUS: &str = "recording_status";
pub const STOP: &str = "recording_stop";
pub const LIST: &str = "recording_list";
pub const DELETE: &str = "recording_delete";
pub const QUERY: &str = "recording_query";
pub const COMPARE: &str = "recording_compare";
pub const ARCHIVE: &str = "recording_archive";
pub const EXPORT: &str = "recording_export";
pub const CAMERA_FRAMES: &str = "recording_camera_frames";
pub const VIDEO_EXPORT: &str = "recording_video_export";
pub const REPLAY: &str = "recording_replay";
pub const SCENARIO: &str = "recording_scenario";
pub const TRIGGERS: &str = "recording_triggers";
pub const MARK: &str = "recording_mark";
pub const EVENTS: &str = "recording_events";
pub const MAX_QUERY_SAMPLES: usize = 16;

pub fn handles(name: &str) -> bool {
    TOOLS.iter().any(|tool| tool.name == name)
}

const fn spec(name: &'static str, description: &'static str, schema: fn() -> Value) -> ToolSpec {
    ToolSpec {
        name,
        description,
        class: Some(Class::Read),
        also: None,
        schema,
        group: binding::RECORDING,
        wait: Duration::from_secs(5),
    }
}
fn session() -> Value {
    json!({"type":"string","description":"The viewer_session from viewer_status, already pinned by MCP."})
}
fn id() -> Value {
    json!({"type":"string","description":"Recording ID returned by recording_create."})
}
fn session_schema() -> Value {
    json!({"type":"object","properties":{"viewer_session":session()},"required":["viewer_session"],"additionalProperties":false})
}
fn recording_schema() -> Value {
    json!({"type":"object","properties":{"viewer_session":session(),"recording_id":id()},"required":["viewer_session","recording_id"],"additionalProperties":false})
}
fn cadence() -> Value {
    json!({"oneOf":[
        {"type":"object","properties":{"mode":{"const":"interval"},"milliseconds":{"type":"integer","minimum":recording::MIN_INTERVAL_MS,"maximum":recording::MAX_INTERVAL_MS}},"required":["mode","milliseconds"],"additionalProperties":false},
        {"type":"object","properties":{"mode":{"const":"hz"},"hz":{"type":"integer","minimum":1,"maximum":20}},"required":["mode","hz"],"additionalProperties":false},
        {"type":"object","properties":{"mode":{"const":"on_change"},"min_interval_ms":{"type":"integer","minimum":recording::MIN_INTERVAL_MS,"maximum":recording::MAX_INTERVAL_MS}},"required":["mode","min_interval_ms"],"additionalProperties":false},
        {"type":"object","properties":{"mode":{"const":"every_received_update"}},"required":["mode"],"additionalProperties":false},
        {"type":"object","properties":{"mode":{"const":"every_rendered_frame"}},"required":["mode"],"additionalProperties":false}
    ]})
}
fn replay_schema() -> Value {
    json!({"type":"object","additionalProperties":false,"required":["viewer_session","action"],"properties":{
        "viewer_session":session(),"action":{"enum":["open","open_archive","status","play","pause","seek","step","speed","loop","close"]},
        "tracks":{"type":"array","minItems":1,"maxItems":4,"items":{"type":"object","additionalProperties":false,"required":["recording_id","track_id"],"properties":{"recording_id":id(),"track_id":{"type":"string"},"anchor_us":{"type":"integer","minimum":0},"marker_sequence":{"type":"integer","minimum":1}}}},
        "archives":{"type":"array","minItems":1,"maxItems":4,"items":{"type":"object","additionalProperties":false,"required":["archive_id"],"properties":{"archive_id":{"type":"string"},"anchor_us":{"type":"integer","minimum":0},"marker_sequence":{"type":"integer","minimum":1}}}},
        "local_origin":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"},"description":"Current region point at which anonymous archive poses are aligned; no original world identity is restored."},
        "start_offset_us":{"type":"integer"},"duration_us":{"type":"integer","minimum":1,"maximum":120000000},"max_gap_us":{"type":"integer","minimum":50000,"maximum":5000000},"stream":{"enum":["stored","predicted","received","rendered"]},
        "offset_us":{"type":"integer","minimum":0},"reverse":{"type":"boolean"},"multiplier":{"type":"number","minimum":-4,"maximum":4},"enabled":{"type":"boolean"}
    }})
}

fn camera_schema() -> Value {
    let vector = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}});
    let quaternion = json!({"type":"array","minItems":4,"maxItems":4,"items":{"type":"number"},"description":"Unit [x,y,z,w] quaternion with local +X forward and +Z up."});
    let view = json!({"oneOf":[
        {"type":"object","additionalProperties":false,"required":["mode","position","focus"],"properties":{"mode":{"const":"fixed"},"position":vector,"focus":vector}},
        {"type":"object","additionalProperties":false,"required":["mode","object_id","camera_offset","focus_offset","inherit_rotation","horizon_lock"],"properties":{"mode":{"const":"tracked"},"object_id":{"type":"string"},"camera_offset":vector,"focus_offset":vector,"inherit_rotation":{"type":"boolean"},"horizon_lock":{"type":"boolean"}}},
        {"type":"object","additionalProperties":false,"required":["mode","avatar_id","camera_offset","focus_offset","inherit_rotation","horizon_lock"],"properties":{"mode":{"const":"avatar_tracked"},"avatar_id":{"type":"string"},"camera_offset":vector,"focus_offset":vector,"inherit_rotation":{"type":"boolean"},"horizon_lock":{"type":"boolean"}}},
        {"type":"object","additionalProperties":false,"required":["mode","position","focus"],"properties":{"mode":{"const":"fixed_global"},"position":vector,"focus":vector}},
        {"type":"object","additionalProperties":false,"required":["mode","position","rotation"],"properties":{"mode":{"const":"fixed_pose"},"position":vector,"rotation":quaternion}},
        {"type":"object","additionalProperties":false,"required":["mode","object_id","camera_offset","rotation_offset","inherit_rotation","horizon_lock"],"properties":{"mode":{"const":"mounted"},"object_id":{"type":"string"},"camera_offset":vector,"rotation_offset":quaternion,"inherit_rotation":{"type":"boolean"},"horizon_lock":{"type":"boolean"}}},
        {"type":"object","additionalProperties":false,"required":["mode","object_id","radius","height","period_ms","initial_angle_degrees","focus_offset"],"properties":{"mode":{"const":"orbit"},"object_id":{"type":"string"},"radius":{"type":"number","minimum":0.1,"maximum":64},"height":{"type":"number","minimum":-64,"maximum":64},"period_ms":{"type":"integer","minimum":1000,"maximum":600000},"initial_angle_degrees":{"type":"number"},"focus_offset":vector}},
        {"type":"object","additionalProperties":false,"required":["mode","keyframes"],"properties":{"mode":{"const":"keyframed"},"keyframes":{"type":"array","minItems":2,"maxItems":recording::MAX_CAMERA_KEYFRAMES,"items":{"type":"object","additionalProperties":false,"required":["at_ms","position","rotation"],"properties":{"at_ms":{"type":"integer","minimum":0},"position":vector,"rotation":quaternion}}}}}
    ]});
    let target_loss = json!({"oneOf":[
        {"type":"object","additionalProperties":false,"required":["mode"],"properties":{"mode":{"const":"gap"}}},
        {"type":"object","additionalProperties":false,"required":["mode","max_age_ms"],"properties":{
            "mode":{"const":"hold_last_pose"},"max_age_ms":{"type":"integer","minimum":1,"maximum":5000}
        }}
    ],"description":"Optional fallback while the target is currently authorized; gap is the default."});
    json!({"type":"object","additionalProperties":false,"required":["view","hz","width","height","fov_degrees"],"properties":{
        "view":view,"secondary_view":view,"passes":{"type":"array","uniqueItems":true,"minItems":1,"maxItems":4,"items":{"enum":["color","depth","normals","object_id"]},"description":"Diagnostic passes require 128x128 images. Color is the default."},"object_ids":{"type":"array","uniqueItems":true,"maxItems":8,"items":{"type":"string"},"description":"Explicit authorized recorded track objects for local ordinal IDs, required with object_id pass."},"target_loss":target_loss,"jpeg_quality":{"type":"integer","minimum":40,"maximum":90,"default":75},"hz":{"type":"integer","minimum":1,"maximum":recording::MAX_CAMERA_HZ,"description":"Primary view rate. Legacy dual-view hz:2 without secondary_hz retains 1 Hz per view."},"secondary_hz":{"type":"integer","minimum":1,"maximum":recording::MAX_CAMERA_HZ,"description":"Independent secondary rate; combined requested rate at most 60 Hz."},"width":{"type":"integer","minimum":128,"maximum":recording::MAX_CAMERA_EDGE},"height":{"type":"integer","minimum":128,"maximum":recording::MAX_CAMERA_EDGE},"fov_degrees":{"type":"number","minimum":5,"maximum":120},"near_clip_m":{"type":"number","minimum":0.02,"maximum":2.0,"default":0.05},"tracking_smoothing_ms":{"type":"integer","minimum":50,"maximum":5000,"description":"Optional exponential time constant for authorized tracked views; omitted disables smoothing."}
    }})
}

fn camera_frames_schema() -> Value {
    json!({"type":"object","additionalProperties":false,"required":["viewer_session","recording_id"],"properties":{"viewer_session":session(),"recording_id":id(),"sequence":{"type":"integer","minimum":1},"after_sequence":{"type":"integer","minimum":0},"view_index":{"type":"integer","minimum":1,"maximum":2}}})
}

fn create_schema() -> Value {
    let probes = json!({"type":"array","maxItems":recording::MAX_PROBES,"items":{"type":"object","properties":{
                "probe_id":{"type":"string","minLength":1,"maxLength":64},"frame":{"enum":["prim_local","global"]},
                "origin_mm":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":-4294967295000_i64,"maximum":4294967295000_i64}},
                "direction":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":-1000000,"maximum":1000000}},
                "range_mm":{"type":"integer","minimum":1,"maximum":recording::MAX_PROBE_RANGE_MM},
                "sweep_radius_mm":{"type":"integer","minimum":0,"maximum":recording::MAX_SWEEP_RADIUS_MM},
                "sources":{"type":"array","minItems":1,"maxItems":3,"uniqueItems":true,"items":{"enum":["terrain","water","viewer_geometry"]}},
                "targets":{"type":"array","maxItems":recording::MAX_PROBE_TARGETS,"uniqueItems":true,"items":{"type":"string"}}
            },"required":["probe_id","frame","origin_mm","direction","range_mm","sources"],"additionalProperties":false}});
    json!({"type":"object","properties":{
    "viewer_session":session(),"client_request_id":{"type":"string","minLength":1,"maxLength":128},
    "config":{"type":"object","properties":{
        "tracks":{"type":"array","minItems":1,"maxItems":recording::MAX_TRACKS,"items":{"type":"object","properties":{
            "track_id":{"type":"string","minLength":1,"maxLength":64},"object_id":{"type":"string"},
            "fields":{"type":"array","minItems":1,"maxItems":recording::MAX_FIELDS,"uniqueItems":true,"items":{"type":"string"}},
            "faces":{"type":"array","maxItems":recording::MAX_FACES,"uniqueItems":true,"items":{"type":"integer","minimum":0,"maximum":63}},"cadence":cadence(),
            "probes":probes
        },"required":["track_id","object_id","fields","cadence"],"additionalProperties":false}},
        "duration_ms":{"type":"integer","minimum":1,"maximum":recording::MAX_DURATION_MS},"rolling_retention_ms":{"type":"integer","minimum":1000,"maximum":recording::MAX_DURATION_MS,"description":"Optional bounded rolling history. Older committed recording segments are evicted; must not exceed duration_ms."},"start_delay_ms":{"type":"integer","minimum":0,"maximum":recording::MAX_DELAY_MS,"default":0},"capture_controls":{"type":"boolean","default":false,"description":"Opt in to local semantic movement and prepared-control observations; never raw keys or text."},
        "script_diagnostics":{"type":"array","maxItems":recording::MAX_TRACKS,"uniqueItems":true,"items":{"type":"string"},"description":"Opt in to typed owner-only script diagnostics from explicitly selected recorded owned prim UUIDs."},"camera":camera_schema()
    },"required":["tracks","duration_ms"],"additionalProperties":false}
},"required":["viewer_session","client_request_id","config"],"additionalProperties":false})
}
fn update_schema() -> Value {
    json!({"type":"object","properties":{"viewer_session":session(),"recording_id":id(),"track_id":{"type":"string","maxLength":64},"cadence":cadence()},"required":["viewer_session","recording_id","track_id","cadence"],"additionalProperties":false})
}

fn query_schema() -> Value {
    json!({"type":"object","additionalProperties":false,
    "required":["viewer_session","recording_id","track_id","start_us","end_us"],
    "properties":{
        "viewer_session":session(),"recording_id":id(),"track_id":{"type":"string","maxLength":64},
        "start_us":{"type":"integer","minimum":0,"maximum":recording::MAX_DURATION_MS * 1000},
        "end_us":{"type":"integer","minimum":0,"maximum":recording::MAX_DURATION_MS * 1000},
        "after_sequence":{"type":"integer","minimum":0},
        "limit":{"type":"integer","minimum":1,"maximum":MAX_QUERY_SAMPLES,"default":8},
        "fields":{"type":"array","minItems":1,"maxItems":recording::MAX_FIELDS,"uniqueItems":true,"items":{"type":"string"}},
        "summary":{"type":"object","additionalProperties":false,"required":["field"],"properties":{"field":{"type":"string"},"motion_metric":{"enum":["component_x","component_y","component_z","magnitude","displacement","path_distance","curvature","relative_speed","jerk","angular_acceleration","angular_speed"]},"max_gap_us":{"type":"integer","minimum":1000,"maximum":5000000},"face":{"type":"integer","minimum":0,"maximum":63},"source":{"enum":["received","viewer_state","predicted","rendered","calculated","script_reported"]},"freshness":{"enum":["cached","refreshed","unknown"]},"buckets":{"type":"integer","minimum":1,"maximum":64,"default":16},"exclude":{"type":"array","maxItems":16,"items":{"type":"object","additionalProperties":false,"required":["start_us","end_us","reason"],"properties":{"start_us":{"type":"integer","minimum":0},"end_us":{"type":"integer","minimum":0},"reason":{"type":"string","minLength":1,"maxLength":256}}}}}}
    }})
}

fn export_schema() -> Value {
    let mut schema = query_schema();
    schema["properties"]["format"] = json!({"enum":["archive","jsonl","csv"]});
    schema["properties"]["include_camera"] = json!({"enum":["metadata","images"]});
    schema["properties"]["camera_after_sequence"] = json!({"type":"integer","minimum":0});
    schema["properties"]["include_events"] = json!({"type":"boolean","default":false,"description":"Include bounded anonymous committed local control and selected-track script diagnostic events in an archive."});
    schema["properties"]["control_after_sequence"] = json!({"type":"integer","minimum":0,"default":0});
    schema["properties"]["script_after_sequence"] = json!({"type":"integer","minimum":0,"default":0});
    schema["required"] = json!([
        "viewer_session",
        "recording_id",
        "track_id",
        "start_us",
        "end_us",
        "fields",
        "format"
    ]);
    schema
}

fn compare_schema() -> Value {
    let side = json!({"type":"object","additionalProperties":false,"required":["recording_id","track_id","anchor"],"properties":{
        "recording_id":id(),"track_id":{"type":"string","maxLength":64},
        "anchor":{"oneOf":[
            {"type":"object","additionalProperties":false,"required":["kind","elapsed_us"],"properties":{"kind":{"const":"elapsed"},"elapsed_us":{"type":"integer","minimum":0}}},
            {"type":"object","additionalProperties":false,"required":["kind","sequence"],"properties":{"kind":{"enum":["marker","control"]},"sequence":{"type":"integer","minimum":1}}},
            {"type":"object","additionalProperties":false,"required":["kind","start_us","end_us","distance_m","max_gap_us"],"properties":{"kind":{"const":"path_distance"},"start_us":{"type":"integer","minimum":0},"end_us":{"type":"integer","minimum":1},"distance_m":{"type":"number","minimum":0},"max_gap_us":{"type":"integer","minimum":50000,"maximum":5000000}}}
        ]}
    }});
    json!({"type":"object","additionalProperties":false,"required":["viewer_session","baseline","candidate","field","start_offset_us","step_us","points","max_distance_us","tolerance","minimum_coverage"],"properties":{
        "viewer_session":session(),"baseline":side,"candidate":side,"field":{"type":"string"},
        "start_offset_us":{"type":"integer"},"step_us":{"type":"integer","minimum":50000,"maximum":10000000},
        "points":{"type":"integer","minimum":1,"maximum":crate::trial_comparison::MAX_POINTS},
        "max_distance_us":{"type":"integer","minimum":0,"maximum":10000000},
        "tolerance":{"type":"number","minimum":0},"minimum_coverage":{"type":"number","exclusiveMinimum":0,"maximum":1}
    }})
}

fn mark_schema() -> Value {
    json!({"type":"object","additionalProperties":false,
    "required":["viewer_session","recording_id","client_request_id","text"],
    "properties":{
        "viewer_session":session(),"recording_id":id(),
        "client_request_id":{"type":"string","minLength":1,"maxLength":128},
        "elapsed_us":{"type":"integer","minimum":0,"maximum":recording::MAX_DURATION_MS * 1000},
        "text":{"type":"string","minLength":1,"maxLength":recording::MAX_MARKER_TEXT},
        "tags":{"type":"array","maxItems":8,"uniqueItems":true,"items":{"type":"string","minLength":1,"maxLength":32}},
        "severity":{"type":"string","enum":["info","warning","error"],"default":"info"},
        "exclusion_reason":{"type":"string","minLength":1,"maxLength":256}
    }})
}

fn events_schema() -> Value {
    json!({"type":"object","additionalProperties":false,
    "required":["viewer_session","recording_id"],
    "properties":{
        "viewer_session":session(),"recording_id":id(),
        "start_us":{"type":"integer","minimum":0,"maximum":recording::MAX_DURATION_MS * 1000},
        "end_us":{"type":"integer","minimum":0,"maximum":recording::MAX_DURATION_MS * 1000},
        "after_sequence":{"type":"integer","minimum":0},
        "tag":{"type":"string","minLength":1,"maxLength":32},
        "severity":{"type":"string","enum":["info","warning","error"]},
        "kind":{"type":"string","enum":["markers","controls","script_diagnostics"],"default":"markers"},
        "limit":{"type":"integer","minimum":1,"maximum":64,"default":32}
    }})
}

pub const TOOLS: &[ToolSpec] = &[
    spec(
        SCENARIO,
        "Validate, dry run, start, inspect, cancel or report a versioned experiment with an explicitly isolated viewer, bounded trials, matched initial pose, native control leases, markers, capture and observable assertions. Starting requires Navigation and Read Allow.",
        || json!({"type":"object","additionalProperties":false,"required":["viewer_session","action"],"properties":{"viewer_session":session(),"action":{"enum":["validate","dry_run","start","status","cancel","report","fixture_report"]},"plan":{"type":"object","description":"Scenario version 1; fixture_id, mode demo/live, target UUID, expected_region, initial pose/seat and settle tolerance, recording capture config, trials with repetitions, steps and assertions."},"fixture":{"type":"object","description":"Offline fixture version 1 with explicitly supplied timestamped position/velocity samples, marker times, normalized horizontal heading, gap and stopping tolerances, assertions. No inputs or world edits."}}}),
    ),
    spec(
        REPLAY,
        "Open up to four authorized finalized recording tracks as historical local-only pose overlays, aligned by elapsed time or marker. Play, pause, seek, step, set speed, reverse, loop and close. No simulator edits. Choose stored, predicted, native received or acknowledged rendered region poses.",
        replay_schema,
    ),
    spec(
        CAMERA_FRAMES,
        "List committed synchronized camera frame metadata, or retrieve one frame by sequence with its JPEG. Requires current Camera and Read access and target authorization.",
        camera_frames_schema,
    ),
    ToolSpec {
        wait: Duration::from_secs(30),
        ..spec(
            VIDEO_EXPORT,
            "Encode a finalized authorized color-camera window to bounded MP4 or WebM using an existing locally configured compatible encoder. Preserves actual requested elapsed time and explicitly replaces unavailable intervals with black; returns digest and original timing map. Requires Camera and Read Allow.",
            || json!({"type":"object","additionalProperties":false,"required":["viewer_session","recording_id","view_index","start_us","end_us","format"],"properties":{"viewer_session":session(),"recording_id":id(),"view_index":{"type":"integer","minimum":1,"maximum":2},"start_us":{"type":"integer","minimum":0},"end_us":{"type":"integer","minimum":0},"format":{"enum":["mp4","webm"]}}}),
        )
    },
    ToolSpec {
        group: binding::RECORDING_ARCHIVE,
        ..spec(
            ARCHIVE,
            "Open a portable bounded recording archive page using its exact JSON payload and SHA-256, retrieve the validated historical data, or close the local in-memory archive. No disk path or simulator objects are accessed.",
            || json!({"type":"object","additionalProperties":false,"required":["viewer_session","action"],"properties":{"viewer_session":session(),"action":{"enum":["open","get","close"]},"payload":{"type":"string","maxLength":524288},"sha256":{"type":"string","minLength":64,"maxLength":64},"archive_id":{"type":"string"}}}),
        )
    },
    ToolSpec {
        wait: Duration::from_secs(30),
        ..spec(
            EXPORT,
            "Export a bounded currently authorized page of selected numeric, vector or boolean fields as archive JSON, JSONL or CSV. Includes SHA-256 integrity, anonymous marker timing metadata and continuation cursor. No raw identities, free text, protected assets or paths are exported.",
            export_schema,
        )
    },
    ToolSpec {
        wait: Duration::from_secs(30),
        ..spec(
            COMPARE,
            "Compare one recorded scalar field in two finalized current-session tracks, aligned by elapsed time, a committed marker or control event. Returns nearest observed sample references, provenance, deltas, coverage and tolerance results. Both tracks require current retrieval permission.",
            compare_schema,
        )
    },
    ToolSpec {
        group: binding::RECORDING_TRIGGERS,
        ..spec(
            TRIGGERS,
            "Arm, disarm or inspect bounded compound predicates on recorded fields. Query the returned original journal time windows, including available pre/post history and gaps.",
            || json!({"type":"object","additionalProperties":false,"required":["viewer_session","recording_id","action"],"properties":{"viewer_session":session(),"recording_id":id(),"action":{"enum":["arm","disarm","status"]},"rules":{"type":"array","minItems":1,"maxItems":8,"items":{"type":"object","description":"Rule id, predicates, combine all/any, debounce_us, cooldown_us, max_age_us, pre_us, post_us, optional burst {track_id,cadence,duration_us}; predicates select track_id, field, optional face and condition above/below/change/missing."}}}}),
        )
    },
    spec(
        MARK,
        "Add an idempotent local marker to a running recording, optionally referring to an earlier elapsed time. Exclusion notes preserve all raw samples.",
        mark_schema,
    ),
    spec(
        EVENTS,
        "List timestamped local markers or opt-in semantic control events for a current-session recording, with bounds and a sequence cursor. Tag and severity apply to markers. Accepted and committed events are distinguished.",
        events_schema,
    ),
    ToolSpec {
        wait: Duration::from_secs(30),
        ..spec(
            QUERY,
            "Reconstruct a bounded page of stored samples on one track in a current viewer-session recording. The time window is inclusive, in microseconds since recording start. Supply the returned after-sequence cursor for the next page. An optional summary selects a numeric field for exact percentiles and extrema buckets with explicit reasoned exclusion intervals. Current object and field rights must permit retrieval.",
            query_schema,
        )
    },
    spec(
        CAPABILITIES,
        "Discover supported recording tracks, rates, storage and limits for this viewer session.",
        session_schema,
    ),
    spec(
        CREATE,
        "Create a local bounded recording with object property tracks and an explicit idempotency key. No samples are recorded until start.",
        create_schema,
    ),
    spec(
        START,
        "Start or schedule an existing recording. The viewer samples autonomously while MCP is idle.",
        recording_schema,
    ),
    spec(
        UPDATE,
        "Update one track's cadence with a timestamped configuration revision.",
        update_schema,
    ),
    spec(
        STATUS,
        "Read one recording's phase, achieved counts, missed deadlines, queue, disk and error state.",
        recording_schema,
    ),
    spec(
        STOP,
        "Stop a recording immediately and finalize asynchronously. Repeating stop is harmless.",
        recording_schema,
    ),
    spec(LIST, "List recordings owned by this viewer session.", session_schema),
    spec(
        DELETE,
        "Delete one completed recording from this viewer session's local storage. Running recordings must be stopped first.",
        recording_schema,
    ),
];
