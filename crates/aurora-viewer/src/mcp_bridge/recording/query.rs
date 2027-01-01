//! Bounded asynchronous reconstruction of a currently authorized track.
use super::*;
use folderstorm_mcp_bridge::object_properties::field_spec;
use folderstorm_mcp_bridge::recording::TrackConfig;
use folderstorm_mcp_bridge::recording_store::WindowRequest;
use folderstorm_mcp_bridge::server::Pending;
use std::collections::BTreeSet;
use std::io;
use std::time::Duration;

const MAX_PAGE_BYTES: usize = 1024 * 1024;
const WAIT: Duration = Duration::from_secs(25);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryArgs {
    viewer_session: String,
    recording_id: String,
    track_id: String,
    start_us: u64,
    end_us: u64,
    #[serde(default)]
    after_sequence: Option<u64>,
    #[serde(default = "default_limit")]
    limit: usize,
    fields: Option<Vec<String>>,
    summary: Option<super::summary::Request>,
    format: Option<super::export::Format>,
    #[serde(default)]
    include_events: bool,
    #[serde(default)]
    control_after_sequence: u64,
    #[serde(default)]
    script_after_sequence: u64,
    include_camera: Option<CameraExport>,
    #[serde(default)]
    camera_after_sequence: u64,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CameraExport {
    Metadata,
    Images,
}

fn default_limit() -> usize {
    8
}

pub(super) struct QueryWait {
    pub(super) recording_ids: Vec<String>,
    pub(super) call: Option<Pending>,
    pub(super) tracks: Vec<TrackConfig>,
    pub(super) camera: Option<recording::CameraConfig>,
    pub(super) diagnostic_source: Option<Uuid>,
    pub(super) receiver: mpsc::Receiver<io::Result<Value>>,
    pub(super) deadline: Instant,
}

pub(super) fn authorize(objects: &mut Objects, world: &World, track: &TrackConfig, now: Instant) -> Result<(), ToolError> {
    if world.rlva.has("showloc") {
        return Err(err(
            ErrorCode::PermissionDenied,
            "location privacy restriction prevents recording retrieval",
        ));
    }
    if !Building::recording_probe_targets_authorized(objects, world, track) {
        return Err(err(
            ErrorCode::PermissionDenied,
            "one or more recorded probe targets are no longer authorized",
        ));
    }
    let current = Building::recording_snapshot(objects, world, track, "query-auth", 0, now).map_err(|availability| match availability {
        Availability::Pending => err(ErrorCode::NotReady, "current object properties are pending"),
        _ => err(ErrorCode::PermissionDenied, "recorded object is no longer available to this viewer"),
    })?;
    for path in &track.fields {
        let name_or_identity = matches!(
            path.as_str(),
            "object.name" | "object.description" | "object.creator_id" | "object.owner_id" | "object.group_id"
        );
        if name_or_identity && (world.rlva.has("shownames") || world.rlva.has("shownametags")) {
            return Err(err(
                ErrorCode::PermissionDenied,
                "current name privacy restriction prevents this field",
            ));
        }
        let requires_current_value = name_or_identity
            || matches!(
                path.as_str(),
                "permissions.base"
                    | "permissions.owner"
                    | "permissions.next_owner"
                    | "permissions.group_share"
                    | "permissions.everyone_move"
                    | "permissions.everyone_copy"
            );
        if current
            .fields
            .get(path)
            .is_some_and(|value| value.availability == Availability::PermissionDenied)
            || current
                .faces
                .values()
                .filter_map(|values| values.get(path))
                .any(|value| value.availability == Availability::PermissionDenied)
            || (requires_current_value
                && current
                    .fields
                    .get(path)
                    .is_none_or(|value| value.availability != Availability::Available))
        {
            return Err(err(
                ErrorCode::PermissionDenied,
                "one or more selected historical fields are no longer authorized",
            ));
        }
    }
    Ok(())
}

fn read_page(root: PathBuf, request: QueryArgs, track: TrackConfig, finalized: bool) -> io::Result<Value> {
    if let Some(summary) = &request.summary {
        return super::summary::read(
            &root,
            &request.recording_id,
            &track,
            request.start_us,
            request.end_us,
            summary,
            finalized,
        );
    }
    let window = recording_store::read_track_window(
        &root,
        &request.recording_id,
        &request.track_id,
        WindowRequest {
            start_us: request.start_us,
            end_us: request.end_us,
            limit: request.limit,
            after_sequence: request.after_sequence,
        },
    )?;
    let fields: BTreeSet<_> = track.fields.iter().map(String::as_str).collect();
    let object = Uuid::parse_str(&track.object_id).map_err(io::Error::other)?;
    let mut samples = Vec::with_capacity(request.limit);
    let mut total = 0usize;
    let mut last_sequence = None;
    let mut truncated = window.truncated;
    let retained_start_us = window.retained_start_us;
    for mut sample in window.samples {
        if let Some(snapshot) = &mut sample.snapshot {
            if Uuid::parse_str(&snapshot.object_id).ok() != Some(object) {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "recording object mismatch"));
            }
            snapshot.extra.clear();
            snapshot.fields.retain(|path, _| fields.contains(path.as_str()));
            snapshot.faces.retain(|face, values| {
                values.retain(|path, _| fields.contains(path.as_str()));
                (track.faces.is_empty() || track.faces.contains(face)) && !values.is_empty()
            });
            for value in snapshot
                .fields
                .values_mut()
                .chain(snapshot.faces.values_mut().flat_map(|values| values.values_mut()))
            {
                value.extra.clear();
            }
        }
        let sequence = sample.timing.sequence;
        let encoded = serde_json::to_vec(&sample).map_err(io::Error::other)?;
        if total.saturating_add(encoded.len()) > MAX_PAGE_BYTES {
            if samples.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "recording sample exceeds query page limit",
                ));
            }
            truncated = true;
            break;
        }
        total += encoded.len();
        samples.push(serde_json::from_slice::<Value>(&encoded).map_err(io::Error::other)?);
        last_sequence = Some(sequence);
    }
    Ok(json!({
        "recording_id":request.recording_id,"track_id":request.track_id,
        "start_us":request.start_us,"end_us":request.end_us,"after_sequence":request.after_sequence,
        "storage_finalized_at_request":finalized,"samples":samples,"truncated":truncated,
        "retained_start_us":retained_start_us,"history_evicted":retained_start_us.is_some_and(|cutoff|request.start_us<cutoff),
        "last_sequence":last_sequence, "next_after_sequence":if truncated {last_sequence} else {None}
    }))
}

impl Recordings {
    pub(crate) fn start_query(&mut self, call: Pending, objects: &mut Objects, cx: &Ctx, now: Instant, allow_camera: bool) {
        match self.prepare_query(&call.arguments, call.tool == tool::EXPORT, objects, cx, now, allow_camera) {
            Ok(mut query) => {
                query.call = Some(call);
                self.query = Some(query);
            }
            Err(error) => call.answer(Err(error)),
        }
    }

    fn prepare_query(
        &self,
        args: &Value,
        exporting: bool,
        objects: &mut Objects,
        cx: &Ctx,
        now: Instant,
        allow_camera: bool,
    ) -> Result<QueryWait, ToolError> {
        let request: QueryArgs = decode(args)?;
        session(cx, &request.viewer_session)?;
        if exporting != request.format.is_some() {
            return Err(invalid("choose an export format only for recording_export"));
        }
        if request.include_camera.is_some() && (!matches!(request.format, Some(super::export::Format::Archive)) || !allow_camera) {
            return Err(err(
                ErrorCode::PermissionDenied,
                "camera export requires archive format and Camera Allow",
            ));
        }
        if request.camera_after_sequence != 0 && request.include_camera.is_none() {
            return Err(invalid("camera cursor requires camera export"));
        }
        if request.include_events && !matches!(request.format, Some(super::export::Format::Archive)) {
            return Err(invalid("portable events require archive format"));
        }
        if !request.include_events && (request.control_after_sequence != 0 || request.script_after_sequence != 0) {
            return Err(invalid("event cursors require include_events"));
        }
        if self.query.is_some() {
            return Err(err(ErrorCode::Busy, "only one recording query can run per viewer session"));
        }
        if request.start_us > request.end_us
            || request.end_us > recording::MAX_DURATION_MS * 1000
            || !(1..=tool::MAX_QUERY_SAMPLES).contains(&request.limit)
        {
            return Err(invalid("invalid recording query window or page limit"));
        }
        let run = self.runs.get(&request.recording_id);
        if run.is_none() && (exporting || request.include_events || request.include_camera.is_some()) {
            return Err(err(
                ErrorCode::NotAllowed,
                "recovered recordings support authorized property and summary queries only",
            ));
        }
        let (root, mut track, finalized) = if let Some(run) = run {
            if run.deletion.is_some() || !run.writer.status().ready {
                return Err(err(ErrorCode::Busy, "recording storage is not ready to query"));
            }
            let track = run
                .timeline
                .track(&request.track_id)
                .cloned()
                .ok_or_else(|| err(ErrorCode::NotFound, "recording track not found"))?;
            let root = self
                .root
                .clone()
                .ok_or_else(|| err(ErrorCode::Internal, "missing recording root"))?;
            (root, track, run.writer.status().finalized)
        } else {
            self.recovery.query_source(&request.recording_id, &request.track_id)?
        };
        if let Some(fields) = &request.fields {
            if fields.is_empty()
                || fields.len() > recording::MAX_FIELDS
                || fields.iter().collect::<BTreeSet<_>>().len() != fields.len()
                || fields
                    .iter()
                    .any(|field| !track.fields.contains(field) || field_spec(field).is_none())
            {
                return Err(invalid("query fields must be a unique subset of recorded fields"));
            }
            track.fields.clone_from(fields);
        }
        if exporting && (track.fields.iter().any(|field| !super::export::safe_field(field)) || request.fields.is_none()) {
            return Err(invalid("export requires an explicit numeric, vector or boolean field subset"));
        }
        if let Some(summary) = &request.summary {
            if exporting || request.fields.is_some() || request.after_sequence.is_some() {
                return Err(invalid(
                    "summary cannot be combined with archive export or raw page field or cursor selections",
                ));
            }
            summary.validate(&track, request.start_us, request.end_us)?;
            track.fields = summary.required_fields();
            if let Some(face) = summary.face {
                track.faces = vec![face];
            }
        }
        let world = cx.objects.world.ok_or_else(|| err(ErrorCode::NotReady, "viewer world not ready"))?;
        authorize(objects, world, &track, now)?;
        let recording_id = request.recording_id.clone();
        let worker_track = track.clone();
        let format = request.format;
        let mut context = run.filter(|_| exporting).map(|run| {
            let committed_markers = run.writer.status().markers_written;
            json!({"viewer_version":aurora_version::version(),"fields":track.fields,"faces":track.faces,"cadence":track.cadence,
            "markers":run.markers.iter().filter_map(|marker| marker.export_metadata(request.start_us,request.end_us,committed_markers)).collect::<Vec<_>>() })
        });
        let camera = if let Some(mode) = request.include_camera {
            let run = run.ok_or_else(|| err(ErrorCode::NotAllowed, "recovered camera export is unavailable"))?;
            let camera = run
                .timeline
                .config
                .camera
                .as_ref()
                .ok_or_else(|| err(ErrorCode::NotFound, "recording has no camera track"))?;
            super::camera_track::config_access(objects, world, camera, now)?;
            if let Some(context) = &mut context {
                context["camera"] = run.camera.portable_page(
                    request.start_us,
                    request.end_us,
                    request.camera_after_sequence,
                    matches!(mode, CameraExport::Images),
                    run.writer.status().camera_frames_written,
                );
            }
            Some(camera.clone())
        } else {
            None
        };
        let diagnostic_source = if request.include_events {
            let run = run.ok_or_else(|| err(ErrorCode::NotAllowed, "recovered event export is unavailable"))?;
            let source = Uuid::parse_str(&track.object_id).map_err(|_| invalid("invalid recorded diagnostic source"))?;
            let diagnostic_source = run.diagnostics.selected(source).then_some(source);
            if let Some(source) = diagnostic_source {
                objects.diagnostic_owner(&cx.objects, source)?;
            }
            let storage = run.writer.status();
            if let Some(context) = &mut context {
                context["events"] = json!(super::portable_events::PortableEvents {
                    controls: run.controls.portable_page(
                        run.timeline.config.capture_controls,
                        request.start_us,
                        request.end_us,
                        request.control_after_sequence,
                        storage.control_events_written
                    ),
                    script_diagnostics: run.diagnostics.portable_page(
                        source,
                        request.start_us,
                        request.end_us,
                        request.script_after_sequence,
                        storage.script_diagnostics_written
                    ),
                });
            }
            diagnostic_source
        } else {
            None
        };
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("cypher-recording-query".into())
            .spawn(move || {
                let result = read_page(root, request, worker_track, finalized).and_then(|page| match (format, context) {
                    (Some(format), Some(context)) => super::export::encode(page, format, context),
                    _ => Ok(page),
                });
                let _ = sender.send(result);
            })
            .map_err(|_| err(ErrorCode::Internal, "could not start recording query worker"))?;
        Ok(QueryWait {
            recording_ids: vec![recording_id],
            call: None,
            tracks: vec![track],
            camera,
            diagnostic_source,
            receiver,
            deadline: now + WAIT,
        })
    }

    pub(super) fn poll_query(&mut self, objects: &mut Objects, world: &World, allow_read: bool, allow_camera: bool, now: Instant) {
        let Some(mut query) = self.query.take() else { return };
        if (!allow_read || now >= query.deadline)
            && let Some(call) = query.call.take()
        {
            let error = if allow_read {
                err(ErrorCode::Timeout, "recording window query timed out")
            } else {
                err(ErrorCode::PermissionDenied, "read permission revoked during recording query")
            };
            call.answer(Err(error));
        }
        match query.receiver.try_recv() {
            Ok(result) => {
                if let Some(call) = query.call.take() {
                    let camera_access = query.camera.as_ref().map_or(Ok(()), |mode| {
                        if allow_camera {
                            super::camera_track::config_access(objects, world, mode, now)
                        } else {
                            Err(err(ErrorCode::PermissionDenied, "camera access revoked during export"))
                        }
                    });
                    let result = camera_access
                        .and_then(|()| query.tracks.iter().try_for_each(|track| authorize(objects, world, track, now)))
                        .and_then(|()| {
                            query.diagnostic_source.map_or(Ok(()), |source| {
                                objects.diagnostic_owner(
                                    &super::super::objects::Scene {
                                        world: Some(world),
                                        props: &[],
                                    },
                                    source,
                                )
                            })
                        })
                        .and_then(|()| {
                            result.map_err(|failure| {
                                if failure.kind() == io::ErrorKind::WouldBlock {
                                    err(ErrorCode::Busy, "retention advanced while preparing the export; retry the query")
                                } else {
                                    err(ErrorCode::Internal, "could not reconstruct recorded window")
                                }
                            })
                        });
                    call.answer(result);
                }
            }
            Err(mpsc::TryRecvError::Empty) => self.query = Some(query),
            Err(mpsc::TryRecvError::Disconnected) => {
                if let Some(call) = query.call.take() {
                    call.answer(Err(err(ErrorCode::Internal, "recording query worker stopped")));
                }
            }
        }
    }
}
