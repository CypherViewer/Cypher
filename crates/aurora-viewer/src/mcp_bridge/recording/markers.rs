//! Timestamped local marker annotations in the existing append-only journal.
use super::*;
use folderstorm_mcp_bridge::recording::{Marker, Severity};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct MarkArgs {
    viewer_session: String,
    recording_id: String,
    client_request_id: String,
    elapsed_us: Option<u64>,
    text: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    severity: Severity,
    exclusion_reason: Option<String>,
}
#[derive(Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum EventKind {
    #[default]
    Markers,
    Controls,
    ScriptDiagnostics,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EventArgs {
    viewer_session: String,
    recording_id: String,
    #[serde(default)]
    start_us: u64,
    end_us: Option<u64>,
    #[serde(default)]
    after_sequence: u64,
    tag: Option<String>,
    severity: Option<Severity>,
    #[serde(default)]
    kind: EventKind,
    #[serde(default = "default_limit")]
    limit: usize,
}

fn default_limit() -> usize {
    32
}

pub(super) struct EvictedMarker {
    fingerprint: Vec<u8>,
    sequence: u64,
}

fn fingerprint(request: &MarkArgs) -> Result<Vec<u8>, ToolError> {
    let bytes = serde_json::to_vec(request).map_err(|_| err(ErrorCode::Internal, "could not identify marker request"))?;
    Ok(Sha256::digest(bytes).to_vec())
}

pub(super) struct SavedMarker {
    request: MarkArgs,
    marker: Marker,
}

impl SavedMarker {
    pub(super) fn elapsed_us(&self) -> u64 {
        self.marker.elapsed_us
    }

    pub(super) fn evicted_receipt(&self) -> Result<(String, EvictedMarker), ToolError> {
        let fingerprint = fingerprint(&self.request)?;
        Ok((
            self.request.client_request_id.clone(),
            EvictedMarker {
                fingerprint,
                sequence: self.marker.sequence,
            },
        ))
    }

    pub(super) fn export_metadata(&self, start: u64, end: u64, committed: u64) -> Option<Value> {
        let marker = &self.marker;
        (marker.sequence<=committed && (start..=end).contains(&marker.elapsed_us)).then(||json!({"sequence":marker.sequence,"elapsed_us":marker.elapsed_us,"submitted_us":marker.submitted_us,"severity":marker.severity,"has_exclusion":marker.exclusion_reason.is_some()}))
    }

    pub(super) fn anchor(&self, sequence: u64, committed: u64) -> Option<u64> {
        (self.marker.sequence == sequence && sequence <= committed).then_some(self.marker.elapsed_us)
    }
}

fn valid_text(value: &str, maximum: usize) -> bool {
    !value.trim().is_empty() && value.len() <= maximum && !value.chars().any(char::is_control)
}

fn marker_reply(run: &Run, marker: &Marker) -> Value {
    json!({"recording_id":run.manifest.recording_id,"marker":marker,
        "committed":marker.sequence <= run.writer.status().markers_written})
}

impl Recordings {
    pub(super) fn mark(&mut self, args: &Value, cx: &Ctx, elapsed: u64) -> Result<Value, ToolError> {
        let request: MarkArgs = decode(args)?;
        session(cx, &request.viewer_session)?;
        if request.client_request_id.is_empty()
            || request.client_request_id.len() > 128
            || !request
                .client_request_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        {
            return Err(invalid("invalid client_request_id"));
        }
        if !valid_text(&request.text, recording::MAX_MARKER_TEXT)
            || request.tags.len() > 8
            || request.tags.iter().collect::<BTreeSet<_>>().len() != request.tags.len()
            || request.tags.iter().any(|tag| !valid_text(tag, 32))
            || request.exclusion_reason.as_deref().is_some_and(|reason| !valid_text(reason, 256))
        {
            return Err(invalid("invalid marker text, tags or exclusion reason"));
        }
        let run = self
            .runs
            .get_mut(&request.recording_id)
            .ok_or_else(|| err(ErrorCode::NotFound, "recording not found in this viewer session"))?;
        if run.deletion.is_some() {
            return Err(err(ErrorCode::Busy, "recording is being deleted"));
        }
        run.prune_rolling();
        if let Some(expired) = run.evicted_markers.get(&request.client_request_id) {
            if expired.fingerprint != fingerprint(&request)? {
                return Err(err(ErrorCode::Conflict, "marker request id was used with different arguments"));
            }
            return Ok(json!({"recording_id":request.recording_id,"sequence":expired.sequence,
                "marker_evicted":true,"committed":true,"retained_start_us":run.retention_start()}));
        }
        if let Some(saved) = run
            .markers
            .iter()
            .find(|saved| saved.request.client_request_id == request.client_request_id)
        {
            if saved.request != request {
                return Err(err(ErrorCode::Conflict, "marker request id was used with different arguments"));
            }
            return Ok(marker_reply(run, &saved.marker));
        }
        if run.timeline.phase != Phase::Running {
            return Err(err(ErrorCode::NotReady, "new markers require a running recording"));
        }
        let started = run
            .timeline
            .started_us
            .ok_or_else(|| err(ErrorCode::NotReady, "recording has not started"))?;
        let submitted_us = elapsed.saturating_sub(started);
        let elapsed_us = request.elapsed_us.unwrap_or(submitted_us);
        if elapsed_us > submitted_us || submitted_us > run.timeline.config.duration_ms * 1000 {
            return Err(invalid("marker time must refer to captured elapsed time"));
        }
        if run.retention_start().is_some_and(|cutoff| elapsed_us < cutoff) {
            return Err(err(ErrorCode::NotFound, "marker time is outside retained recording history"));
        }
        if run.marker_count >= recording::MAX_MARKERS as u64 {
            return Err(err(ErrorCode::Busy, "recording marker limit reached"));
        }
        let marker = Marker {
            sequence: run.marker_count + 1,
            elapsed_us,
            submitted_us,
            origin: "mcp".into(),
            text: request.text.clone(),
            tags: request.tags.clone(),
            severity: request.severity,
            exclusion_reason: request.exclusion_reason.clone(),
        };
        if run.writer.enqueue(JournalEvent::Marker { marker: marker.clone() }) != Enqueue::Queued {
            return Err(err(ErrorCode::Busy, "recording writer cannot accept marker"));
        }
        let reply = marker_reply(run, &marker);
        run.marker_count = marker.sequence;
        run.markers.push(SavedMarker { request, marker });
        Ok(reply)
    }

    pub(super) fn events(&self, args: &Value, cx: &Ctx, objects: &Objects) -> Result<Value, ToolError> {
        let request: EventArgs = decode(args)?;
        session(cx, &request.viewer_session)?;
        let end_us = request.end_us.unwrap_or(recording::MAX_DURATION_MS * 1000);
        if request.start_us > end_us
            || end_us > recording::MAX_DURATION_MS * 1000
            || !(1..=64).contains(&request.limit)
            || request.tag.as_deref().is_some_and(|tag| !valid_text(tag, 32))
        {
            return Err(invalid("invalid marker interval or page"));
        }
        let run = self
            .runs
            .get(&request.recording_id)
            .ok_or_else(|| err(ErrorCode::NotFound, "recording not found in this viewer session"))?;
        if run.deletion.is_some() {
            return Err(err(ErrorCode::Busy, "recording is being deleted"));
        }
        if request.kind == EventKind::Controls {
            if request.tag.is_some() || request.severity.is_some() {
                return Err(invalid("tag and severity filters only apply to markers"));
            }
            let mut page = run.controls.page(
                request.start_us,
                end_us,
                request.after_sequence,
                request.limit,
                run.writer.status().control_events_written,
            );
            page["recording_id"] = json!(request.recording_id);
            page["retained_start_us"] = json!(run.retention_start());
            page["capture_enabled"] = json!(run.timeline.config.capture_controls);
            return Ok(page);
        }
        if request.kind == EventKind::ScriptDiagnostics {
            if request.tag.is_some() || request.severity.is_some() {
                return Err(invalid("tag and severity filters only apply to markers"));
            }
            run.diagnostics.authorize(cx, objects)?;
            let mut page = run.diagnostics.page(
                request.start_us,
                end_us,
                request.after_sequence,
                request.limit,
                run.writer.status().script_diagnostics_written,
            );
            page["recording_id"] = json!(request.recording_id);
            page["retained_start_us"] = json!(run.retention_start());
            return Ok(page);
        }
        let mut matches = run.markers.iter().map(|saved| &saved.marker).filter(|marker| {
            marker.sequence > request.after_sequence
                && (request.start_us..=end_us).contains(&marker.elapsed_us)
                && request.tag.as_ref().is_none_or(|tag| marker.tags.contains(tag))
                && request.severity.is_none_or(|severity| marker.severity == severity)
        });
        let committed_count = run.writer.status().markers_written;
        let mut last = None;
        let events: Vec<_> = matches
            .by_ref()
            .take(request.limit)
            .map(|marker| {
                last = Some(marker.sequence);
                json!({"marker":marker,"committed":marker.sequence <= committed_count})
            })
            .collect();
        let truncated = matches.next().is_some();
        Ok(json!({"recording_id":request.recording_id,"events":events,"truncated":truncated,
            "retained_start_us":run.retention_start(),
            "next_after_sequence":if truncated {last} else {None},"last_sequence":last}))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TriggerArgs {
    viewer_session: String,
    recording_id: String,
    action: String,
    rules: Option<Vec<folderstorm_mcp_bridge::recording_triggers::ConfigRule>>,
}

impl Run {
    pub(super) fn flush_trigger_markers(&mut self, elapsed_us: u64) {
        let retained_start = self.retention_start();
        for window in &self.triggers.windows()[self.trigger_markers..] {
            if retained_start.is_some_and(|cutoff| window.triggered_us < cutoff) {
                self.trigger_markers += 1;
                continue;
            }
            if self.marker_count >= recording::MAX_MARKERS as u64 {
                break;
            }
            let request = MarkArgs {
                viewer_session: self.manifest.viewer_session.clone(),
                recording_id: self.manifest.recording_id.clone(),
                client_request_id: format!("trigger-{}", window.sequence),
                elapsed_us: Some(window.triggered_us),
                text: format!("Trigger {}: window {}..{} us", window.rule_id, window.begin_us, window.end_us),
                tags: vec!["trigger".into(), window.rule_id.clone()],
                severity: Severity::Info,
                exclusion_reason: None,
            };
            let marker = Marker {
                sequence: self.marker_count + 1,
                elapsed_us: window.triggered_us,
                submitted_us: elapsed_us,
                origin: "trigger".into(),
                text: request.text.clone(),
                tags: request.tags.clone(),
                severity: request.severity,
                exclusion_reason: None,
            };
            if self.writer.enqueue(JournalEvent::Marker { marker: marker.clone() }) != Enqueue::Queued {
                break;
            }
            self.marker_count = marker.sequence;
            self.queued_trigger_markers.insert(window.sequence);
            self.markers.push(SavedMarker { request, marker });
            self.trigger_markers += 1;
        }
    }
}
impl Recordings {
    pub(super) fn trigger_call(&mut self, args: &Value, cx: &Ctx, elapsed: u64) -> Result<Value, ToolError> {
        let request: TriggerArgs = decode(args)?;
        session(cx, &request.viewer_session)?;
        let run = self
            .runs
            .get_mut(&request.recording_id)
            .ok_or_else(|| err(ErrorCode::NotFound, "recording not found"))?;
        if run.deletion.is_some() {
            return Err(err(ErrorCode::Busy, "recording is being deleted"));
        }
        match request.action.as_str() {
            "arm" if matches!(run.timeline.phase, Phase::Created | Phase::Scheduled | Phase::Running) => run
                .triggers
                .arm(
                    request.rules.ok_or_else(|| invalid("trigger rules required"))?,
                    &run.timeline.config,
                )
                .map_err(invalid)?,
            "arm" => return Err(err(ErrorCode::NotReady, "recording is no longer active")),
            "disarm" => run.triggers.disarm(),
            "status" => {}
            _ => return Err(invalid("unknown trigger action")),
        }
        let relative = run
            .timeline
            .stopped_us
            .unwrap_or(elapsed)
            .saturating_sub(run.timeline.started_us.unwrap_or(elapsed));
        let retained_start = run.retention_start();
        let windows = run
            .triggers
            .windows()
            .iter()
            .map(|window| {
                json!({
                    "window":window,"post_available_us":window.end_us.min(relative),"post_complete":relative>=window.end_us,
                    "coverage_basis":"queued_original_samples; verify committed values via query",
                    "marker_queued":run.queued_trigger_markers.contains(&window.sequence),
                    "prehistory_retained":retained_start.is_none_or(|cutoff| cutoff <= window.begin_us),
                    "window_retained":retained_start.is_none_or(|cutoff| cutoff <= window.end_us)
                })
            })
            .collect::<Vec<_>>();
        Ok(
            json!({"recording_id":request.recording_id,"armed":run.triggers.active(),"windows":windows,"dropped_windows":run.triggers.dropped_windows(),"active_burst_baselines":run.burst_baselines,"burst_error":run.burst_error,"storage":run.writer.status(),"retention":if run.timeline.config.rolling_retention_ms.is_some() {"rolling_journal"} else {"bounded_original_journal"},"retained_start_us":retained_start}),
        )
    }
}
