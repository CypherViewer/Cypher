//! Login binding and capability versions (folderstorm/plans/mcp-receipts.md,
//! sections 2 and 3): the `viewer_session` that names one login of one
//! running bridge, and the map of tool groups each side implements.
//!
//! - **`viewer_session`**: `vs-` and 32 hex digits from the OS random
//!   source, new for each login generation the viewer reports and for each
//!   start of the bridge (its epoch: a new [`crate::Bridge`] remembers no
//!   session of an older one). Not the agent id, not the simulator's session
//!   id, and not a secret: the token is still required, and the value is
//!   useless elsewhere.
//! - **Capabilities**: `{group: version}`. The viewer advertises its own in
//!   `/v1/health` and `viewer_status`; the sidecar sends its own with every
//!   call (`CallRequest::features`). An addition keeps `API_VERSION` 1; a
//!   field whose meaning changes raises its group's version (the viewer then
//!   keeps the older meaning for a sidecar declaring the older version); a
//!   broken wire raises `API_VERSION`.

use crate::protocol::{ErrorCode, ToolError, ToolSpec, building};
use std::collections::BTreeMap;

/// `{group: version}`.
pub type Capabilities = BTreeMap<String, u32>;

/// Phases 1 and 2: the inventory and outfit reads and changes,
/// `viewer_status`, `wait_for_bake`.
pub const INVENTORY: &str = "inventory";
/// `viewer_session`, `CallRequest::session` and `session_changed`, with the
/// capability negotiation itself (`CallRequest::features`, `unsupported`).
pub const LOGIN_BINDING: &str = "login_binding";
/// Phase 3, part 1: the camera, pictures and thumbnails (#21).
pub const CAMERA: &str = "camera";
/// Phase 3, part 2: the inventory gaps (#25).
pub const INVENTORY_GAPS: &str = "inventory_gaps";
/// Resident lookup and inventory gifts, including receiving-side confirmation.
pub const DISTRIBUTION: &str = "distribution";
/// Phase 3, part 3: the world observations (#27).
pub const WORLD: &str = "world";
/// Session routing (folderstorm/plans/mcp-routing.md): the shared
/// discovery folder, and `profile`, `managed` and `character` in health and
/// `viewer_status`.
pub const SESSIONS: &str = "sessions";

/// Receipts (mcp-receipts.md, section 4): `operation_id`,
/// `client_request_id`, `assistant_operation_status`, the `conflict` code.
pub const RECEIPTS: &str = "receipts";
/// Batch plans (mcp-receipts.md, section 6): the previews,
/// `inventory_execute_plan`, the `stale` code.
pub const PLANS: &str = "plans";
/// Guarded operations (mcp-receipts.md, section 5): early answers,
/// `assistant_operation_cancel`, the `cancelled` code.
pub const OPERATIONS: &str = "operations";
/// Explicit MCP session activity boundaries.
pub const ACTIVITY: &str = "activity";
/// Folderstorm: the navigation tools (phase 3, part 4): `navigation_*`, the
/// `navigation` permission class.
pub const NAVIGATION: &str = "navigation";
/// Folderstorm: content editing (mcp-content.md): notecard and script
/// reads, previews, saves and compiles, and the `Content` class.
pub const CONTENT: &str = "content";
/// Folderstorm: object inspection and lifecycle (mcp-objects.md): the
/// `object_*` tools and the `objects` and `take` classes.
pub const OBJECTS: &str = "objects";
/// Folderstorm: scripts inside objects (mcp-task-scripts.md): the
/// `object_script_*` tools, `script_debug_poll` and the `scripts` class.
pub const TASK_SCRIPTS: &str = "task_scripts";
/// Folderstorm: script testing (mcp-script-testing.md): touch, script
/// dialogs, channel lines, test recipes and the `interact` class.
pub const SCRIPT_TESTING: &str = "script_testing";
/// Folderstorm: building (mcp-building.md): the `build_*` tools, the
/// inventory permission tools and the `build` class.
pub const BUILDING: &str = "building";
/// Guarded per-link physics writes.
pub const PHYSICS: &str = "physics";
pub const BUILD_BATCH: &str = "build_batch";
pub const BUILD_FEATURES: &str = "build_features";
/// Folderstorm: gestures (mcp-gestures.md): the `gesture_*` tools and the
/// `gestures` class.
pub const GESTURES: &str = "gestures";
/// Folderstorm: own posing (mcp-gestures.md): the `pose_*` tools and the
/// `pose` class.
pub const POSING: &str = "posing";
/// Folderstorm: the camera read (mcp-uploads.md): `camera_get`.
pub const CAMERA_READ: &str = "camera_read";
/// Native display preference snapshots and conditional edits.
pub const PREFERENCES: &str = "preferences";
/// Folderstorm: file uploads (mcp-uploads.md): the `inventory_upload_*`
/// tools, `inventory_snapshot_upload` and the `upload` class.
pub const UPLOADS: &str = "uploads";
pub const RECORDING: &str = "recording";
pub const RECORDING_ARCHIVE: &str = "recording_archive";
pub const RECORDING_ARCHIVE_CAMERA: &str = "recording_archive_camera";
pub const RECORDING_ARCHIVE_EVENTS: &str = "recording_archive_events";
pub const RECORDING_TRIGGERS: &str = "recording_triggers";
pub const RECORDING_SCRIPT_DIAGNOSTICS: &str = "recording_script_diagnostics";

/// What this build implements. Later groups add theirs.
pub const CAPABILITIES: &[(&str, u32)] = &[
    (INVENTORY, 2),
    (CAMERA, 1),
    (INVENTORY_GAPS, 1),
    (DISTRIBUTION, 1),
    (WORLD, 1),
    (LOGIN_BINDING, 1),
    (SESSIONS, 1),
    (RECEIPTS, 1),   // Folderstorm: receipts (mcp-receipts.md, checkpoint 3)
    (PLANS, 1),      // Folderstorm: batch plans (checkpoint 4)
    (OPERATIONS, 1), // Folderstorm: guarded operations (checkpoint 5)
    (ACTIVITY, 1),
    (NAVIGATION, 7),     // Folderstorm: navigation (phase 3, part 4)
    (CONTENT, 2),        // Folderstorm: content editing (mcp-content.md)
    (OBJECTS, 2),        // Folderstorm: object inspection and lifecycle (mcp-objects.md)
    (TASK_SCRIPTS, 2),   // Folderstorm: scripts inside objects (mcp-task-scripts.md)
    (SCRIPT_TESTING, 1), // Folderstorm: script testing (mcp-script-testing.md)
    (RECORDING, 10),
    (RECORDING_ARCHIVE, 1),
    (RECORDING_ARCHIVE_CAMERA, 1),
    (RECORDING_ARCHIVE_EVENTS, 1),
    (RECORDING_TRIGGERS, 2),
    (RECORDING_SCRIPT_DIAGNOSTICS, 1),
    (BUILD_FEATURES, 2),
    (BUILDING, 9), // Native General controls and parametric base transitions.
    (PHYSICS, 1),
    (BUILD_BATCH, 1),
    (GESTURES, 1),    // Folderstorm: gestures (mcp-gestures.md)
    (POSING, 1),      // Folderstorm: own posing (mcp-gestures.md)
    (CAMERA_READ, 1), // Folderstorm: camera read (mcp-uploads.md)
    (PREFERENCES, 1),
    (UPLOADS, 1), // Folderstorm: file uploads (mcp-uploads.md)
];

/// [`CAPABILITIES`] as a map.
pub fn capabilities() -> Capabilities {
    CAPABILITIES
        .iter()
        .map(|(group, version)| ((*group).to_owned(), *version))
        .collect()
}

/// What a viewer that advertises no capabilities implements: phases 1 and
/// 2, without login binding.
pub fn assumed() -> Capabilities {
    [(INVENTORY.to_owned(), 1)].into_iter().collect()
}

/// Whether a viewer implements the minimum group version for this tool.
pub fn supports(viewer: &Capabilities, spec: &ToolSpec) -> bool {
    let minimum = match spec.name {
        building::LINK | building::UNLINK => 3,
        building::PROPERTY_CATALOGUE | building::OBJECT_INSPECT => 4,
        building::LINKSET_INSPECT => 5,
        crate::protocol::recording::QUERY => 2,
        crate::protocol::recording::COMPARE | crate::protocol::recording::EXPORT => 5,
        crate::protocol::recording::CAMERA_FRAMES => 6,
        crate::protocol::recording::VIDEO_EXPORT => 9,
        crate::protocol::recording::REPLAY => 7,
        crate::protocol::recording::SCENARIO => 8,
        crate::protocol::recording::MARK | crate::protocol::recording::EVENTS => 3,
        building::SHAPE => 6,
        building::ALIGN | building::SNAP => 2,
        crate::protocol::objects::CREATE_SCRIPT => 2,
        building::EDIT | "navigation_control" | "navigation_message" | "navigation_events" | "navigation_permission_reply" => 2,
        _ => 1,
    };
    viewer.get(spec.group).is_some_and(|version| *version >= minimum)
}

/// The groups this build implements that `other` lacks, or knows only in
/// an older version.
pub fn missing(other: &Capabilities) -> Vec<&'static str> {
    CAPABILITIES
        .iter()
        .filter(|(group, version)| other.get(*group).is_none_or(|v| v < version))
        .map(|(group, _)| *group)
        .collect()
}

/// A fresh `viewer_session`.
pub fn new_viewer_session() -> std::io::Result<String> {
    random_id("vs-")
}

/// `prefix` and 32 hex digits from the OS random source: a
/// `viewer_session` (`vs-`), the host controller's `host_session` (`hc-`).
pub fn random_id(prefix: &str) -> std::io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(format!("no random source: {e}")))?;
    Ok(format!("{prefix}{}", bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

/// Whether `value` has the form of a `viewer_session`.
pub fn is_viewer_session(value: &str) -> bool {
    is_random_id(value, "vs-")
}

/// Whether `value` has the form of a [`random_id`] with that prefix.
pub fn is_random_id(value: &str, prefix: &str) -> bool {
    value.len() == prefix.len() + 32 && value.starts_with(prefix) && value[prefix.len()..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// A bound call reached another login than the one it was pinned to.
pub fn session_changed(current: Option<&str>) -> ToolError {
    let now = if current.is_some() {
        "the viewer is on another login now (logged out and in again, another character, or local assistant access turned off and on)"
    } else {
        "the viewer is logged out now"
    };
    ToolError {
        viewer_session: current.map(str::to_owned),
        ..ToolError::new(
            ErrorCode::SessionChanged,
            format!(
                "{now}: this call was not run. Ids from earlier answers may belong to another inventory: call viewer_status and look again before retrying"
            ),
        )
    }
}

/// The viewer does not implement `spec`: it is older than the sidecar.
pub fn unsupported(spec: &ToolSpec) -> ToolError {
    let product = folderstorm_brand::PRODUCT;
    ToolError::new(
        ErrorCode::Unsupported,
        format!(
            "the running {product} is older than this assistant connector: it does not have `{}` (tool group `{}`). Update {product}; nothing was sent",
            spec.name, spec.group
        ),
    )
}

/// Folderstorm: whether a viewer implementing `viewer` can take these
/// arguments of a tool it has: a `client_request_id` needs `receipts` (an
/// older viewer would refuse it as an unknown argument, and dropping it
/// would make a retry unsafe without a word).
pub fn check_arguments(viewer: &Capabilities, spec: &ToolSpec, arguments: &serde_json::Value) -> Result<(), ToolError> {
    if spec.name == crate::protocol::recording::QUERY
        && arguments.get("summary").is_some()
        && viewer.get(RECORDING_TRIGGERS).is_none_or(|version| *version < 2)
    {
        return Err(ToolError::new(ErrorCode::Unsupported, "Update the viewer for recording summaries"));
    }
    if ((spec.name == building::EDIT
        && matches!(
            arguments["action"].as_str(),
            Some("sale" | "include_in_search" | "group" | "deed_to_group" | "group_share" | "everyone_move" | "everyone_copy" | "media")
        ))
        || (spec.name == building::SHAPE && arguments["changes"].get("base_type").is_some())
        || (spec.name == building::OBJECT_GET && arguments["media"] == true))
        && viewer.get(BUILDING).is_none_or(|version| *version < 9)
    {
        return Err(ToolError::new(
            ErrorCode::Unsupported,
            "Update the viewer for native General or base-type editing",
        ));
    }
    if spec.name == building::MATERIAL
        && (arguments.get("legacy").is_some() || arguments.get("reset_legacy").is_some())
        && viewer.get(BUILDING).is_none_or(|version| *version < 8)
    {
        return Err(ToolError::new(
            ErrorCode::Unsupported,
            "Update the viewer for native legacy material edits",
        ));
    }
    if ((spec.name == crate::protocol::recording::CREATE && arguments["config"].get("script_diagnostics").is_some())
        || (spec.name == crate::protocol::recording::EVENTS && arguments["kind"] == "script_diagnostics"))
        && viewer.get(RECORDING_SCRIPT_DIAGNOSTICS).is_none_or(|version| *version < 1)
    {
        return Err(ToolError::new(
            ErrorCode::Unsupported,
            "Update the viewer for typed recording script diagnostics",
        ));
    }
    if spec.name == crate::protocol::recording::EXPORT
        && ["include_events", "control_after_sequence", "script_after_sequence"]
            .iter()
            .any(|key| arguments.get(*key).is_some())
        && viewer.get(RECORDING_ARCHIVE_EVENTS).is_none_or(|version| *version < 1)
    {
        return Err(ToolError::new(
            ErrorCode::Unsupported,
            "Update the viewer for anonymous portable recording events",
        ));
    }
    // Never let an older viewer treat a targeted stand as unconditional,
    // or a script language choice as the previous Mono default.
    if spec.name == "navigation_control" {
        let required = match arguments["action"].as_str() {
            Some("pointer_move") => 5,
            Some("input_sequence") => 6,
            Some("automation_mode") => 7,
            Some("held_input")
                if arguments["keys"]
                    .as_array()
                    .is_some_and(|keys| keys.iter().any(|key| key == "mouse_right")) =>
            {
                6
            }
            _ => 0,
        };
        if required != 0 && viewer.get(NAVIGATION).is_none_or(|version| *version < required) {
            return Err(ToolError::new(
                ErrorCode::Unsupported,
                "Update the viewer for this native input action",
            ));
        }
    }
    if spec.name == "navigation_control"
        && matches!(arguments["action"].as_str(), Some("held_input" | "mouse_delta"))
        && viewer.get(NAVIGATION).is_none_or(|v| *v < 4)
    {
        return Err(ToolError::new(
            ErrorCode::Unsupported,
            "Update the viewer for held movement and relative mouse input",
        ));
    }
    if spec.name == "navigation_control"
        && (arguments["action"] == "unsit" || (arguments["action"] == "stand" && arguments.get("object_id").is_some()))
        && viewer.get(NAVIGATION).is_none_or(|v| *v < 3)
    {
        return Err(ToolError::new(ErrorCode::Unsupported, "Update the viewer for targeted unsit"));
    }
    if matches!(spec.group, CONTENT | TASK_SCRIPTS)
        && (arguments.get("language").is_some() || arguments["compiler"] == "luau")
        && viewer.get(spec.group).is_none_or(|v| *v < 2)
    {
        return Err(ToolError::new(
            ErrorCode::Unsupported,
            "Update the viewer for explicit script languages",
        ));
    }
    // Version 2 understands single-child unlink and up to 15 standalone
    // roots per link request. Do not strip a scope selector for old viewers.
    if spec.name == building::EDIT && viewer.get(BUILDING).is_none_or(|version| *version < 3) {
        let children = arguments.get("children");
        if arguments.get("all").is_some()
            || (arguments["action"] == "unlink" && children.is_some())
            || children.and_then(serde_json::Value::as_array).is_some_and(|rows| rows.len() > 15)
        {
            return Err(ToolError::new(
                ErrorCode::Unsupported,
                "Update the viewer for grouped link and unlink operations",
            ));
        }
    }
    if spec.name == crate::protocol::recording::EXPORT
        && arguments.get("include_camera").is_some()
        && !viewer.contains_key(RECORDING_ARCHIVE_CAMERA)
    {
        return Err(ToolError::new(
            ErrorCode::Unsupported,
            "Update the viewer for portable camera archives",
        ));
    }
    if spec.name == crate::protocol::recording::CREATE
        && arguments["config"].get("camera").is_some_and(|v| !v.is_null())
        && viewer.get(RECORDING).is_none_or(|v| *v < 6)
    {
        return Err(ToolError::new(
            ErrorCode::Unsupported,
            "Update the viewer for recording camera tracks",
        ));
    }
    if spec.name == crate::protocol::recording::CREATE
        && arguments["config"]["camera"].is_object()
        && (arguments["config"]["camera"].get("secondary_hz").is_some()
            || arguments["config"]["camera"]["hz"].as_u64().is_some_and(|hz| {
                hz > 2
                    || arguments["config"]["duration_ms"]
                        .as_u64()
                        .is_some_and(|ms| ms.saturating_mul(hz).div_ceil(1000) > 120)
            }))
        && viewer.get(RECORDING).is_none_or(|version| *version < 10)
    {
        return Err(ToolError::new(
            ErrorCode::Unsupported,
            "Update the viewer for high-rate or long camera recordings",
        ));
    }
    if spec.name == crate::protocol::recording::CREATE
        && (arguments["config"]["camera"].get("passes").is_some()
            || arguments["config"]["camera"].get("object_ids").is_some()
            || arguments["config"]["tracks"].as_array().is_some_and(|tracks| {
                tracks.iter().any(|track| {
                    track["fields"].as_array().is_some_and(|fields| {
                        fields.iter().any(|field| {
                            matches!(
                                field.as_str(),
                                Some("motion.composed_received_position" | "motion.composed_received_rotation")
                            )
                        })
                    })
                })
            }))
        && viewer.get(RECORDING).is_none_or(|version| *version < 9)
    {
        return Err(ToolError::new(
            ErrorCode::Unsupported,
            "Update the viewer for diagnostic camera passes or composed received poses",
        ));
    }
    if matches!(spec.name, building::SURFACE | building::MATERIAL)
        && viewer.get(BUILDING).is_none_or(|version| *version < 7)
        && ["faces", "all_faces", "bump", "shininess", "planar", "overrides", "reset_overrides"]
            .iter()
            .any(|key| arguments.get(*key).is_some())
    {
        return Err(ToolError::new(
            ErrorCode::Unsupported,
            "Update the viewer for face masks and material overrides",
        ));
    }
    if spec.name == "items_wear" && arguments.get("attachment_point").is_some() && viewer.get(INVENTORY).is_none_or(|version| *version < 2)
    {
        return Err(ToolError::new(
            ErrorCode::Unsupported,
            "Update the viewer for targeted attachment placement",
        ));
    }
    if arguments.get(crate::receipts::CLIENT_REQUEST_ID).is_some() && !viewer.contains_key(RECEIPTS) {
        let product = folderstorm_brand::PRODUCT;
        return Err(ToolError::new(
            ErrorCode::Unsupported,
            format!(
                "the running {product} is older than this assistant connector: `{}` cannot take a `client_request_id` (tool group `{RECEIPTS}`). Update {product}, or call it without one; nothing was sent",
                spec.name
            ),
        ));
    }
    Ok(())
}

/// The `viewer_session` of each login generation, for one bridge.
#[derive(Debug, Default)]
pub(crate) struct Binding {
    generation: Option<u64>,
    session: Option<String>,
    /// The random source failed for this generation (logged once).
    failed: bool,
}

impl Binding {
    /// The viewer's login now: generation `generation`, logged in or not.
    pub(crate) fn update(&mut self, generation: u64, logged_in: bool) {
        if self.generation != Some(generation) {
            self.generation = Some(generation);
            self.session = None;
            self.failed = false;
        }
        if !logged_in {
            self.session = None;
        } else if self.session.is_none() && !self.failed {
            match new_viewer_session() {
                Ok(session) => self.session = Some(session),
                Err(e) => {
                    // no binding until the next login: bound calls are refused
                    log::warn!("local assistant bridge: no viewer session: {e}");
                    self.failed = true;
                }
            }
        }
    }

    pub(crate) fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{self, CallRequest, Health};
    use serde_json::json;

    #[test]
    fn a_viewer_session_is_fresh_for_each_generation_and_absent_logged_out() {
        let mut b = Binding::default();
        b.update(0, false);
        assert_eq!(b.session(), None);
        b.update(1, true);
        let first = b.session().expect("logged in").to_owned();
        assert!(is_viewer_session(&first), "{first}");
        b.update(1, true);
        assert_eq!(b.session(), Some(first.as_str()), "the same login on every frame");
        b.update(2, false);
        assert_eq!(b.session(), None);
        b.update(3, true);
        let second = b.session().expect("logged in").to_owned();
        assert_ne!(first, second);
        // a new bridge (a new epoch) never gives the same value again for
        // the same generation
        let mut other = Binding::default();
        other.update(3, true);
        assert_ne!(other.session(), Some(second.as_str()));
        assert!(!is_viewer_session("vs-12"));
        assert!(!is_viewer_session(&format!("xx-{}", &first[3..])));
    }

    #[test]
    fn query_capability_does_not_disable_older_recording_lifecycle() {
        let current = capabilities();
        let mut old = current.clone();
        old.insert(RECORDING.to_owned(), 1);
        let query = protocol::tool(crate::protocol::recording::QUERY).expect("listed");
        assert!(supports(&current, query));
        assert!(!supports(&old, query));
        assert!(supports(&old, protocol::tool(crate::protocol::recording::STATUS).expect("listed")));
        old.insert(RECORDING.to_owned(), 2);
        assert!(supports(&old, query));
        for name in [crate::protocol::recording::MARK, crate::protocol::recording::EVENTS] {
            let spec = protocol::tool(name).expect("listed");
            assert!(supports(&current, spec));
            assert!(!supports(&old, spec));
        }
    }

    #[test]
    fn surface_masks_and_overrides_require_v7_without_breaking_single_faces() {
        let current = capabilities();
        let mut previous = current.clone();
        previous.insert(BUILDING.to_owned(), 6);
        for (name, patch) in [
            (building::SURFACE, serde_json::json!({"faces":[0,1],"glow":0.5})),
            (building::MATERIAL, serde_json::json!({"face":0,"overrides":{"roughness":0.5}})),
        ] {
            let spec = protocol::tool(name).expect("tool");
            assert!(check_arguments(&current, spec, &patch).is_ok());
            assert_eq!(
                check_arguments(&previous, spec, &patch).expect_err("older viewer").code,
                ErrorCode::Unsupported
            );
            assert!(check_arguments(&previous, spec, &serde_json::json!({"face":0})).is_ok());
        }
    }

    #[test]
    fn legacy_materials_require_v8_without_breaking_pbr_edits() {
        let current = capabilities();
        let mut previous = current.clone();
        previous.insert(BUILDING.to_owned(), 7);
        let material = protocol::tool(building::MATERIAL).expect("material tool");
        for arguments in [json!({"face":0,"legacy":{"glossiness":100}}), json!({"face":0,"reset_legacy":true})] {
            assert!(check_arguments(&current, material, &arguments).is_ok());
            assert_eq!(
                check_arguments(&previous, material, &arguments).expect_err("older viewer").code,
                ErrorCode::Unsupported
            );
        }
        assert!(check_arguments(&previous, material, &json!({"face":0,"overrides":{"roughness":0.5}})).is_ok());
    }

    #[test]
    fn linkset_calls_negotiate_v3_without_disabling_v2_edits() {
        let current = capabilities();
        assert_eq!(current[BUILDING], 9);
        let mut v5 = current.clone();
        v5.insert(BUILDING.to_owned(), 5);
        let shape = protocol::tool(building::SHAPE).expect("listed");
        assert!(supports(&current, shape));
        assert!(!supports(&v5, shape));
        assert!(supports(&v5, protocol::tool(building::LINKSET_INSPECT).expect("listed")));
        let mut v4 = current.clone();
        v4.insert(BUILDING.to_owned(), 4);
        let page = protocol::tool(building::LINKSET_INSPECT).expect("listed");
        assert!(supports(&current, page));
        assert!(!supports(&v4, page));
        assert!(supports(&v4, protocol::tool(building::OBJECT_INSPECT).expect("listed")));
        let mut v3 = current.clone();
        v3.insert(BUILDING.to_owned(), 3);
        for name in [building::PROPERTY_CATALOGUE, building::OBJECT_INSPECT] {
            let spec = protocol::tool(name).expect("listed");
            assert!(supports(&current, spec));
            assert!(!supports(&v3, spec));
            assert!(!supports(&assumed(), spec));
        }
        let mut previous = current.clone();
        previous.insert(BUILDING.to_owned(), 2);
        for name in [building::LINK, building::UNLINK] {
            let spec = protocol::tool(name).expect("listed");
            assert!(supports(&current, spec));
            assert!(supports(&v3, spec));
            assert!(!supports(&previous, spec));
            assert!(!supports(&assumed(), spec));
        }
        let edit = protocol::tool(building::EDIT).expect("edit");
        assert!(supports(&previous, edit));
        let roots = |n: usize| {
            (0..n)
                .map(|i| json!({"object_id":format!("object-{i}"),"revision":format!("read-{i}")}))
                .collect::<Vec<_>>()
        };
        for legacy in [
            json!({"action":"link","children":roots(15)}),
            json!({"action":"unlink"}),
            json!({"action":"name","value":"Example"}),
        ] {
            assert!(check_arguments(&previous, edit, &legacy).is_ok());
        }
        for grouped in [
            json!({"action":"link","children":roots(16)}),
            json!({"action":"unlink","children":roots(1)}),
            json!({"action":"unlink","all":true}),
        ] {
            assert_eq!(
                check_arguments(&previous, edit, &grouped).expect_err("requires v3").code,
                ErrorCode::Unsupported
            );
            assert!(check_arguments(&current, edit, &grouped).is_ok());
        }
    }

    #[test]
    fn old_viewers_do_not_receive_targeted_unsit_or_lua() {
        let mut old = capabilities();
        old.insert(NAVIGATION.into(), 2);
        old.insert(CONTENT.into(), 1);
        old.insert(TASK_SCRIPTS.into(), 1);
        for (tool, args) in [
            ("navigation_control", serde_json::json!({"action":"stand","object_id":"seat"})),
            ("navigation_control", serde_json::json!({"action":"unsit","object_id":"seat"})),
            ("inventory_save_compile_script", serde_json::json!({"language":"slua"})),
            ("object_script_save_compile", serde_json::json!({"compiler":"luau"})),
        ] {
            let spec = protocol::tool(tool).unwrap();
            assert!(check_arguments(&old, spec, &args).is_err());
            assert!(check_arguments(&capabilities(), spec, &args).is_ok());
        }
        assert!(
            check_arguments(
                &old,
                protocol::tool("navigation_control").unwrap(),
                &serde_json::json!({"action":"stand"})
            )
            .is_ok()
        );
    }
    #[test]
    fn old_navigation_viewers_do_not_receive_held_input() {
        let mut old = capabilities();
        old.insert(NAVIGATION.into(), 3);
        let spec = protocol::tool("navigation_control").unwrap();
        for args in [
            serde_json::json!({"action":"held_input","keys":["forward"],"duration_ms":100}),
            serde_json::json!({"action":"mouse_delta","dx":20,"dy":0}),
        ] {
            assert_eq!(check_arguments(&old, spec, &args).unwrap_err().code, ErrorCode::Unsupported);
            assert!(check_arguments(&capabilities(), spec, &args).is_ok());
        }
    }

    #[test]
    fn pointer_and_sequence_require_their_native_navigation_versions() {
        let mut old = capabilities();
        let spec = protocol::tool("navigation_control").unwrap();
        let pointer = serde_json::json!({"action":"pointer_move","x":10,"y":10});
        let sequence = serde_json::json!({"action":"input_sequence","steps":[{"keys":["forward"],"duration_ms":200}]});
        old.insert(NAVIGATION.into(), 4);
        assert_eq!(check_arguments(&old, spec, &pointer).unwrap_err().code, ErrorCode::Unsupported);
        old.insert(NAVIGATION.into(), 5);
        assert!(check_arguments(&old, spec, &pointer).is_ok());
        assert_eq!(check_arguments(&old, spec, &sequence).unwrap_err().code, ErrorCode::Unsupported);
        assert!(check_arguments(&capabilities(), spec, &sequence).is_ok());
        let right = serde_json::json!({"action":"held_input","keys":["mouse_right"],"duration_ms":200});
        assert_eq!(check_arguments(&old, spec, &right).unwrap_err().code, ErrorCode::Unsupported);
        assert!(check_arguments(&capabilities(), spec, &right).is_ok());
        let mode = serde_json::json!({"action":"automation_mode","background_inputs":true,"foreground_rendering":true});
        old.insert(NAVIGATION.into(), 6);
        assert_eq!(check_arguments(&old, spec, &mode).unwrap_err().code, ErrorCode::Unsupported);
        assert!(check_arguments(&capabilities(), spec, &mode).is_ok());
    }

    #[test]
    fn script_diagnostics_require_their_independent_capability() {
        let mut older = capabilities();
        older.remove(RECORDING_SCRIPT_DIAGNOSTICS);
        for (name, args) in [
            (
                crate::protocol::recording::CREATE,
                serde_json::json!({"config":{"script_diagnostics":["source"]}}),
            ),
            (crate::protocol::recording::EVENTS, serde_json::json!({"kind":"script_diagnostics"})),
        ] {
            let spec = protocol::tool(name).expect("tool");
            assert_eq!(
                check_arguments(&older, spec, &args).expect_err("unsupported viewer").code,
                ErrorCode::Unsupported
            );
            assert!(check_arguments(&capabilities(), spec, &args).is_ok());
        }
        let spec = protocol::tool(crate::protocol::recording::CREATE).expect("create");
        assert!(check_arguments(&older, spec, &serde_json::json!({"config":{}})).is_ok());
    }

    #[test]
    fn portable_events_are_independently_negotiated() {
        let mut older = capabilities();
        older.remove(RECORDING_ARCHIVE_EVENTS);
        let spec = protocol::tool(crate::protocol::recording::EXPORT).expect("export");
        let args = serde_json::json!({"format":"archive","include_events":true});
        assert_eq!(
            check_arguments(&older, spec, &args).expect_err("older viewer").code,
            ErrorCode::Unsupported
        );
        assert!(check_arguments(&capabilities(), spec, &args).is_ok());
        assert!(check_arguments(&older, spec, &serde_json::json!({"format":"archive"})).is_ok());
    }

    #[test]
    fn this_build_supports_its_own_catalogue() {
        let mine = capabilities();
        assert!(protocol::all().all(|t| supports(&mine, t)), "every tool has a group of this build");
        assert!(
            protocol::all().filter(|t| t.group == INVENTORY).all(|t| supports(&assumed(), t)),
            "phases 1 and 2 for a viewer that advertises nothing"
        );
        assert!(!protocol::all().all(|t| supports(&assumed(), t)), "not the later groups");
        assert!(missing(&mine).is_empty());
        let mut previous = capabilities();
        previous.insert(NAVIGATION.to_owned(), 1);
        previous.insert(BUILDING.to_owned(), 1);
        previous.insert(INVENTORY.to_owned(), 1);
        assert!(!supports(&previous, protocol::tool("build_object_edit").unwrap()));
        assert!(!supports(&previous, protocol::tool("navigation_control").unwrap()));
        assert!(supports(&previous, protocol::tool("navigation_status").unwrap()));
        let wear = protocol::tool("items_wear").unwrap();
        assert!(check_arguments(&previous, wear, &serde_json::json!({"attachment_point":31})).is_err());
        assert_eq!(
            missing(&assumed()),
            vec![
                INVENTORY,
                CAMERA,
                INVENTORY_GAPS,
                DISTRIBUTION,
                WORLD,
                LOGIN_BINDING,
                SESSIONS,
                RECEIPTS,
                PLANS,
                OPERATIONS,
                ACTIVITY,
                NAVIGATION,
                CONTENT,
                OBJECTS,
                TASK_SCRIPTS,
                SCRIPT_TESTING,
                RECORDING,
                RECORDING_ARCHIVE,
                RECORDING_ARCHIVE_CAMERA,
                RECORDING_ARCHIVE_EVENTS,
                RECORDING_TRIGGERS,
                RECORDING_SCRIPT_DIAGNOSTICS,
                BUILD_FEATURES,
                BUILDING,
                PHYSICS,
                BUILD_BATCH,
                GESTURES,
                POSING,
                CAMERA_READ,
                PREFERENCES,
                UPLOADS
            ]
        );
        // a newer viewer: a later version and a group this build lacks
        let mut newer = capabilities();
        newer.insert("inventory".to_owned(), 2);
        newer.insert("plans".to_owned(), 1);
        assert!(protocol::all().all(|t| supports(&newer, t)));
        assert!(missing(&newer).is_empty());
        // a tool of a group the viewer lacks
        let later = ToolSpec {
            name: "chat_send",
            group: "chat",
            ..*protocol::tool("worn_items").expect("a tool")
        };
        assert!(!supports(&mine, &later));
        let e = unsupported(&later);
        assert_eq!(e.code, ErrorCode::Unsupported);
        assert!(e.message.contains("Update"), "{e}");
    }

    #[test]
    fn new_codes_reach_only_a_sidecar_that_declares_them() {
        let old = None;
        let new = Some(capabilities());
        let changed = session_changed(Some("vs-0123456789abcdef0123456789abcdef"));
        assert_eq!(changed.clone().for_sidecar(new.as_ref()), changed);
        let mapped = changed.clone().for_sidecar(old);
        assert_eq!(mapped.code, ErrorCode::NotReady);
        assert_eq!(mapped.viewer_session, None, "today's fields only");
        assert_eq!(mapped.message, changed.message);
        let spec = protocol::tool("worn_items").expect("a tool");
        assert_eq!(unsupported(spec).for_sidecar(old).code, ErrorCode::UnknownTool);
        assert_eq!(unsupported(spec).for_sidecar(new.as_ref()).code, ErrorCode::Unsupported);
        // a sidecar declaring capabilities without login binding
        let partial: Capabilities = [("inventory".to_owned(), 1)].into_iter().collect();
        assert_eq!(ErrorCode::SessionChanged.for_sidecar(Some(&partial)), ErrorCode::NotReady);
        // the old codes go through unchanged
        for code in [ErrorCode::PermissionDenied, ErrorCode::NotReady, ErrorCode::Timeout] {
            assert_eq!(code.for_sidecar(old), code);
        }
        assert_eq!(serde_json::to_value(ErrorCode::SessionChanged).expect("json"), "session_changed");
        assert_eq!(serde_json::to_value(ErrorCode::Unsupported).expect("json"), "unsupported");
    }

    #[test]
    fn older_and_newer_wires_read_each_other() {
        // an older viewer's health: no capabilities, no session
        let old: Health =
            serde_json::from_value(json!({"api": 1, "product": "P", "version": "0.1", "read_allowed": true})).expect("an older health");
        assert_eq!(old.capabilities(), assumed());
        assert_eq!(old.viewer_session, None);
        // a newer viewer's health, with fields this build does not know
        let newer: Health = serde_json::from_value(json!({
            "api": 1, "product": "P", "version": "9", "read_allowed": false,
            "capabilities": {"inventory": 1, "login_binding": 1, "plans": 1},
            "viewer_session": "vs-0123456789abcdef0123456789abcdef",
            "operations_live": 3
        }))
        .expect("a newer health");
        assert_eq!(newer.capabilities().get("plans"), Some(&1));
        // this build's health as an older sidecar reads it: the fields it
        // knows are there
        let mine = Health {
            api: 1,
            product: "P".into(),
            version: "1".into(),
            read_allowed: true,
            capabilities: Some(capabilities()),
            viewer_session: None,
            profile: None,
            managed: false,
            character: None,
        };
        let wire = serde_json::to_value(&mine).expect("json");
        assert_eq!(wire["api"], 1);
        assert!(wire.get("viewer_session").is_none(), "absent while logged out");
        // an older sidecar's call, and a newer sidecar's with a field this
        // build does not know
        let call: CallRequest = serde_json::from_value(json!({"tool": "worn_items", "arguments": {}})).expect("an older call");
        assert_eq!((call.session, call.features), (None, None));
        let call: CallRequest = serde_json::from_value(json!({
            "tool": "worn_items", "session": "vs-0123456789abcdef0123456789abcdef",
            "features": {"inventory": 1, "receipts": 1}, "client_request_id": "x"
        }))
        .expect("a newer call");
        assert_eq!(call.features.expect("features").get("receipts"), Some(&1));
        // an unbound call is today's body exactly
        let wire = serde_json::to_value(CallRequest {
            tool: "worn_items".into(),
            arguments: json!({}),
            session: None,
            features: None,
        })
        .expect("json");
        assert_eq!(wire, json!({"tool": "worn_items", "arguments": {}}));
        // a newer viewer's error with a code this build does not know
        // fails to parse: the client keeps its message (client.rs)
        assert!(serde_json::from_value::<ToolError>(json!({"code": "some_later_code", "message": "m"})).is_err());
    }
}
