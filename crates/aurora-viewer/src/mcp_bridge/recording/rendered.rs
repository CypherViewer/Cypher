//! Correlate authorized rigid draw-model snapshots with native primary frame
//! submissions and acknowledgments. No GPU readback or wait is introduced.
use super::*;
use aurora_render::{PrimaryFrameAck, PrimaryFrameBatch, PrimaryFrameSubmissions, Renderer};
use folderstorm_mcp_bridge::object_properties::{Frame, Freshness, Observation, Source, field_spec};
use winit::window::WindowId;

const MAX_PENDING_FRAMES: usize = 8;
const MODEL_FIELDS: [&str; 3] = ["motion.rendered_position", "motion.rendered_rotation", "motion.rendered_scale"];

#[derive(Clone)]
enum PreparedObservation {
    Sample {
        snapshot: Snapshot,
        report: Option<recording::NetworkReportStamp>,
        snapshot_us: u64,
    },
    Unavailable(Availability),
    Dropped(SampleResult),
}

#[derive(Clone)]
struct PreparedTrack {
    recording_id: String,
    track: recording::TrackConfig,
    observation: PreparedObservation,
}

#[derive(Default)]
pub(crate) struct PreparedFrame {
    tracks: Vec<PreparedTrack>,
}

struct PendingTrack {
    recording_id: String,
    track: recording::TrackConfig,
    due: recording::Due,
    observation: PreparedObservation,
}

#[derive(Default)]
pub(super) struct PendingFrames {
    window: Option<WindowId>,
    frames: BTreeMap<u64, Vec<PendingTrack>>,
}

impl PendingFrames {
    pub(super) fn discard_recording(&mut self, id: &str, run: &mut Run) {
        for tracks in self.frames.values_mut() {
            tracks.retain(|pending| {
                if pending.recording_id != id {
                    return true;
                }
                run.rendered_status.pending_samples = run.rendered_status.pending_samples.saturating_sub(1);
                run.timeline.record_event_missing_result(&pending.due.track_id);
                false
            });
        }
        self.frames.retain(|_, tracks| !tracks.is_empty());
    }
}

#[derive(Default, Serialize)]
pub(super) struct FrameStatus {
    native_submissions: u64,
    native_acknowledgments: u64,
    submitted_track_samples: u64,
    acknowledged_staged_samples: u64,
    pending_samples: usize,
    renderer_submission_notifications_dropped: u64,
    renderer_ack_notifications_dropped: u64,
    renderer_missing_results: u64,
}

fn model_unknown(snapshot: &mut Snapshot) {
    for path in MODEL_FIELDS {
        if let Some(observation) = snapshot.fields.get_mut(path)
            && observation.availability != Availability::PermissionDenied
            && let Some(spec) = field_spec(path)
        {
            *observation = Observation::unavailable(Availability::Unknown).with_spec(spec);
        }
    }
}

fn filter_revoked(snapshot: &mut Snapshot, current: &Snapshot) {
    for (name, value) in &mut snapshot.fields {
        if let Some(current) = current.fields.get(name)
            && current.availability == Availability::PermissionDenied
        {
            *value = current.clone();
        }
    }
    for (face, fields) in &mut snapshot.faces {
        for (name, value) in fields {
            if let Some(current) = current.faces.get(face).and_then(|fields| fields.get(name))
                && current.availability == Availability::PermissionDenied
            {
                *value = current.clone();
            }
        }
    }
}

impl Recordings {
    pub fn rendered_enabled(&self) -> bool {
        !self.rendered_frames.frames.is_empty()
            || self.runs.values().any(|run| {
                matches!(run.timeline.phase, Phase::Scheduled | Phase::Running)
                    && run
                        .timeline
                        .config
                        .tracks
                        .iter()
                        .any(|track| track.cadence == Cadence::EveryRenderedFrame)
            })
    }

    pub fn prepare_rendered(
        &mut self,
        objects: &mut Objects,
        world: &World,
        scene: &crate::scene::Scene,
        renderer: &Renderer,
        world_drawn: bool,
    ) -> PreparedFrame {
        let Some(clock) = &self.clock else {
            return PreparedFrame::default();
        };
        let now = Instant::now();
        let unix = clock.unix(clock.elapsed(now));
        let mut tracks = Vec::new();
        let (budget, work) = (&mut self.event_budget, &mut self.event_work);
        for (id, run) in &mut self.runs {
            if !matches!(run.timeline.phase, Phase::Scheduled | Phase::Running)
                || run.timeline.started_us.is_none_or(|start| clock.elapsed(now) < start)
            {
                continue;
            }
            for track in run
                .timeline
                .config
                .tracks
                .iter()
                .filter(|track| track.cadence == Cadence::EveryRenderedFrame)
            {
                let observation = if let Err(result) = budget.claim(*work) {
                    PreparedObservation::Dropped(result)
                } else if world.rlva.has("showloc") {
                    PreparedObservation::Unavailable(Availability::PermissionDenied)
                } else {
                    let started = Instant::now();
                    let result = Building::recording_snapshot(objects, world, track, "pending-render", unix, now);
                    let result = match result {
                        Ok(mut snapshot) => {
                            let pose = world_drawn
                                .then(|| Uuid::parse_str(&track.object_id).ok())
                                .flatten()
                                .and_then(|object| scene.recorded_rigid_pose(world, renderer, object));
                            if let Some(pose) = pose {
                                for (name, value) in [
                                    (MODEL_FIELDS[0], json!(pose.position.to_array())),
                                    (MODEL_FIELDS[1], json!(pose.rotation.to_array())),
                                    (MODEL_FIELDS[2], json!(pose.scale.to_array())),
                                ] {
                                    if let Some(field) = snapshot.fields.get_mut(name)
                                        && field.availability != Availability::PermissionDenied
                                        && let Some(spec) = field_spec(name)
                                    {
                                        let frame = if name == MODEL_FIELDS[2] { Frame::PrimLocal } else { Frame::Region };
                                        *field =
                                            Observation::available(value, Source::Rendered, Freshness::Cached, Some(frame)).with_spec(spec);
                                    }
                                }
                            }
                            PreparedObservation::Sample {
                                snapshot,
                                report: network_report(world, &track.object_id),
                                snapshot_us: micros(started.elapsed()),
                            }
                        }
                        Err(availability) => PreparedObservation::Unavailable(availability),
                    };
                    let spent = started.elapsed();
                    *work = work.saturating_add(spent);
                    run.sampling_work.total_us = run.sampling_work.total_us.saturating_add(micros(spent));
                    run.sampling_work.peak_us = run.sampling_work.peak_us.max(micros(spent));
                    result
                };
                tracks.push(PreparedTrack {
                    recording_id: id.clone(),
                    track: track.clone(),
                    observation,
                });
            }
        }
        PreparedFrame { tracks }
    }

    fn drop_rendered_frame(&mut self, index: u64) {
        if let Some(tracks) = self.rendered_frames.frames.remove(&index) {
            for pending in tracks {
                if let Some(run) = self.runs.get_mut(&pending.recording_id) {
                    run.rendered_status.pending_samples = run.rendered_status.pending_samples.saturating_sub(1);
                    run.timeline.record_event_missing_result(&pending.due.track_id);
                }
            }
        }
    }

    pub fn rendered_results(
        &mut self,
        objects: &mut Objects,
        world: &World,
        window: WindowId,
        prepared: PreparedFrame,
        submissions: PrimaryFrameSubmissions,
        results: PrimaryFrameBatch,
    ) {
        if self.rendered_frames.window != Some(window) {
            let old: Vec<_> = self.rendered_frames.frames.keys().copied().collect();
            for index in old {
                self.drop_rendered_frame(index);
            }
            self.rendered_frames.window = Some(window);
        }
        let Some(clock) = &self.clock else { return };
        // Every actual native submission has a distinct packet index. Copies
        // of the same prepared model are used only for primary submissions
        // returned by this invocation; no skipped frames are fabricated.
        let native_submissions = submissions.frames.len() as u64;
        let native_acknowledgments = results.frames.len() as u64;
        for submission in submissions.frames {
            let submitted = clock.elapsed(submission.submitted_at);
            let mut pending = Vec::new();
            for prepared in &prepared.tracks {
                let Some(run) = self.runs.get_mut(&prepared.recording_id) else {
                    continue;
                };
                let Some(due) = run.timeline.rendered_due(&prepared.track.track_id, submitted) else {
                    continue;
                };
                run.rendered_status.submitted_track_samples = run.rendered_status.submitted_track_samples.saturating_add(1);
                match &prepared.observation {
                    PreparedObservation::Dropped(result) => run.timeline.record_result(&due.track_id, *result),
                    PreparedObservation::Unavailable(Availability::PermissionDenied) => {
                        run.timeline.record_result(&due.track_id, SampleResult::Dropped);
                        run.finish(submitted, "recorded_target_permission_revoked");
                    }
                    PreparedObservation::Unavailable(_) => {
                        run.timeline.record_result(&due.track_id, SampleResult::Dropped);
                        run.previous.remove(&due.track_id);
                    }
                    PreparedObservation::Sample { .. } => {
                        run.rendered_status.pending_samples = run.rendered_status.pending_samples.saturating_add(1);
                        pending.push(PendingTrack {
                            recording_id: prepared.recording_id.clone(),
                            track: prepared.track.clone(),
                            due,
                            observation: prepared.observation.clone(),
                        });
                    }
                }
            }
            if !pending.is_empty() {
                if self.rendered_frames.frames.len() >= MAX_PENDING_FRAMES
                    && let Some(oldest) = self.rendered_frames.frames.keys().next().copied()
                    && let Some(old) = self.rendered_frames.frames.remove(&oldest)
                {
                    for old in old {
                        if let Some(run) = self.runs.get_mut(&old.recording_id) {
                            run.rendered_status.pending_samples = run.rendered_status.pending_samples.saturating_sub(1);
                            run.timeline.record_event_missing_result(&old.due.track_id);
                        }
                    }
                }
                self.rendered_frames.frames.insert(submission.index, pending);
            }
        }
        for run in self.runs.values_mut() {
            if run.rendered_status.pending_samples > 0
                || matches!(run.timeline.phase, Phase::Scheduled | Phase::Running)
                    && run
                        .timeline
                        .config
                        .tracks
                        .iter()
                        .any(|track| track.cadence == Cadence::EveryRenderedFrame)
            {
                run.rendered_status.native_submissions = run.rendered_status.native_submissions.saturating_add(native_submissions);
                run.rendered_status.native_acknowledgments =
                    run.rendered_status.native_acknowledgments.saturating_add(native_acknowledgments);
                run.rendered_status.renderer_submission_notifications_dropped = run
                    .rendered_status
                    .renderer_submission_notifications_dropped
                    .saturating_add(submissions.dropped);
                run.rendered_status.renderer_ack_notifications_dropped = run
                    .rendered_status
                    .renderer_ack_notifications_dropped
                    .saturating_add(results.dropped);
                run.rendered_status.renderer_missing_results = run.rendered_status.renderer_missing_results.saturating_add(results.missing);
            }
        }
        for ack in results.frames {
            let Some(tracks) = self.rendered_frames.frames.remove(&ack.index) else {
                continue;
            };
            for mut pending in tracks {
                let Some(run) = self.runs.get_mut(&pending.recording_id) else {
                    continue;
                };
                run.rendered_status.pending_samples = run.rendered_status.pending_samples.saturating_sub(1);
                run.rendered_status.acknowledged_staged_samples = run.rendered_status.acknowledged_staged_samples.saturating_add(1);
                if run.timeline.phase != Phase::Running {
                    run.timeline.record_event_missing_result(&pending.due.track_id);
                    continue;
                }
                let Some(start) = run.timeline.started_us else { continue };
                let acknowledged_us = clock.elapsed(ack.acknowledged_at).saturating_sub(start);
                let received_us = clock.elapsed(ack.received_at).saturating_sub(start);
                if acknowledged_us < pending.due.elapsed_us || received_us < acknowledged_us {
                    run.timeline.record_event_missing_result(&pending.due.track_id);
                    continue;
                }
                let PreparedObservation::Sample {
                    mut snapshot,
                    report,
                    snapshot_us,
                } = pending.observation
                else {
                    continue;
                };
                if world.rlva.has("showloc") {
                    run.timeline.record_result(&pending.due.track_id, SampleResult::Dropped);
                    run.finish(clock.elapsed(ack.received_at), "recorded_target_permission_revoked");
                    continue;
                }
                if self.event_work >= Duration::from_micros(MAX_SAMPLING_US_PER_FRAME) {
                    run.timeline.record_result(&pending.due.track_id, SampleResult::CpuBudgetDropped);
                    continue;
                }
                let started = Instant::now();
                let current = Building::recording_snapshot(
                    objects,
                    world,
                    &pending.track,
                    "frame-auth",
                    clock.unix(clock.elapsed(ack.received_at)),
                    ack.received_at,
                );
                let spent = started.elapsed();
                self.event_work = self.event_work.saturating_add(spent);
                run.sampling_work.total_us = run.sampling_work.total_us.saturating_add(micros(spent));
                match current {
                    Ok(current) => filter_revoked(&mut snapshot, &current),
                    Err(availability) => {
                        run.previous.remove(&pending.due.track_id);
                        run.timeline.record_result(&pending.due.track_id, SampleResult::Dropped);
                        if availability == Availability::PermissionDenied {
                            run.finish(clock.elapsed(ack.received_at), "recorded_target_permission_revoked");
                        }
                        continue;
                    }
                }
                if ack.unshown || !ack.presented || ack.window_refused {
                    model_unknown(&mut snapshot);
                }
                snapshot.revision = format!("{}-{}", pending.recording_id, pending.due.sequence);
                snapshot.sampled_at_unix_ms = clock.unix(start.saturating_add(pending.due.elapsed_us));
                pending.due.source_event = Some(source_event(&pending.due, ack, acknowledged_us, received_us));
                run.store_sample(
                    pending.due,
                    &pending.track,
                    Ok(snapshot),
                    report,
                    snapshot_us.saturating_add(micros(spent)),
                );
            }
        }
        // If the renderer has no pending result, all unmatched submissions
        // are explicitly missing. Also bound our retained model snapshots
        // independently when the worker stalls or a notification is lost.
        let retain = results.pending.min(MAX_PENDING_FRAMES);
        while self.rendered_frames.frames.len() > retain {
            let Some(index) = self.rendered_frames.frames.keys().next().copied() else {
                break;
            };
            self.drop_rendered_frame(index);
        }
    }
}

fn source_event(due: &recording::Due, ack: PrimaryFrameAck, acknowledged_us: u64, received_us: u64) -> recording::SourceEvent {
    recording::SourceEvent::RenderedFrame {
        frame_index: ack.index,
        submitted_us: due.elapsed_us,
        acknowledged_us,
        received_us,
        presented: ack.presented,
        unshown: ack.unshown,
        window_refused: ack.window_refused,
    }
}
