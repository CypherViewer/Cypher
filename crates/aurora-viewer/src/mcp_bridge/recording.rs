//! Viewer-owned object-property recordings. The frame thread samples a
//! bounded number of tracks, while storage runs on separate bounded workers.
mod archive;
mod camera_diagnostics;
pub(crate) mod camera_track;
mod comparison;
mod controls;
mod diagnostics;
mod export;
mod markers;
mod portable_events;
mod query;
mod recovery;
pub(crate) mod rendered;
pub(crate) mod replay;
pub(super) use recovery::session_root;
mod summary;
mod video;

use super::{
    building::Building,
    objects::Objects,
    tools::{Ctx, Session, err},
};
use crate::world::World;
use folderstorm_mcp_bridge::object_properties::{Availability, Snapshot};
use folderstorm_mcp_bridge::recording::{self, Cadence, Config, Delta, Payload, Phase, Sample, SampleResult, Timeline};
use folderstorm_mcp_bridge::recording_store::{self, Enqueue, JournalEvent, Manifest, Terminal, Writer};
use folderstorm_mcp_bridge::{ErrorCode, ToolError, binding, protocol::recording as tool, receipts};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

const MAX_RECORDINGS: usize = 4;
const MAX_SAMPLES_PER_FRAME: usize = 8;
const MAX_SAMPLING_US_PER_FRAME: u64 = 2000;

/// Bound the additional sampling work between observations. A single
/// observation is not preemptible; always give at least one due track a
/// chance, then shed sampling work when the soft CPU time limit is reached.
#[derive(Default)]
struct FrameBudget {
    used: usize,
}

impl FrameBudget {
    fn claim(&mut self, elapsed: Duration) -> Result<(), SampleResult> {
        if self.used >= MAX_SAMPLES_PER_FRAME {
            return Err(SampleResult::SlotDropped);
        }
        if self.used > 0 && elapsed >= Duration::from_micros(MAX_SAMPLING_US_PER_FRAME) {
            return Err(SampleResult::CpuBudgetDropped);
        }
        self.used += 1;
        Ok(())
    }
}

#[derive(Default, Serialize)]
struct SamplingWork {
    due_frames: u64,
    total_us: u64,
    peak_us: u64,
}

fn micros(elapsed: Duration) -> u64 {
    u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX)
}

fn network_report(world: &World, object_id: &str) -> Option<recording::NetworkReportStamp> {
    let object = Uuid::parse_str(object_id).ok()?;
    let object = world.objects.get(world.objects.index_of_uuid(&object)?)?;
    let timing = object.report_timing?;
    Some(recording::NetworkReportStamp {
        region_handle: object.key.region,
        local_id: object.key.local_id,
        serial: timing.serial,
        received: timing.received,
    })
}
const TOMBSTONES: usize = 32;

struct ClockAnchor {
    monotonic: Instant,
    unix_ms: u64,
}
impl ClockAnchor {
    fn new(now: Instant) -> Self {
        Self {
            monotonic: now,
            unix_ms: u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis()).unwrap_or(u64::MAX),
        }
    }
    fn elapsed(&self, now: Instant) -> u64 {
        u64::try_from(now.saturating_duration_since(self.monotonic).as_micros()).unwrap_or(u64::MAX)
    }
    fn unix(&self, timing_us: u64) -> u64 {
        self.unix_ms.saturating_add(timing_us / 1000)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionArgs {
    viewer_session: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateArgs {
    viewer_session: String,
    client_request_id: String,
    config: Config,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordingArgs {
    viewer_session: String,
    recording_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    viewer_session: String,
    recording_id: String,
    track_id: String,
    cadence: Cadence,
}

struct Previous {
    snapshot: Snapshot,
    since_keyframe: u64,
}
struct Run {
    manifest: Manifest,
    request_id: String,
    timeline: Timeline,
    writer: Writer,
    previous: BTreeMap<String, Previous>,
    unavailable: BTreeMap<String, Availability>,
    deletion: Option<mpsc::Receiver<bool>>,
    delete_failed: bool,
    markers: Vec<markers::SavedMarker>,
    marker_count: u64,
    evicted_markers: BTreeMap<String, markers::EvictedMarker>,
    queued_trigger_markers: std::collections::BTreeSet<u64>,
    retained_cutoff_us: Option<u64>,
    sampling_work: SamplingWork,
    controls: controls::Trace,
    camera: camera_track::Track,
    diagnostics: diagnostics::Trace,
    triggers: folderstorm_mcp_bridge::recording_triggers::Engine,
    trigger_markers: usize,
    burst_baselines: BTreeMap<String, Cadence>,
    burst_error: Option<String>,
    rendered_status: rendered::FrameStatus,
}
impl Run {
    fn retention_start(&self) -> Option<u64> {
        self.retained_cutoff_us.max(self.writer.status().retained_start_us)
    }

    fn prune_rolling(&mut self) {
        if self.timeline.config.rolling_retention_ms.is_none() {
            return;
        }
        let Some(cutoff) = self.writer.status().retained_start_us else {
            return;
        };
        if self.retained_cutoff_us.is_some_and(|prior| cutoff <= prior) {
            return;
        }
        self.retained_cutoff_us = Some(cutoff);
        self.controls.prune_before(cutoff);
        self.diagnostics.prune_before(cutoff);
        self.camera.prune_before(cutoff);
        let receipts = &mut self.evicted_markers;
        self.markers.retain(|marker| {
            if marker.elapsed_us() >= cutoff {
                return true;
            }
            if let Ok((id, receipt)) = marker.evicted_receipt() {
                receipts.insert(id, receipt);
            }
            false
        });
    }

    fn answer(&self, now_us: u64) -> Value {
        let stats = self.timeline.stats();
        let storage = self.writer.status();
        let duration = self
            .timeline
            .started_us
            .map(|start| self.timeline.stopped_us.unwrap_or(now_us).saturating_sub(start))
            .filter(|duration| *duration > 0);
        let rate = |count: u64| duration.map(|us| count as f64 * 1_000_000.0 / us as f64);
        let rates: BTreeMap<_, _> = self
            .timeline
            .config
            .tracks
            .iter()
            .filter_map(|track| {
                let stat = stats.get(&track.track_id)?;
                let committed = storage.samples_by_track.get(&track.track_id).copied().unwrap_or_default();
                Some((
                    track.track_id.clone(),
                    json!({
                        "requested_max_hz":track.cadence.interval_us().ok().map(|period| 1_000_000.0 / period as f64),
                        "attempted_hz":rate(stat.sampling_attempts),
                        "queued_hz":rate(stat.queued),
                        "committed_hz":rate(committed)
                    }),
                ))
            })
            .collect();
        json!({"recording_id":self.manifest.recording_id,"viewer_session":self.manifest.viewer_session,"created_at_unix_ms":self.manifest.created_at_unix_ms,"clock_anchor_unix_ms":self.manifest.clock_anchor_unix_ms,"phase":self.timeline.phase,"configuration_revision":self.timeline.configuration_revision,"config":self.timeline.config,"started_us":self.timeline.started_us,"stopped_us":self.timeline.stopped_us,"stop_reason":self.timeline.stop_reason,"tracks":stats,"track_rates":rates,"sampling_work":self.sampling_work,"controls":self.controls.status(),"camera":self.camera.status(),"script_diagnostics":self.diagnostics.status(),"rendered_frames":self.rendered_status,"retained_start_us":self.retention_start(),"retained_markers":self.markers.len(),"storage":storage,"deleting":self.deletion.is_some(),"delete_failed":self.delete_failed})
    }
    fn sync_bursts(&mut self, now: u64, relative: u64) {
        let active = self.triggers.active_bursts(relative);
        if active.is_empty() && self.burst_baselines.is_empty() {
            return;
        }
        let mut baseline = self.burst_baselines.clone();
        let mut changes = Vec::new();
        for track in &self.timeline.config.tracks {
            let desired = if let Some(burst) = active.get(&track.track_id) {
                let original = *baseline.entry(track.track_id.clone()).or_insert(track.cadence);
                if burst.interval_us().ok() < original.interval_us().ok() {
                    *burst
                } else {
                    original
                }
            } else if let Some(original) = baseline.remove(&track.track_id) {
                original
            } else {
                continue;
            };
            if desired != track.cadence {
                // Apply rate decreases before increases to avoid a transient aggregate budget violation.
                changes.push((
                    desired.interval_us().ok() < track.cadence.interval_us().ok(),
                    track.track_id.clone(),
                    desired,
                ));
            }
        }
        changes.sort_by_key(|(increasing, _, _)| *increasing);
        let mut timeline = self.timeline.clone();
        for (_, track, cadence) in &changes {
            if let Err(reason) = timeline.update_cadence(track, *cadence, now) {
                self.burst_error = Some(reason.into());
                return;
            }
        }
        if !changes.is_empty() {
            if self.writer.enqueue(JournalEvent::Configuration {
                revision: timeline.configuration_revision,
                elapsed_us: relative,
                config: timeline.config.clone(),
            }) != Enqueue::Queued
            {
                self.burst_error = Some("writer unavailable for trigger cadence transition".into());
                return;
            }
            self.timeline = timeline;
            for (_, track, _) in changes {
                self.previous.remove(&track);
                self.unavailable.remove(&track);
            }
        }
        self.burst_baselines = baseline;
    }
    fn store_sample(
        &mut self,
        mut timing: recording::Due,
        track: &recording::TrackConfig,
        observation: Result<Snapshot, Availability>,
        report: Option<recording::NetworkReportStamp>,
        snapshot_us: u64,
    ) {
        self.timeline.record_observation(&timing.track_id, report, snapshot_us);
        if observation.is_err() {
            timing.source_event = None;
        }
        let mut new_previous = None;
        let mut unavailable = None;
        let payload = match observation {
            Ok(snapshot) => {
                self.triggers.observe(&timing.track_id, timing.elapsed_us, Some(&snapshot));
                self.unavailable.remove(&timing.track_id);
                let before = self.previous.get(&timing.track_id);
                let delta = before.and_then(|prior| Delta::between(&prior.snapshot, &snapshot));
                if track.cadence.on_change() && delta.as_ref().is_some_and(|patch| !patch.changed()) {
                    self.timeline.record_result(&timing.track_id, SampleResult::Unchanged);
                    return;
                }
                let since = before.map_or(recording::KEYFRAME_INTERVAL, |prior| prior.since_keyframe);
                let (payload, count) = match delta {
                    Some(delta) if since < recording::KEYFRAME_INTERVAL => (Payload::Delta { delta }, since + 1),
                    _ => (
                        Payload::Keyframe {
                            snapshot: snapshot.clone(),
                        },
                        0,
                    ),
                };
                new_previous = Some(Previous {
                    snapshot,
                    since_keyframe: count,
                });
                payload
            }
            Err(availability) => {
                self.triggers.observe(&timing.track_id, timing.elapsed_us, None);
                self.previous.remove(&timing.track_id);
                if track.cadence.on_change() && self.unavailable.get(&timing.track_id) == Some(&availability) {
                    self.timeline.record_result(&timing.track_id, SampleResult::Unchanged);
                    return;
                }
                unavailable = Some(availability);
                Payload::Unavailable { availability }
            }
        };
        let track_id = timing.track_id.clone();
        let sample_time = timing.elapsed_us;
        let sample_seq = timing.sequence;
        let missed = timing.missed_intervals;
        let available = new_previous.is_some();
        match self.writer.enqueue(JournalEvent::Sample {
            sample: Sample { timing, payload },
        }) {
            Enqueue::Queued => {
                self.triggers
                    .note_queued_sample(&track_id, sample_time, sample_seq, available, missed);
                self.timeline.record_result(&track_id, SampleResult::Queued);
                if let Some(previous) = new_previous {
                    self.previous.insert(track_id.clone(), previous);
                }
                if let Some(state) = unavailable {
                    self.unavailable.insert(track_id, state);
                }
            }
            Enqueue::Full | Enqueue::Closed => {
                self.timeline.record_result(&track_id, SampleResult::QueueDropped);
            }
        }
    }

    fn finish(&mut self, now: u64, why: &str) {
        self.timeline.stop(now, why);
        self.diagnostics.finish();
        self.previous.clear();
        self.unavailable.clear();
        // Normal clip end closes admission but lets already rendered frames
        // finish their bounded asynchronous GPU/encoder work. Cancellation and
        // permission/error stops still release the queue immediately.
        let graceful = matches!(why, "duration_complete" | "manual");
        if graceful && self.camera.draining() {
            if now.saturating_sub(self.timeline.stopped_us.unwrap_or(now)) <= camera_track::TIMEOUT_US {
                return;
            }
            self.camera.cancel(&self.writer, "camera_timeout");
        } else {
            self.camera.cancel(&self.writer, why);
        }
        self.writer.finish(Terminal {
            end_us: self.timeline.stopped_us.unwrap_or(now),
            reason: self.timeline.stop_reason.clone().unwrap_or_else(|| why.into()),
        });
    }
}

#[derive(Default)]
pub(crate) struct Recordings {
    clock: Option<ClockAnchor>,
    root: Option<PathBuf>,
    runs: BTreeMap<String, Run>,
    archives: BTreeMap<String, Value>,
    deleted: VecDeque<(String, String)>,
    round_robin: usize,
    query: Option<query::QueryWait>,
    replay: Option<replay::Replay>,
    recovery: recovery::Recovery,
    event_budget: FrameBudget,
    event_work: Duration,
    rendered_frames: rendered::PendingFrames,
}

fn decode<T: serde::de::DeserializeOwned>(args: &Value) -> Result<T, ToolError> {
    serde_json::from_value(args.clone()).map_err(|_| err(ErrorCode::InvalidArguments, "invalid recording arguments"))
}
fn session(cx: &Ctx, id: &str) -> Result<(), ToolError> {
    if cx.session == Session::LoggedOut || !binding::is_viewer_session(id) || cx.viewer_session.as_deref() != Some(id) {
        return Err(err(
            ErrorCode::NotReady,
            "give the exact logged-in viewer_session from viewer_status",
        ));
    }
    Ok(())
}
fn recording_world<'a>(cx: &Ctx<'a>) -> Result<&'a World, ToolError> {
    let world = cx.objects.world.ok_or_else(|| err(ErrorCode::NotReady, "viewer world not ready"))?;
    if world.agent_id.is_nil() || cx.session != Session::Demo && world.social_grid.is_empty() {
        return Err(err(ErrorCode::NotReady, "recording account and grid identity are not ready"));
    }
    Ok(world)
}

fn invalid(reason: impl Into<String>) -> ToolError {
    err(ErrorCode::InvalidArguments, reason)
}

impl Recordings {
    pub fn call(&mut self, name: &str, args: &Value, cx: &Ctx, objects: &Objects, now: Instant) -> Result<Value, ToolError> {
        let anchor = self.clock.get_or_insert_with(|| ClockAnchor::new(now));
        let elapsed = anchor.elapsed(now);
        let unix = anchor.unix(elapsed);
        match name {
            tool::CAPABILITIES => {
                let request: SessionArgs = decode(args)?;
                session(cx, &request.viewer_session)?;
                let spatial_probes = json!({"frames":["prim_local","global"],"sources":["terrain","water","viewer_geometry"],"max_probes":recording::MAX_PROBES,"max_targets_per_probe":recording::MAX_PROBE_TARGETS,"max_range_mm":recording::MAX_PROBE_RANGE_MM,"max_sweep_radius_mm":recording::MAX_SWEEP_RADIUS_MM,"max_sampled_rays":10,"max_hz":5,"solver_contacts":false});
                let restart_recovery = json!({"profile_and_grid_account_scoped":true,"list_discovers_prior_sessions":true,"property_query":true,"old_unscoped_sessions":false});
                let camera = json!({"modes":["fixed","tracked","avatar_tracked","fixed_global","fixed_pose","mounted","orbit","keyframed"],"near_clip_m":[0.02,2.0],"far_clip":"infinite","tracking_smoothing_ms":[50,5000],"diagnostic_size":[128,128],"depth_of_field":false,"hud":false,"ui":false,"maximum_journal_bytes":recording_store::MAX_JOURNAL_BYTES,"max_edge":recording::MAX_CAMERA_EDGE,"max_hz":recording::MAX_CAMERA_HZ,"max_aggregate_hz":recording::MAX_CAMERA_AGGREGATE_HZ,"independent_rates":true,"max_pending":camera_track::MAX_PENDING,"maximum_views":recording::MAX_CAMERA_VIEWS, "interleaved_views":true,"target_loss":{"modes":["gap","hold_last_pose"],"max_hold_age_ms":5000,"requires_current_target_access":true},"jpeg_quality_range":[40,90],"independent_secondary_view":true,"requires_camera_allow":true,"passes":["color","depth","normals","object_id"],"format":"jpeg","diagnostic_format":"png","video_export":{"formats":["mp4","webm"],"max_window_us":60000000,"optional_existing_encoder":true}});
                Ok(
                    json!({"schema_version":recording::VERSION,"viewer_session":request.viewer_session,"track_types":["object_properties","camera"],"cadence":["interval","hz","on_change","every_received_update","every_rendered_frame"],"limits":{"recordings_per_session":MAX_RECORDINGS,"tracks_per_recording":recording::MAX_TRACKS,"fields_per_track":recording::MAX_FIELDS,"faces_per_track":recording::MAX_FACES,"minimum_interval_ms":recording::MIN_INTERVAL_MS,"maximum_duration_ms":recording::MAX_DURATION_MS,"aggregate_hz":recording::MAX_AGGREGATE_HZ,"samples_per_frame":MAX_SAMPLES_PER_FRAME,"sampling_us_per_frame":MAX_SAMPLING_US_PER_FRAME,"queue_capacity":recording_store::QUEUE_CAPACITY,"maximum_journal_bytes":recording_store::MAX_JOURNAL_BYTES},"spatial_probes":spatial_probes,"storage":"indexed_jsonl_local","restart_recovery":restart_recovery,"rolling_buffer":{"history_us":folderstorm_mcp_bridge::recording_triggers::MAX_HISTORY_US,"window_references":true,"physical_retention":true,"config_field":"rolling_retention_ms"},"every_received_update":true,"every_rendered_frame":true,"query":{"max_samples":tool::MAX_QUERY_SAMPLES,"one_in_flight":true,"time_unit":"recording_elapsed_us"},"camera":camera,"export":{"formats":["archive","jsonl","csv"],"typed_fields_only":true,"archive_events":{"opt_in":true,"maximum_per_kind":portable_events::MAX_EVENTS_PER_KIND}},"comparison":{"max_points":folderstorm_mcp_bridge::trial_comparison::MAX_POINTS,"anchors":["elapsed","marker","control"],"method":"nearest_observed_sample"},"markers":{"maximum":recording::MAX_MARKERS,"text_bytes":recording::MAX_MARKER_TEXT,"running_only":true},"control_capture":{"opt_in":true,"maximum_events":recording::MAX_CONTROL_EVENTS,"source":"prepared_agent_update","raw_keys":false},"script_diagnostics":{"opt_in":true,"maximum_events":recording::MAX_SCRIPT_DIAGNOSTICS,"maximum_message_bytes":recording::MAX_SCRIPT_DIAGNOSTIC_BYTES,"source":"owner_say","clock_alignment":"unknown"}}),
                )
            }
            tool::CREATE => {
                let request: CreateArgs = decode(args)?;
                session(cx, &request.viewer_session)?;
                let key = &request.client_request_id;
                if key.is_empty() || key.len() > 128 || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
                    return Err(invalid("invalid client_request_id"));
                }
                if let Some(prior) = self.runs.values().find(|run| &run.request_id == key) {
                    if prior.manifest.config != request.config {
                        return Err(err(
                            ErrorCode::Conflict,
                            "this recording request id was used for different configuration",
                        ));
                    }
                    return Ok(prior.answer(elapsed));
                }
                if self.deleted.iter().any(|(_, request_id)| request_id == key) {
                    return Err(err(ErrorCode::Conflict, "this recording request was deleted"));
                }
                if self.runs.len() >= MAX_RECORDINGS {
                    return Err(err(ErrorCode::Busy, "delete a completed recording before creating another"));
                }
                for track in &request.config.tracks {
                    Uuid::parse_str(&track.object_id).map_err(|_| invalid("object_id must be a UUID"))?;
                }
                let timeline = Timeline::new(request.config.clone()).map_err(invalid)?;
                let diagnostics = diagnostics::Trace::new(&request.config, cx, objects)?;
                let recording_id = receipts::new_operation_id()
                    .map_err(|_| err(ErrorCode::Internal, "could not allocate recording id"))?
                    .replacen("op-", "rec-", 1);
                let world = recording_world(cx)?;
                let root = self
                    .root
                    .get_or_insert_with(|| session_root(world, &request.viewer_session))
                    .clone();
                let manifest = Manifest {
                    schema_version: recording::VERSION,
                    recording_id: recording_id.clone(),
                    viewer_session: request.viewer_session,
                    created_at_unix_ms: unix,
                    clock_anchor_unix_ms: anchor.unix_ms,
                    config: request.config,
                };
                let writer = Writer::open(root, manifest.clone()).map_err(|message| err(ErrorCode::Internal, message))?;
                let run = Run {
                    manifest,
                    request_id: request.client_request_id,
                    timeline,
                    writer,
                    previous: BTreeMap::new(),
                    unavailable: BTreeMap::new(),
                    deletion: None,
                    delete_failed: false,
                    markers: Vec::new(),
                    marker_count: 0,
                    evicted_markers: BTreeMap::new(),
                    queued_trigger_markers: Default::default(),
                    retained_cutoff_us: None,
                    sampling_work: SamplingWork::default(),
                    controls: controls::Trace::default(),
                    camera: camera_track::Track::default(),
                    diagnostics,
                    triggers: Default::default(),
                    trigger_markers: 0,
                    burst_baselines: BTreeMap::new(),
                    burst_error: None,
                    rendered_status: Default::default(),
                };
                let result = run.answer(elapsed);
                self.runs.insert(recording_id, run);
                Ok(result)
            }
            tool::LIST => {
                let request: SessionArgs = decode(args)?;
                session(cx, &request.viewer_session)?;
                self.recovery.start(recording_world(cx)?, &request.viewer_session)?;
                self.recovery.poll();
                Ok(
                    json!({"viewer_session":request.viewer_session,"recordings":self.runs.values().map(|run| run.answer(elapsed)).collect::<Vec<_>>(),"recovery":self.recovery.list(&request.viewer_session)}),
                )
            }
            tool::ARCHIVE => self.archive_call(args, cx),
            tool::TRIGGERS => self.trigger_call(args, cx, elapsed),
            tool::MARK => self.mark(args, cx, elapsed),
            tool::EVENTS => self.events(args, cx, objects),
            tool::UPDATE => {
                let request: UpdateArgs = decode(args)?;
                session(cx, &request.viewer_session)?;
                let run = self
                    .runs
                    .get_mut(&request.recording_id)
                    .ok_or_else(|| err(ErrorCode::NotFound, "recording not found in this viewer session"))?;
                if run.burst_baselines.contains_key(&request.track_id) {
                    return Err(err(
                        ErrorCode::Busy,
                        "wait for the bounded trigger burst to restore this track's cadence",
                    ));
                }
                let mut next = run.timeline.clone();
                if next.update_cadence(&request.track_id, request.cadence, elapsed).map_err(invalid)? {
                    let event = JournalEvent::Configuration {
                        revision: next.configuration_revision,
                        elapsed_us: elapsed.saturating_sub(next.started_us.unwrap_or(elapsed)),
                        config: next.config.clone(),
                    };
                    if run.writer.enqueue(event) != Enqueue::Queued {
                        return Err(err(ErrorCode::Busy, "recording writer not available to commit configuration"));
                    }
                    run.timeline = next;
                    run.previous.remove(&request.track_id);
                    run.unavailable.remove(&request.track_id);
                }
                Ok(run.answer(elapsed))
            }
            tool::START | tool::STATUS | tool::STOP | tool::DELETE => {
                let request: RecordingArgs = decode(args)?;
                session(cx, &request.viewer_session)?;
                if name == tool::START
                    && self
                        .runs
                        .get(&request.recording_id)
                        .is_some_and(|run| run.timeline.config.camera.is_some())
                    && self.runs.iter().any(|(id, run)| {
                        id != &request.recording_id
                            && run.timeline.config.camera.is_some()
                            && matches!(run.timeline.phase, Phase::Running | Phase::Scheduled)
                    })
                {
                    return Err(err(
                        ErrorCode::Busy,
                        "only one independent camera recording can use the secondary renderer",
                    ));
                }
                self.recovery.poll();
                let query_busy = self
                    .query
                    .as_ref()
                    .is_some_and(|query| query.recording_ids.contains(&request.recording_id));
                if !self.runs.contains_key(&request.recording_id)
                    && let Some(result) = self.recovery.call(name, &request.recording_id, &request.viewer_session, query_busy)
                {
                    return result;
                }
                if name == tool::DELETE && self.deleted.iter().any(|(id, _)| id == &request.recording_id) {
                    return Ok(json!({"recording_id":request.recording_id,"deleted":true}));
                }
                if name == tool::DELETE && self.replay.as_ref().is_some_and(|replay| replay.references(&request.recording_id)) {
                    return Err(err(ErrorCode::Busy, "close replay before deleting its recording"));
                }
                let run = self
                    .runs
                    .get_mut(&request.recording_id)
                    .ok_or_else(|| err(ErrorCode::NotFound, "recording not found in this viewer session"))?;
                match name {
                    tool::START => {
                        if run.timeline.phase == Phase::Created {
                            if run.writer.status().error.is_some() {
                                return Err(err(ErrorCode::Internal, "recording storage failed"));
                            }
                            run.diagnostics.authorize(cx, objects)?;
                            run.diagnostics.arm()?;
                            let mut next = run.timeline.clone();
                            next.start(elapsed).map_err(invalid)?;
                            let start_time = unix.saturating_add(next.config.start_delay_ms);
                            if run.writer.enqueue(JournalEvent::Start {
                                start_unix_ms: start_time,
                                configuration_revision: next.configuration_revision,
                            }) != Enqueue::Queued
                            {
                                return Err(err(ErrorCode::Busy, "recording writer cannot commit start"));
                            }
                            run.timeline = next;
                        } else {
                            run.timeline.start(elapsed).map_err(invalid)?;
                        }
                    }
                    tool::STOP => {
                        if run.timeline.phase == Phase::Running
                            && let Some(start) = run.timeline.started_us
                        {
                            run.diagnostics.poll(
                                objects,
                                &cx.objects,
                                anchor,
                                start,
                                run.timeline.config.duration_ms * 1000,
                                &run.writer,
                            );
                        }
                        self.rendered_frames.discard_recording(&request.recording_id, run);
                        run.finish(elapsed, "manual");
                    }
                    tool::DELETE => {
                        if self
                            .query
                            .as_ref()
                            .is_some_and(|query| query.recording_ids.contains(&request.recording_id))
                        {
                            return Err(err(ErrorCode::Busy, "wait for the recording query before deleting"));
                        }
                        if !matches!(run.timeline.phase, Phase::Stopped | Phase::Failed | Phase::Interrupted)
                            || !run.writer.status().finalized
                        {
                            return Err(err(ErrorCode::Busy, "stop and finalize the recording before deleting it"));
                        }
                        if run.deletion.is_none() {
                            let root = self
                                .root
                                .clone()
                                .ok_or_else(|| err(ErrorCode::Internal, "missing recording root"))?;
                            let id = request.recording_id.clone();
                            let (tx, rx) = mpsc::sync_channel(1);
                            std::thread::Builder::new()
                                .name("cypher-recording-delete".into())
                                .spawn(move || {
                                    let _ = tx.send(recording_store::delete(&root, &id).is_ok());
                                })
                                .map_err(|_| err(ErrorCode::Internal, "could not start recording deletion"))?;
                            run.deletion = Some(rx);
                            run.delete_failed = false;
                        }
                    }
                    _ => {}
                }
                Ok(run.answer(elapsed))
            }
            _ => Err(err(ErrorCode::UnknownTool, "unknown recording tool")),
        }
    }

    pub fn received_targets(&self) -> Vec<Uuid> {
        self.runs
            .values()
            .filter(|run| matches!(run.timeline.phase, Phase::Scheduled | Phase::Running))
            .flat_map(|run| &run.timeline.config.tracks)
            .filter(|track| track.cadence == Cadence::EveryReceivedUpdate)
            .filter_map(|track| Uuid::parse_str(&track.object_id).ok())
            .collect()
    }

    pub fn received_lock_drops(&mut self, object: Uuid, count: u64) {
        for run in self.runs.values_mut() {
            if !matches!(run.timeline.phase, Phase::Scheduled | Phase::Running) {
                continue;
            }
            for track in &run.timeline.config.tracks.clone() {
                if track.cadence == Cadence::EveryReceivedUpdate && Uuid::parse_str(&track.object_id).ok() == Some(object) {
                    run.timeline.record_event_lock_drops(&track.track_id, count);
                }
            }
        }
    }

    /// Called synchronously after the store applies one real native report,
    /// before a later object report can overwrite it. Use the same
    /// authorization and persistence path as periodic recording.
    pub fn capture_received(&mut self, objects: &mut Objects, world: &World, object: Uuid, raw: super::ReceivedMotion) {
        let Some(clock) = &self.clock else { return };
        let Some(native) = world.objects.index_of_uuid(&object).and_then(|idx| world.objects.get(idx)) else {
            return;
        };
        let Some(stamp) = native.report_timing else { return };
        if stamp.received < clock.monotonic {
            return;
        }
        let now = stamp.applied;
        let predicted = world.objects.predicted(native, now).0;
        let applied = clock.elapsed(now);
        let received = clock.elapsed(stamp.received);
        let unix = clock.unix(applied);
        let (event_budget, event_work) = (&mut self.event_budget, &mut self.event_work);
        for (id, run) in &mut self.runs {
            let tracks: Vec<_> = run
                .timeline
                .config
                .tracks
                .iter()
                .filter(|track| track.cadence == Cadence::EveryReceivedUpdate && Uuid::parse_str(&track.object_id).ok() == Some(object))
                .cloned()
                .collect();
            for track in tracks {
                let Some(mut timing) = run
                    .timeline
                    .received_due(&track.track_id, applied, received, stamp.serial, stamp.full)
                else {
                    continue;
                };
                if let Some(recording::SourceEvent::ReceivedUpdate { packet_sequence, .. }) = &mut timing.source_event {
                    *packet_sequence = stamp.packet.map(|packet| packet.sequence);
                }
                if let Err(result) = event_budget.claim(*event_work) {
                    run.timeline.record_result(&timing.track_id, result);
                    continue;
                }
                let started = Instant::now();
                if world.rlva.has("showloc") {
                    run.timeline.record_result(&timing.track_id, SampleResult::Dropped);
                    run.finish(applied, "recorded_target_permission_revoked");
                    continue;
                }
                let revision = format!("{id}-{}", timing.sequence);
                let mut observation = Building::recording_snapshot(objects, world, &track, &revision, unix, now);
                if let Ok(snapshot) = &mut observation {
                    let parent_pose = if native.parent_id == 0 {
                        Some((glam::Vec3::ZERO, glam::Quat::IDENTITY))
                    } else {
                        world
                            .objects
                            .parent_of(native)
                            .filter(|&idx| world.objects.get(idx).is_some_and(|parent| parent.key.region == native.key.region))
                            .and_then(|idx| crate::build::replace::region_transform(world, idx))
                    };
                    raw.apply_to_snapshot(snapshot, predicted, parent_pose);
                }
                if matches!(observation, Err(Availability::PermissionDenied)) {
                    run.timeline.record_result(&timing.track_id, SampleResult::Dropped);
                    run.finish(applied, "recorded_target_permission_revoked");
                    continue;
                }
                let report = observation.is_ok().then(|| network_report(world, &track.object_id)).flatten();
                if observation.is_err() {
                    // No incoming timestamp or report serial is persisted for an
                    // unresolved target. Start with a fresh keyframe on recovery.
                    run.previous.remove(&track.track_id);
                    run.timeline.record_observation(&track.track_id, None, micros(started.elapsed()));
                    run.timeline.record_result(&track.track_id, SampleResult::Dropped);
                } else {
                    run.store_sample(timing, &track, observation, report, micros(started.elapsed()));
                }
                let spent = started.elapsed();
                *event_work = event_work.saturating_add(spent);
                run.sampling_work.total_us = run.sampling_work.total_us.saturating_add(micros(spent));
                run.sampling_work.peak_us = run.sampling_work.peak_us.max(micros(spent));
            }
        }
    }

    pub fn prune_rolling(&mut self) {
        for run in self.runs.values_mut() {
            run.prune_rolling();
        }
    }

    pub fn tick(
        &mut self,
        objects: &mut Objects,
        world: &World,
        scene: Option<&crate::scene::Scene>,
        allow_read: bool,
        allow_camera: bool,
        now: Instant,
    ) {
        self.recovery.poll();
        self.prune_rolling();
        self.poll_query(objects, world, allow_read, allow_camera, now);
        if let Some(replay) = &mut self.replay {
            replay.poll(objects, world, allow_read, now);
            replay.update_images(&self.runs, objects, world, allow_read && allow_camera, now);
        }
        let Some(clock) = &self.clock else { return };
        if self.runs.is_empty() {
            return;
        }
        let elapsed = clock.elapsed(now);
        let unix = clock.unix(elapsed);
        let mut deleted = Vec::new();
        let mut budget = std::mem::take(&mut self.event_budget);
        let event_work = std::mem::take(&mut self.event_work);
        let frame_started = Instant::now();
        // Rotate session priority when all requested rates align on a frame.
        let ids: Vec<_> = self.runs.keys().cloned().collect();
        let offset = self.round_robin % ids.len();
        self.round_robin = (offset + 1) % ids.len();
        for id in ids.iter().cycle().skip(offset).take(ids.len()) {
            let Some(run) = self.runs.get_mut(id) else { continue };
            if let Some(rx) = &run.deletion {
                match rx.try_recv() {
                    Ok(true) => deleted.push(id.clone()),
                    Ok(false) | Err(mpsc::TryRecvError::Disconnected) => {
                        run.deletion = None;
                        run.delete_failed = true;
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
                continue;
            }
            if let Some(error) = run.writer.status().error {
                if run.timeline.phase != Phase::Failed {
                    self.rendered_frames.discard_recording(id, run);
                    run.timeline.fail(elapsed, &error);
                    run.finish(elapsed, &error);
                }
                continue;
            }
            if !allow_read {
                self.rendered_frames.discard_recording(id, run);
                run.finish(elapsed, "permission_revoked");
                continue;
            }
            if matches!(run.timeline.phase, Phase::Scheduled | Phase::Running)
                && let Some(start) = run.timeline.started_us.filter(|start| elapsed >= *start)
            {
                run.diagnostics.poll(
                    objects,
                    &super::objects::Scene {
                        world: Some(world),
                        props: &[],
                    },
                    clock,
                    start,
                    run.timeline.config.duration_ms * 1000,
                    &run.writer,
                );
            }
            let due = run.timeline.due(elapsed);
            if run.timeline.phase == Phase::Stopped {
                self.rendered_frames.discard_recording(id, run);
                run.finish(elapsed, "duration_complete");
                continue;
            }
            if due.is_empty() && !run.triggers.active() {
                continue;
            }
            let run_started = Instant::now();
            for timing in due {
                if let Err(result) = budget.claim(event_work.saturating_add(frame_started.elapsed())) {
                    run.timeline.record_result(&timing.track_id, result);
                    continue;
                }
                let Some(track) = run.timeline.track(&timing.track_id).cloned() else {
                    continue;
                };
                let revision = format!("{}-{}", id, timing.sequence);
                let sampling_started = Instant::now();
                let observation = Building::recording_snapshot_with_scene(objects, world, scene, &track, &revision, unix, now);
                let snapshot_us = micros(sampling_started.elapsed());
                let report = observation.is_ok().then(|| network_report(world, &track.object_id)).flatten();
                run.store_sample(timing, &track, observation, report, snapshot_us);
            }
            if run.timeline.phase == Phase::Running {
                let relative = elapsed.saturating_sub(run.timeline.started_us.unwrap_or(elapsed));
                run.triggers.tick(relative);
                run.sync_bursts(elapsed, relative);
                run.flush_trigger_markers(relative);
            }
            let work_us = micros(run_started.elapsed());
            run.sampling_work.due_frames = run.sampling_work.due_frames.saturating_add(1);
            run.sampling_work.total_us = run.sampling_work.total_us.saturating_add(work_us);
            run.sampling_work.peak_us = run.sampling_work.peak_us.max(work_us);
        }
        for id in deleted {
            if let Some(run) = self.runs.remove(&id) {
                if self.deleted.len() >= TOMBSTONES {
                    self.deleted.pop_front();
                }
                self.deleted.push_back((id, run.request_id));
            }
        }
    }

    pub(crate) fn replay_display(&self) -> Option<replay::Display> {
        self.replay.as_ref()?.display()
    }

    pub fn automation_in_progress(&self) -> bool {
        self.runs
            .values()
            .any(|run| matches!(run.timeline.phase, Phase::Scheduled | Phase::Running))
            || self.query.as_ref().is_some_and(|query| query.call.is_some())
            || self.replay.as_ref().is_some_and(replay::Replay::active)
    }

    pub fn refuse_query(&mut self, refusal: &ToolError) {
        if let Some(query) = &mut self.query
            && let Some(call) = query.call.take()
        {
            call.answer(Err(refusal.clone()));
        }
    }

    pub fn cancel_activity(&mut self, now: Instant) {
        self.replay = None;
        let Some(clock) = &self.clock else { return };
        let elapsed = clock.elapsed(now);
        for (id, run) in &mut self.runs {
            if matches!(run.timeline.phase, Phase::Scheduled | Phase::Running) {
                self.rendered_frames.discard_recording(id, run);
                run.finish(elapsed, "user_cancelled");
            }
        }
    }

    pub fn stop_all(&mut self, now: Instant, reason: &str) {
        self.replay = None;
        let Some(clock) = &self.clock else { return };
        let elapsed = clock.elapsed(now);
        for (id, run) in &mut self.runs {
            self.rendered_frames.discard_recording(id, run);
            run.finish(elapsed, reason);
        }
    }
    pub fn clear(&mut self, now: Instant) {
        self.stop_all(now, "login_changed");
        if let Some(mut query) = self.query.take()
            && let Some(call) = query.call.take()
        {
            call.answer(Err(err(ErrorCode::SessionChanged, "viewer login changed")));
        }
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_budget_sheds_time_or_slots_without_starving_first_observation() {
        let mut budget = FrameBudget::default();
        assert_eq!(budget.claim(Duration::from_millis(20)), Ok(()));
        assert_eq!(
            budget.claim(Duration::from_micros(MAX_SAMPLING_US_PER_FRAME)),
            Err(SampleResult::CpuBudgetDropped)
        );
        let mut budget = FrameBudget::default();
        for _ in 0..MAX_SAMPLES_PER_FRAME {
            assert_eq!(budget.claim(Duration::ZERO), Ok(()));
        }
        assert_eq!(budget.claim(Duration::ZERO), Err(SampleResult::SlotDropped));
    }
}
