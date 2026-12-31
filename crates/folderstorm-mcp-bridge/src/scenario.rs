//! Versioned, bounded repeatable experiment plans and observable assertions.
use crate::recording::Config;
use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;
pub const MAX_TRIALS: usize = 4;
pub const MAX_STEPS: usize = 32;
pub const MAX_TRIAL_MS: u64 = 120_000;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub version: u32,
    pub fixture_id: String,
    pub mode: Mode,
    pub target: String,
    pub expected_region: u64,
    pub initial: Initial,
    pub capture: Config,
    pub trials: Vec<Trial>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Demo,
    Live,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Initial {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub position_tolerance_m: f32,
    pub rotation_tolerance_rad: f32,
    pub max_speed_mps: f32,
    pub settle_ms: u64,
    pub timeout_ms: u64,
    pub seat_object: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    pub id: String,
    pub repetitions: u32,
    pub steps: Vec<Step>,
    pub assertions: Vec<Assertion>,
    #[serde(default)]
    pub setup: Vec<BuildPatch>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BuildPatch {
    pub tool: String,
    pub arguments: serde_json::Value,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    Hold {
        keys: Vec<String>,
        duration_ms: u64,
    },
    Wait {
        duration_ms: u64,
    },
    WaitFor {
        metric: Metric,
        min: f64,
        max: f64,
        timeout_ms: u64,
    },
    Mark {
        label: String,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    Speed,
    VerticalSpeed,
    Height,
    Travel,
    LateralDrift,
    PeakSpeed,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Assertion {
    pub metric: Metric,
    pub min: f64,
    pub max: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Pass,
    Fail,
    Inconclusive,
}

impl Assertion {
    pub fn evaluate(&self, observed: Option<f64>) -> Outcome {
        match observed.filter(|value| value.is_finite()) {
            Some(value) if (self.min..=self.max).contains(&value) => Outcome::Pass,
            Some(_) => Outcome::Fail,
            None => Outcome::Inconclusive,
        }
    }
}

fn token(value: &str) -> bool {
    !value.is_empty() && value.len() <= 64 && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
fn valid_range(min: f64, max: f64) -> bool {
    min.is_finite() && max.is_finite() && min <= max
}

impl Step {
    pub fn maximum_ms(&self) -> u64 {
        match self {
            Self::Hold { duration_ms, .. } | Self::Wait { duration_ms } => *duration_ms,
            Self::WaitFor { timeout_ms, .. } => *timeout_ms,
            Self::Mark { .. } => 0,
        }
    }
}

impl Plan {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.version != VERSION || !token(&self.fixture_id) || self.expected_region == 0 {
            return Err("invalid scenario version, fixture or region");
        }
        self.capture.validate()?;
        if self.capture.start_delay_ms != 0 || self.trials.is_empty() || self.trials.len() > MAX_TRIALS {
            return Err("invalid capture delay or trial count");
        }
        let initial = &self.initial;
        let norm = initial.rotation.iter().map(|value| value * value).sum::<f32>();
        if initial.position.iter().any(|v| !v.is_finite())
            || !norm.is_finite()
            || (norm - 1.0).abs() > 0.001
            || !(0.01..=5.0).contains(&initial.position_tolerance_m)
            || !(0.01..=1.0).contains(&initial.rotation_tolerance_rad)
            || !(0.0..=2.0).contains(&initial.max_speed_mps)
            || !(100..=10_000).contains(&initial.settle_ms)
            || initial.timeout_ms < initial.settle_ms
            || initial.timeout_ms > 30_000
        {
            return Err("invalid initial pose, tolerances or settling time");
        }
        let mut runs = 0usize;
        let mut ids = std::collections::HashSet::new();
        for trial in &self.trials {
            runs += trial.repetitions as usize;
            if !token(&trial.id)
                || !ids.insert(&trial.id)
                || trial.repetitions == 0
                || runs > MAX_TRIALS
                || trial.steps.is_empty()
                || trial.steps.len() > MAX_STEPS
                || trial.assertions.len() > 16
            {
                return Err("invalid trial id, repetition, step or assertion count");
            }
            if trial.setup.len() > 8
                || trial.setup.iter().any(|patch| {
                    !matches!(
                        patch.tool.as_str(),
                        "build_object_transform" | "build_object_surface" | "build_object_physics"
                    ) || patch.arguments.as_object().is_none_or(|args| {
                        args.is_empty()
                            || args.contains_key("revision")
                            || args.contains_key("physics_revision")
                            || args.contains_key("client_request_id")
                            || args.contains_key("texture_item")
                            || args.contains_key("material_code")
                    })
                })
            {
                return Err("invalid reversible trial setup patch");
            }
            if trial.setup.iter().any(|patch| {
                patch.arguments["object_id"]
                    .as_str()
                    .is_none_or(|id| id != self.target && !self.capture.tracks.iter().any(|track| track.object_id == id))
            }) {
                return Err("setup targets must be explicitly listed in the scenario or capture");
            }
            let mut duration = 0u64;
            for step in &trial.steps {
                let valid = match step {
                    Step::Hold { keys, duration_ms } => {
                        let mut seen = std::collections::HashSet::new();
                        (100..=5000).contains(duration_ms)
                            && !keys.is_empty()
                            && keys.len() <= 10
                            && keys.iter().all(|key| {
                                [
                                    "forward",
                                    "back",
                                    "turn_left",
                                    "turn_right",
                                    "strafe_left",
                                    "strafe_right",
                                    "up",
                                    "down",
                                    "brake",
                                    "mouse_left",
                                ]
                                .contains(&key.as_str())
                                    && seen.insert(key)
                            })
                    }
                    Step::Wait { duration_ms } => (100..=30_000).contains(duration_ms),
                    Step::WaitFor { min, max, timeout_ms, .. } => valid_range(*min, *max) && (100..=30_000).contains(timeout_ms),
                    Step::Mark { label } => token(label),
                };
                if !valid {
                    return Err("invalid scenario step");
                }
                duration = duration.saturating_add(step.maximum_ms());
            }
            if duration > MAX_TRIAL_MS
                || duration.saturating_add(1000) > self.capture.duration_ms
                || trial.assertions.iter().any(|a| !valid_range(a.min, a.max))
            {
                return Err("trial exceeds capture duration or invalid assertion range");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_regression_and_missing_observation() {
        let assertion = Assertion {
            metric: Metric::Travel,
            min: 1.0,
            max: 2.0,
        };
        assert_eq!(assertion.evaluate(Some(1.5)), Outcome::Pass);
        assert_eq!(assertion.evaluate(Some(2.5)), Outcome::Fail);
        assert_eq!(assertion.evaluate(None), Outcome::Inconclusive);
        assert_eq!(assertion.evaluate(Some(f64::NAN)), Outcome::Inconclusive);
    }
}
