//! Bounded trigger predicates over original sample observations. Missing or stale
//! values have explicit state and never become fabricated numeric measurements.
use crate::{
    object_properties::{Availability, Snapshot, ValueKind, field_spec},
    recording::{Cadence, Config},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

pub const MAX_RULES: usize = 8;
pub const MAX_PREDICATES: usize = 4;
pub const MAX_WINDOWS: usize = 64;
pub const MAX_HISTORY_US: u64 = 60_000_000;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigRule {
    pub id: String,
    pub predicates: Vec<Predicate>,
    pub combine: Combine,
    pub debounce_us: u64,
    pub cooldown_us: u64,
    pub max_age_us: u64,
    pub pre_us: u64,
    pub post_us: u64,
    #[serde(default)]
    pub burst: Option<Burst>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Burst {
    pub track_id: String,
    pub cadence: Cadence,
    pub duration_us: u64,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Combine {
    All,
    Any,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Predicate {
    pub track_id: String,
    pub field: String,
    pub face: Option<u8>,
    pub condition: Condition,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    Above { threshold: f64, hysteresis: f64 },
    Below { threshold: f64, hysteresis: f64 },
    Change { minimum_delta: f64 },
    Missing,
}
impl ConfigRule {
    pub fn validate(&self, capture: &Config) -> Result<(), &'static str> {
        if self.id.is_empty()
            || self.id.len() > 32
            || !self.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            || self.predicates.is_empty()
            || self.predicates.len() > MAX_PREDICATES
            || self.pre_us > MAX_HISTORY_US
            || self.post_us > MAX_HISTORY_US
            || self.debounce_us > MAX_HISTORY_US
            || self.cooldown_us > MAX_HISTORY_US
            || !(50_000..=MAX_HISTORY_US).contains(&self.max_age_us)
        {
            return Err("invalid trigger limits");
        }
        if let Some(burst) = &self.burst {
            let track = capture
                .tracks
                .iter()
                .find(|track| track.track_id == burst.track_id)
                .ok_or("burst track was not recorded")?;
            if !(50_000..=self.post_us).contains(&burst.duration_us)
                || burst.cadence.on_change()
                || burst.cadence.interval_us()? >= track.cadence.interval_us()?
            {
                return Err("burst must temporarily increase a recorded track's fixed sampling rate within the post window");
            }
        }
        for p in &self.predicates {
            let track = capture
                .tracks
                .iter()
                .find(|t| t.track_id == p.track_id)
                .ok_or("trigger track was not recorded")?;
            let field = field_spec(&p.field).ok_or("unknown trigger field")?;
            if !track.fields.contains(&p.field) || field.face != p.face.is_some() || p.face.is_some_and(|face| !track.faces.contains(&face))
            {
                return Err("trigger field/face was not recorded");
            }
            let valid = match p.condition {
                Condition::Above { threshold, hysteresis } | Condition::Below { threshold, hysteresis } => {
                    field.kind == ValueKind::Number && threshold.is_finite() && hysteresis.is_finite() && hysteresis >= 0.0
                }
                Condition::Change { minimum_delta } => field.kind == ValueKind::Number && minimum_delta.is_finite() && minimum_delta > 0.0,
                Condition::Missing => true,
            };
            if !valid {
                return Err("invalid trigger condition for field type");
            }
        }
        Ok(())
    }
}
#[derive(Default)]
struct State {
    last: Option<f64>,
    observed_at: Option<u64>,
    active: bool,
}
struct Rule {
    config: ConfigRule,
    states: Vec<State>,
    since: Option<u64>,
    last_fire: Option<u64>,
    latched: bool,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct QueuedCoverage {
    pub queued_samples: u64,
    pub available_snapshots: u64,
    pub missed_intervals: u64,
    pub first_us: Option<u64>,
    pub last_us: Option<u64>,
    pub first_sequence: Option<u64>,
    pub last_sequence: Option<u64>,
}

struct RingSample {
    track_id: String,
    time: u64,
    sequence: u64,
    available: bool,
    missed: u64,
}
impl QueuedCoverage {
    fn note(&mut self, sample: &RingSample) {
        self.queued_samples += 1;
        self.available_snapshots += u64::from(sample.available);
        self.missed_intervals = self.missed_intervals.saturating_add(sample.missed);
        self.first_us.get_or_insert(sample.time);
        self.first_sequence.get_or_insert(sample.sequence);
        self.last_us = Some(sample.time);
        self.last_sequence = Some(sample.sequence);
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct TrackWindow {
    pub history_first_us: Option<u64>,
    pub prehistory_complete: bool,
    pub pre: QueuedCoverage,
    pub post: QueuedCoverage,
}

#[derive(Clone, Debug, Serialize)]
pub struct Window {
    pub sequence: u64,
    pub rule_id: String,
    pub triggered_us: u64,
    pub begin_us: u64,
    pub end_us: u64,
    pub first_available_us: Option<u64>,
    pub prehistory_complete: bool,
    pub requested_pre_us: u64,
    pub tracks: BTreeMap<String, TrackWindow>,
    pub burst: Option<Burst>,
}
#[derive(Default)]
pub struct Engine {
    rules: Vec<Rule>,
    // Only time/sequence references are retained here. Original samples live in
    // the bounded journal; overlapping windows share the same evidence.
    ring: VecDeque<RingSample>,
    // The most recently removed reference per track establishes whether
    // pruning crossed the requested interval or only preceded it.
    evicted_through: BTreeMap<String, u64>,
    tracks: Vec<String>,
    windows: Vec<Window>,
    dropped_windows: u64,
}
impl Engine {
    pub fn arm(&mut self, configs: Vec<ConfigRule>, capture: &Config) -> Result<(), &'static str> {
        if configs.is_empty() || configs.len() > MAX_RULES {
            return Err("invalid trigger rule count");
        }
        let mut ids = std::collections::HashSet::new();
        for config in &configs {
            config.validate(capture)?;
            if !ids.insert(config.id.as_str()) {
                return Err("duplicate trigger rule id");
            }
        }
        // Admit the worst possible overlapping burst rates, not just one rule.
        let mut maximum = capture.clone();
        for burst in configs.iter().filter_map(|config| config.burst.as_ref()) {
            if let Some(track) = maximum.tracks.iter_mut().find(|track| track.track_id == burst.track_id)
                && burst.cadence.interval_us()? < track.cadence.interval_us()?
            {
                track.cadence = burst.cadence;
            }
        }
        maximum.validate()?;
        self.tracks = capture.tracks.iter().map(|track| track.track_id.clone()).collect();
        self.rules = configs
            .into_iter()
            .map(|config| Rule {
                states: (0..config.predicates.len()).map(|_| State::default()).collect(),
                config,
                since: None,
                last_fire: None,
                latched: false,
            })
            .collect();
        Ok(())
    }
    pub fn disarm(&mut self) {
        self.rules.clear();
    }
    pub fn active(&self) -> bool {
        !self.rules.is_empty()
    }
    pub fn windows(&self) -> &[Window] {
        &self.windows
    }
    pub fn dropped_windows(&self) -> u64 {
        self.dropped_windows
    }
    pub fn active_bursts(&self, time: u64) -> BTreeMap<String, Cadence> {
        let mut active = BTreeMap::<String, Cadence>::new();
        for window in &self.windows {
            if let Some(burst) = &window.burst
                && (window.triggered_us..window.triggered_us.saturating_add(burst.duration_us)).contains(&time)
            {
                active
                    .entry(burst.track_id.clone())
                    .and_modify(|current| {
                        if burst.cadence.interval_us().ok() < current.interval_us().ok() {
                            *current = burst.cadence;
                        }
                    })
                    .or_insert(burst.cadence);
            }
        }
        active
    }
    fn prune(&mut self, time: u64) {
        while self
            .ring
            .front()
            .is_some_and(|sample| time.saturating_sub(sample.time) > MAX_HISTORY_US)
            || self.ring.len() > 5000
        {
            if let Some(sample) = self.ring.pop_front() {
                self.evicted_through.insert(sample.track_id, sample.time);
            }
        }
    }
    pub fn note_queued_sample(&mut self, track: &str, time: u64, sequence: u64, available: bool, missed: u64) {
        let sample = RingSample {
            track_id: track.into(),
            time,
            sequence,
            available,
            missed,
        };
        for window in &mut self.windows {
            if (window.begin_us..=window.end_us).contains(&time)
                && let Some(coverage) = window.tracks.get_mut(track)
            {
                if time <= window.triggered_us {
                    coverage.pre.note(&sample);
                } else {
                    coverage.post.note(&sample);
                }
            }
        }
        self.ring.push_back(sample);
        self.prune(time);
    }
    pub fn observe(&mut self, track: &str, time: u64, snapshot: Option<&Snapshot>) {
        for rule in &mut self.rules {
            for (predicate, state) in rule.config.predicates.iter().zip(&mut rule.states) {
                if predicate.track_id != track {
                    continue;
                }
                let observation = snapshot.and_then(|snapshot| match predicate.face {
                    Some(face) => snapshot.faces.get(&face)?.get(&predicate.field),
                    None => snapshot.fields.get(&predicate.field),
                });
                let available = observation.is_some_and(|o| o.availability == Availability::Available);
                let value = observation
                    .filter(|o| o.availability == Availability::Available)
                    .and_then(|o| o.value.as_ref()?.as_f64())
                    .filter(|v| v.is_finite());
                state.active = match predicate.condition {
                    Condition::Missing => !available,
                    Condition::Above { threshold, hysteresis } => {
                        value.is_some_and(|v| v >= if state.active { threshold - hysteresis } else { threshold })
                    }
                    Condition::Below { threshold, hysteresis } => {
                        value.is_some_and(|v| v <= if state.active { threshold + hysteresis } else { threshold })
                    }
                    Condition::Change { minimum_delta } => value.zip(state.last).is_some_and(|(a, b)| (a - b).abs() >= minimum_delta),
                };
                state.last = value;
                state.observed_at = Some(time);
            }
        }
        self.evaluate(time);
    }
    fn evaluate(&mut self, time: u64) {
        self.prune(time);
        for rule in &mut self.rules {
            let mut active = rule.states.iter().zip(&rule.config.predicates).map(|(state, p)| {
                let fresh = state
                    .observed_at
                    .is_some_and(|at| time.saturating_sub(at) <= rule.config.max_age_us);
                if matches!(p.condition, Condition::Missing) {
                    !fresh || state.active
                } else {
                    fresh && state.active
                }
            });
            let qualified = match rule.config.combine {
                Combine::All => active.all(|v| v),
                Combine::Any => active.any(|v| v),
            };
            if !qualified {
                rule.since = None;
                rule.latched = false;
                continue;
            }
            let since = *rule.since.get_or_insert(time);
            if rule.latched
                || time.saturating_sub(since) < rule.config.debounce_us
                || rule
                    .last_fire
                    .is_some_and(|last| time.saturating_sub(last) < rule.config.cooldown_us)
            {
                continue;
            }
            rule.latched = true;
            rule.last_fire = Some(time);
            if self.windows.len() >= MAX_WINDOWS {
                self.dropped_windows += 1;
                continue;
            }
            let begin = time.saturating_sub(rule.config.pre_us);
            let first = self.ring.front().map(|sample| sample.time);
            let mut tracks: BTreeMap<_, _> = self.tracks.iter().map(|track| (track.clone(), TrackWindow::default())).collect();
            for sample in &self.ring {
                if let Some(coverage) = tracks.get_mut(&sample.track_id) {
                    coverage.history_first_us.get_or_insert(sample.time);
                    if (begin..=time).contains(&sample.time) {
                        coverage.pre.note(sample);
                    }
                }
            }
            for (track, coverage) in &mut tracks {
                let covers_start = coverage
                    .history_first_us
                    .is_some_and(|first| first <= begin || self.evicted_through.get(track).is_some_and(|last| *last <= begin));
                coverage.prehistory_complete = rule.config.pre_us == 0 || (time >= rule.config.pre_us && covers_start);
            }
            let complete = !tracks.is_empty() && tracks.values().all(|coverage| coverage.prehistory_complete);
            self.windows.push(Window {
                sequence: self.windows.len() as u64 + 1,
                rule_id: rule.config.id.clone(),
                triggered_us: time,
                begin_us: begin,
                end_us: time.saturating_add(rule.config.post_us),
                first_available_us: first,
                prehistory_complete: complete,
                requested_pre_us: rule.config.pre_us,
                tracks,
                burst: rule.config.burst.clone(),
            });
        }
    }
    pub fn tick(&mut self, time: u64) {
        if self.active() {
            self.evaluate(time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_sixty_second_history_does_not_require_a_sample_on_the_exact_boundary() {
        let mut engine = Engine {
            tracks: vec!["slow".into(), "fast".into()],
            ..Default::default()
        };
        for i in 0..=350 {
            engine.note_queued_sample("slow", i * 200_000, i * 2, true, 0);
            engine.note_queued_sample("fast", i * 200_000 + 50_000, i * 2 + 1, true, 0);
        }
        engine.rules.push(Rule {
            config: ConfigRule {
                id: "trigger".into(),
                predicates: vec![Predicate {
                    track_id: "slow".into(),
                    field: "motion.speed".into(),
                    face: None,
                    condition: Condition::Missing,
                }],
                combine: Combine::All,
                debounce_us: 0,
                cooldown_us: 1_000_000,
                max_age_us: 100_000,
                pre_us: MAX_HISTORY_US,
                post_us: 500_000,
                burst: None,
            },
            states: vec![State::default()],
            since: None,
            last_fire: None,
            latched: false,
        });
        engine.observe("slow", 70_075_000, None);
        let window = &engine.windows()[0];
        assert_eq!(window.begin_us, 10_075_000);
        assert!(window.prehistory_complete);
        assert!(window.tracks["slow"].pre.first_us.unwrap() > window.begin_us);
        assert!(window.tracks["fast"].pre.first_us.unwrap() > window.begin_us);
        // A capacity-limited history may have lost samples inside the requested
        // window. It must never be labelled complete.
        engine.rules[0].latched = false;
        engine.rules[0].last_fire = None;
        for i in 0..=5002 {
            engine.note_queued_sample("slow", 71_000_000 + i * 1_000, 1000 + i, true, 0);
        }
        engine.observe("slow", 76_003_000, None);
        let window = &engine.windows()[1];
        assert!(!window.prehistory_complete);
        assert!(!window.tracks["slow"].prehistory_complete);
    }

    #[test]
    fn bounded_ring_wrap_and_overlapping_missing_triggers() {
        let config = ConfigRule {
            id: "missing".into(),
            predicates: vec![Predicate {
                track_id: "wheel".into(),
                field: "motion.speed".into(),
                face: None,
                condition: Condition::Missing,
            }],
            combine: Combine::All,
            debounce_us: 100_000,
            cooldown_us: 1_000_000,
            max_age_us: 100_000,
            pre_us: 60_000_000,
            post_us: 500_000,
            burst: Some(Burst {
                track_id: "wheel".into(),
                cadence: Cadence::Hz { hz: 10 },
                duration_us: 300_000,
            }),
        };
        let mut engine = Engine::default();
        for i in 0..701 {
            engine.note_queued_sample("wheel", i * 100_000, i, true, 0);
        }
        assert_eq!(engine.ring.front().unwrap().time, 10_000_000);
        engine.tracks = vec!["wheel".into(), "absent".into()];
        engine.rules.push(Rule {
            config: config.clone(),
            states: vec![State::default()],
            since: None,
            last_fire: None,
            latched: false,
        });
        engine.rules.push(Rule {
            config: ConfigRule {
                id: "overlap".into(),
                burst: Some(Burst {
                    track_id: "wheel".into(),
                    cadence: Cadence::Hz { hz: 20 },
                    duration_us: 100_000,
                }),
                ..config
            },
            states: vec![State::default()],
            since: None,
            last_fire: None,
            latched: false,
        });
        engine.tick(70_000_000);
        engine.tick(70_100_000);
        assert_eq!(engine.windows().len(), 2);
        assert_eq!(engine.windows()[0].begin_us, 10_100_000);
        assert!(!engine.windows()[0].prehistory_complete);
        assert!(engine.windows()[0].tracks["wheel"].prehistory_complete);
        assert_eq!(engine.windows()[0].tracks["absent"].pre.queued_samples, 0);
        engine.note_queued_sample("wheel", 70_200_000, 701, false, 1);
        engine.note_queued_sample("wheel", 70_400_000, 702, true, 0);
        for window in engine.windows() {
            assert_eq!(window.tracks["wheel"].post.queued_samples, 2);
            assert_eq!(window.tracks["wheel"].post.available_snapshots, 1);
            assert_eq!(window.tracks["wheel"].post.missed_intervals, 1);
            assert_eq!(window.tracks["wheel"].post.last_sequence, Some(702));
        }
        assert_eq!(engine.windows()[0].end_us, 70_600_000);
        assert_eq!(engine.active_bursts(70_150_000)["wheel"], Cadence::Hz { hz: 20 });
        assert_eq!(engine.active_bursts(70_250_000)["wheel"], Cadence::Hz { hz: 10 });
        assert!(engine.active_bursts(70_400_000).is_empty());
        engine.tick(71_000_000);
        assert_eq!(engine.windows().len(), 2);
    }
}
