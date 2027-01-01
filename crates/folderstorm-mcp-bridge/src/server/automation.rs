//! Visible lifetime of MCP activity. Sequential calls from one client share
//! an idle window, and clients with task boundaries can explicitly open and
//! finish an activity. Cancellation invalidates queued calls by generation.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const QUIET_GRACE: Duration = Duration::from_secs(8);
const SESSION_IDLE: Duration = Duration::from_secs(120);
const MAX_CLIENTS: usize = 64;

#[derive(Default)]
struct Activity {
    active: usize,
    last_finished: Option<Instant>,
    session: Option<(String, Instant)>,
    finishing: bool,
}

impl Activity {
    fn visible(&self, now: Instant) -> bool {
        self.active > 0
            || self
                .session
                .as_ref()
                .is_some_and(|(_, at)| now.saturating_duration_since(*at) < SESSION_IDLE)
            || self.last_finished.is_some_and(|at| now.saturating_duration_since(at) < QUIET_GRACE)
    }
}

#[derive(Default)]
struct State {
    generation: u64,
    clients: HashMap<Option<String>, Activity>,
}

#[derive(Clone, Default)]
pub(super) struct Tracker(Arc<Mutex<State>>);

impl Tracker {
    pub fn begin(&self, client: Option<&str>) -> Guard {
        let now = Instant::now();
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.clients.retain(|_, activity| activity.visible(now));
        let mut key = client.map(str::to_owned);
        if state.clients.len() >= MAX_CLIENTS && !state.clients.contains_key(&key) {
            key = None;
        }
        let entry = state.clients.entry(key.clone()).or_default();
        entry.active += 1;
        entry.last_finished = None;
        entry.finishing = false;
        if let Some((_, at)) = &mut entry.session {
            *at = now;
        }
        Guard {
            tracker: self.clone(),
            generation: state.generation,
            client: key,
        }
    }

    pub fn open(&self, client: &str, id: String, now: Instant) -> Option<String> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.clients.retain(|_, activity| activity.visible(now));
        let key = Some(client.to_owned());
        if state.clients.len() >= MAX_CLIENTS && !state.clients.contains_key(&key) {
            return None;
        }
        let activity = state.clients.entry(key).or_default();
        let session = activity.session.get_or_insert((id, now));
        session.1 = now;
        activity.finishing = false;
        Some(session.0.clone())
    }

    pub fn finish(&self, client: &str, id: Option<&str>) -> bool {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let key = Some(client.to_owned());
        let Some(activity) = state.clients.get_mut(&key) else {
            return false;
        };
        if let Some(id) = id
            && !activity.session.as_ref().is_some_and(|(current, _)| current == id)
        {
            return false;
        }
        activity.session = None;
        activity.last_finished = None;
        activity.finishing = true;
        if activity.active == 0 {
            state.clients.remove(&key);
        }
        true
    }

    pub fn visible(&self, now: Instant) -> bool {
        let state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.clients.values().any(|activity| activity.visible(now))
    }

    pub fn cancel(&self) -> bool {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let had_activity = state.clients.values().any(|activity| activity.visible(Instant::now()));
        state.generation = state.generation.wrapping_add(1);
        state.clients.clear();
        had_activity
    }
}

pub(super) struct Guard {
    tracker: Tracker,
    generation: u64,
    client: Option<String>,
}
impl Guard {
    pub fn cancelled(&self) -> bool {
        self.tracker.0.lock().unwrap_or_else(PoisonError::into_inner).generation != self.generation
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        let mut state = self.tracker.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.generation != self.generation {
            return;
        }
        if let Some(activity) = state.clients.get_mut(&self.client) {
            activity.active = activity.active.saturating_sub(1);
            if activity.active == 0 {
                if activity.finishing {
                    state.clients.remove(&self.client);
                } else {
                    let now = Instant::now();
                    activity.last_finished = Some(now);
                    if let Some((_, at)) = &mut activity.session {
                        *at = now;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consecutive_calls_stay_visible_across_planning_gaps() {
        let tracker = Tracker::default();
        assert!(!tracker.visible(Instant::now()));
        let first = tracker.begin(Some("first"));
        let second = tracker.begin(Some("first"));
        drop(first);
        assert!(tracker.visible(Instant::now() + Duration::from_secs(10)));
        drop(second);
        assert!(tracker.visible(Instant::now() + Duration::from_secs(5)));
        assert!(!tracker.visible(Instant::now() + QUIET_GRACE));
    }

    #[test]
    fn explicit_sessions_end_without_clearing_other_clients_or_pending_calls() {
        let tracker = Tracker::default();
        let now = Instant::now();
        assert_eq!(tracker.open("one", "first".into(), now).as_deref(), Some("first"));
        assert_eq!(tracker.open("two", "second".into(), now).as_deref(), Some("second"));
        assert!(tracker.visible(now + Duration::from_secs(60)));
        let pending = tracker.begin(Some("one"));
        assert!(!tracker.finish("one", Some("stale")));
        assert!(tracker.finish("one", Some("first")));
        assert!(tracker.finish("two", Some("second")));
        assert!(tracker.visible(Instant::now()));
        drop(pending);
        assert!(!tracker.visible(Instant::now()));
        assert_eq!(tracker.open("one", "next".into(), now).as_deref(), Some("next"));
        assert!(!tracker.finish("one", Some("first")));
        assert!(!tracker.visible(now + SESSION_IDLE));
        assert!(tracker.finish("one", None));
        assert!(!tracker.visible(Instant::now()));
    }

    #[test]
    fn cancellation_invalidates_old_calls_without_counting_them_against_the_next_activity() {
        let tracker = Tracker::default();
        let first = tracker.begin(None);
        assert!(tracker.cancel());
        assert!(first.cancelled());
        assert!(!tracker.visible(Instant::now()));
        let next = tracker.begin(None);
        assert!(!next.cancelled());
        drop(first);
        assert!(tracker.visible(Instant::now() + Duration::from_secs(1)));
        drop(next);
        assert!(!tracker.visible(Instant::now() + QUIET_GRACE));
    }
}
