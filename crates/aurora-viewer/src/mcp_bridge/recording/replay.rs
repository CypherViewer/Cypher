//! Local historical replay. It never creates or changes a simulator object.
use super::*;
use base64::Engine as _;
use folderstorm_mcp_bridge::object_properties::{Frame, Observation, Source};
use folderstorm_mcp_bridge::recording::TrackConfig;
use folderstorm_mcp_bridge::recording_store::{ReconstructedSample, Window};
use glam::Quat;
use std::sync::Arc;

const MAX_GHOSTS: usize = 4;
const MAX_SAMPLES: usize = 512;
const MAX_DURATION_US: u64 = 120_000_000;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Stream {
    Stored,
    Predicted,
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
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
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
struct Point {
    time: u64,
    ghost: Option<Ghost>,
}
struct LoadedTrack {
    recording_id: String,
    track: TrackConfig,
    anchor_us: u64,
    points: Vec<Point>,
}

struct Prepared {
    recording_id: String,
    track: TrackConfig,
    anchor_us: u64,
    range: (u64, u64),
}

struct Load {
    receiver: mpsc::Receiver<std::io::Result<Vec<LoadedTrack>>>,
    auth: Vec<(String, TrackConfig)>,
    deadline: Instant,
}

pub struct DisplayTrack {
    pub ghost: Option<Ghost>,
    pub path: Vec<[f32; 3]>,
    pub image: Option<DisplayImage>,
}
#[derive(Clone)]
pub struct DisplayImage {
    pub recording_id: String,
    pub sequence: u64,
    pub requested_us: u64,
    pub pixels: Arc<egui::ColorImage>,
}
struct ImageJob {
    index: usize,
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
    images: BTreeMap<usize, DisplayImage>,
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
    let (pos, rot) = match stream {
        Stream::Stored => ("transform.region_position", "transform.region_rotation"),
        Stream::Predicted => ("motion.predicted_position", "motion.predicted_rotation"),
    };
    let pos = observation(sample, pos).filter(|obs| obs.frame == Some(Frame::Region))?;
    let rotation = observation(sample, rot)
        .filter(|obs| obs.frame == Some(Frame::Region))
        .and_then(numeric_vector::<4>)
        .map(Quat::from_array)
        .filter(|q| q.is_normalized())?;
    let position = numeric_vector::<3>(pos)?;
    let scale = observation(sample, "transform.scale")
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
        source: pos.source?,
        elapsed_us: sample.timing.elapsed_us,
        parent_known: parent.is_some() || root == Some(object_id),
        velocity: observation(sample, "motion.velocity")
            .filter(|obs| obs.frame == Some(Frame::Region) || root == Some(object_id))
            .and_then(numeric_vector::<3>),
        acceleration: observation(sample, "motion.acceleration")
            .filter(|obs| obs.frame == Some(Frame::Region) || root == Some(object_id))
            .and_then(numeric_vector::<3>),
        probes: probe_values(sample, snapshot.region_handle),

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
    })
}

impl LoadedTrack {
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
                    ghost,
                    path,
                    image: self.images.get(&index).cloned(),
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
            let ghost=self.time(track).and_then(|time|track.select(time,self.max_gap_us));
            json!({"recording_id":track.recording_id,"track_id":track.track.track_id,"ghost":ghost,"samples":track.points.len(),"available":ghost.is_some()})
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
        let desired = self
            .tracks
            .iter()
            .enumerate()
            .filter_map(|(index, track)| {
                let run = runs.get(&track.recording_id)?;
                let camera = run.timeline.config.camera.as_ref()?;
                super::camera_track::target_access(objects, world, &camera.view, now).ok()?;
                let frame = run
                    .camera
                    .nearest_image(self.time(track)?, self.max_gap_us, run.writer.status().camera_frames_written)?;
                Some((index, track.recording_id.as_str(), frame))
            })
            .collect::<Vec<_>>();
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
        if self.tracks.iter().any(|track| {
            Uuid::parse_str(&track.track.object_id)
                .ok()
                .is_none_or(|id| objects.build_prim(&scene, world, id).is_err())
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
                    let required = match stream {
                        Stream::Stored => ["transform.region_position", "transform.region_rotation"],
                        Stream::Predicted => ["motion.predicted_position", "motion.predicted_rotation"],
                    };
                    if required.iter().any(|path| !track.fields.iter().any(|v| v == path)) {
                        return Err(invalid("required replay pose stream was not recorded"));
                    }
                    track.fields.retain(|field| {
                        required.contains(&field.as_str())
                            || matches!(
                                field.as_str(),
                                "transform.scale"
                                    | "object.parent_id"
                                    | "object.root_id"
                                    | "motion.velocity"
                                    | "motion.acceleration"
                                    | "spatial.terrain_probes"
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
            let refs: Vec<_> = replay
                .tracks
                .iter()
                .filter_map(|track| {
                    let run = self.runs.get(&track.recording_id)?;
                    let camera = run.timeline.config.camera.as_ref()?;
                    super::camera_track::target_access(objects, world, &camera.view, now).ok()?;
                    let frame =
                        run.camera
                            .nearest_ref(replay.time(track)?, replay.max_gap_us, run.writer.status().camera_frames_written)?;
                    Some(json!({"recording_id":track.recording_id,"frame":frame}))
                })
                .collect();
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
                parent: Some(parent.into()),
            }),
        }
    }

    #[test]
    fn historical_trails_stop_at_missing_samples_relinks_regions_and_gaps() {
        let track = LoadedTrack {
            recording_id: "test".into(),
            anchor_us: 0,
            track: TrackConfig {
                track_id: "child".into(),
                object_id: "test".into(),
                fields: Vec::new(),
                faces: Vec::new(),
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
    }
}
