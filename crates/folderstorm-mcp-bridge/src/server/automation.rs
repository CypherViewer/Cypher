//! The visible lifetime of an accepted MCP call. A guard remains attached to
//! the Pending call through queued work and early receipts. Cancellation
//! advances the generation so queued calls cannot run after the user stops it.
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const QUIET_GRACE: Duration = Duration::from_millis(350);

#[derive(Default)]
struct State {
    generation: u64,
    active: usize,
    last_finished: Option<Instant>,
}

#[derive(Clone, Default)]
pub(super) struct Tracker(Arc<Mutex<State>>);

impl Tracker {
    pub fn begin(&self) -> Guard {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.active += 1;
        state.last_finished = None;
        Guard {
            tracker: self.clone(),
            generation: state.generation,
        }
    }

    pub fn visible(&self, now: Instant) -> bool {
        let state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.active > 0
            || state
                .last_finished
                .is_some_and(|finished| now.saturating_duration_since(finished) < QUIET_GRACE)
    }

    pub fn cancel(&self) -> bool {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let had_active = state.active != 0;
        state.generation = state.generation.wrapping_add(1);
        state.active = 0;
        state.last_finished = None;
        had_active
    }
}

pub(super) struct Guard {
    tracker: Tracker,
    generation: u64,
}
impl Guard {
    pub fn cancelled(&self) -> bool {
        self.tracker.0.lock().unwrap_or_else(PoisonError::into_inner).generation != self.generation
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        let mut state = self.tracker.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.generation == self.generation {
            state.active = state.active.saturating_sub(1);
            if state.active == 0 {
                state.last_finished = Some(Instant::now());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn active_calls_and_short_completion_grace_do_not_mark_idle_connections() {
        let tracker = Tracker::default();
        assert!(!tracker.visible(Instant::now()));
        let first = tracker.begin();
        let second = tracker.begin();
        assert!(tracker.visible(Instant::now()));
        drop(first);
        assert!(tracker.visible(Instant::now() + Duration::from_secs(1)));
        drop(second);
        assert!(tracker.visible(Instant::now()));
        assert!(!tracker.visible(Instant::now() + QUIET_GRACE));
    }
    #[test]
    fn cancellation_invalidates_old_calls_without_counting_them_against_the_next_activity() {
        let tracker = Tracker::default();
        let first = tracker.begin();
        assert!(tracker.cancel());
        assert!(first.cancelled());
        assert!(!tracker.visible(Instant::now()));
        let next = tracker.begin();
        assert!(!next.cancelled());
        drop(first);
        assert!(tracker.visible(Instant::now() + Duration::from_secs(1)));
        drop(next);
        assert!(!tracker.visible(Instant::now() + QUIET_GRACE));
    }
}
