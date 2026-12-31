//! Opt-in trace of semantic movement and prepared local AgentUpdate flags.
use super::*;
use folderstorm_mcp_bridge::recording::{ControlEvent, ControlState};

const ANALOG_INTERVAL_US: u64 = 50_000;
const HEARTBEAT_US: u64 = 1_000_000;

#[derive(Default)]
pub(super) struct Trace {
    events: VecDeque<ControlEvent>,
    accepted: u64,
    queue_drops: u64,
    capacity_drops: u64,
    coalesced_analog_observations: u64,
}

impl Trace {
    pub(super) fn prune_before(&mut self, cutoff: u64) {
        while self.events.front().is_some_and(|event| event.elapsed_us < cutoff) {
            self.events.pop_front();
        }
    }

    pub(super) fn status(&self) -> Value {
        json!({"accepted_events":self.accepted,"retained_events":self.events.len(),"queue_drops":self.queue_drops,
            "capacity_drops":self.capacity_drops,"coalesced_analog_observations":self.coalesced_analog_observations})
    }

    fn observe(&mut self, state: ControlState, elapsed_us: u64, writer: &Writer) {
        if let Some(previous) = self.events.back() {
            let interval = elapsed_us.saturating_sub(previous.elapsed_us);
            if state == previous.state && interval < HEARTBEAT_US {
                return;
            }
            if !state.digital_changed(previous.state) && interval < ANALOG_INTERVAL_US {
                self.coalesced_analog_observations = self.coalesced_analog_observations.saturating_add(1);
                return;
            }
        }
        if self.events.len() >= recording::MAX_CONTROL_EVENTS {
            self.capacity_drops = self.capacity_drops.saturating_add(1);
            return;
        }
        let event = ControlEvent {
            sequence: self.accepted.saturating_add(1),
            elapsed_us,
            state,
        };
        if writer.enqueue(JournalEvent::Control { event: event.clone() }) == Enqueue::Queued {
            self.accepted = event.sequence;
            self.events.push_back(event);
        } else {
            self.queue_drops = self.queue_drops.saturating_add(1);
        }
    }

    pub(super) fn anchor(&self, sequence: u64, committed: u64) -> Option<u64> {
        self.events
            .iter()
            .find(|event| event.sequence == sequence && sequence <= committed)
            .map(|event| event.elapsed_us)
    }

    pub(super) fn committed_window(&self, start: u64, end: u64, committed: u64) -> Vec<ControlEvent> {
        self.events
            .iter()
            .filter(|event| event.sequence <= committed && (start..=end).contains(&event.elapsed_us))
            .cloned()
            .collect()
    }

    pub(super) fn portable_page(
        &self,
        enabled: bool,
        start: u64,
        end: u64,
        after: u64,
        committed: u64,
    ) -> super::portable_events::EventPage<ControlEvent> {
        let events = self
            .events
            .iter()
            .filter(|event| enabled && event.sequence > after && event.sequence <= committed && (start..=end).contains(&event.elapsed_us))
            .cloned();
        super::portable_events::EventPage::collect(
            super::portable_events::Source::PreparedAgentUpdate,
            enabled,
            after,
            events,
            |event| event.sequence,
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
                json!({"control":event,"committed":event.sequence <= committed})
            })
            .collect();
        let truncated = matches.next().is_some();
        json!({"kind":"controls","events":events,"truncated":truncated,
            "next_after_sequence":if truncated {last} else {None},"last_sequence":last})
    }
}

impl Recordings {
    pub(crate) fn controls_enabled(&self) -> bool {
        self.runs
            .values()
            .any(|run| run.timeline.config.capture_controls && run.timeline.phase == Phase::Running)
    }

    pub(crate) fn observe_controls(&mut self, state: ControlState, now: Instant) {
        let Some(clock) = &self.clock else { return };
        let elapsed = clock.elapsed(now);
        for run in self.runs.values_mut() {
            if run.timeline.config.capture_controls
                && run.timeline.phase == Phase::Running
                && let Some(start) = run.timeline.started_us
            {
                let relative = elapsed.saturating_sub(start);
                if relative <= run.timeline.config.duration_ms * 1000 {
                    run.controls.observe(state, relative, &run.writer);
                }
            }
        }
    }
}

#[cfg(test)]
mod replay_tests {
    use super::*;

    #[test]
    fn replay_control_window_excludes_uncommitted_and_outside_samples() {
        let mut trace = Trace {
            accepted: 4,
            events: (1..=4)
                .map(|sequence| ControlEvent {
                    sequence,
                    elapsed_us: sequence * 100,
                    state: ControlState {
                        requested_flags: sequence as u32,
                        ..Default::default()
                    },
                })
                .collect(),
            ..Default::default()
        };
        let window = trace.committed_window(150, 400, 3);
        assert_eq!(window.iter().map(|event| event.sequence).collect::<Vec<_>>(), vec![2, 3]);
        assert!(trace.committed_window(0, 500, 0).is_empty());
        assert!(trace.committed_window(500, 600, 4).is_empty());
        trace.prune_before(250);
        assert_eq!(trace.events.iter().map(|event| event.sequence).collect::<Vec<_>>(), vec![3, 4]);
        assert_eq!(trace.status()["accepted_events"], 4);
        assert_eq!(trace.status()["retained_events"], 2);
        assert!(trace.anchor(2, 4).is_none());
        assert_eq!(
            trace
                .committed_window(0, 500, 3)
                .iter()
                .map(|event| event.sequence)
                .collect::<Vec<_>>(),
            vec![3]
        );
    }
}
