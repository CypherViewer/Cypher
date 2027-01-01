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
    Build {
        patches: Vec<BuildPatch>,
        timeout_ms: u64,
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
    PathDistance,
    ImpactSpeed,
    ReboundHeight,
    StoppingDistance,
    RecoverySeconds,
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
            Self::WaitFor { timeout_ms, .. } | Self::Build { timeout_ms, .. } => *timeout_ms,
            Self::Mark { .. } => 0,
        }
    }
}

impl Trial {
    pub fn requires_build(&self) -> bool {
        !self.setup.is_empty() || self.steps.iter().any(|step| matches!(step, Step::Build { .. }))
    }
}

impl Plan {
    fn valid_patches(&self, patches: &[BuildPatch]) -> bool {
        patches.len() <= 8
            && patches.iter().all(|patch| {
                matches!(
                    patch.tool.as_str(),
                    "build_object_transform" | "build_object_surface" | "build_object_physics"
                ) && patch.arguments.as_object().is_some_and(|args| {
                    !args.is_empty()
                        && !["revision", "physics_revision", "client_request_id", "texture_item", "material_code"]
                            .iter()
                            .any(|key| args.contains_key(*key))
                }) && patch.arguments["object_id"]
                    .as_str()
                    .is_some_and(|id| id == self.target || self.capture.tracks.iter().any(|track| track.object_id == id))
            })
    }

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
            if !self.valid_patches(&trial.setup) {
                return Err("invalid reversible trial setup patch or undeclared target");
            }
            if trial.steps.iter().filter(|step| matches!(step, Step::Build { .. })).count() > 3 {
                return Err("at most three recorded Build batches per trial");
            }
            let mut duration = 0u64;
            for step in &trial.steps {
                let valid = match step {
                    Step::Hold { keys, duration_ms } => {
                        let mut seen = std::collections::HashSet::new();
                        (100..=5000).contains(duration_ms)
                            && !keys.is_empty()
                            && keys.len() <= 11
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
                                    "mouse_right",
                                ]
                                .contains(&key.as_str())
                                    && seen.insert(key)
                            })
                    }
                    Step::Wait { duration_ms } => (100..=30_000).contains(duration_ms),
                    Step::WaitFor { min, max, timeout_ms, .. } => valid_range(*min, *max) && (100..=30_000).contains(timeout_ms),
                    Step::Mark { label } => token(label),
                    Step::Build { patches, timeout_ms } => {
                        !patches.is_empty() && self.valid_patches(patches) && (100..=30_000).contains(timeout_ms)
                    }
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

pub const MAX_FIXTURE_SAMPLES: usize = 2400;
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ObservedSample {
    pub elapsed_us: u64,
    pub position: Option<[f64; 3]>,
    pub velocity: Option<[f64; 3]>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ObservedMarker {
    pub label: String,
    pub elapsed_us: u64,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub version: u32,
    pub fixture_id: String,
    pub samples: Vec<ObservedSample>,
    pub markers: Vec<ObservedMarker>,
    pub heading: [f64; 2],
    pub max_gap_us: u64,
    pub stop_speed_mps: f64,
    pub assertions: Vec<Assertion>,
}
fn magnitude(value: [f64; 3]) -> f64 {
    value.iter().map(|v| v * v).sum::<f64>().sqrt()
}
fn displacement(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
}
fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    magnitude(displacement(a, b))
}
impl Fixture {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.version != VERSION
            || !token(&self.fixture_id)
            || self.samples.is_empty()
            || self.samples.len() > MAX_FIXTURE_SAMPLES
            || self.markers.len() > MAX_STEPS
            || self.assertions.len() > 16
            || !(50_000..=5_000_000).contains(&self.max_gap_us)
            || !(0.01..=2.0).contains(&self.stop_speed_mps)
            || self.heading.iter().any(|v| !v.is_finite())
            || (self.heading.iter().map(|v| v * v).sum::<f64>() - 1.0).abs() > 0.001
        {
            return Err("invalid fixture limits or heading");
        }
        if self.samples.windows(2).any(|w| w[1].elapsed_us <= w[0].elapsed_us)
            || self.samples.iter().any(|s| {
                s.elapsed_us > MAX_TRIAL_MS * 1000
                    || s.position
                        .iter()
                        .flatten()
                        .chain(s.velocity.iter().flatten())
                        .any(|v| !v.is_finite())
            })
            || self.markers.iter().any(|m| !token(&m.label) || m.elapsed_us > MAX_TRIAL_MS * 1000)
            || self.assertions.iter().any(|a| !valid_range(a.min, a.max))
        {
            return Err("invalid observed samples, markers or assertions");
        }
        Ok(())
    }
    fn anchor(&self, label: &str) -> Option<u64> {
        self.markers.iter().find(|m| m.label == label).map(|m| m.elapsed_us)
    }
    fn before(&self, time: u64) -> Option<&ObservedSample> {
        let sample = self.samples.iter().rev().find(|s| s.elapsed_us <= time)?;
        (time - sample.elapsed_us <= self.max_gap_us).then_some(sample)
    }
    fn after(&self, time: u64) -> Option<&ObservedSample> {
        let sample = self.samples.iter().find(|s| s.elapsed_us >= time)?;
        (sample.elapsed_us - time <= self.max_gap_us).then_some(sample)
    }
    fn contiguous(&self, samples: &[ObservedSample]) -> bool {
        !samples.is_empty()
            && samples
                .windows(2)
                .all(|w| w[1].elapsed_us.saturating_sub(w[0].elapsed_us) <= self.max_gap_us)
    }
    pub fn metric(&self, metric: Metric) -> Option<f64> {
        let first = self.samples.first()?;
        let last = self.samples.last()?;
        match metric {
            Metric::Speed => Some(magnitude(last.velocity?)),
            Metric::VerticalSpeed => Some(last.velocity?[2]),
            Metric::Height => Some(last.position?[2]),
            Metric::Travel => Some(distance(first.position?, last.position?)),
            Metric::LateralDrift => {
                let delta = displacement(first.position?, last.position?);
                Some((-self.heading[1] * delta[0] + self.heading[0] * delta[1]).abs())
            }
            Metric::PeakSpeed => {
                if !self.contiguous(&self.samples) {
                    return None;
                }
                self.samples
                    .iter()
                    .map(|s| s.velocity.map(magnitude))
                    .collect::<Option<Vec<_>>>()?
                    .into_iter()
                    .reduce(f64::max)
            }
            Metric::PathDistance => {
                if !self.contiguous(&self.samples) {
                    return None;
                }
                self.samples
                    .windows(2)
                    .map(|w| Some(distance(w[0].position?, w[1].position?)))
                    .try_fold(0.0, |sum, part| Some(sum + part?))
            }
            Metric::ImpactSpeed => Some(magnitude(self.before(self.anchor("impact")?)?.velocity?)),
            Metric::ReboundHeight => {
                let impact = self.anchor("impact")?;
                let baseline = self.after(impact)?;
                let start = self.samples.partition_point(|p| p.elapsed_us < baseline.elapsed_us);
                let after = &self.samples[start..];
                if !self.contiguous(after) {
                    return None;
                }
                let heights = after.iter().map(|s| s.position.map(|p| p[2])).collect::<Option<Vec<_>>>()?;
                Some((heights.into_iter().reduce(f64::max)? - baseline.position?[2]).max(0.0))
            }
            Metric::StoppingDistance => {
                let brake = self.anchor("brake")?;
                let first = self.after(brake)?;
                let start = self.samples.partition_point(|p| p.elapsed_us < first.elapsed_us);
                let mut previous = first;
                for next in &self.samples[start..] {
                    if next.elapsed_us.saturating_sub(previous.elapsed_us) > self.max_gap_us {
                        return None;
                    }
                    if magnitude(next.velocity?) <= self.stop_speed_mps {
                        return Some(distance(first.position?, next.position?));
                    }
                    previous = next;
                }
                None
            }
            Metric::RecoverySeconds => {
                let impact = self.anchor("impact")?;
                let recovery = self.anchor("recovery")?;
                Some(recovery.checked_sub(impact)? as f64 / 1e6)
            }
        }
    }
    pub fn report(&self) -> Result<serde_json::Value, &'static str> {
        self.validate()?;
        let assertions = self
            .assertions
            .iter()
            .map(|assertion| {
                let observed = self.metric(assertion.metric);
                serde_json::json!({"assertion":assertion,"observed":observed,"outcome":assertion.evaluate(observed)})
            })
            .collect::<Vec<_>>();
        let outcome = if assertions.iter().any(|row| row["outcome"] == "fail") {
            Outcome::Fail
        } else if assertions.is_empty() || assertions.iter().any(|row| row["outcome"] == "inconclusive") {
            Outcome::Inconclusive
        } else {
            Outcome::Pass
        };
        Ok(
            serde_json::json!({"fixture_id":self.fixture_id,"source":"offline_supplied_observations","outcome":outcome,"assertions":assertions,"sample_count":self.samples.len(),"markers":self.markers,"max_gap_us":self.max_gap_us,"interpolation":false}),
        )
    }
}

#[cfg(test)]
mod fixture_tests {
    use super::*;
    #[test]
    fn observed_vehicle_metrics_require_explicit_markers_and_contiguous_samples() {
        let samples = vec![
            ObservedSample {
                elapsed_us: 0,
                position: Some([0.0, 0.0, 2.0]),
                velocity: Some([3.0, 0.0, -4.0]),
            },
            ObservedSample {
                elapsed_us: 100_000,
                position: Some([1.0, 0.0, 0.0]),
                velocity: Some([2.0, 0.0, 1.0]),
            },
            ObservedSample {
                elapsed_us: 200_000,
                position: Some([2.0, 0.2, 0.8]),
                velocity: Some([0.5, 0.0, 0.0]),
            },
            ObservedSample {
                elapsed_us: 300_000,
                position: Some([2.2, 0.2, 0.0]),
                velocity: Some([0.0; 3]),
            },
        ];
        let mut fixture = Fixture {
            version: 1,
            fixture_id: "drop-brake".into(),
            samples,
            markers: vec![
                ObservedMarker {
                    label: "impact".into(),
                    elapsed_us: 50_000,
                },
                ObservedMarker {
                    label: "brake".into(),
                    elapsed_us: 100_000,
                },
                ObservedMarker {
                    label: "recovery".into(),
                    elapsed_us: 300_000,
                },
            ],
            heading: [1.0, 0.0],
            max_gap_us: 120_000,
            stop_speed_mps: 0.1,
            assertions: vec![
                Assertion {
                    metric: Metric::ImpactSpeed,
                    min: 4.9,
                    max: 5.1,
                },
                Assertion {
                    metric: Metric::ReboundHeight,
                    min: 0.7,
                    max: 0.9,
                },
            ],
        };
        assert_eq!(fixture.report().expect("fixture")["outcome"], "pass");
        assert_eq!(fixture.metric(Metric::RecoverySeconds), Some(0.25));
        assert!(fixture.metric(Metric::StoppingDistance).is_some());
        fixture.assertions[0].max = 4.0;
        fixture.assertions[0].min = 3.0;
        assert_eq!(fixture.report().expect("regression")["outcome"], "fail");
        fixture.samples[0].velocity = None;
        fixture.samples[2].position = None;
        assert_eq!(fixture.report().expect("missing")["outcome"], "inconclusive");
    }
}
