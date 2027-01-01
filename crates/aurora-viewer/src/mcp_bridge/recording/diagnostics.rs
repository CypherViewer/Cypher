//! Opt-in, typed script-reported observations from the bounded owner-only feed.
use super::*;
use crate::mcp_bridge::{objects::Scene, script_feed};
use folderstorm_mcp_bridge::recording::{MAX_SCRIPT_DIAGNOSTICS, ScriptDiagnosticEvent};

#[derive(Default)]
pub(super) struct Trace {
    sources: Vec<Uuid>,
    cursor: Option<(String, u64)>,
    events: VecDeque<ScriptDiagnosticEvent>,
    accepted: u64,
    previous: BTreeMap<(Uuid, u16), (u64, u64)>,
    malformed: u64,
    feed_lines_lost: u64,
    pending_feed_loss: u64,
    feed_resets: u64,
    feed_unavailable: bool,
    unauthorized_sources: u64,
    queue_drops: u64,
    capacity_drops: u64,
    unprocessed_feed_lines_at_stop: u64,
}

impl Trace {
    pub(super) fn new(config: &Config, cx: &Ctx, objects: &Objects) -> Result<Self, ToolError> {
        let sources = config
            .script_diagnostics
            .iter()
            .map(|id| Uuid::parse_str(id).map_err(|_| invalid("script diagnostic source must be a UUID")))
            .collect::<Result<Vec<_>, _>>()?;
        if sources.iter().collect::<std::collections::BTreeSet<_>>().len() != sources.len() {
            return Err(invalid("script diagnostic source UUIDs must be distinct"));
        }
        let trace = Self {
            sources,
            ..Self::default()
        };
        trace.authorize(cx, objects)?;
        Ok(trace)
    }

    pub(super) fn enabled(&self) -> bool {
        !self.sources.is_empty()
    }

    pub(super) fn authorize(&self, cx: &Ctx, objects: &Objects) -> Result<(), ToolError> {
        if self.enabled() {
            for &source in &self.sources {
                objects.diagnostic_owner(&cx.objects, source)?;
            }
        }
        Ok(())
    }

    pub(super) fn arm(&mut self) -> Result<(), ToolError> {
        if self.enabled() {
            self.cursor = Some(script_feed::mark().ok_or_else(|| err(ErrorCode::NotReady, "owner-only script feed is not capturing"))?);
        }
        Ok(())
    }

    pub(super) fn poll(&mut self, objects: &Objects, scene: &Scene, clock: &ClockAnchor, start: u64, duration_us: u64, writer: &Writer) {
        let Some((epoch, from)) = self.cursor.as_ref() else { return };
        let Some((current_epoch, next)) = script_feed::mark() else {
            self.feed_unavailable = true;
            return;
        };
        if &current_epoch != epoch {
            self.feed_resets = self.feed_resets.saturating_add(1);
            self.cursor = Some((current_epoch, next));
            self.previous.clear();
            return;
        }
        if next == *from {
            return;
        }
        let authorized: Vec<_> = self
            .sources
            .iter()
            .copied()
            .filter(|source| objects.diagnostic_owner(scene, *source).is_ok())
            .collect();
        self.unauthorized_sources = self
            .unauthorized_sources
            .saturating_add((self.sources.len() - authorized.len()) as u64);
        let Some(page) = script_feed::diagnostics_since(epoch, *from, &authorized) else {
            return;
        };
        self.cursor = Some((current_epoch, page.next));
        self.feed_lines_lost = self.feed_lines_lost.saturating_add(page.dropped_lines);
        self.pending_feed_loss = self.pending_feed_loss.saturating_add(page.dropped_lines);
        self.malformed = self.malformed.saturating_add(page.malformed);
        for sample in page.samples {
            let receipt = clock.elapsed(sample.received);
            let Some(elapsed_us) = receipt.checked_sub(start).filter(|elapsed| *elapsed <= duration_us) else {
                continue;
            };
            let diagnostic = sample.diagnostic;
            let key = (sample.object, diagnostic.link_number);
            let current = (diagnostic.source_sequence, diagnostic.source_clock_us);
            let previous = self.previous.get(&key).copied();
            let sequence_nonmonotonic = previous.is_some_and(|prior| current.0 <= prior.0);
            let source_clock_regressed = previous.is_some_and(|prior| current.1 < prior.1);
            let missing_source_sequences = previous
                .filter(|_| !sequence_nonmonotonic && !source_clock_regressed)
                .map(|prior| current.0.saturating_sub(prior.0).saturating_sub(1));
            if !sequence_nonmonotonic || source_clock_regressed {
                self.previous.insert(key, current);
            }
            if self.events.len() >= MAX_SCRIPT_DIAGNOSTICS {
                self.capacity_drops = self.capacity_drops.saturating_add(1);
                continue;
            }
            let event = ScriptDiagnosticEvent {
                sequence: self.accepted.saturating_add(1),
                elapsed_us,
                object_id: sample.object.to_string(),
                diagnostic,
                missing_source_sequences,
                sequence_nonmonotonic,
                source_clock_regressed,
                feed_lines_lost_before: self.pending_feed_loss,
            };
            if writer.enqueue(JournalEvent::ScriptDiagnostic { event: event.clone() }) == Enqueue::Queued {
                self.pending_feed_loss = 0;
                self.accepted = event.sequence;
                self.events.push_back(event);
            } else {
                self.queue_drops = self.queue_drops.saturating_add(1);
            }
        }
    }

    pub(super) fn finish(&mut self) {
        if let Some((epoch, from)) = self.cursor.take()
            && let Some((current, next)) = script_feed::mark()
            && epoch == current
        {
            self.unprocessed_feed_lines_at_stop = next.saturating_sub(from);
        }
    }

    pub(super) fn prune_before(&mut self, cutoff: u64) {
        self.events.retain(|event| event.elapsed_us >= cutoff);
    }

    pub(super) fn status(&self) -> Value {
        json!({"capture_enabled":self.enabled(),"accepted_events":self.accepted,"retained_events":self.events.len(),"malformed":self.malformed,
            "feed_lines_lost":self.feed_lines_lost,"feed_resets":self.feed_resets,"feed_unavailable":self.feed_unavailable,
            "unauthorized_source_checks":self.unauthorized_sources,"queue_drops":self.queue_drops,
            "capacity_drops":self.capacity_drops,"unprocessed_feed_lines_at_stop":self.unprocessed_feed_lines_at_stop,
            "source":"script_reported","source_clock":"script_elapsed_us","clock_alignment":"unknown",
            "clock_offset_us":null,"clock_drift_ppm":null})
    }

    pub(super) fn selected(&self, source: Uuid) -> bool {
        self.sources.contains(&source)
    }

    pub(super) fn portable_page(
        &self,
        source: Uuid,
        start: u64,
        end: u64,
        after: u64,
        committed: u64,
    ) -> super::portable_events::EventPage<super::portable_events::Diagnostic> {
        let enabled = self.selected(source);
        let id = source.to_string();
        let events = self
            .events
            .iter()
            .filter(|event| {
                enabled
                    && event.object_id == id
                    && event.sequence > after
                    && event.sequence <= committed
                    && (start..=end).contains(&event.elapsed_us)
            })
            .map(super::portable_events::Diagnostic::from_event);
        super::portable_events::EventPage::collect(
            super::portable_events::Source::ScriptReported,
            enabled,
            after,
            events,
            super::portable_events::Diagnostic::sequence,
        )
    }

    pub(super) fn page(&self, start: u64, end: u64, after: u64, limit: usize, committed: u64) -> Value {
        let mut matches = self
            .events
            .iter()
            .filter(|event| event.sequence > after && (start..=end).contains(&event.elapsed_us));
        let mut last = None;
        let events: Vec<_> = matches
            .by_ref()
            .take(limit)
            .map(|event| {
                last = Some(event.sequence);
                json!({"script_diagnostic":event,"committed":event.sequence <= committed})
            })
            .collect();
        let truncated = matches.next().is_some();
        json!({"kind":"script_diagnostics","events":events,"truncated":truncated,
            "next_after_sequence":if truncated {last} else {None},"last_sequence":last,"status":self.status()})
    }
}
