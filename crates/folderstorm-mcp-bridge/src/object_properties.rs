//! Versioned, permission-filtered object property data shared by inspection
//! and future recording/replay. Observations describe a local sampling
//! instant, never an inferred simulator update timestamp.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

// Internally tagged journal events buffer nested maps through Serde's value
// deserializer, so JSON object keys no longer use serde_json's integer-key
// conversion. Decode the serialized decimal face keys explicitly.
pub(crate) fn deserialize_face_map<'de, D, V>(deserializer: D) -> Result<BTreeMap<u8, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    V: Deserialize<'de>,
{
    let entries = BTreeMap::<String, V>::deserialize(deserializer)?;
    entries
        .into_iter()
        .map(|(key, value)| {
            let index = key.parse::<u8>().map_err(serde::de::Error::custom)?;
            if index.to_string() != key {
                return Err(serde::de::Error::custom("invalid face index"));
            }
            Ok((index, value))
        })
        .collect()
}

pub const VERSION: u32 = 1;
pub const MAX_TARGETS: usize = 16;
pub const MAX_FIELDS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Available,
    Unknown,
    Unsupported,
    Pending,
    Stale,
    PermissionDenied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Received,
    ViewerState,
    Predicted,
    Rendered,
    Calculated,
    ScriptReported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    Cached,
    Refreshed,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frame {
    Region,
    Global,
    Parent,
    PrimLocal,
    TextureUv,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueKind {
    Uuid,
    UuidList,
    Text,
    Bool,
    Integer,
    Number,
    Vec2,
    Vec3,
    QuatXyzw,
    Rgba,
    Rights,
    EffectiveRights,
    ActionDecisions,
    ShapeControls,
    PbrOverride,
    TerrainProbes,
    Enum,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct FieldSpec {
    pub path: &'static str,
    pub kind: ValueKind,
    pub units: &'static str,
    pub source: Source,
    pub face: bool,
    pub edit: Option<&'static str>,
    pub notes: &'static str,
    pub edit_range: Option<[f64; 2]>,
    pub wire_step: Option<f64>,
    pub enum_values: &'static [&'static str],
}

macro_rules! field {
    ($path:literal, $kind:ident, $units:literal, $source:ident, $face:expr, $edit:expr, $notes:literal) => {
        FieldSpec {
            path: $path,
            kind: ValueKind::$kind,
            units: $units,
            source: Source::$source,
            face: $face,
            edit: $edit,
            notes: $notes,
            edit_range: match $path.as_bytes() {
                b"face.color" | b"face.glow" => Some([0.0, 1.0]),
                b"face.uv_scale" => Some([-100.0, 100.0]),
                b"face.uv_offset" => Some([-1.0, 1.0]),
                b"face.uv_rotation" => Some([-std::f32::consts::TAU as f64, std::f32::consts::TAU as f64]),
                _ => None,
            },
            wire_step: match $path.as_bytes() {
                b"face.color" | b"face.glow" => Some(1.0 / 255.0),
                _ => None,
            },
            enum_values: match $path.as_bytes() {
                b"face.legacy_alpha_mode" => &["inherited", "opaque", "blend", "mask", "emissive"],
                b"face.texture_kind" => &["default", "blank", "transparent", "other"],
                b"geometry.kind" => &["parametric", "sculpt", "mesh"],
                b"physics.shape" => &["prim", "none", "convex_hull"],
                b"feature.reflection_probe.shape" => &["box", "sphere"],
                b"feature.reflection_probe.mode" => &["static", "dynamic", "mirror_environment", "mirror_everything"],
                _ => &[],
            },
        }
    };
}

/// Paths are stable across the viewer, inspector and recordings. Unsupported
/// native controls are listed in the parity matrix until their data path is
/// implemented. Asset identities are deliberately absent.
pub const FIELDS: &[FieldSpec] = &[
    field!(
        "object.name",
        Text,
        "",
        Received,
        false,
        Some("build_object_edit"),
        "Refreshed only with object properties."
    ),
    field!(
        "object.description",
        Text,
        "",
        Received,
        false,
        Some("build_object_edit"),
        "Refreshed only with object properties."
    ),
    field!(
        "object.click_action",
        Integer,
        "",
        Received,
        false,
        Some("build_object_edit"),
        "Native CLICK_ACTION code from a full object update."
    ),
    field!(
        "object.sale_type",
        Integer,
        "",
        Received,
        false,
        Some("build_object_edit"),
        "Native sale mode from received object properties, 0 none, 1 original, 2 copy, 3 contents."
    ),
    field!(
        "object.sale_price",
        Integer,
        "L$",
        Received,
        false,
        Some("build_object_edit"),
        "Native configured sale price from received object properties."
    ),
    field!(
        "flags.include_in_search",
        Bool,
        "",
        Received,
        false,
        Some("build_object_edit"),
        "Native search visibility flag from a full object update."
    ),
    field!(
        "permissions.group_share",
        Bool,
        "",
        Received,
        false,
        Some("build_object_edit"),
        "All native group share bits (Move, Copy, Modify); requires personal owner properties."
    ),
    field!(
        "permissions.everyone_move",
        Bool,
        "",
        Received,
        false,
        Some("build_object_edit"),
        "Everyone Move permission; requires personal owner properties."
    ),
    field!(
        "permissions.everyone_copy",
        Bool,
        "",
        Received,
        false,
        Some("build_object_edit"),
        "Everyone Copy permission; requires personal owner properties."
    ),
    field!(
        "object.root_id",
        Uuid,
        "",
        Calculated,
        false,
        None,
        "Root UUID in the currently loaded family."
    ),
    field!(
        "object.parent_id",
        Uuid,
        "",
        Calculated,
        false,
        None,
        "Absent for a world root; unknown if the parent is unresolved."
    ),
    field!(
        "object.prim_ids",
        UuidList,
        "",
        Calculated,
        false,
        None,
        "Loaded linkset member UUIDs; an incomplete scene can omit members."
    ),
    field!(
        "transform.position",
        Vec3,
        "m",
        ViewerState,
        false,
        Some("build_object_transform"),
        "Region axes for roots; parent-local for children."
    ),
    field!(
        "transform.rotation",
        QuatXyzw,
        "unit quaternion",
        ViewerState,
        false,
        Some("build_object_transform"),
        "Region axes for roots; parent-local for children, x,y,z,w."
    ),
    field!(
        "transform.scale",
        Vec3,
        "m",
        ViewerState,
        false,
        Some("build_object_transform"),
        "Prim scale in local axes, not bounds or collision dimensions."
    ),
    field!(
        "flags.physical",
        Bool,
        "",
        ViewerState,
        false,
        None,
        "Last object update; native feature edit not yet exposed."
    ),
    field!("flags.phantom", Bool, "", ViewerState, false, None, "Last object update."),
    field!("flags.temporary", Bool, "", ViewerState, false, None, "Last object update."),
    field!(
        "permissions.may_move",
        Bool,
        "",
        ViewerState,
        false,
        None,
        "Object update flag; does not authorize an edit by itself."
    ),
    field!(
        "permissions.may_copy",
        Bool,
        "",
        ViewerState,
        false,
        None,
        "Object update flag; does not authorize asset export."
    ),
    field!(
        "permissions.effective",
        EffectiveRights,
        "",
        ViewerState,
        false,
        None,
        "Root's simulator-provided per-agent rights, distinct from owner and creator permission masks."
    ),
    field!(
        "permissions.actions",
        ActionDecisions,
        "",
        Calculated,
        false,
        None,
        "MCP action eligibility and reason; each planner rechecks the actual action before sending."
    ),
    field!(
        "permissions.base",
        Rights,
        "",
        Received,
        false,
        None,
        "Copy/modify/transfer, needs refreshed properties."
    ),
    field!(
        "permissions.owner",
        Rights,
        "",
        Received,
        false,
        None,
        "Copy/modify/transfer, needs refreshed properties."
    ),
    field!(
        "permissions.next_owner",
        Rights,
        "",
        Received,
        false,
        Some("build_object_next_owner_set"),
        "Copy/modify/transfer, needs refreshed properties."
    ),
    field!(
        "geometry.face_count",
        Integer,
        "",
        Calculated,
        false,
        None,
        "Viewer-derived face count; mesh data may be incomplete."
    ),
    field!(
        "transform.region_position",
        Vec3,
        "m",
        Calculated,
        false,
        None,
        "Composed rezzed prim position in its root region; unknown for unresolved or worn objects."
    ),
    field!(
        "transform.region_rotation",
        QuatXyzw,
        "",
        Calculated,
        false,
        None,
        "Composed rezzed prim rotation in its root region."
    ),
    field!(
        "transform.global_position",
        Vec3,
        "m",
        Calculated,
        false,
        None,
        "Region position plus the root region handle origin in double precision."
    ),
    field!(
        "bounds.oriented_half_extents",
        Vec3,
        "m",
        Calculated,
        false,
        None,
        "Estimated half extents from prim scale; not mesh or collision geometry."
    ),
    field!(
        "bounds.region_min",
        Vec3,
        "m",
        Calculated,
        false,
        None,
        "Axis-aligned minimum of estimated scale-box in root region coordinates."
    ),
    field!(
        "bounds.region_max",
        Vec3,
        "m",
        Calculated,
        false,
        None,
        "Axis-aligned maximum of estimated scale-box in root region coordinates."
    ),
    field!(
        "object.creator_id",
        Uuid,
        "",
        Received,
        false,
        None,
        "Refreshed object creator; subject to identity privacy restrictions."
    ),
    field!(
        "object.owner_id",
        Uuid,
        "",
        Received,
        false,
        None,
        "Refreshed object owner; subject to identity privacy restrictions."
    ),
    field!(
        "object.group_id",
        Uuid,
        "",
        Received,
        false,
        None,
        "Refreshed group; nil UUID means no group."
    ),
    field!(
        "object.attachment_point",
        Integer,
        "",
        ViewerState,
        false,
        None,
        "Root attachment point; zero for a rezzed linkset."
    ),
    field!(
        "geometry.kind",
        Enum,
        "",
        ViewerState,
        false,
        None,
        "Parametric, sculpt or mesh; no asset identity."
    ),
    field!(
        "geometry.native_controls",
        ShapeControls,
        "native UI units",
        ViewerState,
        false,
        Some("build_object_shape"),
        "Native numeric controls for canonical non-flexible parametric primitives, including degrees and hollow percent."
    ),
    field!(
        "geometry.profile_curve",
        Integer,
        "",
        ViewerState,
        false,
        None,
        "Native profile curve code including hollow shape."
    ),
    field!(
        "geometry.path_curve",
        Integer,
        "",
        ViewerState,
        false,
        None,
        "Native path curve code."
    ),
    field!(
        "geometry.profile_cut",
        Vec2,
        "normalized",
        ViewerState,
        false,
        None,
        "Profile cut begin/end in the native normalized representation."
    ),
    field!(
        "geometry.path_cut",
        Vec2,
        "normalized",
        ViewerState,
        false,
        None,
        "Path cut begin/end in the native normalized representation."
    ),
    field!(
        "geometry.hollow",
        Number,
        "normalized",
        ViewerState,
        false,
        None,
        "Profile hollow fraction."
    ),
    field!(
        "geometry.path_scale",
        Vec2,
        "normalized",
        ViewerState,
        false,
        None,
        "Native path scale, including applicable taper/hole size."
    ),
    field!(
        "geometry.shear",
        Vec2,
        "normalized",
        ViewerState,
        false,
        None,
        "Native path shear parameters."
    ),
    field!(
        "geometry.twist",
        Vec2,
        "normalized",
        ViewerState,
        false,
        None,
        "Native twist begin/end parameters; UI angle conversion depends on the curve."
    ),
    field!("geometry.taper", Vec2, "normalized", ViewerState, false, None, "Native path taper."),
    field!(
        "geometry.radius_offset",
        Number,
        "normalized",
        ViewerState,
        false,
        None,
        "Native radius offset."
    ),
    field!(
        "geometry.revolutions",
        Number,
        "turns",
        ViewerState,
        false,
        None,
        "Native path revolutions."
    ),
    field!("geometry.skew", Number, "normalized", ViewerState, false, None, "Native path skew."),
    field!(
        "geometry.sculpt_mirror",
        Bool,
        "",
        Received,
        false,
        Some("build_object_shape"),
        "Native sculpt mirror flag; no sculpt texture identity."
    ),
    field!(
        "geometry.sculpt_invert",
        Bool,
        "",
        Received,
        false,
        Some("build_object_shape"),
        "Native sculpt inside-out flag; no sculpt texture identity."
    ),
    field!(
        "geometry.sculpt_kind",
        Integer,
        "",
        ViewerState,
        false,
        None,
        "Sculpt kind code; no mesh or sculpt asset UUID."
    ),
    field!(
        "feature.light.enabled",
        Bool,
        "",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Native light presence."
    ),
    field!(
        "feature.light.color",
        Rgba,
        "0..1",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Linear RGB and intensity alpha."
    ),
    field!(
        "feature.light.intensity",
        Number,
        "0..1",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Native light intensity."
    ),
    field!(
        "feature.light.radius",
        Number,
        "m",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Light radius."
    ),
    field!(
        "feature.light.falloff",
        Number,
        "ratio",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Light falloff."
    ),
    field!(
        "feature.flexible.enabled",
        Bool,
        "",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Received flexible path and parameter presence."
    ),
    field!(
        "feature.flexible.softness",
        Integer,
        "level",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Native flex softness."
    ),
    field!(
        "feature.flexible.gravity",
        Number,
        "normalized",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Configured flex gravity."
    ),
    field!(
        "feature.flexible.tension",
        Number,
        "normalized",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Configured flex tension."
    ),
    field!(
        "feature.flexible.air_friction",
        Number,
        "normalized",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Configured flex air friction."
    ),
    field!(
        "feature.flexible.wind_sensitivity",
        Number,
        "normalized",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Configured flex wind sensitivity."
    ),
    field!(
        "feature.flexible.user_force",
        Vec3,
        "normalized",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Configured local flex force, not measured force."
    ),
    field!(
        "feature.projector.enabled",
        Bool,
        "",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Native projector parameter presence."
    ),
    field!(
        "feature.projector.parameters",
        Vec3,
        "native",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Projector FOV, focus and ambiance; excludes texture identity."
    ),
    field!(
        "feature.reflection_probe.enabled",
        Bool,
        "",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Native reflection probe parameter presence."
    ),
    field!(
        "feature.reflection_probe.ambiance",
        Number,
        "normalized",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Configured probe ambiance."
    ),
    field!(
        "feature.reflection_probe.clip_distance",
        Number,
        "m",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Configured probe coverage."
    ),
    field!(
        "feature.reflection_probe.flags",
        Integer,
        "flags",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Native probe shape and update flags."
    ),
    field!(
        "feature.reflection_probe.shape",
        Enum,
        "",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Native probe shape flag."
    ),
    field!(
        "feature.reflection_probe.mode",
        Enum,
        "",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Native probe update and mirror flags."
    ),
    field!(
        "feature.animated_mesh.enabled",
        Bool,
        "",
        ViewerState,
        false,
        Some("build_object_feature"),
        "Received animated mesh flag on this prim."
    ),
    field!(
        "object.seated_avatar_count",
        Integer,
        "",
        Calculated,
        false,
        None,
        "Direct seated avatars currently loaded under this prim; no resident identities or authoritative server occupancy."
    ),
    field!(
        "geometry.bound_lod",
        Integer,
        "",
        ViewerState,
        false,
        None,
        "LOD of the currently bound native geometry, when the renderer has bound a supported geometry record."
    ),
    field!(
        "geometry.pending_lod",
        Integer,
        "",
        ViewerState,
        false,
        None,
        "LOD requested for native geometry that is not ready yet, if known."
    ),
    field!(
        "geometry.render_placeholder",
        Bool,
        "",
        ViewerState,
        false,
        None,
        "Whether the bound geometry is the native missing-sculpt placeholder; unknown until geometry is bound."
    ),
    field!(
        "feature.texture_animation.enabled",
        Bool,
        "",
        Received,
        false,
        None,
        "Whether the last stored TextureAnim mode requests animation."
    ),
    field!(
        "feature.texture_animation.mode",
        Integer,
        "",
        Received,
        false,
        None,
        "Last stored TextureAnim mode bits, without an asset identifier."
    ),
    field!(
        "feature.texture_animation.face",
        Integer,
        "",
        Received,
        false,
        None,
        "Last stored TextureAnim target face, -1 for all faces."
    ),
    field!(
        "feature.texture_animation.grid",
        Vec2,
        "",
        Received,
        false,
        None,
        "Last stored TextureAnim frame grid."
    ),
    field!(
        "feature.texture_animation.start",
        Number,
        "native mode units",
        Received,
        false,
        None,
        "Last stored TextureAnim start parameter."
    ),
    field!(
        "feature.texture_animation.length",
        Number,
        "native mode units",
        Received,
        false,
        None,
        "Last stored TextureAnim length parameter."
    ),
    field!(
        "feature.texture_animation.rate",
        Number,
        "native mode units/s",
        Received,
        false,
        None,
        "Last stored TextureAnim rate parameter; rotate/scale modes interpret it in their native units."
    ),
    field!(
        "feature.particles.present",
        Bool,
        "",
        Received,
        false,
        None,
        "Whether the object has a stored particle source block; this does not establish current visible particles."
    ),
    field!(
        "feature.particles.pattern",
        Integer,
        "",
        Received,
        false,
        None,
        "Decoded emitter pattern from the stored particle source block."
    ),
    field!(
        "feature.particles.burst_interval",
        Number,
        "s",
        Received,
        false,
        None,
        "Decoded emitter burst interval."
    ),
    field!(
        "feature.particles.burst_count",
        Integer,
        "",
        Received,
        false,
        None,
        "Decoded particles per burst."
    ),
    field!(
        "feature.particles.source_lifetime",
        Number,
        "s",
        Received,
        false,
        None,
        "Decoded source lifetime, zero means indefinite."
    ),
    field!(
        "feature.particles.particle_lifetime",
        Number,
        "s",
        Received,
        false,
        None,
        "Decoded particle template lifetime."
    ),
    field!(
        "feature.particles.acceleration",
        Vec3,
        "m/s2",
        Received,
        false,
        None,
        "Decoded particle acceleration; texture and target identities are never disclosed."
    ),
    field!(
        "feature.sound.requested",
        Bool,
        "",
        Received,
        false,
        None,
        "The latest attached-sound state requests a non-nil sound, without disclosing its identity; does not establish audible playback."
    ),
    field!(
        "feature.sound.gain",
        Number,
        "ratio",
        Received,
        false,
        None,
        "Latest attached-sound requested gain, only when a sound is requested."
    ),
    field!(
        "feature.sound.flags",
        Integer,
        "",
        Received,
        false,
        None,
        "Latest attached-sound request flags; no audio payload or asset identity."
    ),
    field!(
        "feature.sound.radius",
        Number,
        "m",
        Received,
        false,
        None,
        "Latest attached-sound requested cutoff radius."
    ),
    field!(
        "feature.media.present",
        Bool,
        "",
        Received,
        false,
        None,
        "Whether the latest object update reports a media marker, without disclosing the URL."
    ),
    field!(
        "contents.item_count",
        Integer,
        "",
        ViewerState,
        false,
        None,
        "Count of listed non-folder items from an existing current and authorized object-contents snapshot, bounded to 10000 items."
    ),
    field!(
        "contents.script_count",
        Integer,
        "",
        ViewerState,
        false,
        None,
        "Count of script items in that authorized snapshot; no item names, source or asset IDs."
    ),
    field!(
        "contents.snapshot_age",
        Number,
        "s",
        Calculated,
        false,
        None,
        "Age of the verified contents snapshot on the local clock."
    ),
    field!(
        "contents.inventory_serial",
        Integer,
        "",
        Received,
        false,
        None,
        "Inventory serial of the verified contents snapshot when reported."
    ),
    field!(
        "physics.center_of_mass",
        Vec3,
        "m",
        Received,
        false,
        None,
        "Unsupported: the simulator does not provide the actual solver center of mass."
    ),
    field!(
        "physics.inertia",
        Vec3,
        "kg m2",
        Received,
        false,
        None,
        "Unsupported: the actual simulator inertia tensor is unavailable; no approximation is substituted."
    ),
    field!(
        "motion.velocity",
        Vec3,
        "m/s",
        Received,
        false,
        None,
        "Last stored simulator velocity, not a reconstructed packet timestamp."
    ),
    field!(
        "motion.acceleration",
        Vec3,
        "m/s2",
        Received,
        false,
        None,
        "Last stored simulator acceleration."
    ),
    field!(
        "motion.angular_velocity",
        Vec3,
        "rad/s",
        Received,
        false,
        None,
        "Last stored simulator angular velocity."
    ),
    field!(
        "motion.reported_position",
        Vec3,
        "m",
        ViewerState,
        false,
        None,
        "Stored base position before extrapolation or smoothing; local preview values may be present."
    ),
    field!(
        "motion.reported_rotation",
        QuatXyzw,
        "",
        ViewerState,
        false,
        None,
        "Stored base rotation before extrapolation or smoothing."
    ),
    field!(
        "motion.composed_received_position",
        Vec3,
        "m",
        Calculated,
        false,
        None,
        "Raw received local position composed with the parent hierarchy observed at application time, in region axes. Recording every received update only."
    ),
    field!(
        "motion.composed_received_rotation",
        QuatXyzw,
        "",
        Calculated,
        false,
        None,
        "Raw received local rotation composed with the parent hierarchy observed at application time. Recording every received update only."
    ),
    field!(
        "motion.rendered_position",
        Vec3,
        "m",
        Rendered,
        false,
        None,
        "Rigid prim's native primary frame draw-model translation in its region axes, correlated with the acknowledged frame; unknown if the model is unresolved or the frame was unshown."
    ),
    field!(
        "motion.rendered_rotation",
        QuatXyzw,
        "unit quaternion",
        Rendered,
        false,
        None,
        "Rigid prim's native primary frame draw-model rotation in its region axes; does not prove pixel visibility."
    ),
    field!(
        "motion.rendered_scale",
        Vec3,
        "m",
        Rendered,
        false,
        None,
        "Scale decomposed from the rigid model supplied to an acknowledged primary render frame."
    ),
    field!(
        "motion.predicted_position",
        Vec3,
        "m",
        Predicted,
        false,
        None,
        "Native viewer predicted draw position at this sample; not a GPU frame measurement."
    ),
    field!(
        "motion.predicted_rotation",
        QuatXyzw,
        "",
        Predicted,
        false,
        None,
        "Native viewer predicted draw rotation at this sample."
    ),
    field!(
        "motion.prediction_offset",
        Vec3,
        "m",
        Calculated,
        false,
        None,
        "Predicted position minus stored base position, in the same coordinate frame."
    ),
    field!(
        "motion.speed",
        Number,
        "m/s",
        Calculated,
        false,
        None,
        "Magnitude of the stored reported linear velocity vector."
    ),
    field!(
        "motion.angular_speed",
        Number,
        "rad/s",
        Calculated,
        false,
        None,
        "Magnitude of the stored reported angular velocity vector."
    ),
    field!(
        "motion.full_update_serial",
        Integer,
        "",
        ViewerState,
        false,
        None,
        "Viewer counter of full object updates; terse reports do not advance it."
    ),
    field!(
        "motion.report_age",
        Number,
        "s",
        Calculated,
        false,
        None,
        "Age since the last report on the object's region simulation clock; not network or wall latency."
    ),
    field!(
        "timing.update_serial",
        Integer,
        "",
        ViewerState,
        false,
        None,
        "Local per-object counter of network-stamped full and terse reports; does not count sampling ticks."
    ),
    field!(
        "timing.update_kind",
        Text,
        "",
        Received,
        false,
        None,
        "Full or terse object report; only network-stamped reports are available."
    ),
    field!(
        "timing.update_age",
        Number,
        "s",
        Calculated,
        false,
        None,
        "Monotonic local time since the latest network-stamped object report."
    ),
    field!(
        "timing.queue_delay",
        Number,
        "s",
        Calculated,
        false,
        None,
        "Local elapsed time from report receipt to frame application."
    ),
    field!(
        "timing.arrival_interval",
        Number,
        "s",
        Calculated,
        false,
        None,
        "Local time between the last two network-stamped reports; not simulator tick time."
    ),
    field!(
        "motion.correction_position",
        Vec3,
        "m",
        Calculated,
        false,
        None,
        "Decoded report position minus the previous predicted pose at application, in their common local frame. Unknown for first reports and coordinate frame changes."
    ),
    field!(
        "motion.correction_rotation",
        Number,
        "rad",
        Calculated,
        false,
        None,
        "Angular distance between the previous predicted rotation and decoded rotation at application."
    ),
    field!(
        "motion.correction_smoothed",
        Bool,
        "",
        ViewerState,
        false,
        None,
        "Whether the actual motion correction path activated smoothing for the report."
    ),
    field!(
        "timing.packet_sequence",
        Integer,
        "",
        Received,
        false,
        None,
        "Actual UDP sequence of the incoming object packet, scoped to its simulator circuit. Gaps between object packet sequences do not imply object loss."
    ),
    field!(
        "timing.packet_kind",
        Text,
        "",
        Received,
        false,
        None,
        "Native object datagram form: full, compressed, terse or cached notice. Unknown for synthetic events."
    ),
    field!(
        "timing.viewer_frame_serial",
        Integer,
        "",
        ViewerState,
        false,
        None,
        "Serial of the last completed main-view frame; native event provenance supplies independent primary render packet indices."
    ),
    field!(
        "timing.viewer_frame_age",
        Number,
        "s",
        Calculated,
        false,
        None,
        "Local age of the latest completed main-view frame measurement."
    ),
    field!(
        "timing.viewer_frame_time",
        Number,
        "ms",
        ViewerState,
        false,
        None,
        "Actual paced interval between native frames, including limiter and stalls."
    ),
    field!(
        "timing.viewer_fps",
        Number,
        "frames/s",
        Calculated,
        false,
        None,
        "Reciprocal of the actual paced interval; not an averaged display FPS."
    ),
    field!(
        "timing.viewer_work_time",
        Number,
        "ms",
        ViewerState,
        false,
        None,
        "Main loop wall time excluding the frame limiter, including existing GPU pacing waits where applicable."
    ),
    field!(
        "timing.viewer_cpu_encode_time",
        Number,
        "ms",
        ViewerState,
        false,
        None,
        "Latest native rendering CPU encoding or frame packet preparation duration."
    ),
    field!(
        "timing.viewer_gpu_latest_time",
        Number,
        "ms",
        Rendered,
        false,
        None,
        "Latest asynchronous GPU timestamp duration for an actual native primary render packet."
    ),
    field!(
        "timing.viewer_gpu_frame_index",
        Integer,
        "",
        Rendered,
        false,
        None,
        "Exact primary render packet index of the latest GPU timestamp result."
    ),
    field!(
        "timing.viewer_gpu_result_age",
        Number,
        "s",
        Calculated,
        false,
        None,
        "Time since the GPU timestamp result was harvested by the renderer."
    ),
    field!(
        "timing.main_region_handoff_serial",
        Integer,
        "",
        ViewerState,
        false,
        None,
        "Count of observed changes of the agent main simulator, including the initial region."
    ),
    field!(
        "timing.main_region_handoff_age",
        Number,
        "s",
        Calculated,
        false,
        None,
        "Local age of the last observed agent main-region handoff."
    ),
    field!(
        "timing.session_packets_in",
        Integer,
        "packets",
        ViewerState,
        false,
        None,
        "Cumulative incoming datagrams since the active login's first measured frame."
    ),
    field!(
        "timing.session_packets_out",
        Integer,
        "packets",
        ViewerState,
        false,
        None,
        "Cumulative outgoing datagrams since the active login's first measured frame."
    ),
    field!(
        "timing.session_bytes_in",
        Integer,
        "B",
        ViewerState,
        false,
        None,
        "Cumulative incoming datagram bytes since the active login's first measured frame."
    ),
    field!(
        "timing.session_bytes_out",
        Integer,
        "B",
        ViewerState,
        false,
        None,
        "Cumulative outgoing datagram bytes since the active login's first measured frame."
    ),
    field!(
        "timing.session_confirmed_lost",
        Integer,
        "packets",
        ViewerState,
        false,
        None,
        "Cumulative confirmed sequence losses across the network session, after the circuit loss deadline."
    ),
    field!(
        "timing.session_sequence_gaps",
        Integer,
        "packets",
        ViewerState,
        false,
        None,
        "Cumulative provisional sequence holes across the network session."
    ),
    field!(
        "timing.session_sequence_late",
        Integer,
        "packets",
        ViewerState,
        false,
        None,
        "Cumulative sequence holes filled before their deadline."
    ),
    field!(
        "timing.session_unacked",
        Integer,
        "packets",
        ViewerState,
        false,
        None,
        "Reliable packets currently awaiting acknowledgments."
    ),
    field!(
        "timing.session_http_queued",
        Integer,
        "requests",
        ViewerState,
        false,
        None,
        "Current number of queued HTTP requests."
    ),
    field!(
        "timing.session_events_queued",
        Integer,
        "events",
        ViewerState,
        false,
        None,
        "Native session events waiting for the viewer when the frame measurement was published."
    ),
    field!(
        "timing.session_rate_interval",
        Number,
        "s",
        Calculated,
        false,
        None,
        "Duration of the actual consecutive-frame counter measurement interval."
    ),
    field!(
        "timing.session_in_kbps",
        Number,
        "kb/s",
        Calculated,
        false,
        None,
        "Incoming session datagram throughput calculated from actual counter differences."
    ),
    field!(
        "timing.session_out_kbps",
        Number,
        "kb/s",
        Calculated,
        false,
        None,
        "Outgoing session datagram throughput calculated from actual counter differences."
    ),
    field!(
        "timing.session_confirmed_loss_percent",
        Number,
        "%",
        Calculated,
        false,
        None,
        "Ratio of newly confirmed losses to received plus newly confirmed lost datagrams during the counter measurement. Loss confirmations may refer to earlier packets."
    ),
    field!(
        "timing.main_ping",
        Number,
        "ms",
        Received,
        false,
        None,
        "Last actual main-circuit RTT for the matching target region; stale if older than ten seconds."
    ),
    field!(
        "timing.main_ping_age",
        Number,
        "s",
        Calculated,
        false,
        None,
        "Local age of the last main-circuit RTT for the matching target region."
    ),
    field!(
        "timing.sim_stats_age",
        Number,
        "s",
        Calculated,
        false,
        None,
        "Local time since the latest matching main-region statistics message."
    ),
    field!(
        "timing.sim_fps",
        Number,
        "frames/s",
        Received,
        false,
        None,
        "Simulator FPS from the matching main-region statistics message."
    ),
    field!(
        "timing.physics_fps",
        Number,
        "frames/s",
        Received,
        false,
        None,
        "Physics FPS from the matching main-region statistics message."
    ),
    field!(
        "timing.time_dilation",
        Number,
        "ratio",
        Received,
        false,
        None,
        "Simulator time dilation from the matching main-region statistics message."
    ),
    field!(
        "timing.sim_frame_time",
        Number,
        "ms",
        Received,
        false,
        None,
        "Simulator frame time; not viewer frame time."
    ),
    field!(
        "timing.script_time",
        Number,
        "ms",
        Received,
        false,
        None,
        "Aggregate simulator script frame time; not individual script execution time."
    ),
    field!(
        "timing.physics_time",
        Number,
        "ms",
        Received,
        false,
        None,
        "Aggregate simulator physics frame time."
    ),
    field!(
        "timing.main_agents",
        Number,
        "count",
        Received,
        false,
        None,
        "Main agent count in the matching main-region report."
    ),
    field!(
        "timing.child_agents",
        Number,
        "count",
        Received,
        false,
        None,
        "Child agent count in the matching main-region report."
    ),
    field!(
        "timing.total_objects",
        Number,
        "count",
        Received,
        false,
        None,
        "Total object count reported by the main simulator."
    ),
    field!(
        "timing.active_objects",
        Number,
        "count",
        Received,
        false,
        None,
        "Active object count reported by the main simulator."
    ),
    field!(
        "timing.active_scripts",
        Number,
        "count",
        Received,
        false,
        None,
        "Active script count reported by the main simulator."
    ),
    field!(
        "timing.sim_spare_time",
        Number,
        "ms",
        Received,
        false,
        None,
        "Simulator spare frame time from the matching main-region report."
    ),
    field!(
        "physics.shape",
        Enum,
        "",
        Received,
        false,
        Some("build_object_physics"),
        "Simulator-reported physics shape type for this exact prim."
    ),
    field!(
        "physics.density",
        Number,
        "kg/m^3",
        Received,
        false,
        Some("build_object_physics"),
        "Configured density; not measured mass."
    ),
    field!(
        "physics.friction",
        Number,
        "ratio",
        Received,
        false,
        Some("build_object_physics"),
        "Configured friction when present in the capability response."
    ),
    field!(
        "physics.restitution",
        Number,
        "ratio",
        Received,
        false,
        Some("build_object_physics"),
        "Configured restitution when present in the capability response."
    ),
    field!(
        "physics.gravity_multiplier",
        Number,
        "ratio",
        Received,
        false,
        Some("build_object_physics"),
        "Configured gravity multiplier when present in the capability response."
    ),
    field!(
        "physics.revision",
        Text,
        "",
        Calculated,
        false,
        None,
        "Complete fresh simulator physics baseline token for guarded per-link changes."
    ),
    field!(
        "physics.data_age",
        Number,
        "s",
        Calculated,
        false,
        None,
        "Local elapsed time since the matching GetObjectPhysicsData reply."
    ),
    field!(
        "physics.material_code",
        Integer,
        "",
        ViewerState,
        false,
        Some("build_object_physics"),
        "Material preset from the object's native material update."
    ),
    field!(
        "physics.linkset_physical",
        Bool,
        "",
        ViewerState,
        false,
        Some("build_object_physics"),
        "Physical flag of the currently observed linkset root."
    ),
    field!(
        "physics.linkset_phantom",
        Bool,
        "",
        ViewerState,
        false,
        Some("build_object_physics"),
        "Phantom flag of the currently observed linkset root."
    ),
    field!(
        "physics.linkset_temporary",
        Bool,
        "",
        ViewerState,
        false,
        Some("build_object_physics"),
        "Temporary flag of the currently observed linkset root."
    ),
    field!(
        "physics.mass_kg",
        Number,
        "kg",
        Received,
        false,
        None,
        "Unavailable from the current native capability; no geometry-derived mass."
    ),
    field!(
        "physics.mass",
        Number,
        "kg",
        Received,
        false,
        None,
        "Unsupported until actual simulator mass is available; never substitute density or zero."
    ),
    field!(
        "environment.wind_velocity",
        Vec3,
        "m/s",
        Calculated,
        false,
        None,
        "Native interpolation of the latest received Wind layer at the permitted prim's region position; unknown before a layer arrives."
    ),
    field!(
        "environment.wind_age",
        Number,
        "s",
        Calculated,
        false,
        None,
        "Monotonic age of the latest received Wind layer for the prim's region."
    ),
    field!(
        "environment.parcel_local_id",
        Integer,
        "",
        Received,
        false,
        None,
        "Region-local parcel identifier when the viewer has received the parcel's bitmap and the prim is inside it."
    ),
    field!(
        "environment.parcel_flags",
        Integer,
        "bits",
        Received,
        false,
        None,
        "Last received public parcel flags at the prim's known location."
    ),
    field!(
        "environment.viewer_sun_direction",
        Vec3,
        "unit vector",
        ViewerState,
        false,
        None,
        "Sun direction in the main viewer's shown local sky; may include personal environment overrides."
    ),
    field!(
        "environment.viewer_moon_direction",
        Vec3,
        "unit vector",
        ViewerState,
        false,
        None,
        "Moon direction in the main viewer's shown local sky; may include personal environment overrides."
    ),
    field!(
        "spatial.configured_probes",
        TerrainProbes,
        "m",
        Calculated,
        false,
        None,
        "Configured local/global diagnostic rays against received terrain, water, and selected current viewer geometry. Sweeps are finite parallel-ray estimates, not simulator collision results. Recording only."
    ),
    field!(
        "spatial.terrain_probes",
        TerrainProbes,
        "m",
        Calculated,
        false,
        None,
        "Four local scale-box bottom corners and bottom center. Vertical clearance to actually received bilinear terrain, with world positions, normals, slope, and missing-sample status. Not a collision proxy."
    ),
    field!(
        "spatial.minimum_terrain_clearance",
        Number,
        "m",
        Calculated,
        false,
        None,
        "Minimum signed vertical clearance of all five terrain scale-box probes; unknown if any probe is unresolved. Diagnostic geometry, not a solver contact."
    ),
    field!(
        "face.color",
        Rgba,
        "0..1",
        ViewerState,
        true,
        Some("build_object_surface"),
        "RGBA including opacity; texture-entry quantization applies."
    ),
    field!(
        "face.glow",
        Number,
        "0..1",
        ViewerState,
        true,
        Some("build_object_surface"),
        "Texture-entry glow, not light intensity."
    ),
    field!(
        "face.fullbright",
        Bool,
        "",
        ViewerState,
        true,
        Some("build_object_surface"),
        "Legacy texture-entry flag."
    ),
    field!(
        "face.bump",
        Integer,
        "",
        ViewerState,
        true,
        Some("build_object_surface"),
        "Stored legacy bump code."
    ),
    field!(
        "face.shininess",
        Integer,
        "",
        ViewerState,
        true,
        Some("build_object_surface"),
        "Stored legacy shininess code."
    ),
    field!(
        "face.planar",
        Bool,
        "",
        ViewerState,
        true,
        Some("build_object_surface"),
        "Planar texture mapping."
    ),
    field!(
        "face.media_present",
        Bool,
        "",
        ViewerState,
        true,
        None,
        "Media presence only; no URL."
    ),
    field!(
        "face.legacy_material_present",
        Bool,
        "",
        ViewerState,
        true,
        None,
        "Legacy normal/specular material presence; no asset identity."
    ),
    field!(
        "face.legacy_alpha_mode",
        Enum,
        "",
        ViewerState,
        true,
        Some("build_object_material"),
        "Stored legacy alpha interpretation, or inherited texture format."
    ),
    field!(
        "face.legacy_alpha_cutoff",
        Integer,
        "byte",
        ViewerState,
        true,
        Some("build_object_material"),
        "Legacy alpha mask cutoff."
    ),
    field!(
        "face.legacy_normal_present",
        Bool,
        "",
        ViewerState,
        true,
        Some("build_object_material"),
        "Normal map presence only."
    ),
    field!(
        "face.legacy_normal_scale",
        Vec2,
        "repeats",
        ViewerState,
        true,
        Some("build_object_material"),
        "Normal map repeats."
    ),
    field!(
        "face.legacy_normal_offset",
        Vec2,
        "UV",
        ViewerState,
        true,
        Some("build_object_material"),
        "Normal map offset."
    ),
    field!(
        "face.legacy_normal_rotation",
        Number,
        "rad",
        ViewerState,
        true,
        Some("build_object_material"),
        "Normal map rotation."
    ),
    field!(
        "face.legacy_specular_present",
        Bool,
        "",
        ViewerState,
        true,
        Some("build_object_material"),
        "Specular map presence only."
    ),
    field!(
        "face.legacy_specular_scale",
        Vec2,
        "repeats",
        ViewerState,
        true,
        Some("build_object_material"),
        "Specular map repeats."
    ),
    field!(
        "face.legacy_specular_offset",
        Vec2,
        "UV",
        ViewerState,
        true,
        Some("build_object_material"),
        "Specular map offset."
    ),
    field!(
        "face.legacy_specular_rotation",
        Number,
        "rad",
        ViewerState,
        true,
        Some("build_object_material"),
        "Specular map rotation."
    ),
    field!(
        "face.legacy_specular_color",
        Rgba,
        "normalized",
        ViewerState,
        true,
        Some("build_object_material"),
        "Specular sRGB color and alpha."
    ),
    field!(
        "face.legacy_glossiness",
        Integer,
        "byte",
        ViewerState,
        true,
        Some("build_object_material"),
        "Legacy specular exponent."
    ),
    field!(
        "face.legacy_environment",
        Integer,
        "byte",
        ViewerState,
        true,
        Some("build_object_material"),
        "Legacy environment intensity."
    ),
    field!(
        "face.uv_scale",
        Vec2,
        "repeats",
        ViewerState,
        true,
        Some("build_object_surface"),
        "Texture repeats S,T."
    ),
    field!(
        "face.uv_offset",
        Vec2,
        "UV",
        ViewerState,
        true,
        Some("build_object_surface"),
        "Texture offset S,T."
    ),
    field!(
        "face.uv_rotation",
        Number,
        "rad",
        ViewerState,
        true,
        Some("build_object_surface"),
        "Texture rotation in radians."
    ),
    field!(
        "face.texture_kind",
        Enum,
        "",
        Calculated,
        true,
        Some("build_object_surface"),
        "Only the existing safe texture-kind classification; no asset UUID."
    ),
    field!(
        "face.pbr_override",
        PbrOverride,
        "",
        ViewerState,
        true,
        Some("build_object_material"),
        "Stored scalar overrides and texture slot state without asset identities. Null scalar means inherited; transforms are relative override values."
    ),
    field!(
        "face.pbr_present",
        Bool,
        "",
        Calculated,
        true,
        Some("build_object_material"),
        "Presence of material, no protected ID or override data."
    ),
];

pub fn field_spec(path: &str) -> Option<&'static FieldSpec> {
    FIELDS.iter().find(|field| field.path == path)
}

/// Unknown field paths and extra metadata survive deserializing historic or
/// future recordings. Availability and value are intentionally separate:
/// an unavailable sample must carry no plausible numeric value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    pub availability: Availability,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    pub freshness: Freshness,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub units: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wire_step: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<Frame>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Observation {
    pub fn available(value: Value, source: Source, freshness: Freshness, frame: Option<Frame>) -> Self {
        if value.is_null() {
            return Self::unavailable(Availability::Unknown);
        }
        Self {
            availability: Availability::Available,
            value: Some(value),
            source: Some(source),
            freshness,
            units: None,
            wire_step: None,
            frame,
            extra: BTreeMap::new(),
        }
    }

    pub fn with_spec(mut self, spec: &FieldSpec) -> Self {
        self.units = Some(spec.units.to_owned());
        self.wire_step = spec.wire_step;
        self
    }

    pub fn unavailable(availability: Availability) -> Self {
        Self {
            availability,
            value: None,
            source: None,
            freshness: Freshness::Unknown,
            units: None,
            wire_step: None,
            frame: None,
            extra: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub schema_version: u32,
    pub object_id: String,
    pub region_handle: u64,
    pub sampled_at_unix_ms: u64,
    pub revision: String,
    pub fields: BTreeMap<String, Observation>,
    /// Face index is zero-based for the specified prim, not a linkset-wide
    /// number. Stable identity is the prim UUID plus this index.
    #[serde(deserialize_with = "deserialize_face_map")]
    pub faces: BTreeMap<u8, BTreeMap<String, Observation>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FieldChange {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face: Option<u8>,
}

impl Snapshot {
    /// Compare only caller-authorized values and their availability, source
    /// and frame. A different sampling time alone is not a property change.
    pub fn changes_since(&self, earlier: &Self) -> Option<Vec<FieldChange>> {
        if self.object_id != earlier.object_id
            || self.region_handle != earlier.region_handle
            || self.schema_version != earlier.schema_version
        {
            return None;
        }
        let mut changes = Vec::new();
        fn compare_fields(
            now: &BTreeMap<String, Observation>,
            old: &BTreeMap<String, Observation>,
            face: Option<u8>,
            changes: &mut Vec<FieldChange>,
        ) {
            for path in now.keys().chain(old.keys()).collect::<std::collections::BTreeSet<_>>() {
                let differs = match (now.get(path), old.get(path)) {
                    (Some(a), Some(b)) => {
                        a.availability != b.availability || a.value != b.value || a.source != b.source || a.frame != b.frame
                    }
                    (None, None) => false,
                    _ => true,
                };
                if differs {
                    changes.push(FieldChange { path: path.clone(), face });
                }
            }
        }
        compare_fields(&self.fields, &earlier.fields, None, &mut changes);
        let empty = BTreeMap::new();
        for face in self
            .faces
            .keys()
            .chain(earlier.faces.keys())
            .collect::<std::collections::BTreeSet<_>>()
        {
            compare_fields(
                self.faces.get(face).unwrap_or(&empty),
                earlier.faces.get(face).unwrap_or(&empty),
                Some(*face),
                &mut changes,
            );
        }
        Some(changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn missing_values_are_not_zero_and_older_unknown_fields_round_trip() {
        let old = json!({"schema_version":0,"object_id":"00000000-0000-0000-0000-000000000000","region_handle":1,
            "sampled_at_unix_ms":77,"revision":"rev-old","fields":{"future.field":{"availability":"unknown","freshness":"unknown","future_metadata":42}},
            "faces":{}, "future_snapshot_metadata":"retained"});
        let snapshot: Snapshot = serde_json::from_value(old.clone()).expect("older recording");
        assert_eq!(serde_json::to_value(snapshot).expect("round trip"), old);
        assert!(Observation::unavailable(Availability::Unsupported).value.is_none());
    }

    #[test]
    fn changes_use_values_and_frames_not_clock_and_reject_region_changes() {
        let mut prior = Snapshot {
            schema_version: VERSION,
            object_id: "00000000-0000-0000-0000-000000000000".into(),
            region_handle: 1,
            sampled_at_unix_ms: 1,
            revision: "rev-1".into(),
            fields: BTreeMap::new(),
            faces: BTreeMap::new(),
            extra: BTreeMap::new(),
        };
        prior.fields.insert(
            "transform.position".into(),
            Observation::available(json!([1, 2, 3]), Source::Received, Freshness::Cached, Some(Frame::Region)),
        );
        let mut next = prior.clone();
        next.sampled_at_unix_ms = 2;
        assert!(next.changes_since(&prior).expect("same object").is_empty());
        next.fields.get_mut("transform.position").expect("field").frame = Some(Frame::Parent);
        assert_eq!(next.changes_since(&prior).expect("same object").len(), 1);
        next.region_handle = 2;
        assert!(next.changes_since(&prior).is_none());
    }
}
