//! Bounded monotonic recording schedule and versioned keyframe/delta format.
//! The caller supplies actual viewer observation times; missed deadlines
//! never create artificial simulator samples.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::object_properties::{Availability, Observation, Snapshot, field_spec};

pub const VERSION: u32 = 1;
pub const MAX_TRACKS: usize = 8;
pub const MAX_FIELDS: usize = 16;
pub const MAX_FACES: usize = 8;
pub const MAX_DURATION_MS: u64 = 30 * 60 * 1000;
pub const MAX_DELAY_MS: u64 = 60 * 1000;
pub const MIN_INTERVAL_MS: u64 = 50;
pub const MAX_INTERVAL_MS: u64 = 10_000;
pub const MAX_AGGREGATE_HZ: u64 = 80;
pub const KEYFRAME_INTERVAL: u64 = 30;
pub const MAX_MARKERS: usize = 256;
pub const MAX_MARKER_TEXT: usize = 512;
pub const MAX_CONTROL_EVENTS: usize = 8192;
pub const MAX_SCRIPT_DIAGNOSTICS: usize = 4096;
pub const MAX_SCRIPT_DIAGNOSTIC_BYTES: usize = 512;

/// Semantic local movement and the control flags prepared for AgentUpdate.
/// No raw keyboard events, text fields, chat or avatar identities.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlState {
    pub requested_flags: u32,
    pub prepared_flags: u32,
    pub captured_flags: u32,
    pub pad_yaw_millirad_per_sec: i32,
    pub joystick_yaw_millirad_per_sec: i32,
    pub joystick_pitch_millirad_per_sec: i32,
    pub focused: bool,
    pub seated: bool,
    pub mouselook: bool,
    pub autopilot: bool,
    pub mcp_held: bool,
}

impl ControlState {
    pub fn digital_changed(self, other: Self) -> bool {
        let without_analog = |state: Self| Self {
            pad_yaw_millirad_per_sec: 0,
            joystick_yaw_millirad_per_sec: 0,
            joystick_pitch_millirad_per_sec: 0,
            ..state
        };
        without_analog(self) != without_analog(other)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlEvent {
    pub sequence: u64,
    pub elapsed_us: u64,
    pub state: ControlState,
}

/// The script reports one fixed metric per owner-only diagnostic message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptMetric {
    TickInterval,
    RayCount,
    SuspensionTravel,
    WheelLoad,
    Throttle,
    Brake,
    Steering,
    ForceCommand,
    ModeCode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptUnit {
    Microseconds,
    Count,
    Metres,
    Newtons,
    Normalized,
    Code,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ScriptValue {
    Scalar(f64),
    Vector([f64; 3]),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptDiagnostic {
    pub version: u8,
    pub link_number: u16,
    pub source_sequence: u64,
    pub source_clock_us: u64,
    pub metric: ScriptMetric,
    pub unit: ScriptUnit,
    pub value: ScriptValue,
}

impl ScriptDiagnostic {
    pub const PREFIX: &str = "CYPHER_DIAG_V1 ";

    pub fn parse(message: &str) -> Option<Self> {
        if message.len() > MAX_SCRIPT_DIAGNOSTIC_BYTES || message.chars().any(char::is_control) {
            return None;
        }
        let reported: Self = serde_json::from_str(message.strip_prefix(Self::PREFIX)?).ok()?;
        (reported.valid()).then_some(reported)
    }

    pub fn valid(self) -> bool {
        use ScriptMetric as Metric;
        use ScriptUnit as Unit;
        use ScriptValue as Value;
        const MAX_EXACT_JSON_INTEGER: u64 = (1 << 53) - 1;
        if self.version != 1
            || self.link_number > 256
            || !(1..=MAX_EXACT_JSON_INTEGER).contains(&self.source_sequence)
            || self.source_clock_us > MAX_EXACT_JSON_INTEGER
        {
            return false;
        }
        let bounded = |v: f64| v.is_finite() && v.abs() <= 1e12;
        match (self.metric, self.unit, self.value) {
            (Metric::TickInterval, Unit::Microseconds, Value::Scalar(v)) => bounded(v) && v > 0.0,
            (Metric::RayCount, Unit::Count, Value::Scalar(v)) | (Metric::ModeCode, Unit::Code, Value::Scalar(v)) => {
                bounded(v) && v >= 0.0 && v.fract() == 0.0
            }
            (Metric::SuspensionTravel, Unit::Metres, Value::Scalar(v)) => bounded(v),
            (Metric::WheelLoad, Unit::Newtons, Value::Scalar(v)) => bounded(v) && v >= 0.0,
            (Metric::Throttle | Metric::Brake, Unit::Normalized, Value::Scalar(v)) => (0.0..=1.0).contains(&v),
            (Metric::Steering, Unit::Normalized, Value::Scalar(v)) => (-1.0..=1.0).contains(&v),
            (Metric::ForceCommand, Unit::Newtons, Value::Vector(v)) => v.into_iter().all(bounded),
            _ => false,
        }
    }
}

/// The elapsed time is the viewer's monotonic receipt time relative to
/// recording start. Source sequence, link and clock are script claims.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScriptDiagnosticEvent {
    pub sequence: u64,
    pub elapsed_us: u64,
    pub object_id: String,
    pub diagnostic: ScriptDiagnostic,
    pub missing_source_sequences: Option<u64>,
    pub sequence_nonmonotonic: bool,
    pub source_clock_regressed: bool,
    pub feed_lines_lost_before: u64,
}

/// Bound optional diagnostic rays independently of the property cadence.
pub const MAX_PROBES: usize = 5;
pub const MAX_PROBE_TARGETS: usize = 4;
pub const MAX_PROBE_RANGE_MM: u32 = 64_000;
pub const MAX_SWEEP_RADIUS_MM: u32 = 500;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    #[default]
    Info,
    Warning,
    Error,
}

/// A local timeline annotation. The annotation time may refer to an
/// earlier observation; submitted_us preserves when it was actually added.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    pub sequence: u64,
    pub elapsed_us: u64,
    pub submitted_us: u64,
    pub origin: String,
    pub text: String,
    pub tags: Vec<String>,
    pub severity: Severity,
    pub exclusion_reason: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum Cadence {
    Interval { milliseconds: u64 },
    Hz { hz: u64 },
    OnChange { min_interval_ms: u64 },
    EveryReceivedUpdate,
    EveryRenderedFrame,
}

impl Cadence {
    pub fn interval_us(self) -> Result<u64, &'static str> {
        let millis = match self {
            Self::Interval { milliseconds } => milliseconds,
            Self::OnChange { min_interval_ms } => min_interval_ms,
            Self::Hz { hz } if (1..=20).contains(&hz) => return Ok(1_000_000 / hz),
            Self::Hz { .. } => return Err("hz must be from 1 to 20"),
            Self::EveryReceivedUpdate | Self::EveryRenderedFrame => return Err("native event cadence has no periodic interval"),
        };
        if !(MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(&millis) {
            return Err("sample interval must be from 50 to 10000 milliseconds");
        }
        Ok(millis * 1000)
    }

    pub fn period_us(self) -> Result<Option<u64>, &'static str> {
        if matches!(self, Self::EveryReceivedUpdate | Self::EveryRenderedFrame) {
            Ok(None)
        } else {
            self.interval_us().map(Some)
        }
    }

    pub fn on_change(self) -> bool {
        matches!(self, Self::OnChange { .. })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeFrame {
    PrimLocal,
    Global,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeSource {
    Terrain,
    Water,
    ViewerGeometry,
}

/// Geometry queries use integer millimetres for stable config comparison.
/// Directions are normalized by the viewer; a sampled sweep is an explicit
/// finite set of parallel rays and is never a simulator collision query.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProbeConfig {
    pub probe_id: String,
    pub frame: ProbeFrame,
    pub origin_mm: [i64; 3],
    pub direction: [i32; 3],
    pub range_mm: u32,
    #[serde(default)]
    pub sweep_radius_mm: u32,
    pub sources: Vec<ProbeSource>,
    #[serde(default)]
    pub targets: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackConfig {
    pub track_id: String,
    pub object_id: String,
    pub fields: Vec<String>,
    #[serde(default)]
    pub faces: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub probes: Vec<ProbeConfig>,
    pub cadence: Cadence,
}

fn valid_token(value: &str) -> bool {
    !value.is_empty() && value.len() <= 64 && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub const MAX_CAMERA_HZ: u8 = 60;
pub const MAX_CAMERA_AGGREGATE_HZ: u8 = 60;
pub const MAX_CAMERA_EDGE: u32 = 512;
pub const MAX_CAMERA_KEYFRAMES: usize = 32;
pub const MAX_CAMERA_VIEWS: usize = 2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraKeyframe {
    pub at_ms: u64,
    pub position: [f32; 3],
    /// Unit quaternion, with +X forward and +Z up.
    pub rotation: [f32; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum CameraMode {
    Fixed {
        position: [f32; 3],
        focus: [f32; 3],
    },
    Tracked {
        object_id: String,
        camera_offset: [f32; 3],
        focus_offset: [f32; 3],
        inherit_rotation: bool,
        horizon_lock: bool,
    },
    AvatarTracked {
        avatar_id: String,
        camera_offset: [f32; 3],
        focus_offset: [f32; 3],
        inherit_rotation: bool,
        horizon_lock: bool,
    },
    FixedGlobal {
        position: [f64; 3],
        focus: [f64; 3],
    },
    FixedPose {
        position: [f32; 3],
        rotation: [f32; 4],
    },
    Mounted {
        object_id: String,
        camera_offset: [f32; 3],
        rotation_offset: [f32; 4],
        inherit_rotation: bool,
        horizon_lock: bool,
    },
    Orbit {
        object_id: String,
        radius: f32,
        height: f32,
        period_ms: u64,
        initial_angle_degrees: f32,
        focus_offset: [f32; 3],
    },
    Keyframed {
        keyframes: Vec<CameraKeyframe>,
    },
}

impl CameraMode {
    pub fn target_id(&self) -> Option<&str> {
        match self {
            Self::Tracked { object_id, .. } | Self::Mounted { object_id, .. } | Self::Orbit { object_id, .. } => Some(object_id),
            _ => None,
        }
    }

    pub fn avatar_id(&self) -> Option<&str> {
        if let Self::AvatarTracked { avatar_id, .. } = self {
            Some(avatar_id)
        } else {
            None
        }
    }

    pub fn has_target(&self) -> bool {
        self.target_id().is_some() || self.avatar_id().is_some()
    }

    pub fn region_local(&self) -> bool {
        matches!(self, Self::Fixed { .. } | Self::FixedPose { .. } | Self::Keyframed { .. })
    }
}

/// What to do when a currently authorized target cannot resolve a fresh pose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum CameraTargetLoss {
    #[default]
    Gap,
    HoldLastPose {
        max_age_ms: u64,
    },
}

impl CameraTargetLoss {
    fn is_gap(&self) -> bool {
        *self == Self::Gap
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraPass {
    Color,
    Depth,
    Normals,
    ObjectId,
}

pub fn default_camera_passes() -> Vec<CameraPass> {
    vec![CameraPass::Color]
}
fn default_passes(passes: &[CameraPass]) -> bool {
    passes == [CameraPass::Color]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraConfig {
    pub view: CameraMode,
    #[serde(default)]
    pub secondary_view: Option<CameraMode>,
    #[serde(default = "default_camera_passes", skip_serializing_if = "default_passes")]
    pub passes: Vec<CameraPass>,
    /// Explicitly selected tracked objects; index plus one is the local image ID.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub object_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "CameraTargetLoss::is_gap")]
    pub target_loss: CameraTargetLoss,
    #[serde(default = "default_jpeg_quality")]
    pub jpeg_quality: u8,
    pub hz: u8,
    /// Explicit independent secondary rate. Omitted dual-view configuration retains legacy aggregate 2 Hz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_hz: Option<u8>,
    pub width: u32,
    pub height: u32,
    pub fov_degrees: f32,
    #[serde(default = "default_near_clip", skip_serializing_if = "is_default_near_clip")]
    pub near_clip_m: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracking_smoothing_ms: Option<u64>,
}

fn default_near_clip() -> f32 {
    0.05
}
fn is_default_near_clip(value: &f32) -> bool {
    *value == default_near_clip()
}

fn default_jpeg_quality() -> u8 {
    75
}
fn first_camera_view() -> u8 {
    1
}

impl CameraMode {
    fn validate(&self, duration_ms: u64, tracks: &[TrackConfig]) -> bool {
        let finite = |point: &[f32; 3]| point.iter().all(|n| n.is_finite());
        let unit = |rotation: &[f32; 4]| {
            rotation.iter().all(|n| n.is_finite()) && (rotation.iter().map(|n| n * n).sum::<f32>() - 1.0).abs() <= 0.001
        };
        let permitted_target = self.target_id().is_none_or(|id| tracks.iter().any(|track| track.object_id == id));
        let mode = match self {
            CameraMode::Fixed { position, focus } => finite(position) && finite(focus) && position != focus,
            CameraMode::FixedGlobal { position, focus } => position.iter().chain(focus).all(|n| n.is_finite()) && position != focus,
            CameraMode::FixedPose { position, rotation } => finite(position) && unit(rotation),
            CameraMode::Tracked {
                camera_offset,
                focus_offset,
                ..
            } => finite(camera_offset) && finite(focus_offset) && camera_offset != focus_offset,
            CameraMode::AvatarTracked {
                avatar_id,
                camera_offset,
                focus_offset,
                ..
            } => {
                crate::receipts::is_uuid(avatar_id)
                    && avatar_id != "00000000-0000-0000-0000-000000000000"
                    && finite(camera_offset)
                    && finite(focus_offset)
                    && camera_offset != focus_offset
            }
            CameraMode::Mounted {
                camera_offset,
                rotation_offset,
                ..
            } => finite(camera_offset) && unit(rotation_offset),
            CameraMode::Orbit {
                radius,
                height,
                period_ms,
                initial_angle_degrees,
                focus_offset,
                ..
            } => {
                (0.1..=64.0).contains(radius)
                    && (-64.0..=64.0).contains(height)
                    && (1000..=600_000).contains(period_ms)
                    && initial_angle_degrees.is_finite()
                    && finite(focus_offset)
            }
            CameraMode::Keyframed { keyframes } => {
                (2..=MAX_CAMERA_KEYFRAMES).contains(&keyframes.len())
                    && keyframes[0].at_ms == 0
                    && keyframes.windows(2).all(|pair| pair[0].at_ms < pair[1].at_ms)
                    && keyframes
                        .iter()
                        .all(|key| key.at_ms <= duration_ms && finite(&key.position) && unit(&key.rotation))
            }
        };
        permitted_target && mode
    }
}

impl CameraConfig {
    pub fn diagnostics(&self) -> bool {
        self.passes.iter().any(|p| *p != CameraPass::Color)
    }
    pub fn view_count(&self) -> usize {
        1 + usize::from(self.secondary_view.is_some())
    }
    pub fn view_at(&self, index: u8) -> Option<&CameraMode> {
        match index {
            1 => Some(&self.view),
            2 => self.secondary_view.as_ref(),
            _ => None,
        }
    }
    /// Rate of each independent view. Legacy dual-view `hz:2` means 1+1 Hz.
    pub fn view_hz(&self, index: u8) -> Option<u8> {
        match (index, self.secondary_view.is_some(), self.secondary_hz) {
            (1, true, None) => Some(self.hz / 2),
            (1, _, _) => Some(self.hz),
            (2, true, Some(hz)) => Some(hz),
            (2, true, None) => Some(self.hz / 2),
            _ => None,
        }
    }
    /// Stagger the second view to avoid coinciding deadlines at equal rates.
    pub fn view_phase_us(&self, index: u8) -> u64 {
        if index == 2 {
            500_000 / u64::from(self.view_hz(2).unwrap_or(1).max(self.view_hz(1).unwrap_or(1)).max(1))
        } else {
            0
        }
    }
    pub fn validate(&self, duration_ms: u64, tracks: &[TrackConfig]) -> bool {
        self.view.validate(duration_ms, tracks)
            && !self.passes.is_empty()
            && self.passes.len() <= 4
            && self.passes.iter().enumerate().all(|(i, pass)| !self.passes[..i].contains(pass))
            && (!self.diagnostics() || (self.width == 128 && self.height == 128))
            && (if self.passes.contains(&CameraPass::ObjectId) {
                !self.object_ids.is_empty()
                    && self.object_ids.len() <= MAX_TRACKS
                    && self
                        .object_ids
                        .iter()
                        .enumerate()
                        .all(|(i, id)| !self.object_ids[..i].contains(id) && tracks.iter().any(|t| &t.object_id == id))
            } else {
                self.object_ids.is_empty()
            })
            && match (&self.secondary_view, self.secondary_hz) {
                (None, None) => true,
                (Some(view), None) => self.hz == 2 && view.validate(duration_ms, tracks),
                (Some(view), Some(hz)) => {
                    (1..=MAX_CAMERA_HZ).contains(&hz)
                        && self.hz.saturating_add(hz) <= MAX_CAMERA_AGGREGATE_HZ
                        && view.validate(duration_ms, tracks)
                }
                (None, Some(_)) => false,
            }
            && match self.target_loss {
                CameraTargetLoss::Gap => true,
                CameraTargetLoss::HoldLastPose { max_age_ms } => {
                    (1..=5000).contains(&max_age_ms)
                        && (self.view.has_target() || self.secondary_view.as_ref().is_some_and(CameraMode::has_target))
                }
            }
            && (40..=90).contains(&self.jpeg_quality)
            && (1..=MAX_CAMERA_HZ).contains(&self.hz)
            && (128..=MAX_CAMERA_EDGE).contains(&self.width)
            && (128..=MAX_CAMERA_EDGE).contains(&self.height)
            && (5.0..=120.0).contains(&self.fov_degrees)
            && (0.02..=2.0).contains(&self.near_clip_m)
            && self.tracking_smoothing_ms.is_none_or(|ms| {
                (50..=5000).contains(&ms) && (self.view.has_target() || self.secondary_view.as_ref().is_some_and(CameraMode::has_target))
            })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraPose {
    pub region_handle: u64,
    pub position: [f32; 3],
    pub focus: [f32; 3],
    pub up: [f32; 3],
    pub fov_degrees: f32,
    pub target_object_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_avatar_id: Option<String>,
    pub target_full_update_serial: Option<u64>,
    #[serde(default = "default_near_clip")]
    pub near_clip_m: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraDiagnostic {
    pub pass: CameraPass,
    pub encoding: String,
    pub png_base64: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraFrame {
    pub sequence: u64,
    #[serde(default = "first_camera_view")]
    pub view_index: u8,
    pub scheduled_us: u64,
    pub requested_us: u64,
    pub readback_us: Option<u64>,
    pub completed_us: Option<u64>,
    pub pose: Option<CameraPose>,
    /// Original recording elapsed time of the last authorized resolved pose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_from_us: Option<u64>,
    pub size: Option<[u32; 2]>,
    pub jpeg_base64: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostic_images: Vec<CameraDiagnostic>,
    pub dropped_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub tracks: Vec<TrackConfig>,
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rolling_retention_ms: Option<u64>,
    #[serde(default)]
    pub start_delay_ms: u64,
    #[serde(default)]
    pub capture_controls: bool,
    #[serde(default)]
    pub camera: Option<CameraConfig>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub script_diagnostics: Vec<String>,
}

impl Config {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.tracks.is_empty() || self.tracks.len() > MAX_TRACKS {
            return Err("recording needs 1 to 8 tracks");
        }
        if self.duration_ms == 0 || self.duration_ms > MAX_DURATION_MS || self.start_delay_ms > MAX_DELAY_MS {
            return Err("duration or scheduled delay is outside the recording limits");
        }
        if self
            .rolling_retention_ms
            .is_some_and(|retention| !(1000..=self.duration_ms).contains(&retention))
        {
            return Err("rolling retention must be from 1000 ms to the recording duration");
        }
        if self
            .camera
            .as_ref()
            .is_some_and(|camera| !camera.validate(self.duration_ms, &self.tracks))
        {
            return Err("invalid camera track, target or capture budget");
        }
        if self.script_diagnostics.len() > MAX_TRACKS
            || self.script_diagnostics.iter().collect::<BTreeSet<_>>().len() != self.script_diagnostics.len()
            || self
                .script_diagnostics
                .iter()
                .any(|id| !self.tracks.iter().any(|track| &track.object_id == id))
        {
            return Err("script diagnostic selectors must be distinct recorded object IDs");
        }
        let mut ids = BTreeSet::new();
        let mut rate = 0;
        let mut event_tracks = 0;
        for track in &self.tracks {
            if !valid_token(&track.track_id) || !ids.insert(&track.track_id) || !valid_token(&track.object_id) {
                return Err("invalid or repeated track selector");
            }
            if track.fields.is_empty()
                || track.fields.len() > MAX_FIELDS
                || track.fields.iter().collect::<BTreeSet<_>>().len() != track.fields.len()
            {
                return Err("each track needs 1 to 16 distinct known fields");
            }
            let mut uses_faces = false;
            for path in &track.fields {
                let spec = field_spec(path).ok_or("unknown property recording path")?;
                uses_faces |= spec.face;
                if path.starts_with("motion.composed_received_") && track.cadence != Cadence::EveryReceivedUpdate {
                    return Err("composed received pose fields require every_received_update cadence");
                }
                if path.starts_with("motion.rendered_") && track.cadence != Cadence::EveryRenderedFrame {
                    return Err("rendered model fields require every_rendered_frame cadence");
                }
            }
            if track.faces.len() > MAX_FACES
                || track.faces.iter().any(|face| *face >= 64)
                || track.faces.iter().collect::<BTreeSet<_>>().len() != track.faces.len()
                || uses_faces && track.faces.is_empty()
            {
                return Err("recorded face fields require 1 to 8 distinct explicit face indices");
            }
            let configured = track.fields.iter().any(|path| path == "spatial.configured_probes");
            if configured == track.probes.is_empty() || track.probes.len() > MAX_PROBES {
                return Err("configured probe field requires 1 to 5 probe definitions");
            }
            let mut probe_ids = BTreeSet::new();
            let mut rays = 0;
            for probe in &track.probes {
                if !valid_token(&probe.probe_id)
                    || !probe_ids.insert(&probe.probe_id)
                    || probe.direction == [0; 3]
                    || probe.direction.iter().any(|v| v.unsigned_abs() > 1_000_000)
                    || !(1..=MAX_PROBE_RANGE_MM).contains(&probe.range_mm)
                    || probe.sweep_radius_mm > MAX_SWEEP_RADIUS_MM
                    || probe.origin_mm.iter().any(|v| v.unsigned_abs() > 4_294_967_295_000)
                    || probe.frame == ProbeFrame::PrimLocal && probe.origin_mm.iter().any(|v| v.unsigned_abs() > 64_000)
                    || probe.sources.is_empty()
                    || probe.sources.len() > 3
                    || probe.sources.iter().collect::<BTreeSet<_>>().len() != probe.sources.len()
                    || probe.targets.len() > MAX_PROBE_TARGETS
                    || probe.targets.iter().collect::<BTreeSet<_>>().len() != probe.targets.len()
                    || probe.sources.contains(&ProbeSource::ViewerGeometry) == probe.targets.is_empty()
                    || probe
                        .targets
                        .iter()
                        .any(|id| id == &track.object_id || !self.tracks.iter().any(|other| &other.object_id == id))
                {
                    return Err("invalid spatial probe geometry, source or tracked target selector");
                }
                rays += if probe.sweep_radius_mm == 0 { 1 } else { 5 };
            }
            if let Some(period) = track.cadence.period_us()? {
                if rays > 10 || configured && period < 200_000 {
                    return Err("configured probes permit at most 10 sampled rays per observation and 5 Hz");
                }
                rate += 1_000_000_u64.div_ceil(period);
            } else {
                if configured {
                    return Err("configured probes require a periodic cadence");
                }
                event_tracks += 1;
            }
        }
        if event_tracks > 4 {
            return Err("at most four native event tracks per recording");
        }
        if rate > MAX_AGGREGATE_HZ {
            return Err("aggregate requested sample rate exceeds 80 Hz");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Created,
    Scheduled,
    Running,
    Stopped,
    Failed,
    Interrupted,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackStats {
    pub due: u64,
    pub missed: u64,
    pub queued: u64,
    pub dropped: u64,
    pub unchanged: u64,
    pub slot_drops: u64,
    pub cpu_budget_drops: u64,
    pub queue_drops: u64,
    pub total_lateness_us: u64,
    pub peak_lateness_us: u64,
    pub sampling_attempts: u64,
    pub snapshot_work_us: u64,
    pub peak_snapshot_us: u64,
    pub distinct_report_observations: u64,
    pub repeated_report_observations: u64,
    pub unavailable_report_observations: u64,
    pub received_reports_between_samples: u64,
    pub event_lock_drops: u64,
    pub event_missing_results: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetworkReportStamp {
    pub region_handle: u64,
    pub local_id: u32,
    pub serial: u64,
    pub received: std::time::Instant,
}

#[derive(Clone, Debug)]
struct Clock {
    period_us: Option<u64>,
    next_us: u64,
    stats: TrackStats,
    last_report: Option<NetworkReportStamp>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Due {
    pub track_id: String,
    pub configuration_revision: u64,
    pub sequence: u64,
    pub elapsed_us: u64,
    pub scheduled_us: u64,
    pub missed_intervals: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_event: Option<SourceEvent>,
}

/// Native event provenance. Receipt and application share recording time;
/// receipt may precede the recording start if its application was queued.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SourceEvent {
    ReceivedUpdate {
        received_offset_us: i64,
        applied_us: u64,
        report_serial: u64,
        full: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        packet_sequence: Option<u32>,
    },
    RenderedFrame {
        frame_index: u64,
        submitted_us: u64,
        acknowledged_us: u64,
        received_us: u64,
        presented: bool,
        unshown: bool,
        window_refused: bool,
    },
}

/// A deterministic monotonic clock, with no I/O or sleep on the frame thread.
/// All caller times are microseconds since a private viewer clock anchor.
#[derive(Clone, Debug)]
pub struct Timeline {
    pub config: Config,
    pub phase: Phase,
    pub configuration_revision: u64,
    pub started_us: Option<u64>,
    pub stopped_us: Option<u64>,
    pub stop_reason: Option<String>,
    sequence: u64,
    clocks: Vec<Clock>,
    round_robin: usize,
}

impl Timeline {
    pub fn new(config: Config) -> Result<Self, &'static str> {
        config.validate()?;
        let clocks = config
            .tracks
            .iter()
            .map(|track| {
                Ok(Clock {
                    period_us: track.cadence.period_us()?,
                    next_us: 0,
                    stats: TrackStats::default(),
                    last_report: None,
                })
            })
            .collect::<Result<_, &'static str>>()?;
        Ok(Self {
            config,
            phase: Phase::Created,
            configuration_revision: 1,
            started_us: None,
            stopped_us: None,
            stop_reason: None,
            sequence: 0,
            clocks,
            round_robin: 0,
        })
    }

    pub fn start(&mut self, now_us: u64) -> Result<(), &'static str> {
        match self.phase {
            Phase::Created => {
                let start = now_us.saturating_add(self.config.start_delay_ms * 1000);
                self.started_us = Some(start);
                self.phase = if start > now_us { Phase::Scheduled } else { Phase::Running };
                for clock in &mut self.clocks {
                    clock.next_us = start;
                }
                Ok(())
            }
            Phase::Scheduled | Phase::Running => Ok(()),
            _ => Err("a terminal recording cannot be restarted"),
        }
    }

    pub fn stop(&mut self, now_us: u64, reason: &str) {
        if matches!(self.phase, Phase::Stopped | Phase::Failed | Phase::Interrupted) {
            return;
        }
        self.phase = Phase::Stopped;
        self.stopped_us = Some(now_us);
        self.stop_reason = Some(reason.to_owned());
    }

    pub fn fail(&mut self, now_us: u64, reason: &str) {
        self.phase = Phase::Failed;
        self.stopped_us = Some(now_us);
        self.stop_reason = Some(reason.to_owned());
    }

    pub fn update_cadence(&mut self, track_id: &str, cadence: Cadence, now_us: u64) -> Result<bool, &'static str> {
        if matches!(self.phase, Phase::Stopped | Phase::Failed | Phase::Interrupted) {
            return Err("recording has ended");
        }
        let index = self
            .config
            .tracks
            .iter()
            .position(|track| track.track_id == track_id)
            .ok_or("unknown recording track")?;
        if self.config.tracks[index].cadence == cadence {
            return Ok(false);
        }
        let mut next = self.config.clone();
        next.tracks[index].cadence = cadence;
        next.validate()?;
        let period = cadence.period_us()?;
        self.config = next;
        self.configuration_revision = self.configuration_revision.saturating_add(1);
        self.clocks[index].period_us = period;
        self.clocks[index].next_us = if self.phase == Phase::Scheduled {
            self.started_us.unwrap_or(now_us)
        } else {
            now_us.saturating_add(period.unwrap_or(0))
        };
        Ok(true)
    }

    pub fn due(&mut self, now_us: u64) -> Vec<Due> {
        let Some(start) = self.started_us else { return Vec::new() };
        if self.phase == Phase::Scheduled && now_us >= start {
            self.phase = Phase::Running;
        }
        if self.phase != Phase::Running {
            return Vec::new();
        }
        if now_us.saturating_sub(start) >= self.config.duration_ms * 1000 {
            self.stop(now_us, "duration_complete");
            return Vec::new();
        }
        let mut due = Vec::new();
        // Rotate priority across tracks when several deadlines align.
        let count = self.clocks.len();
        for offset in 0..count {
            let index = (self.round_robin + offset) % count;
            let track = &self.config.tracks[index];
            let clock = &mut self.clocks[index];
            let Some(period) = clock.period_us else {
                continue;
            };
            if now_us < clock.next_us {
                continue;
            }
            let missed = (now_us - clock.next_us) / period;
            let scheduled = clock.next_us.saturating_add(missed.saturating_mul(period));
            clock.next_us = scheduled.saturating_add(period);
            clock.stats.due = clock.stats.due.saturating_add(1);
            clock.stats.missed = clock.stats.missed.saturating_add(missed);
            let lateness = now_us.saturating_sub(scheduled);
            clock.stats.total_lateness_us = clock.stats.total_lateness_us.saturating_add(lateness);
            clock.stats.peak_lateness_us = clock.stats.peak_lateness_us.max(lateness);
            self.sequence = self.sequence.saturating_add(1);
            due.push(Due {
                track_id: track.track_id.clone(),
                configuration_revision: self.configuration_revision,
                sequence: self.sequence,
                elapsed_us: now_us - start,
                scheduled_us: scheduled - start,
                missed_intervals: missed,
                source_event: None,
            });
        }
        if !due.is_empty() {
            self.round_robin = (self.round_robin + 1) % count;
        }
        due
    }

    /// Admit each native report independently of periodic sampling. The
    /// caller records the outcome even if the frame or writer budget sheds it.
    pub fn received_due(&mut self, track_id: &str, applied: u64, received: u64, serial: u64, full: bool) -> Option<Due> {
        let mut due = self.event_due(track_id, applied, Cadence::EveryReceivedUpdate)?;
        let start = self.started_us?;
        let received_offset_us = if received >= start {
            i64::try_from(received - start).unwrap_or(i64::MAX)
        } else {
            -i64::try_from(start - received).unwrap_or(i64::MAX)
        };
        due.scheduled_us = received.saturating_sub(start);
        due.source_event = Some(SourceEvent::ReceivedUpdate {
            received_offset_us,
            applied_us: due.elapsed_us,
            report_serial: serial,
            full,
            packet_sequence: None,
        });
        Some(due)
    }

    pub fn rendered_due(&mut self, track_id: &str, submitted: u64) -> Option<Due> {
        self.event_due(track_id, submitted, Cadence::EveryRenderedFrame)
    }

    fn event_due(&mut self, track_id: &str, event_us: u64, cadence: Cadence) -> Option<Due> {
        let start = self.started_us?;
        if self.phase == Phase::Scheduled && event_us >= start {
            self.phase = Phase::Running;
        }
        if self.phase != Phase::Running || event_us < start || event_us - start >= self.config.duration_ms * 1000 {
            return None;
        }
        let index = self
            .config
            .tracks
            .iter()
            .position(|track| track.track_id == track_id && track.cadence == cadence)?;
        let clock = &mut self.clocks[index];
        clock.stats.due = clock.stats.due.saturating_add(1);
        self.sequence = self.sequence.saturating_add(1);
        let elapsed_us = event_us - start;
        Some(Due {
            track_id: track_id.to_owned(),
            configuration_revision: self.configuration_revision,
            sequence: self.sequence,
            elapsed_us,
            scheduled_us: elapsed_us,
            missed_intervals: 0,
            source_event: None,
        })
    }

    pub fn track(&self, id: &str) -> Option<&TrackConfig> {
        self.config.tracks.iter().find(|track| track.track_id == id)
    }

    pub fn stats(&self) -> BTreeMap<String, TrackStats> {
        self.config
            .tracks
            .iter()
            .zip(&self.clocks)
            .map(|(track, clock)| (track.track_id.clone(), clock.stats.clone()))
            .collect()
    }

    pub fn record_event_lock_drops(&mut self, track: &str, count: u64) {
        if let Some(index) = self.config.tracks.iter().position(|entry| entry.track_id == track) {
            let stats = &mut self.clocks[index].stats;
            stats.event_lock_drops = stats.event_lock_drops.saturating_add(count);
            self.sequence = self.sequence.saturating_add(count);
            stats.due = stats.due.saturating_add(count);
            stats.dropped = stats.dropped.saturating_add(count);
        }
    }

    pub fn record_event_missing_result(&mut self, track: &str) {
        if let Some(index) = self.config.tracks.iter().position(|entry| entry.track_id == track) {
            let stats = &mut self.clocks[index].stats;
            stats.event_missing_results = stats.event_missing_results.saturating_add(1);
            stats.dropped = stats.dropped.saturating_add(1);
        }
    }

    pub fn record_result(&mut self, track: &str, result: SampleResult) {
        if let Some(index) = self.config.tracks.iter().position(|entry| entry.track_id == track) {
            let stats = &mut self.clocks[index].stats;
            let count = match result {
                SampleResult::Queued => &mut stats.queued,
                SampleResult::Dropped => &mut stats.dropped,
                SampleResult::SlotDropped => {
                    stats.slot_drops = stats.slot_drops.saturating_add(1);
                    &mut stats.dropped
                }
                SampleResult::CpuBudgetDropped => {
                    stats.cpu_budget_drops = stats.cpu_budget_drops.saturating_add(1);
                    &mut stats.dropped
                }
                SampleResult::QueueDropped => {
                    stats.queue_drops = stats.queue_drops.saturating_add(1);
                    &mut stats.dropped
                }
                SampleResult::Unchanged => &mut stats.unchanged,
            };
            *count = count.saturating_add(1);
        }
    }

    /// Count observed network updates independently of sampling cadence.
    pub fn record_observation(&mut self, track: &str, stamp: Option<NetworkReportStamp>, snapshot_us: u64) {
        let Some(index) = self.config.tracks.iter().position(|entry| entry.track_id == track) else {
            return;
        };
        let clock = &mut self.clocks[index];
        let stats = &mut clock.stats;
        stats.sampling_attempts = stats.sampling_attempts.saturating_add(1);
        stats.snapshot_work_us = stats.snapshot_work_us.saturating_add(snapshot_us);
        stats.peak_snapshot_us = stats.peak_snapshot_us.max(snapshot_us);
        match stamp {
            None => stats.unavailable_report_observations = stats.unavailable_report_observations.saturating_add(1),
            Some(current) => {
                let previous = clock.last_report.filter(|previous| {
                    previous.region_handle == current.region_handle
                        && previous.local_id == current.local_id
                        && previous.serial <= current.serial
                        && previous.received <= current.received
                });
                if previous == Some(current) {
                    stats.repeated_report_observations = stats.repeated_report_observations.saturating_add(1);
                } else {
                    stats.distinct_report_observations = stats.distinct_report_observations.saturating_add(1);
                    if let Some(previous) = previous {
                        stats.received_reports_between_samples = stats
                            .received_reports_between_samples
                            .saturating_add(current.serial - previous.serial);
                    }
                }
            }
        }
        clock.last_report = stamp;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleResult {
    Queued,
    Dropped,
    SlotDropped,
    CpuBudgetDropped,
    QueueDropped,
    Unchanged,
}

/// Changed field observations and changed face maps. Deletions carry null;
/// a changed face map replaces only that prim-local face.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Delta {
    pub revision: String,
    pub sampled_at_unix_ms: u64,
    pub fields: BTreeMap<String, Option<Observation>>,
    #[serde(deserialize_with = "crate::object_properties::deserialize_face_map")]
    pub faces: BTreeMap<u8, Option<BTreeMap<String, Observation>>>,
}

fn patch<K: Clone + Ord, V: Clone + PartialEq>(old: &BTreeMap<K, V>, new: &BTreeMap<K, V>) -> BTreeMap<K, Option<V>> {
    old.keys()
        .chain(new.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|key| old.get(*key) != new.get(*key))
        .map(|key| (key.clone(), new.get(key).cloned()))
        .collect()
}

impl Delta {
    pub fn between(old: &Snapshot, new: &Snapshot) -> Option<Self> {
        if old.schema_version != new.schema_version
            || old.object_id != new.object_id
            || old.region_handle != new.region_handle
            || old.extra != new.extra
        {
            return None;
        }
        Some(Self {
            revision: new.revision.clone(),
            sampled_at_unix_ms: new.sampled_at_unix_ms,
            fields: patch(&old.fields, &new.fields),
            faces: patch(&old.faces, &new.faces),
        })
    }
    pub fn changed(&self) -> bool {
        !self.fields.is_empty() || !self.faces.is_empty()
    }
    pub fn apply(&self, prior: &Snapshot) -> Snapshot {
        let mut next = prior.clone();
        next.revision.clone_from(&self.revision);
        next.sampled_at_unix_ms = self.sampled_at_unix_ms;
        for (path, value) in &self.fields {
            if let Some(value) = value {
                next.fields.insert(path.clone(), value.clone());
            } else {
                next.fields.remove(path);
            }
        }
        for (face, value) in &self.faces {
            if let Some(value) = value {
                next.faces.insert(*face, value.clone());
            } else {
                next.faces.remove(face);
            }
        }
        next
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Payload {
    Keyframe { snapshot: Snapshot },
    Delta { delta: Delta },
    Unavailable { availability: Availability },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub timing: Due,
    pub payload: Payload,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object_properties::{Frame, Freshness, Source};
    use serde_json::json;

    #[test]
    fn typed_script_diagnostics_require_fixed_metrics_units_and_values() {
        let message = |metric, unit, value| {
            format!(
                "{}{{\"version\":1,\"link_number\":1,\"source_sequence\":1,\"source_clock_us\":1200,\"metric\":{metric},\"unit\":{unit},\"value\":{value}}}",
                ScriptDiagnostic::PREFIX
            )
        };
        let scalar = message("\"tick_interval\"", "\"microseconds\"", "20");
        let tick = ScriptDiagnostic::parse(&scalar).expect("typed tick");
        assert_eq!(tick.value, ScriptValue::Scalar(20.0));
        let vector = message("\"force_command\"", "\"newtons\"", "[1,2,3]");
        assert_eq!(
            ScriptDiagnostic::parse(&vector).expect("force").value,
            ScriptValue::Vector([1.0, 2.0, 3.0])
        );
        for invalid in [
            message("\"private text\"", "\"count\"", "123"),
            message("\"brake\"", "\"count\"", "1"),
            message("\"brake\"", "\"normalized\"", "2"),
            message("\"force_command\"", "\"newtons\"", "\"secret\""),
            message("\"wheel_load\"", "\"newtons\"", "null"),
            scalar.replace("\"value\":20", "\"value\":20,\"text\":\"secret\""),
            scalar.replace("\"source_sequence\":1", "\"source_sequence\":0"),
            format!("{scalar}\n"),
        ] {
            assert!(ScriptDiagnostic::parse(&invalid).is_none());
        }
    }

    fn track(id: &str, cadence: Cadence) -> TrackConfig {
        TrackConfig {
            track_id: id.into(),
            object_id: "00000000-0000-0000-0000-000000000001".into(),
            fields: vec!["transform.position".into()],
            faces: vec![],
            probes: vec![],
            cadence,
        }
    }

    #[test]
    fn rendered_frame_admission_is_independent_of_periodic_and_received_events() {
        let mut config = Config {
            tracks: vec![
                track("native-frame", Cadence::EveryRenderedFrame),
                track("native-report", Cadence::EveryReceivedUpdate),
            ],
            duration_ms: 1000,
            start_delay_ms: 10,
            capture_controls: false,
            camera: None,
            rolling_retention_ms: None,
            script_diagnostics: vec![],
        };
        config.tracks[0].fields = vec!["motion.rendered_position".into()];
        let mut timeline = Timeline::new(config.clone()).expect("mixed event capture");
        timeline.start(100).expect("scheduled");
        assert!(timeline.rendered_due("native-frame", 10000).is_none());
        let first = timeline.rendered_due("native-frame", 10100).expect("first submission");
        let second = timeline.rendered_due("native-frame", 10101).expect("second submission");
        assert_eq!(first.elapsed_us, 0);
        assert_eq!(second.elapsed_us, 1);
        assert_eq!(first.sequence + 1, second.sequence);
        assert!(timeline.due(20000).is_empty());
        assert!(timeline.received_due("native-frame", 20100, 20000, 5, true).is_none());
        let report = timeline
            .received_due("native-report", 20100, 20000, 5, true)
            .expect("separate native report");
        assert_eq!(report.sequence, second.sequence + 1);
        timeline.record_event_missing_result("native-frame");
        assert_eq!(timeline.stats()["native-frame"].due, 2);
        assert_eq!(timeline.stats()["native-frame"].event_missing_results, 1);
        assert_eq!(timeline.stats()["native-frame"].dropped, 1);
        assert!(timeline.update_cadence("native-frame", Cadence::Hz { hz: 5 }, 20200).is_err());
        config.tracks[0].cadence = Cadence::EveryReceivedUpdate;
        assert!(config.validate().is_err());
    }

    #[test]
    fn received_updates_are_not_periodic_and_preserve_each_native_event() {
        let config = Config {
            tracks: vec![track("native", Cadence::EveryReceivedUpdate), track("slow", Cadence::Hz { hz: 1 })],
            duration_ms: 2500,
            start_delay_ms: 0,
            capture_controls: false,
            camera: None,
            rolling_retention_ms: None,
            script_diagnostics: vec![],
        };
        let mut timeline = Timeline::new(config).expect("mixed cadence");
        timeline.start(1000).expect("start");
        let initial = timeline.due(1000);
        assert_eq!(initial.len(), 1);
        assert_eq!(initial[0].track_id, "slow");
        let first = timeline.received_due("native", 1010, 999, 4, true).expect("received full report");
        let second = timeline
            .received_due("native", 1011, 1005, 5, false)
            .expect("received terse report");
        assert_eq!(first.sequence + 1, second.sequence);
        assert_eq!(
            first.source_event,
            Some(SourceEvent::ReceivedUpdate {
                received_offset_us: -1,
                applied_us: 10,
                report_serial: 4,
                full: true,
                packet_sequence: None,
            })
        );
        assert_eq!(
            second.source_event,
            Some(SourceEvent::ReceivedUpdate {
                received_offset_us: 5,
                applied_us: 11,
                report_serial: 5,
                full: false,
                packet_sequence: None,
            })
        );
        assert!(timeline.due(1100).is_empty(), "never infer a periodic event");
        timeline.record_event_lock_drops("native", 2);
        assert_eq!(timeline.stats()["native"].due, 4);
        assert_eq!(timeline.stats()["native"].event_lock_drops, 2);
        let last = timeline.received_due("native", 1140, 1130, 8, false).expect("next report");
        assert_eq!(last.sequence, second.sequence + 3);
        assert!(timeline.received_due("slow", 1150, 1145, 9, false).is_none());
        timeline.update_cadence("native", Cadence::Hz { hz: 5 }, 1160).expect("rate update");
        assert!(timeline.received_due("native", 1170, 1165, 10, false).is_none());
        let periodic = timeline.due(201160);
        assert_eq!(periodic.len(), 1);
        assert!(periodic[0].source_event.is_none());
        assert_eq!(periodic[0].configuration_revision, 2);
    }

    #[test]
    fn configured_probe_limits_require_explicit_tracked_targets_and_bounded_sampling() {
        let mut source = track("subject", Cadence::Hz { hz: 5 });
        let mut target = track("surface", Cadence::Hz { hz: 5 });
        target.object_id = "00000000-0000-0000-0000-000000000002".into();
        source.fields.push("spatial.configured_probes".into());
        source.probes.push(ProbeConfig {
            probe_id: "belly".into(),
            frame: ProbeFrame::PrimLocal,
            origin_mm: [0, 0, -500],
            direction: [0, 0, -1],
            range_mm: 5000,
            sweep_radius_mm: 100,
            sources: vec![ProbeSource::Terrain, ProbeSource::ViewerGeometry],
            targets: vec![target.object_id.clone()],
        });
        let mut config = Config {
            tracks: vec![source, target],
            duration_ms: 1000,
            start_delay_ms: 0,
            capture_controls: false,
            camera: None,
            rolling_retention_ms: None,
            script_diagnostics: Vec::new(),
        };
        assert!(config.validate().is_ok());
        let encoded = serde_json::to_value(&config).expect("config");
        assert_eq!(serde_json::from_value::<Config>(encoded).expect("decode"), config);
        config.tracks[0].cadence = Cadence::Hz { hz: 6 };
        assert!(config.validate().is_err());
        config.tracks[0].cadence = Cadence::Hz { hz: 5 };
        config.tracks[0].probes[0].targets[0] = config.tracks[0].object_id.clone();
        assert!(config.validate().is_err());
        config.tracks[0].probes[0].targets[0] = config.tracks[1].object_id.clone();
        config.tracks[0].probes[0].direction = [0; 3];
        assert!(config.validate().is_err());
    }

    #[test]
    fn independent_rates_update_and_skip_missed_deadlines_without_inventing_samples() {
        let mut recorder = Timeline::new(Config {
            tracks: vec![track("a", Cadence::Hz { hz: 10 }), track("b", Cadence::Hz { hz: 2 })],
            duration_ms: 30_000,
            start_delay_ms: 500,
            capture_controls: false,
            camera: None,
            rolling_retention_ms: None,
            script_diagnostics: Vec::new(),
        })
        .expect("config");
        recorder.start(1_000_000).expect("start");
        assert!(recorder.due(1_499_999).is_empty());
        for t in (1_500_000..11_500_000).step_by(50_000) {
            let _ = recorder.due(t);
        }
        assert_eq!(recorder.stats()["a"].due, 100);
        assert_eq!(recorder.stats()["b"].due, 20);
        assert!(recorder.update_cadence("b", Cadence::Hz { hz: 5 }, 11_500_000).expect("update"));
        for t in (11_500_000..31_500_000).step_by(50_000) {
            let _ = recorder.due(t);
        }
        assert_eq!(recorder.stats()["a"].due, 300);
        assert_eq!(recorder.stats()["b"].due, 119);
        assert!(recorder.due(31_500_000).is_empty());
        assert_eq!(recorder.phase, Phase::Stopped);
        let stopped = recorder.stopped_us;
        recorder.stop(32_000_000, "repeat");
        assert_eq!(recorder.stopped_us, stopped);
        let mut delayed = Timeline::new(Config {
            tracks: vec![track("a", Cadence::Hz { hz: 10 })],
            duration_ms: 3000,
            start_delay_ms: 0,
            capture_controls: false,
            camera: None,
            rolling_retention_ms: None,
            script_diagnostics: Vec::new(),
        })
        .expect("config");
        delayed.start(0).expect("start");
        assert_eq!(delayed.due(550_000).len(), 1);
        assert_eq!(delayed.stats()["a"].missed, 5);
    }

    #[test]
    fn repeated_high_rate_samples_do_not_inflate_network_reports_and_drops_are_distinct() {
        let mut recorder = Timeline::new(Config {
            tracks: vec![track("a", Cadence::Hz { hz: 20 }), track("b", Cadence::Hz { hz: 20 })],
            duration_ms: 2000,
            start_delay_ms: 0,
            capture_controls: false,
            camera: None,
            rolling_retention_ms: None,
            script_diagnostics: Vec::new(),
        })
        .expect("config");
        recorder.start(0).expect("start");
        let receipt = std::time::Instant::now();
        for i in 0..20 {
            let due = recorder.due(i * 50_000);
            assert_eq!(due[0].track_id, if i % 2 == 0 { "a" } else { "b" });
            assert!(due[0].sequence < due[1].sequence);
            let serial = if i < 10 { 7 } else { 10 };
            recorder.record_observation(
                "a",
                Some(NetworkReportStamp {
                    region_handle: 1,
                    local_id: 7,
                    serial,
                    received: receipt + std::time::Duration::from_millis(if i < 10 { 0 } else { 500 }),
                }),
                12,
            );
            recorder.record_result("a", SampleResult::Queued);
        }
        recorder.record_result("b", SampleResult::SlotDropped);
        recorder.record_result("b", SampleResult::CpuBudgetDropped);
        recorder.record_result("b", SampleResult::QueueDropped);
        let stats = recorder.stats();
        assert_eq!(stats["a"].sampling_attempts, 20);
        assert_eq!(stats["a"].distinct_report_observations, 2);
        assert_eq!(stats["a"].repeated_report_observations, 18);
        assert_eq!(stats["a"].received_reports_between_samples, 3);
        assert_eq!(stats["a"].snapshot_work_us, 240);
        assert_eq!(stats["b"].dropped, 3);
        assert_eq!(stats["b"].slot_drops, 1);
        assert_eq!(stats["b"].cpu_budget_drops, 1);
        assert_eq!(stats["b"].queue_drops, 1);
    }

    #[test]
    fn avatar_camera_projection_smoothing_and_unsupported_passes_are_bounded() {
        let base = json!({"view":{"mode":"avatar_tracked","avatar_id":"00000000-0000-0000-0000-00000000000a","camera_offset":[-3,0,1],"focus_offset":[0,0,0],"inherit_rotation":true,"horizon_lock":true},"hz":1,"width":128,"height":128,"fov_degrees":45,"near_clip_m":0.25,"tracking_smoothing_ms":150,"target_loss":{"mode":"hold_last_pose","max_age_ms":2000}});
        let valid: CameraConfig = serde_json::from_value(base.clone()).expect("avatar camera");
        assert!(valid.validate(1000, &[]));
        assert_eq!(valid.near_clip_m, 0.25);
        for (name, value) in [
            ("near_clip_m", json!(0.0)),
            ("near_clip_m", json!(2.1)),
            ("tracking_smoothing_ms", json!(49)),
            ("tracking_smoothing_ms", json!(5001)),
        ] {
            let mut invalid = base.clone();
            invalid[name] = value;
            assert!(!serde_json::from_value::<CameraConfig>(invalid).unwrap().validate(1000, &[]));
        }
        let mut invalid = base.clone();
        invalid["view"]["avatar_id"] = json!("00000000-0000-0000-0000-000000000000");
        assert!(!serde_json::from_value::<CameraConfig>(invalid).unwrap().validate(1000, &[]));
        for (name, value) in [
            ("passes", json!(["unsupported"])),
            ("include_hud", json!(true)),
            ("include_ui", json!(true)),
            ("depth_of_field", json!(true)),
        ] {
            let mut unsupported = base.clone();
            unsupported[name] = value;
            assert!(serde_json::from_value::<CameraConfig>(unsupported).is_err(), "{name}");
        }
    }

    #[test]
    fn diagnostic_camera_passes_are_opt_in_bounded_and_object_ids_are_selected() {
        let tracks = vec![track("root", Cadence::Hz { hz: 1 })];
        let mut config:CameraConfig=serde_json::from_value(json!({"view":{"mode":"fixed","position":[0,0,0],"focus":[1,0,0]},"hz":1,"width":128,"height":128,"fov_degrees":60,"passes":["color","depth","normals","object_id"],"object_ids":[tracks[0].object_id]})).unwrap();
        assert!(config.validate(1000, &tracks));
        config.width = 256;
        assert!(!config.validate(1000, &tracks));
        config.width = 128;
        config.object_ids.clear();
        assert!(!config.validate(1000, &tracks));
        config.passes.retain(|pass| *pass != CameraPass::ObjectId);
        assert!(config.validate(1000, &tracks));
        config.passes.push(CameraPass::Depth);
        assert!(!config.validate(1000, &tracks));
    }

    #[test]
    fn independent_camera_rates_and_duration_replace_snapshot_count_limit() {
        let tracks = vec![track("root", Cadence::Hz { hz: 1 })];
        let mut camera: CameraConfig = serde_json::from_value(
            json!({"view":{"mode":"fixed","position":[0,0,0],"focus":[1,0,0]},"hz":30,"width":128,"height":128,"fov_degrees":60}),
        )
        .unwrap();
        assert!(camera.validate(MAX_DURATION_MS, &tracks));
        assert_eq!(camera.view_hz(1), Some(30));
        camera.secondary_view = Some(camera.view.clone());
        assert!(!camera.validate(10_000, &tracks));
        camera.secondary_hz = Some(15);
        assert!(camera.validate(MAX_DURATION_MS, &tracks));
        assert_eq!([camera.view_hz(1), camera.view_hz(2)], [Some(30), Some(15)]);
        camera.secondary_hz = Some(31);
        assert!(!camera.validate(10_000, &tracks));
        camera.hz = 2;
        camera.secondary_hz = None;
        assert!(camera.validate(MAX_DURATION_MS, &tracks));
        assert_eq!([camera.view_hz(1), camera.view_hz(2)], [Some(1), Some(1)]);
        assert_eq!(camera.view_phase_us(2), 500_000);
        camera.secondary_view = None;
        camera.secondary_hz = Some(1);
        assert!(!camera.validate(10_000, &tracks));
        camera.secondary_hz = None;
        camera.hz = 61;
        assert!(!camera.validate(10_000, &tracks));
    }

    #[test]
    fn camera_target_loss_is_opt_in_and_bounded() {
        let tracks = vec![track("root", Cadence::Hz { hz: 2 })];
        let mut camera: CameraConfig = serde_json::from_value(json!({
            "view":{
                "mode":"tracked",
                "object_id":tracks[0].object_id,
                "camera_offset":[1.0,2.0,3.0],
                "focus_offset":[0.0,0.0,0.0],
                "inherit_rotation":true,
                "horizon_lock":true
            },
            "hz":2,"width":128,"height":128,"fov_degrees":45.0
        }))
        .expect("legacy camera");
        assert_eq!(camera.target_loss, CameraTargetLoss::Gap);
        assert!(camera.validate(1000, &tracks));
        assert!(
            serde_json::to_value(&camera)
                .expect("legacy serialization")
                .get("target_loss")
                .is_none()
        );
        camera.target_loss = CameraTargetLoss::HoldLastPose { max_age_ms: 2000 };
        assert!(camera.validate(1000, &tracks));
        for invalid in [0, 5001, u64::MAX] {
            camera.target_loss = CameraTargetLoss::HoldLastPose { max_age_ms: invalid };
            assert!(!camera.validate(1000, &tracks));
        }
        camera.target_loss = CameraTargetLoss::HoldLastPose { max_age_ms: 2000 };
        camera.view = CameraMode::Fixed {
            position: [1.0, 2.0, 3.0],
            focus: [4.0, 5.0, 6.0],
        };
        assert!(!camera.validate(1000, &tracks));
    }

    #[test]
    fn budgets_reject_excessive_rates_and_unbounded_face_selection() {
        let tracks = (0..5).map(|i| track(&format!("t-{i}"), Cadence::Hz { hz: 20 })).collect();
        assert!(
            Timeline::new(Config {
                tracks,
                duration_ms: 1000,
                start_delay_ms: 0,
                capture_controls: false,
                camera: None,
                rolling_retention_ms: None,
                script_diagnostics: Vec::new(),
            })
            .is_err()
        );
        let mut face = track("face", Cadence::Hz { hz: 1 });
        face.fields = vec!["face.color".into()];
        assert!(
            Timeline::new(Config {
                tracks: vec![face],
                duration_ms: 1000,
                start_delay_ms: 0,
                capture_controls: false,
                camera: None,
                rolling_retention_ms: None,
                script_diagnostics: Vec::new(),
            })
            .is_err()
        );
    }

    #[test]
    fn deltas_reconstruct_exact_fields_and_availability_from_keyframe() {
        let mut a = Snapshot {
            schema_version: 1,
            object_id: "object".into(),
            region_handle: 7,
            sampled_at_unix_ms: 100,
            revision: "a".into(),
            fields: BTreeMap::new(),
            faces: BTreeMap::new(),
            extra: BTreeMap::new(),
        };
        a.fields.insert(
            "transform.position".into(),
            Observation::available(json!([1, 2, 3]), Source::ViewerState, Freshness::Cached, Some(Frame::Region)),
        );
        let mut b = a.clone();
        b.revision = "b".into();
        b.sampled_at_unix_ms = 101;
        b.fields.insert(
            "transform.position".into(),
            Observation::available(json!([2, 2, 3]), Source::ViewerState, Freshness::Cached, Some(Frame::Region)),
        );
        b.fields
            .insert("physics.mass".into(), Observation::unavailable(Availability::Unknown));
        let delta = Delta::between(&a, &b).expect("delta");
        assert!(delta.changed());
        let encoded = serde_json::to_string(&delta).expect("serialize");
        let decoded: Delta = serde_json::from_str(&encoded).expect("deserialize");
        assert_eq!(decoded.apply(&a), b);
    }
}
