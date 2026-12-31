//! Bounded anonymous committed input and script diagnostic archive pages.
use super::*;
use folderstorm_mcp_bridge::recording::{ControlEvent, ScriptDiagnostic, ScriptDiagnosticEvent};

pub(super) const MAX_EVENTS_PER_KIND: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Source {
    PreparedAgentUpdate,
    ScriptReported,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EventPage<T> {
    source: Source,
    capture_enabled: bool,
    after_sequence: u64,
    next_after_sequence: Option<u64>,
    truncated: bool,
    events: Vec<T>,
}

impl<T> EventPage<T> {
    pub(super) fn collect(
        source: Source,
        capture_enabled: bool,
        after_sequence: u64,
        mut events: impl Iterator<Item = T>,
        sequence: impl Fn(&T) -> u64,
    ) -> Self {
        let events_page: Vec<_> = events.by_ref().take(MAX_EVENTS_PER_KIND).collect();
        let truncated = events.next().is_some();
        let next_after_sequence = if truncated { events_page.last().map(sequence) } else { None };
        Self {
            source,
            capture_enabled,
            after_sequence,
            next_after_sequence,
            truncated,
            events: events_page,
        }
    }

    fn validate(&self, source: Source, start: u64, end: u64, timing: impl Fn(&T) -> (u64, u64)) -> bool {
        if self.source != source || self.events.len() > MAX_EVENTS_PER_KIND || !self.capture_enabled && !self.events.is_empty() {
            return false;
        }
        let mut sequence = self.after_sequence;
        let mut elapsed = start;
        for event in &self.events {
            let (next_sequence, next_elapsed) = timing(event);
            if next_sequence <= sequence || next_elapsed < elapsed || next_elapsed > end {
                return false;
            }
            sequence = next_sequence;
            elapsed = next_elapsed;
        }
        if self.truncated {
            self.events.len() == MAX_EVENTS_PER_KIND && self.next_after_sequence == Some(sequence)
        } else {
            self.next_after_sequence.is_none()
        }
    }
}

/// Intentionally omit the source object UUID. The enclosing archive contains
/// one selected track, so each script observation belongs to that anonymous prim.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Diagnostic {
    sequence: u64,
    elapsed_us: u64,
    diagnostic: ScriptDiagnostic,
    missing_source_sequences: Option<u64>,
    sequence_nonmonotonic: bool,
    source_clock_regressed: bool,
    feed_lines_lost_before: u64,
}

impl Diagnostic {
    pub(super) fn from_event(event: &ScriptDiagnosticEvent) -> Self {
        Self {
            sequence: event.sequence,
            elapsed_us: event.elapsed_us,
            diagnostic: event.diagnostic,
            missing_source_sequences: event.missing_source_sequences,
            sequence_nonmonotonic: event.sequence_nonmonotonic,
            source_clock_regressed: event.source_clock_regressed,
            feed_lines_lost_before: event.feed_lines_lost_before,
        }
    }

    pub(super) fn sequence(&self) -> u64 {
        self.sequence
    }

    fn valid(&self) -> bool {
        self.diagnostic.valid()
            && self
                .missing_source_sequences
                .is_none_or(|gap| gap < self.diagnostic.source_sequence)
            && (!(self.sequence_nonmonotonic || self.source_clock_regressed) || self.missing_source_sequences.is_none())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PortableEvents {
    pub controls: EventPage<ControlEvent>,
    pub script_diagnostics: EventPage<Diagnostic>,
}

impl PortableEvents {
    pub(super) fn validate(&self, start: u64, end: u64) -> Result<(), ToolError> {
        if !self
            .controls
            .validate(Source::PreparedAgentUpdate, start, end, |event| (event.sequence, event.elapsed_us))
            || !self
                .script_diagnostics
                .validate(Source::ScriptReported, start, end, |event| (event.sequence, event.elapsed_us))
            || !self.script_diagnostics.events.iter().all(Diagnostic::valid)
        {
            return Err(invalid("invalid anonymous input or script diagnostic page"));
        }
        Ok(())
    }
}
