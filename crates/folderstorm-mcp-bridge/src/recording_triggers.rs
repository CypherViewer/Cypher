//! Bounded trigger predicates over original sample observations. Missing or stale
//! values have explicit state and never become fabricated numeric measurements.
use crate::{
    object_properties::{Availability, Snapshot, ValueKind, field_spec},
    recording::Config,
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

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
#[derive(Clone, Debug, Serialize)]
pub struct Window {
    pub sequence: u64,
    pub rule_id: String,
    pub triggered_us: u64,
    pub begin_us: u64,
    pub end_us: u64,
    pub first_available_us: Option<u64>,
    pub prehistory_complete: bool,
}
#[derive(Default)]
pub struct Engine {
    rules: Vec<Rule>,
    // Only time/sequence references are retained here. Original samples live in
    // the bounded journal; overlapping windows share the same evidence.
    ring: VecDeque<(u64, u64)>,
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
    pub fn note_queued_sample(&mut self, time: u64, sequence: u64) {
        self.ring.push_back((time, sequence));
        while self.ring.front().is_some_and(|(old, _)| time.saturating_sub(*old) > MAX_HISTORY_US) || self.ring.len() > 5000 {
            self.ring.pop_front();
        }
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
            let first = self.ring.front().map(|(time, _)| *time);
            self.windows.push(Window {
                sequence: self.windows.len() as u64 + 1,
                rule_id: rule.config.id.clone(),
                triggered_us: time,
                begin_us: begin,
                end_us: time.saturating_add(rule.config.post_us),
                first_available_us: first,
                prehistory_complete: first.is_some_and(|first| first <= begin),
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
        };
        let mut engine = Engine::default();
        for i in 0..701 {
            engine.note_queued_sample(i * 100_000, i);
        }
        assert_eq!(engine.ring.front().unwrap().0, 10_000_000);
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
        assert!(engine.windows()[0].prehistory_complete);
        assert_eq!(engine.windows()[0].end_us, 70_600_000);
        engine.tick(71_000_000);
        assert_eq!(engine.windows().len(), 2);
    }
}
