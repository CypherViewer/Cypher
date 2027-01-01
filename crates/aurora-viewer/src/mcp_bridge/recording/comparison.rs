//! Compare two authorized recording tracks on a shared elapsed-time grid.
use super::query::{QueryWait, authorize};
use super::*;
use folderstorm_mcp_bridge::object_properties::{ValueKind, field_spec};
use folderstorm_mcp_bridge::recording::TrackConfig;
use folderstorm_mcp_bridge::server::Pending;
use folderstorm_mcp_bridge::trial_comparison::{self, Alignment, Trial};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Anchor {
    Elapsed {
        elapsed_us: u64,
    },
    Marker {
        sequence: u64,
    },
    Control {
        sequence: u64,
    },
    PathDistance {
        start_us: u64,
        end_us: u64,
        distance_m: f64,
        max_gap_us: u64,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Side {
    recording_id: String,
    track_id: String,
    anchor: Anchor,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompareArgs {
    viewer_session: String,
    baseline: Side,
    candidate: Side,
    field: String,
    start_offset_us: i64,
    step_us: u64,
    points: usize,
    max_distance_us: u64,
    tolerance: f64,
    minimum_coverage: f64,
}

struct DistanceAnchor {
    start_us: u64,
    end_us: u64,
    distance_m: f64,
    max_gap_us: u64,
}

struct PreparedSide {
    recording_id: String,
    track: TrackConfig,
    anchor_us: u64,
    window: (u64, u64),
    context: Value,
    distance: Option<DistanceAnchor>,
}

impl Recordings {
    fn compare_side(
        &self,
        side: Side,
        field: &str,
        alignment: Alignment,
        objects: &mut Objects,
        world: &World,
        now: Instant,
    ) -> Result<PreparedSide, ToolError> {
        let run = self
            .runs
            .get(&side.recording_id)
            .ok_or_else(|| err(ErrorCode::NotFound, "recording not found in this viewer session"))?;
        let storage = run.writer.status();
        if run.deletion.is_some() || !storage.finalized {
            return Err(err(ErrorCode::NotReady, "trial comparison requires finalized recordings"));
        }
        let mut track = run
            .timeline
            .track(&side.track_id)
            .cloned()
            .ok_or_else(|| err(ErrorCode::NotFound, "recorded track not found"))?;
        if !track.fields.iter().any(|path| path == field) {
            return Err(invalid("comparison field must be captured in both tracks"));
        }
        let distance = match &side.anchor {
            Anchor::PathDistance {
                start_us,
                end_us,
                distance_m,
                max_gap_us,
            } => {
                if start_us >= end_us || !distance_m.is_finite() || *distance_m < 0.0 || !(50_000..=5_000_000).contains(max_gap_us) {
                    return Err(invalid("invalid path-distance anchor bounds"));
                }
                if !track.fields.iter().any(|path| path == "transform.region_position") {
                    return Err(invalid("path-distance anchor requires recorded transform.region_position"));
                }
                Some(DistanceAnchor {
                    start_us: *start_us,
                    end_us: *end_us,
                    distance_m: *distance_m,
                    max_gap_us: *max_gap_us,
                })
            }
            _ => None,
        };
        track
            .fields
            .retain(|path| path == field || distance.is_some() && path == "transform.region_position");
        track.object_id = Uuid::parse_str(&track.object_id)
            .map_err(|_| invalid("invalid track object identity"))?
            .to_string();
        authorize(objects, world, &track, now)?;
        let (anchor_us, anchor_kind) = match side.anchor {
            Anchor::Elapsed { elapsed_us } => (elapsed_us, "elapsed"),
            Anchor::Marker { sequence } => (
                run.markers
                    .iter()
                    .find_map(|marker| marker.anchor(sequence, storage.markers_written))
                    .ok_or_else(|| err(ErrorCode::NotFound, "committed marker not found"))?,
                "marker",
            ),
            Anchor::Control { sequence } => (
                run.controls
                    .anchor(sequence, storage.control_events_written)
                    .ok_or_else(|| err(ErrorCode::NotFound, "committed control event not found"))?,
                "control",
            ),
            Anchor::PathDistance { start_us, .. } => (start_us, "path_distance"),
        };
        let duration = run
            .timeline
            .started_us
            .zip(run.timeline.stopped_us)
            .map(|(start, end)| end.saturating_sub(start))
            .ok_or_else(|| err(ErrorCode::NotReady, "recording has no completed interval"))?;
        if anchor_us > duration || distance.as_ref().is_some_and(|distance| distance.end_us > duration) {
            return Err(invalid("anchor exceeds recording duration"));
        }
        let window = if distance.is_some() {
            (0, 0)
        } else {
            alignment
                .window(anchor_us)
                .ok_or_else(|| invalid("alignment falls outside valid elapsed time"))?
        };
        let context = json!({"recording_id":side.recording_id,"track_id":side.track_id,"anchor_us":anchor_us,"anchor_kind":anchor_kind,"duration_us":duration,
            "viewer_version":aurora_version::version(),"configuration_revision":run.timeline.configuration_revision,"cadence":track.cadence,"track_stats":run.timeline.stats().get(&track.track_id),"stop_reason":run.timeline.stop_reason});
        Ok(PreparedSide {
            recording_id: side.recording_id,
            track,
            anchor_us,
            window,
            context,
            distance,
        })
    }

    pub(crate) fn start_comparison(&mut self, call: Pending, objects: &mut Objects, cx: &Ctx, now: Instant) {
        match self.prepare_comparison(&call.arguments, objects, cx, now) {
            Ok(mut query) => {
                query.call = Some(call);
                self.query = Some(query);
            }
            Err(error) => call.answer(Err(error)),
        }
    }

    fn prepare_comparison(&self, args: &Value, objects: &mut Objects, cx: &Ctx, now: Instant) -> Result<QueryWait, ToolError> {
        let request: CompareArgs = decode(args)?;
        session(cx, &request.viewer_session)?;
        if self.query.is_some() {
            return Err(err(
                ErrorCode::Busy,
                "only one recording query or comparison can run per viewer session",
            ));
        }
        let spec = field_spec(&request.field)
            .filter(|spec| {
                !spec.face
                    && (matches!(spec.kind, ValueKind::Integer | ValueKind::Number) || trial_comparison::vector_position_field(spec.path))
            })
            .ok_or_else(|| invalid("comparison requires a recorded scalar or a supported region/global position field"))?;
        let alignment = Alignment {
            start_offset_us: request.start_offset_us,
            step_us: request.step_us,
            points: request.points,
            max_distance_us: request.max_distance_us,
            tolerance: request.tolerance,
            minimum_coverage: request.minimum_coverage,
        };
        if !alignment.validate() {
            return Err(invalid("invalid comparison bounds, tolerance or coverage"));
        }
        let world = cx.objects.world.ok_or_else(|| err(ErrorCode::NotReady, "viewer world not ready"))?;
        let baseline = self.compare_side(request.baseline, spec.path, alignment, objects, world, now)?;
        let candidate = self.compare_side(request.candidate, spec.path, alignment, objects, world, now)?;
        let ids = vec![baseline.recording_id.clone(), candidate.recording_id.clone()];
        let tracks = vec![baseline.track.clone(), candidate.track.clone()];
        let root = self
            .root
            .clone()
            .ok_or_else(|| err(ErrorCode::Internal, "missing recording root"))?;
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("cypher-trial-comparison".into())
            .spawn(move || {
                let result = (|| {
                    let resolve = |side: &mut PreparedSide| -> std::io::Result<()> {
                        let Some(distance) = &side.distance else { return Ok(()) };
                        let mut search =
                            trial_comparison::PathDistanceSearch::new(distance.distance_m, distance.start_us, distance.max_gap_us);
                        let visit = recording_store::visit_track_window_with_retention(
                            &root,
                            &side.recording_id,
                            &side.track.track_id,
                            recording_store::WindowRequest {
                                start_us: distance.start_us,
                                end_us: distance.end_us,
                                limit: 4096,
                                after_sequence: None,
                            },
                            |timing, snapshot, _| {
                                search.observe(timing, snapshot, &side.track.object_id);
                                Ok(())
                            },
                        )?;
                        if visit.retained_start_us.is_some_and(|start| start > distance.start_us) {
                            return Err(std::io::Error::other("path-distance anchor begins before retained observations"));
                        }
                        let (anchor, observed) = search
                            .anchor
                            .ok_or_else(|| std::io::Error::other("path-distance anchor not reached with continuous observed positions"))?;
                        side.window = alignment
                            .window(anchor)
                            .ok_or_else(|| std::io::Error::other("path-distance alignment falls outside elapsed bounds"))?;
                        side.anchor_us = anchor;
                        side.context["anchor_us"] = json!(anchor);
                        side.context["path_distance"] = json!({
                            "requested_m": distance.distance_m, "observed_m": observed,
                            "start_us": distance.start_us, "end_us": distance.end_us,
                            "method": "first_observed_distance_crossing",
                        });
                        Ok(())
                    };
                    let mut baseline = baseline;
                    let mut candidate = candidate;
                    resolve(&mut baseline)?;
                    resolve(&mut candidate)?;
                    let read = |side: &PreparedSide| {
                        recording_store::read_track_interval(
                            &root,
                            &side.recording_id,
                            &side.track.track_id,
                            side.window.0,
                            side.window.1,
                            trial_comparison::MAX_WINDOW_SAMPLES,
                        )
                    };
                    let baseline_window = read(&baseline)?;
                    let candidate_window = read(&candidate)?;
                    let mut result = trial_comparison::compare(
                        Trial {
                            window: &baseline_window,
                            object_id: &baseline.track.object_id,
                            anchor_us: baseline.anchor_us,
                        },
                        Trial {
                            window: &candidate_window,
                            object_id: &candidate.track.object_id,
                            anchor_us: candidate.anchor_us,
                        },
                        spec.path,
                        alignment,
                    )
                    .ok_or_else(|| std::io::Error::other("invalid comparison alignment"))?;
                    result["baseline_context"] = baseline.context;
                    result["baseline_context"]["retained_start_us"] = json!(baseline_window.retained_start_us);
                    result["candidate_context"] = candidate.context;
                    result["candidate_context"]["retained_start_us"] = json!(candidate_window.retained_start_us);
                    Ok(result)
                })();
                let _ = sender.send(result);
            })
            .map_err(|_| err(ErrorCode::Internal, "could not start comparison worker"))?;
        Ok(QueryWait {
            camera: None,
            recording_ids: ids,
            call: None,
            tracks,
            diagnostic_source: None,
            receiver,
            deadline: now + std::time::Duration::from_secs(25),
        })
    }
}
