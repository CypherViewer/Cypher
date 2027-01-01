//! Local historical replay. It never creates or changes a simulator object.
use super::*;
use base64::Engine as _;
use folderstorm_mcp_bridge::object_properties::{Frame, Observation, Source};
use folderstorm_mcp_bridge::recording::{CameraFrame, ControlEvent, TrackConfig};
use folderstorm_mcp_bridge::recording_store::{ReconstructedSample, Window};
use glam::{Quat, Vec3};
use std::sync::Arc;

const MAX_GHOSTS: usize = 4;
const MAX_SAMPLES: usize = 512;
const MAX_DURATION_US: u64 = 120_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Stream {
    Stored,
    Predicted,
    Received,
    Rendered,
}

impl Stream {
    fn pose_fields(self) -> [&'static str; 2] {
        match self {
            Self::Stored => ["transform.region_position", "transform.region_rotation"],
            Self::Predicted => ["motion.predicted_position", "motion.predicted_rotation"],
            Self::Received => ["motion.reported_position", "motion.reported_rotation"],
            Self::Rendered => ["motion.rendered_position", "motion.rendered_rotation"],
        }
    }

    fn composed_received_fields(self) -> Option<[&'static str; 2]> {
        (self == Self::Received).then_some(["motion.composed_received_position", "motion.composed_received_rotation"])
    }

    fn has_pose(self, fields: &[String]) -> bool {
        let has = |pair: [&str; 2]| pair.iter().all(|path| fields.iter().any(|field| field == path));
        has(self.pose_fields()) || self.composed_received_fields().is_some_and(has)
    }

    fn accepts_composed(self, event: Option<&recording::SourceEvent>, observation: &Observation) -> bool {
        self == Self::Received
            && matches!(event, Some(recording::SourceEvent::ReceivedUpdate { .. }))
            && observation.frame == Some(Frame::Region)
            && observation.source == Some(Source::Calculated)
    }

    fn scale_field(self) -> &'static str {
        match self {
            Self::Rendered => "motion.rendered_scale",
            _ => "transform.scale",
        }
    }

    fn accepts(self, event: Option<&recording::SourceEvent>, observation: &Observation) -> bool {
        match self {
            Self::Stored | Self::Predicted => true,
            Self::Received => {
                matches!(event, Some(recording::SourceEvent::ReceivedUpdate { .. }))
                    && matches!(observation.source, Some(Source::Received | Source::ViewerState))
            }
            Self::Rendered => {
                matches!(
                    event,
                    Some(recording::SourceEvent::RenderedFrame {
                        presented: true,
                        unshown: false,
                        window_refused: false,
                        ..
                    })
                ) && observation.source == Some(Source::Rendered)
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selector {
    recording_id: String,
    track_id: String,
    anchor_us: Option<u64>,
    marker_sequence: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArchiveSelector {
    archive_id: String,
    anchor_us: Option<u64>,
    marker_sequence: Option<u64>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    OpenArchive {
        archives: Vec<ArchiveSelector>,
        local_origin: [f32; 3],
        start_offset_us: i64,
        duration_us: u64,
        max_gap_us: u64,
        stream: Stream,
    },
    Open {
        tracks: Vec<Selector>,
        start_offset_us: i64,
        duration_us: u64,
        max_gap_us: u64,
        stream: Stream,
    },
    Status,
    Play,
    Pause,
    Seek {
        offset_us: u64,
    },
    Step {
        reverse: bool,
    },
    Speed {
        multiplier: f32,
    },
    Loop {
        enabled: bool,
    },
    Close,
}

#[derive(Clone, Serialize)]
pub struct Ghost {
    pub region_handle: u64,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub bounds_known: bool,
    pub source: Source,
    pub elapsed_us: u64,
    pub parent_known: bool,
    pub velocity: Option<[f32; 3]>,
    pub acceleration: Option<[f32; 3]>,
    pub probes: Vec<Probe>,
    pub configured_rays: Vec<ConfiguredRay>,
    #[serde(skip)]
    parent: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct Probe {
    pub origin: [f32; 3],
    pub terrain: Option<[f32; 3]>,
    pub normal: Option<[f32; 3]>,
    pub clearance: Option<f32>,
}
fn probe_values(sample: &ReconstructedSample, handle: u64) -> Vec<Probe> {
    let Some(probes) = observation(sample, "spatial.terrain_probes").and_then(|value| value.value.as_ref()?.get("probes")?.as_array())
    else {
        return Vec::new();
    };
    let (x, y) = aurora_net::handle_to_origin(handle);
    let vector = |value: &Value, global: bool| -> Option<[f32; 3]> {
        let values = value.as_array()?;
        if values.len() != 3 {
            return None;
        }
        let result = [
            (values[0].as_f64()? - if global { f64::from(x) } else { 0.0 }) as f32,
            (values[1].as_f64()? - if global { f64::from(y) } else { 0.0 }) as f32,
            values[2].as_f64()? as f32,
        ];
        result.iter().all(|v| v.is_finite()).then_some(result)
    };
    probes
        .iter()
        .take(5)
        .filter_map(|value| {
            let available = value["availability"] == "available";
            Some(Probe {
                origin: vector(&value["origin_global_m"], true)?,
                terrain: available.then(|| vector(&value["terrain_global_m"], true)).flatten(),
                normal: available.then(|| vector(&value["terrain_normal_global"], false)).flatten(),
                clearance: available
                    .then(|| value["signed_clearance_m"].as_f64().map(|v| v as f32).filter(|v| v.is_finite()))
                    .flatten(),
            })
        })
        .collect()
}
#[derive(Clone, Serialize)]
pub struct ConfiguredRay {
    pub origin: [f32; 3],
    pub end: [f32; 3],
    pub hits: Vec<ConfiguredHit>,
}

#[derive(Clone, Serialize)]
pub struct ConfiguredHit {
    pub source: &'static str,
    pub position: [f32; 3],
    pub normal: Option<[f32; 3]>,
    pub distance: f32,
}

fn configured_ray_values(value: &Value, handle: u64) -> Vec<ConfiguredRay> {
    let Some(probes) = value["probes"].as_array() else {
        return Vec::new();
    };
    let (x, y) = aurora_net::handle_to_origin(handle);
    let vector = |value: &Value, global: bool| -> Option<Vec3> {
        let data = value.as_array()?;
        if data.len() != 3 {
            return None;
        }
        let v = Vec3::new(
            (data[0].as_f64()? - if global { f64::from(x) } else { 0.0 }) as f32,
            (data[1].as_f64()? - if global { f64::from(y) } else { 0.0 }) as f32,
            data[2].as_f64()? as f32,
        );
        v.is_finite().then_some(v)
    };
    probes
        .iter()
        .take(recording::MAX_PROBES)
        .filter_map(|probe| probe["rays"].as_array())
        .flatten()
        .take(10)
        .filter_map(|ray| {
            let origin = vector(&ray["origin_global_m"], true)?;
            let direction = vector(&ray["direction_global"], false)?.try_normalize()?;
            let range = ray["range_m"].as_f64()? as f32;
            if !(0.001..=64.0).contains(&range) {
                return None;
            }
            let hits = ray["surfaces"]
                .as_array()
                .into_iter()
                .flatten()
                .take(6)
                .filter_map(|hit| {
                    if hit["availability"] != "available" || hit["status"] != "hit" {
                        return None;
                    }
                    let source = match hit["source"].as_str()? {
                        "received_terrain_bilinear" => "received_terrain_bilinear",
                        "received_region_water_plane" => "received_region_water_plane",
                        "viewer_triangle_geometry" => "viewer_triangle_geometry",
                        _ => return None,
                    };
                    let distance = hit["distance_m"].as_f64()? as f32;
                    if !(0.0..=range).contains(&distance) {
                        return None;
                    }
                    Some(ConfiguredHit {
                        source,
                        position: vector(&hit["position_global_m"], true)?.to_array(),
                        normal: vector(&hit["normal_global"], false)
                            .and_then(Vec3::try_normalize)
                            .map(|v| v.to_array()),
                        distance,
                    })
                })
                .collect();
            Some(ConfiguredRay {
                origin: origin.to_array(),
                end: (origin + direction * range).to_array(),
                hits,
            })
        })
        .collect()
}

struct Point {
    time: u64,
    ghost: Option<Ghost>,
}
struct LoadedTrack {
    recording_id: String,
    track: TrackConfig,
    anchor_us: u64,
    points: Vec<Point>,
    archived: bool,
    archive_images: Vec<CameraFrame>,
    controls: Vec<ControlEvent>,
}

struct Prepared {
    recording_id: String,
    track: TrackConfig,
    anchor_us: u64,
    range: (u64, u64),
    controls: Vec<ControlEvent>,
}

struct Load {
    receiver: mpsc::Receiver<std::io::Result<Vec<LoadedTrack>>>,
    auth: Vec<(String, TrackConfig)>,
    deadline: Instant,
}

pub struct DisplayTrack {
    pub archived: bool,
    pub ghost: Option<Ghost>,
    pub path: Vec<[f32; 3]>,
    pub images: [Option<DisplayImage>; 2],
    pub control: Option<ControlEvent>,
}
#[derive(Clone)]
pub struct DisplayImage {
    pub recording_id: String,
    pub sequence: u64,
    pub requested_us: u64,
    pub pixels: Arc<egui::ColorImage>,
}
struct ImageJob {
    index: (usize, u8),
    recording_id: String,
    sequence: u64,
    requested_us: u64,
    receiver: mpsc::Receiver<Option<egui::ColorImage>>,
}
pub struct Display {
    pub offset_us: u64,
    pub duration_us: u64,
    pub playing: bool,
    pub tracks: Vec<DisplayTrack>,
}

pub(super) struct Replay {
    load: Option<Load>,
    images: BTreeMap<(usize, u8), DisplayImage>,
    image_job: Option<ImageJob>,
    tracks: Vec<LoadedTrack>,
    start_offset_us: i64,
    duration_us: u64,
    max_gap_us: u64,
    cursor: f64,
    stream: Stream,
    playing: bool,
    speed: f32,
    looping: bool,
    last: Instant,
    error: Option<&'static str>,
}

fn observation<'a>(sample: &'a ReconstructedSample, path: &str) -> Option<&'a Observation> {
    sample
        .snapshot
        .as_ref()?
        .fields
        .get(path)
        .filter(|v| v.availability == Availability::Available)
}
fn numeric_vector<const N: usize>(obs: &Observation) -> Option<[f32; N]> {
    let array = obs.value.as_ref()?.as_array()?;
    if array.len() != N {
        return None;
    }
    let values: Vec<_> = array
        .iter()
        .map(|v| v.as_f64().map(|v| v as f32).filter(|v| v.is_finite()))
        .collect::<Option<_>>()?;
    values.try_into().ok()
}
fn ghost(sample: &ReconstructedSample, stream: Stream, object_id: &str) -> Option<Ghost> {
    let snapshot = sample.snapshot.as_ref()?;
    if snapshot.object_id != object_id {
        return None;
    }
    let [pos, rot] = stream.pose_fields();
    let event = sample.timing.source_event.as_ref();
    let region_pose = |obs: &&Observation| obs.frame == Some(Frame::Region) && stream.accepts(event, obs);
    let pose = || {
        Some((
            observation(sample, pos).filter(region_pose)?,
            observation(sample, rot).filter(region_pose)?,
        ))
    };
    let composed = || {
        let [pos, rot] = stream.composed_received_fields()?;
        let valid = |obs: &&Observation| stream.accepts_composed(event, obs);
        Some((observation(sample, pos).filter(valid)?, observation(sample, rot).filter(valid)?))
    };
    let (pos, rot) = pose().or_else(composed)?;
    let rotation = numeric_vector::<4>(rot).map(Quat::from_array).filter(|q| q.is_normalized())?;
    let position = numeric_vector::<3>(pos)?;
    let scale = observation(sample, stream.scale_field())
        .filter(|obs| stream != Stream::Rendered || stream.accepts(event, obs))
        .and_then(numeric_vector::<3>)
        .filter(|v| v.iter().all(|v| *v > 0.0 && *v <= 64.0));
    let parent = observation(sample, "object.parent_id");
    let root = observation(sample, "object.root_id").and_then(|value| value.value.as_ref()?.as_str());
    Some(Ghost {
        region_handle: snapshot.region_handle,
        position,
        rotation: rotation.to_array(),
        scale: scale.unwrap_or([0.25; 3]),
        bounds_known: scale.is_some(),
        source: if stream == Stream::Received && pos.source != Some(Source::Calculated) {
            Source::Received
        } else {
            pos.source?
        },
        elapsed_us: sample.timing.elapsed_us,
        parent_known: parent.is_some() || root == Some(object_id),
        velocity: observation(sample, "motion.velocity")
            .filter(|obs| obs.frame == Some(Frame::Region) || root == Some(object_id))
            .and_then(numeric_vector::<3>),
        acceleration: observation(sample, "motion.acceleration")
            .filter(|obs| obs.frame == Some(Frame::Region) || root == Some(object_id))
            .and_then(numeric_vector::<3>),
        probes: probe_values(sample, snapshot.region_handle),
        configured_rays: observation(sample, "spatial.configured_probes")
            .and_then(|observation| observation.value.as_ref())
            .map(|value| configured_ray_values(value, snapshot.region_handle))
            .unwrap_or_default(),

        parent: parent.and_then(|value| value.value.as_ref()?.as_str().map(str::to_owned)),
    })
}

fn prepare_points(window: Window, prepared: Prepared, stream: Stream) -> std::io::Result<LoadedTrack> {
    if window.truncated {
        return Err(std::io::Error::other("replay window exceeds sample budget"));
    }
    let points = window
        .samples
        .iter()
        .map(|sample| Point {
            time: sample.timing.elapsed_us,
            ghost: ghost(sample, stream, &prepared.track.object_id),
        })
        .collect();
    Ok(LoadedTrack {
        recording_id: prepared.recording_id,
        track: prepared.track,
        anchor_us: prepared.anchor_us,
        points,
        archived: false,
        archive_images: Vec::new(),
        controls: prepared.controls,
    })
}

#[derive(Clone, Copy)]
struct ArchivePlacement {
    region: u64,
    origin: Vec3,
    start_offset: i64,
    duration: u64,
    max_gap: u64,
    stream: Stream,
}
fn archive_track(page: &Value, selector: ArchiveSelector, placement: ArchivePlacement) -> Result<LoadedTrack, ToolError> {
    let ArchivePlacement {
        region,
        origin,
        start_offset,
        duration,
        max_gap,
        stream,
    } = placement;
    let header = &page["manifest"];
    let first = header["start_us"].as_u64().ok_or_else(|| invalid("archive start unavailable"))?;
    let last = header["end_us"].as_u64().ok_or_else(|| invalid("archive end unavailable"))?;
    let context = &header["context"];
    let anchor = match (selector.anchor_us, selector.marker_sequence) {
        (Some(anchor), None) => anchor,
        (None, Some(marker)) => context["markers"]
            .as_array()
            .and_then(|markers| markers.iter().find(|value| value["sequence"] == marker))
            .and_then(|value| value["elapsed_us"].as_u64())
            .ok_or_else(|| err(ErrorCode::NotFound, "archive marker not found"))?,
        (None, None) => first,
        _ => return Err(invalid("choose an archive elapsed anchor or marker")),
    };
    let start = anchor
        .checked_add_signed(start_offset)
        .ok_or_else(|| invalid("archive replay starts before recording"))?;
    let end = start
        .checked_add(duration)
        .ok_or_else(|| invalid("archive replay range overflow"))?;
    if start < first || end > last || !(first..=last).contains(&anchor) {
        return Err(invalid("archive replay must stay inside its validated page"));
    }
    let [pos, rot] = stream.pose_fields();
    let fields: Vec<String> = serde_json::from_value(context["fields"].clone()).map_err(|_| invalid("archive fields unavailable"))?;
    if !stream.has_pose(&fields) {
        return Err(invalid("archive lacks required pose stream"));
    }
    let rows = page["samples"].as_array().ok_or_else(|| invalid("archive samples unavailable"))?;
    let mut points = Vec::new();
    for row in rows {
        let time = row["elapsed_us"]
            .as_u64()
            .ok_or_else(|| invalid("archive sample time unavailable"))?;
        let observation = |path: &str| {
            serde_json::from_value::<Observation>(row["fields"][path].clone())
                .ok()
                .filter(|obs| obs.availability == Availability::Available)
        };
        let event = serde_json::from_value::<recording::SourceEvent>(row["source_event"].clone()).ok();
        let region_pose = |obs: &Observation| obs.frame == Some(Frame::Region) && stream.accepts(event.as_ref(), obs);
        let pose = (|| {
            let raw = || Some((observation(pos).filter(region_pose)?, observation(rot).filter(region_pose)?));
            let composed = || {
                let [pos, rot] = stream.composed_received_fields()?;
                let valid = |obs: &Observation| stream.accepts_composed(event.as_ref(), obs);
                Some((observation(pos).filter(valid)?, observation(rot).filter(valid)?))
            };
            let (position, rotation) = raw().or_else(composed)?;
            let rotation = numeric_vector::<4>(&rotation).map(Quat::from_array).filter(|q| q.is_normalized())?;
            let scale = observation(stream.scale_field())
                .filter(|obs| stream != Stream::Rendered || stream.accepts(event.as_ref(), obs))
                .and_then(|obs| numeric_vector::<3>(&obs))
                .filter(|v| v.iter().all(|v| *v > 0.0 && *v <= 64.0));
            Some(Ghost {
                region_handle: region,
                position: numeric_vector::<3>(&position).filter(|point| point.iter().all(|value| value.abs() <= 4096.0))?,
                rotation: rotation.to_array(),
                scale: scale.unwrap_or([0.25; 3]),
                bounds_known: scale.is_some(),
                source: if stream == Stream::Received && position.source != Some(Source::Calculated) {
                    Source::Received
                } else {
                    position.source?
                },
                elapsed_us: time,
                parent_known: false,
                velocity: observation("motion.velocity")
                    .filter(|obs| obs.frame == Some(Frame::Region))
                    .and_then(|obs| numeric_vector::<3>(&obs)),
                acceleration: observation("motion.acceleration")
                    .filter(|obs| obs.frame == Some(Frame::Region))
                    .and_then(|obs| numeric_vector::<3>(&obs)),
                probes: Vec::new(),
                configured_rays: Vec::new(),
                parent: None,
            })
        })();
        points.push(Point { time, ghost: pose });
    }
    let base = points
        .iter()
        .rev()
        .find(|point| point.time <= anchor && anchor - point.time <= max_gap)
        .and_then(|point| point.ghost.as_ref())
        .ok_or_else(|| err(ErrorCode::NotReady, "archive anchor has no observed pose"))?;
    let offset = origin - Vec3::from_array(base.position);
    for point in &mut points {
        if let Some(ghost) = &mut point.ghost {
            ghost.position = (Vec3::from_array(ghost.position) + offset).to_array();
        }
    }
    let images = context["camera"]["frames"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let sequence = row["sequence"].as_u64()?;
                    Some(CameraFrame {
                        sequence,
                        view_index: row["view_index"].as_u64().and_then(|index| u8::try_from(index).ok()).unwrap_or(1),
                        scheduled_us: row["scheduled_us"].as_u64()?,
                        requested_us: row["requested_us"].as_u64()?,
                        readback_us: row["readback_us"].as_u64(),
                        completed_us: row["completed_us"].as_u64(),
                        pose: None,
                        held_from_us: row["held_from_us"].as_u64(),
                        size: serde_json::from_value(row["size"].clone()).ok(),
                        jpeg_base64: row["jpeg_base64"].as_str().map(str::to_owned),
                        diagnostic_images: Vec::new(),
                        dropped_reason: row["dropped_reason"].as_str().map(str::to_owned),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let track = TrackConfig {
        track_id: "archive".into(),
        object_id: String::new(),
        fields,
        faces: Vec::new(),
        probes: Vec::new(),
        cadence: serde_json::from_value(context["cadence"].clone()).map_err(|_| invalid("archive cadence unavailable"))?,
    };
    Ok(LoadedTrack {
        recording_id: selector.archive_id,
        track,
        anchor_us: anchor,
        points,
        archived: true,
        archive_images: images,
        controls: Vec::new(),
    })
}

impl LoadedTrack {
    fn observed_control(&self, time: u64, gap: u64) -> Option<&ControlEvent> {
        let index = self.controls.partition_point(|event| event.elapsed_us <= time).checked_sub(1)?;
        let event = self.controls.get(index)?;
        (time - event.elapsed_us <= gap).then_some(event)
    }

    fn archive_frame(&self, time: u64, gap: u64, view: u8, require_image: bool) -> Option<&CameraFrame> {
        self.archive_images
            .iter()
            .filter(|frame| {
                frame.view_index == view && (!require_image || frame.jpeg_base64.is_some()) && frame.requested_us.abs_diff(time) <= gap
            })
            .min_by_key(|frame| frame.requested_us.abs_diff(time))
    }
    fn select(&self, time: u64, gap: u64) -> Option<&Ghost> {
        let index = self.points.partition_point(|point| point.time <= time).checked_sub(1)?;
        let point = self.points.get(index)?;
        (time - point.time <= gap).then_some(point.ghost.as_ref()).flatten()
    }
    fn trail(&self, time: u64, gap: u64, selected: &Ghost) -> Vec<[f32; 3]> {
        if !selected.parent_known {
            return Vec::new();
        }
        let end = self.points.partition_point(|point| point.time <= time);
        let mut previous = selected.elapsed_us;
        let mut points = Vec::new();
        for point in self.points[..end].iter().rev().take(64) {
            let Some(ghost) = &point.ghost else {
                break;
            };
            if previous.saturating_sub(ghost.elapsed_us) > gap
                || ghost.region_handle != selected.region_handle
                || !ghost.parent_known
                || ghost.parent != selected.parent
            {
                break;
            }
            points.push(ghost.position);
            previous = ghost.elapsed_us;
        }
        points.reverse();
        points
    }
}

impl Replay {
    pub(super) fn active(&self) -> bool {
        self.playing || self.load.is_some()
    }
    pub(super) fn references(&self, id: &str) -> bool {
        self.tracks.iter().any(|t| t.recording_id == id)
            || self
                .load
                .as_ref()
                .is_some_and(|load| load.auth.iter().any(|(recording, _)| recording == id))
    }
    fn offset(&self) -> u64 {
        self.cursor.clamp(0.0, self.duration_us as f64) as u64
    }
    fn time(&self, track: &LoadedTrack) -> Option<u64> {
        track
            .anchor_us
            .checked_add_signed(self.start_offset_us.checked_add(self.offset() as i64)?)
    }
    pub(crate) fn display(&self) -> Option<Display> {
        if self.load.is_some() || self.error.is_some() {
            return None;
        }
        let tracks = self
            .tracks
            .iter()
            .enumerate()
            .map(|(index, track)| {
                let time = self.time(track);
                let ghost = time.and_then(|time| track.select(time, self.max_gap_us)).cloned();
                let path = ghost
                    .as_ref()
                    .zip(time)
                    .map_or_else(Vec::new, |(ghost, time)| track.trail(time, self.max_gap_us, ghost));
                DisplayTrack {
                    archived: track.archived,
                    ghost,
                    path,
                    images: [1, 2].map(|view| self.images.get(&(index, view)).cloned()),
                    control: time.and_then(|time| track.observed_control(time, self.max_gap_us)).cloned(),
                }
            })
            .collect();
        Some(Display {
            offset_us: self.offset(),
            duration_us: self.duration_us,
            playing: self.playing,
            tracks,
        })
    }
    fn status(&self) -> Value {
        let tracks=self.tracks.iter().map(|track|{
            let time=self.time(track);
            let ghost=time.and_then(|time|track.select(time,self.max_gap_us));
            let control=time.and_then(|time|track.observed_control(time,self.max_gap_us));
            json!({"recording_id":track.recording_id,"track_id":track.track.track_id,"archive_anchored":track.archived,"ghost":ghost,"samples":track.points.len(),"available":ghost.is_some(),"last_observed_local_control":control})
        }).collect::<Vec<_>>();
        json!({"phase":if self.load.is_some(){"loading"}else if self.error.is_some(){"failed"}else if self.playing{"playing"}else{"paused"},"error":self.error,
            "cursor_us":self.offset(),"duration_us":self.duration_us,"start_offset_us":self.start_offset_us,"speed":self.speed,"loop":self.looping,"stream":self.stream,"tracks":tracks,"method":"hold_observed_pose_without_interpolation"})
    }
    fn step(&mut self, reverse: bool) {
        let cursor = self.offset() as i64;
        let candidates = self
            .tracks
            .iter()
            .flat_map(|track| {
                track
                    .points
                    .iter()
                    .filter_map(move |point| i64::try_from(point.time).ok()?.checked_sub(i64::try_from(track.anchor_us).ok()?))
            })
            .filter_map(|time| time.checked_sub(self.start_offset_us))
            .filter(|offset| (0..=self.duration_us as i64).contains(offset));
        let next = if reverse {
            candidates.filter(|point| *point < cursor).max()
        } else {
            candidates.filter(|point| *point > cursor).min()
        };
        if let Some(next) = next {
            self.cursor = next as f64;
        }
        self.playing = false;
    }
    fn update(&mut self, now: Instant) {
        let dt = now.saturating_duration_since(self.last).as_secs_f64();
        self.last = now;
        if self.playing {
            self.cursor += dt * 1_000_000.0 * f64::from(self.speed);
            if self.looping {
                self.cursor = self.cursor.rem_euclid(self.duration_us as f64);
            } else if self.cursor < 0.0 || self.cursor > self.duration_us as f64 {
                self.cursor = self.cursor.clamp(0.0, self.duration_us as f64);
                self.playing = false;
            }
        }
    }
    pub(super) fn update_images(
        &mut self,
        runs: &BTreeMap<String, Run>,
        objects: &mut Objects,
        world: &World,
        allowed: bool,
        now: Instant,
    ) {
        if !allowed || self.error.is_some() || self.load.is_some() {
            self.images.clear();
            self.image_job = None;
            return;
        }
        let mut desired = Vec::new();
        for (index, track) in self.tracks.iter().enumerate() {
            let Some(time) = self.time(track) else { continue };
            for view_index in 1..=2 {
                let frame = if track.archived {
                    track.archive_frame(time, self.max_gap_us, view_index, true)
                } else {
                    let Some(run) = runs.get(&track.recording_id) else { continue };
                    let Some(config) = run.timeline.config.camera.as_ref() else {
                        continue;
                    };
                    let Some(view) = config.view_at(view_index) else { continue };
                    if super::camera_track::target_access(objects, world, view, now).is_err() {
                        continue;
                    }
                    run.camera
                        .nearest_image(time, self.max_gap_us, run.writer.status().camera_frames_written, view_index)
                };
                if let Some(frame) = frame {
                    desired.push(((index, view_index), track.recording_id.as_str(), frame));
                }
            }
        }
        self.images.retain(|index, image| {
            desired
                .iter()
                .any(|(i, id, frame)| i == index && *id == image.recording_id && frame.sequence == image.sequence)
        });
        if let Some(job) = self.image_job.take() {
            match job.receiver.try_recv() {
                Ok(Some(pixels))
                    if desired
                        .iter()
                        .any(|(i, id, frame)| *i == job.index && *id == job.recording_id && frame.sequence == job.sequence) =>
                {
                    self.images.insert(
                        job.index,
                        DisplayImage {
                            recording_id: job.recording_id,
                            sequence: job.sequence,
                            requested_us: job.requested_us,
                            pixels: Arc::new(pixels),
                        },
                    );
                }
                Err(mpsc::TryRecvError::Empty) => {
                    self.image_job = Some(job);
                    return;
                }
                _ => {}
            }
        }
        let Some((index, recording_id, frame)) = desired.into_iter().find(|(index, _, _)| !self.images.contains_key(index)) else {
            return;
        };
        let Some(encoded) = frame.jpeg_base64.clone() else {
            return;
        };
        let Some([width, height]) = frame.size else {
            return;
        };
        let (sender, receiver) = mpsc::sync_channel(1);
        if std::thread::Builder::new()
            .name("cypher-replay-image".into())
            .spawn(move || {
                let decoded = base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .ok()
                    .and_then(|bytes| image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).ok())
                    .and_then(|image| {
                        if image.width() != width || image.height() != height {
                            return None;
                        }
                        Some(egui::ColorImage::from_rgba_unmultiplied(
                            [width as usize, height as usize],
                            image.to_rgba8().as_raw(),
                        ))
                    });
                let _ = sender.send(decoded);
            })
            .is_ok()
        {
            self.image_job = Some(ImageJob {
                index,
                recording_id: recording_id.into(),
                sequence: frame.sequence,
                requested_us: frame.requested_us,
                receiver,
            });
        }
    }

    pub(super) fn poll(&mut self, objects: &mut Objects, world: &World, allow_read: bool, now: Instant) {
        if !allow_read || world.rlva.has("showloc") {
            self.error = Some("replay_permission_revoked");
            self.load = None;
            self.tracks.clear();
            self.playing = false;
            return;
        }
        if let Some(load) = self.load.take() {
            if now >= load.deadline {
                self.error = Some("replay_load_timeout");
                return;
            }
            match load.receiver.try_recv() {
                Ok(Ok(tracks)) => {
                    if load
                        .auth
                        .iter()
                        .all(|(_, track)| super::query::authorize(objects, world, track, now).is_ok())
                    {
                        self.tracks = tracks;
                        self.last = now;
                    } else {
                        self.error = Some("replay_permission_revoked");
                    }
                }
                Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => self.error = Some("replay_window_unavailable"),
                Err(mpsc::TryRecvError::Empty) => self.load = Some(load),
            }
        }
        let scene = super::super::objects::Scene {
            world: Some(world),
            props: &[],
        };
        if self.tracks.iter().filter(|track| !track.archived).any(|track| {
            Uuid::parse_str(&track.track.object_id)
                .ok()
                .is_none_or(|id| objects.build_prim(&scene, world, id).is_err())
                || !Building::recording_probe_targets_authorized(objects, world, &track.track)
        }) {
            self.error = Some("replay_target_no_longer_authorized");
            self.tracks.clear();
            self.playing = false;
        }
        self.update(now);
    }
}

impl Recordings {
    pub(crate) fn replay_call(
        &mut self,
        args: &Value,
        objects: &mut Objects,
        cx: &Ctx,
        now: Instant,
        camera_allowed: bool,
    ) -> Result<Value, ToolError> {
        let mut args = args.as_object().cloned().ok_or_else(|| invalid("expected replay arguments"))?;
        let session_id = args
            .remove("viewer_session")
            .and_then(|v| v.as_str().map(str::to_owned))
            .ok_or_else(|| invalid("viewer_session required"))?;
        session(cx, &session_id)?;
        let action: Action = decode(&Value::Object(args))?;
        if self.replay.is_none() && matches!(action, Action::Status) {
            return Ok(json!({"phase":"closed"}));
        }
        match action {
            Action::OpenArchive {
                archives,
                local_origin,
                start_offset_us,
                duration_us,
                max_gap_us,
                stream,
            } => {
                if archives.is_empty()
                    || archives.len() > MAX_GHOSTS
                    || !(1..=MAX_DURATION_US).contains(&duration_us)
                    || !(50_000..=5_000_000).contains(&max_gap_us)
                {
                    return Err(invalid("invalid archive replay range or count"));
                }
                if self.replay.as_ref().is_some_and(Replay::active) {
                    return Err(err(ErrorCode::Busy, "close the current replay first"));
                }
                let world = cx
                    .objects
                    .world
                    .ok_or_else(|| err(ErrorCode::NotReady, "viewer world unavailable"))?;
                let origin = Vec3::from_array(local_origin);
                if !origin.is_finite() || origin.distance(world.agent.position) > 64.0 || world.rlva.has("showloc") {
                    return Err(err(ErrorCode::NotAllowed, "archive local anchor outside permitted reach"));
                }
                let region = world.main_region.ok_or_else(|| err(ErrorCode::NotReady, "region unavailable"))?;
                let mut tracks = Vec::new();
                for selector in archives {
                    let page = self
                        .archives
                        .get(&selector.archive_id)
                        .ok_or_else(|| err(ErrorCode::NotFound, "archive not open"))?;
                    tracks.push(archive_track(
                        page,
                        selector,
                        ArchivePlacement {
                            region,
                            origin,
                            start_offset: start_offset_us,
                            duration: duration_us,
                            max_gap: max_gap_us,
                            stream,
                        },
                    )?);
                }
                self.replay = Some(Replay {
                    load: None,
                    tracks,
                    images: BTreeMap::new(),
                    image_job: None,
                    start_offset_us,
                    duration_us,
                    max_gap_us,
                    cursor: 0.0,
                    stream,
                    playing: false,
                    speed: 1.0,
                    looping: false,
                    last: now,
                    error: None,
                });
            }
            Action::Open {
                tracks,
                start_offset_us,
                duration_us,
                max_gap_us,
                stream,
            } => {
                if tracks.is_empty()
                    || tracks.len() > MAX_GHOSTS
                    || !(1..=MAX_DURATION_US).contains(&duration_us)
                    || !(50_000..=5_000_000).contains(&max_gap_us)
                {
                    return Err(invalid("invalid replay duration, track count or gap"));
                }
                if self.replay.as_ref().is_some_and(Replay::active) {
                    return Err(err(ErrorCode::Busy, "close the current replay first"));
                }
                let world = cx
                    .objects
                    .world
                    .ok_or_else(|| err(ErrorCode::NotReady, "viewer world unavailable"))?;
                let mut prepared = Vec::new();
                for selector in tracks {
                    let run = self
                        .runs
                        .get(&selector.recording_id)
                        .ok_or_else(|| err(ErrorCode::NotFound, "recording not found"))?;
                    let storage = run.writer.status();
                    if !storage.finalized || run.deletion.is_some() {
                        return Err(err(ErrorCode::NotReady, "replay requires finalized recordings"));
                    }
                    let anchor = match (selector.anchor_us, selector.marker_sequence) {
                        (Some(anchor), None) => anchor,
                        (None, Some(marker)) => run
                            .markers
                            .iter()
                            .find_map(|m| m.anchor(marker, storage.markers_written))
                            .ok_or_else(|| err(ErrorCode::NotFound, "committed replay marker not found"))?,
                        (None, None) => 0,
                        _ => return Err(invalid("choose elapsed anchor or marker")),
                    };
                    let start = anchor
                        .checked_add_signed(start_offset_us)
                        .ok_or_else(|| invalid("replay starts before recording"))?;
                    let end = start.checked_add(duration_us).ok_or_else(|| invalid("replay range overflow"))?;
                    if end > recording::MAX_DURATION_MS * 1000 {
                        return Err(invalid("replay exceeds recording duration limit"));
                    }
                    let mut track = run
                        .timeline
                        .track(&selector.track_id)
                        .cloned()
                        .ok_or_else(|| err(ErrorCode::NotFound, "replay track not found"))?;
                    let required = stream.pose_fields();
                    if !stream.has_pose(&track.fields) {
                        return Err(invalid("required replay pose stream was not recorded"));
                    }
                    track.fields.retain(|field| {
                        required.contains(&field.as_str())
                            || stream.composed_received_fields().is_some_and(|pair| pair.contains(&field.as_str()))
                            || field == stream.scale_field()
                            || matches!(
                                field.as_str(),
                                "transform.scale"
                                    | "object.parent_id"
                                    | "object.root_id"
                                    | "motion.velocity"
                                    | "motion.acceleration"
                                    | "spatial.terrain_probes"
                                    | "spatial.configured_probes"
                            )
                    });
                    track.object_id = Uuid::parse_str(&track.object_id)
                        .map_err(|_| invalid("invalid recorded target"))?
                        .to_string();
                    super::query::authorize(objects, world, &track, now)?;
                    prepared.push(Prepared {
                        recording_id: selector.recording_id,
                        track,
                        anchor_us: anchor,
                        range: (start.saturating_sub(max_gap_us), end),
                        controls: run
                            .controls
                            .committed_window(start.saturating_sub(max_gap_us), end, storage.control_events_written),
                    });
                }
                let root = self
                    .root
                    .clone()
                    .ok_or_else(|| err(ErrorCode::Internal, "recording root unavailable"))?;
                let auth = prepared
                    .iter()
                    .map(|side| (side.recording_id.clone(), side.track.clone()))
                    .collect();
                let (sender, receiver) = mpsc::sync_channel(1);
                std::thread::Builder::new()
                    .name("cypher-local-replay".into())
                    .spawn(move || {
                        let result = prepared
                            .into_iter()
                            .map(|side| {
                                let window = recording_store::read_track_interval(
                                    &root,
                                    &side.recording_id,
                                    &side.track.track_id,
                                    side.range.0,
                                    side.range.1,
                                    MAX_SAMPLES,
                                )?;
                                prepare_points(window, side, stream)
                            })
                            .collect();
                        let _ = sender.send(result);
                    })
                    .map_err(|_| err(ErrorCode::Internal, "cannot start replay worker"))?;
                self.replay = Some(Replay {
                    load: Some(Load {
                        receiver,
                        auth,
                        deadline: now + Duration::from_secs(25),
                    }),
                    tracks: Vec::new(),
                    images: BTreeMap::new(),
                    image_job: None,
                    start_offset_us,
                    duration_us,
                    max_gap_us,
                    cursor: 0.0,
                    stream,
                    playing: false,
                    speed: 1.0,
                    looping: false,
                    last: now,
                    error: None,
                });
            }
            Action::Close => {
                self.replay = None;
                return Ok(json!({"phase":"closed"}));
            }
            action => {
                let replay = self.replay.as_mut().ok_or_else(|| err(ErrorCode::NotReady, "no replay open"))?;
                replay.update(now);
                if !matches!(action, Action::Status) && (replay.load.is_some() || replay.error.is_some()) {
                    return Err(err(ErrorCode::NotReady, "replay not ready"));
                }
                match action {
                    Action::Status => {}
                    Action::Play => replay.playing = true,
                    Action::Pause => replay.playing = false,
                    Action::Seek { offset_us } => {
                        if offset_us > replay.duration_us {
                            return Err(invalid("seek outside replay"));
                        }
                        replay.cursor = offset_us as f64;
                        replay.playing = false;
                    }
                    Action::Step { reverse } => replay.step(reverse),
                    Action::Speed { multiplier } => {
                        if !multiplier.is_finite() || multiplier == 0.0 || multiplier.abs() > 4.0 {
                            return Err(invalid("speed must be nonzero between -4 and 4"));
                        }
                        replay.speed = multiplier;
                    }
                    Action::Loop { enabled } => replay.looping = enabled,
                    _ => return Err(invalid("invalid replay action")),
                }
            }
        }
        let Some(replay) = &self.replay else {
            return Ok(json!({"phase":"closed"}));
        };
        let mut result = replay.status();
        if camera_allowed && let Some(world) = cx.objects.world {
            let mut refs = Vec::new();
            for track in &replay.tracks {
                let Some(time) = replay.time(track) else { continue };
                for view_index in 1..=2 {
                    if track.archived {
                        if let Some(frame) = track.archive_frame(time, replay.max_gap_us, view_index, false) {
                            refs.push(json!({"archive_id":track.recording_id,"frame":{"sequence":frame.sequence,"view_index":view_index,"requested_us":frame.requested_us,"readback_us":frame.readback_us,"completed_us":frame.completed_us,"held_from_us":frame.held_from_us,"size":frame.size,"has_image":frame.jpeg_base64.is_some(),"dropped_reason":frame.dropped_reason}}));
                        }
                    } else {
                        let Some(run) = self.runs.get(&track.recording_id) else { continue };
                        let Some(config) = run.timeline.config.camera.as_ref() else {
                            continue;
                        };
                        let Some(view) = config.view_at(view_index) else { continue };
                        if super::camera_track::target_access(objects, world, view, now).is_err() {
                            continue;
                        }
                        if let Some(frame) =
                            run.camera
                                .nearest_ref(time, replay.max_gap_us, run.writer.status().camera_frames_written, view_index)
                        {
                            refs.push(json!({"recording_id":track.recording_id,"frame":frame}));
                        }
                    }
                }
            }
            result["camera_frame_refs"] = json!(refs);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(time: u64, region: u64, parent: &str) -> Point {
        Point {
            time,
            ghost: Some(Ghost {
                region_handle: region,
                position: [time as f32, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0; 3],
                bounds_known: true,
                source: Source::Received,
                elapsed_us: time,
                parent_known: true,
                velocity: None,
                acceleration: None,
                probes: Vec::new(),
                configured_rays: Vec::new(),
                parent: Some(parent.into()),
            }),
        }
    }

    #[test]
    fn configured_replay_rays_preserve_origins_and_only_available_hits() {
        let region = (1000_u64 << 32) | 2000;
        let data = json!({"probes":[{"rays":[
            {"origin_global_m":[1001.0,2002.0,10.0],"direction_global":[0.0,0.0,-1.0],"range_m":6.0,
             "surfaces":[{"source":"viewer_triangle_geometry","availability":"available","status":"hit",
                 "position_global_m":[1001.0,2002.0,7.0],"normal_global":[0.0,0.0,1.0],"distance_m":3.0},
                 {"source":"received_terrain_bilinear","availability":"unknown","reason":"terrain_unloaded"}]}
        ]}]});
        let rays = configured_ray_values(&data, region);
        assert_eq!(rays.len(), 1);
        assert_eq!(rays[0].origin, [1.0, 2.0, 10.0]);
        assert_eq!(rays[0].end, [1.0, 2.0, 4.0]);
        assert_eq!(rays[0].hits.len(), 1);
        assert_eq!(rays[0].hits[0].source, "viewer_triangle_geometry");
        assert_eq!(rays[0].hits[0].position, [1.0, 2.0, 7.0]);
        assert_eq!(rays[0].hits[0].distance, 3.0);
    }

    #[test]
    fn anonymous_archive_replay_anchors_poses_locally_without_live_identity() {
        use folderstorm_mcp_bridge::object_properties::Freshness;
        let pose = |x: f32| {
            json!({
                "transform.region_position": Observation::available(json!([x,20.0,30.0]),Source::Received,Freshness::Cached,Some(Frame::Region)),
                "transform.region_rotation": Observation::available(json!([0.0,0.0,0.0,1.0]),Source::Received,Freshness::Cached,Some(Frame::Region)),
            })
        };
        let mut page = json!({"manifest":{"start_us":0,"end_us":1_000_000,"context":{"fields":["transform.region_position","transform.region_rotation"],"cadence":{"mode":"hz","hz":2},"markers":[{"sequence":1,"elapsed_us":0}]}},"samples":[{"elapsed_us":0,"fields":pose(10.0)},{"elapsed_us":500_000,"fields":pose(12.0)},{"elapsed_us":1_000_000,"fields":{}}]});
        page["manifest"]["context"]["camera"]["frames"] = json!([
            {"sequence":1,"scheduled_us":0,"requested_us":10_000,"jpeg_base64":"first","size":[128,128]},
            {"sequence":2,"view_index":2,"scheduled_us":100_000,"requested_us":110_000,"held_from_us":50_000,"jpeg_base64":"second","size":[128,128]},
            {"sequence":3,"view_index":1,"scheduled_us":200_000,"requested_us":210_000,"dropped_reason":"test_gap"}
        ]);
        let selector = ArchiveSelector {
            archive_id: "arc-fixture".into(),
            anchor_us: None,
            marker_sequence: Some(1),
        };
        let track = archive_track(
            &page,
            selector,
            ArchivePlacement {
                region: 99,
                origin: Vec3::new(100.0, 100.0, 40.0),
                start_offset: 0,
                duration: 1_000_000,
                max_gap: 200_000,
                stream: Stream::Stored,
            },
        )
        .expect("anonymous archive replay");
        assert!(track.archived && track.track.object_id.is_empty());
        assert_eq!(track.archive_frame(110_000, 150_000, 1, true).unwrap().sequence, 1);
        assert_eq!(track.archive_frame(110_000, 150_000, 2, true).unwrap().sequence, 2);
        assert_eq!(track.archive_frame(110_000, 150_000, 2, true).unwrap().held_from_us, Some(50_000));
        assert_eq!(track.archive_frame(210_000, 150_000, 1, false).unwrap().sequence, 3);
        assert!(track.archive_frame(210_000, 150_000, 1, true).is_none());
        assert_eq!(track.select(0, 200_000).expect("local anchor").position, [100.0, 100.0, 40.0]);
        let ghost = track.select(500_000, 200_000).expect("local displacement");
        assert_eq!(ghost.position, [102.0, 100.0, 40.0]);
        assert_eq!(ghost.region_handle, 99);
        assert!(!ghost.parent_known);
        assert!(track.trail(500_000, 200_000, ghost).is_empty());
        assert!(track.select(1_000_000, 200_000).is_none());
    }

    #[test]
    fn received_child_replay_uses_recorded_parent_basis_and_preserves_unknown_gaps() {
        use crate::mcp_bridge::ReceivedMotion;
        use folderstorm_mcp_bridge::object_properties::{Freshness, Snapshot};
        let [pos, rot] = Stream::Received.composed_received_fields().expect("composed fields");
        let mut snapshot = Snapshot {
            schema_version: 1,
            object_id: "child".into(),
            region_handle: 99,
            sampled_at_unix_ms: 0,
            revision: "fixture".into(),
            fields: BTreeMap::from([
                (
                    "motion.reported_position".into(),
                    Observation::available(json!([0.0, 0.0, 0.0]), Source::ViewerState, Freshness::Cached, Some(Frame::Parent)),
                ),
                (
                    "motion.reported_rotation".into(),
                    Observation::available(
                        json!([0.0, 0.0, 0.0, 1.0]),
                        Source::ViewerState,
                        Freshness::Cached,
                        Some(Frame::Parent),
                    ),
                ),
                (pos.into(), Observation::unavailable(Availability::Unknown)),
                (rot.into(), Observation::unavailable(Availability::Unknown)),
            ]),
            faces: BTreeMap::new(),
            extra: BTreeMap::new(),
        };
        let raw = ReceivedMotion {
            position: Vec3::X * 2.0,
            rotation: Quat::IDENTITY,
            velocity: Vec3::ZERO,
            acceleration: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
        };
        let parent_rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        raw.apply_to_snapshot(&mut snapshot, Vec3::ZERO, Some((Vec3::new(10.0, 20.0, 30.0), parent_rotation)));
        let sample = |snapshot: Snapshot| ReconstructedSample {
            timing: recording::Due {
                track_id: "child".into(),
                configuration_revision: 1,
                sequence: 1,
                elapsed_us: 100,
                scheduled_us: 100,
                missed_intervals: 0,
                source_event: Some(recording::SourceEvent::ReceivedUpdate {
                    received_offset_us: 95,
                    applied_us: 100,
                    report_serial: 1,
                    full: true,
                    packet_sequence: Some(7),
                }),
            },
            snapshot: Some(snapshot),
            unavailable: None,
        };
        let captured = sample(snapshot.clone());
        let ghost = ghost(&captured, Stream::Received, "child").expect("composed child pose");
        assert_eq!(ghost.source, Source::Calculated);
        assert!(Vec3::from_array(ghost.position).abs_diff_eq(Vec3::new(10.0, 22.0, 30.0), 0.0001));
        assert!(Quat::from_array(ghost.rotation).dot(parent_rotation).abs() > 0.9999);
        assert_eq!(snapshot.fields["motion.reported_position"].value, Some(json!([2.0, 0.0, 0.0])));
        raw.apply_to_snapshot(&mut snapshot, Vec3::ZERO, None);
        assert!(super::ghost(&sample(snapshot.clone()), Stream::Received, "child").is_none());
        snapshot.fields.get_mut(pos).expect("field").availability = Availability::PermissionDenied;
        raw.apply_to_snapshot(&mut snapshot, Vec3::ZERO, Some((Vec3::ZERO, Quat::IDENTITY)));
        assert_eq!(snapshot.fields[pos].availability, Availability::PermissionDenied);
    }

    #[test]
    fn native_replay_preserves_stream_provenance_and_missing_frames() {
        use folderstorm_mcp_bridge::object_properties::Freshness;
        let fixture = |stream: Stream, source: Source, event: Value| {
            let [pos, rot] = stream.pose_fields();
            let pose = |x: f32, frame: Frame| {
                let mut fields = serde_json::Map::new();
                fields.insert(
                    pos.into(),
                    json!(Observation::available(
                        json!([x, 20.0, 30.0]),
                        source,
                        Freshness::Cached,
                        Some(frame)
                    )),
                );
                fields.insert(
                    rot.into(),
                    json!(Observation::available(
                        json!([0.0, 0.0, 0.0, 1.0]),
                        source,
                        Freshness::Cached,
                        Some(frame)
                    )),
                );
                fields.insert(
                    stream.scale_field().into(),
                    json!(Observation::available(
                        json!([2.0, 3.0, 4.0]),
                        source,
                        Freshness::Cached,
                        Some(Frame::PrimLocal)
                    )),
                );
                fields
            };
            let page = json!({
                "manifest":{"start_us":0,"end_us":400_000,"context":{
                    "fields":[pos,rot,stream.scale_field()],"cadence":{"mode":"hz","hz":10}}},
                "samples":[
                    {"elapsed_us":0,"fields":pose(10.0, Frame::Region),"source_event":event},
                    {"elapsed_us":100_000,"fields":pose(12.0, Frame::Region),"source_event":event},
                    {"elapsed_us":200_000,"fields":pose(13.0, Frame::Region)},
                    {"elapsed_us":300_000,"fields":pose(15.0, Frame::Parent),"source_event":event},
                    {"elapsed_us":400_000,"fields":{}}
                ]
            });
            archive_track(
                &page,
                ArchiveSelector {
                    archive_id: "arc-native".into(),
                    anchor_us: Some(0),
                    marker_sequence: None,
                },
                ArchivePlacement {
                    region: 99,
                    origin: Vec3::new(100.0, 100.0, 40.0),
                    start_offset: 0,
                    duration: 400_000,
                    max_gap: 100_000,
                    stream,
                },
            )
            .expect("native archive")
        };
        let received = fixture(
            Stream::Received,
            Source::ViewerState,
            json!({
                "kind":"received_update","received_offset_us":0,"applied_us":0,"report_serial":1,"full":true
            }),
        );
        let rendered = fixture(
            Stream::Rendered,
            Source::Rendered,
            json!({
                "kind":"rendered_frame","frame_index":1,"submitted_us":0,"acknowledged_us":1,
                "received_us":2,"presented":true,"unshown":false,"window_refused":false
            }),
        );
        for (track, source) in [(received, Source::Received), (rendered, Source::Rendered)] {
            let ghost = track.select(100_000, 100_000).expect("native pose");
            assert_eq!(ghost.source, source);
            assert_eq!(ghost.position, [102.0, 100.0, 40.0]);
            assert_eq!(ghost.scale, [2.0, 3.0, 4.0]);
            assert!(track.select(200_000, 100_000).is_none());
            assert!(track.select(300_000, 100_000).is_none());
        }
        let obs = Observation::available(json!([1.0, 2.0, 3.0]), Source::Rendered, Freshness::Cached, Some(Frame::Region));
        let unshown = recording::SourceEvent::RenderedFrame {
            frame_index: 2,
            submitted_us: 0,
            acknowledged_us: 1,
            received_us: 2,
            presented: false,
            unshown: true,
            window_refused: false,
        };
        assert!(!Stream::Rendered.accepts(Some(&unshown), &obs));
        assert!(!Stream::Rendered.accepts(None, &obs));
    }

    #[test]
    fn historical_trails_stop_at_missing_samples_relinks_regions_and_gaps() {
        let track = LoadedTrack {
            recording_id: "test".into(),
            anchor_us: 0,
            archived: false,
            archive_images: Vec::new(),
            controls: vec![
                ControlEvent {
                    sequence: 1,
                    elapsed_us: 100,
                    state: recording::ControlState {
                        requested_flags: 1,
                        prepared_flags: 1,
                        ..Default::default()
                    },
                },
                ControlEvent {
                    sequence: 2,
                    elapsed_us: 400,
                    state: recording::ControlState::default(),
                },
            ],
            track: TrackConfig {
                track_id: "child".into(),
                object_id: "test".into(),
                fields: Vec::new(),
                faces: Vec::new(),
                probes: Vec::new(),
                cadence: recording::Cadence::Hz { hz: 10 },
            },
            points: vec![
                point(100, 1, "a"),
                point(200, 1, "a"),
                Point { time: 300, ghost: None },
                point(400, 1, "a"),
                point(500, 1, "b"),
                point(600, 2, "b"),
                point(1000, 2, "b"),
            ],
        };
        let selected = track.select(250, 100).expect("held observation");
        assert_eq!(selected.elapsed_us, 200);
        assert_eq!(track.trail(250, 100, selected).len(), 2);
        assert!(track.select(350, 100).is_none());
        for time in [400, 500, 600, 1000] {
            let selected = track.select(time, 100).expect("exact observation");
            assert_eq!(track.trail(time, 100, selected).len(), 1);
        }
        assert!(track.select(800, 100).is_none());
        assert!(track.observed_control(99, 100).is_none());
        assert_eq!(track.observed_control(150, 100).expect("timed control").state.requested_flags, 1);
        assert!(track.observed_control(201, 100).is_none());
        assert_eq!(track.observed_control(450, 100).expect("recorded release").state.prepared_flags, 0);
        assert!(track.observed_control(501, 100).is_none());
    }
}
