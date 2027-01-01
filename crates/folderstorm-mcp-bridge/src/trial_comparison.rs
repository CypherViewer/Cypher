//! Bounded scalar trial alignment using observed samples without extrapolation.
use crate::object_properties::{Availability, Frame, Observation, Source, ValueKind, field_spec};
use crate::recording_store::{ReconstructedSample, Window};
use serde_json::{Value, json};

pub const MAX_POINTS: usize = 128;
pub const MAX_WINDOW_SAMPLES: usize = 256;

#[derive(Clone, Copy)]
enum ObservedValue {
    Scalar(f64),
    Vector([f64; 3]),
}
impl ObservedValue {
    fn read(value: &Value, vector: bool) -> Option<Self> {
        if vector {
            let vector: [f64; 3] = serde_json::from_value(value.clone()).ok()?;
            vector.iter().all(|v| v.is_finite()).then_some(Self::Vector(vector))
        } else {
            value.as_f64().filter(|v| v.is_finite()).map(Self::Scalar)
        }
    }
    fn json(self) -> Value {
        match self {
            Self::Scalar(v) => json!(v),
            Self::Vector(v) => json!(v),
        }
    }
    fn delta(self, other: Self) -> Option<(f64, Option<[f64; 3]>)> {
        match (self, other) {
            (Self::Scalar(a), Self::Scalar(b)) => {
                let delta = b - a;
                delta.is_finite().then_some((delta, None))
            }
            (Self::Vector(a), Self::Vector(b)) => {
                let delta = std::array::from_fn(|i| b[i] - a[i]);
                let length = delta.iter().map(|v| v * v).sum::<f64>().sqrt();
                length.is_finite().then_some((length, Some(delta)))
            }
            _ => None,
        }
    }
}

/// Vector comparisons are restricted to position observations expressed in
/// region or global axes; unrelated child-local coordinates are incompatible.
pub fn vector_position_field(field: &str) -> bool {
    matches!(
        field,
        "transform.region_position" | "transform.global_position" | "motion.rendered_position"
    )
}

/// Streaming first observed path-distance crossing, with no pose interpolation.
/// A missing observation, region transition or large gap before the crossing
/// makes the anchor indeterminate.
pub struct PathDistanceSearch {
    distance_m: f64,
    start_us: u64,
    max_gap_us: u64,
    previous: Option<(u64, u64, ObservedValue)>,
    accumulated: f64,
    invalid: bool,
    pub anchor: Option<(u64, f64)>,
}

impl PathDistanceSearch {
    pub fn new(distance_m: f64, start_us: u64, max_gap_us: u64) -> Self {
        Self {
            distance_m,
            start_us,
            max_gap_us,
            previous: None,
            accumulated: 0.0,
            invalid: false,
            anchor: None,
        }
    }

    pub fn observe(&mut self, timing: &crate::recording::Due, snapshot: Option<&crate::object_properties::Snapshot>, object_id: &str) {
        if self.invalid || self.anchor.is_some() {
            return;
        }
        let next = (|| {
            let snapshot = snapshot.filter(|snapshot| snapshot.object_id == object_id)?;
            let observation = snapshot.fields.get("transform.region_position")?;
            if observation.availability != Availability::Available || observation.frame != Some(Frame::Region) {
                return None;
            }
            let value = ObservedValue::read(observation.value.as_ref()?, true)?;
            let elapsed = timing.elapsed_us;
            if let Some((time, region, old)) = self.previous {
                if elapsed <= time || elapsed - time > self.max_gap_us || region != snapshot.region_handle || timing.missed_intervals > 0 {
                    return None;
                }
                self.accumulated += old.delta(value)?.0;
            } else if elapsed.saturating_sub(self.start_us) > self.max_gap_us {
                return None;
            }
            Some((elapsed, snapshot.region_handle, value))
        })();
        self.previous = next;
        self.invalid = next.is_none();
        if let Some((elapsed, _, _)) = next
            && self.accumulated >= self.distance_m
        {
            self.anchor = Some((elapsed, self.accumulated));
        }
    }
}

struct Point<'a> {
    time: u64,
    sequence: u64,
    distance: u64,
    value: ObservedValue,
    observation: &'a Observation,
    region: u64,
}

fn nearest<'a>(samples: &'a [ReconstructedSample], field: &str, target: u64, max_distance: u64, object: &str) -> Option<Point<'a>> {
    let sample = samples.iter().min_by_key(|sample| {
        (
            sample.timing.elapsed_us.abs_diff(target),
            sample.timing.elapsed_us,
            sample.timing.sequence,
        )
    })?;
    let distance = sample.timing.elapsed_us.abs_diff(target);
    if distance > max_distance {
        return None;
    }
    let snapshot = sample.snapshot.as_ref()?;
    if snapshot.object_id != object {
        return None;
    }
    let observation = snapshot.fields.get(field)?;
    if observation.availability != Availability::Available {
        return None;
    }
    let value = ObservedValue::read(observation.value.as_ref()?, vector_position_field(field))?;
    Some(Point {
        time: sample.timing.elapsed_us,
        sequence: sample.timing.sequence,
        distance,
        value,
        observation,
        region: snapshot.region_handle,
    })
}

fn compatible(a: &Point<'_>, b: &Point<'_>) -> bool {
    a.observation.units == b.observation.units
        && a.observation.source == b.observation.source
        && a.observation.source.is_some()
        && a.observation.frame == b.observation.frame
        && (!matches!(a.value, ObservedValue::Vector(_)) || matches!(a.observation.frame, Some(Frame::Region | Frame::Global)))
        && (!matches!(a.observation.frame, Some(Frame::Region | Frame::Parent)) || a.region == b.region)
}

fn point_value(point: &Point<'_>) -> Value {
    json!({"elapsed_us":point.time,"sequence":point.sequence,"alignment_error_us":point.distance,
        "value":point.value.json(),"units":point.observation.units,"source":point.observation.source,"freshness":point.observation.freshness,"frame":point.observation.frame})
}

#[derive(Clone, Copy)]
pub struct Trial<'a> {
    pub window: &'a Window,
    pub object_id: &'a str,
    pub anchor_us: u64,
}

#[derive(Clone, Copy)]
pub struct Alignment {
    pub start_offset_us: i64,
    pub step_us: u64,
    pub points: usize,
    pub max_distance_us: u64,
    pub tolerance: f64,
    pub minimum_coverage: f64,
}

impl Alignment {
    pub fn validate(&self) -> bool {
        (1..=MAX_POINTS).contains(&self.points)
            && (50_000..=10_000_000).contains(&self.step_us)
            && self.max_distance_us <= self.step_us
            && self.tolerance.is_finite()
            && self.tolerance >= 0.0
            && self.minimum_coverage.is_finite()
            && (0.0..=1.0).contains(&self.minimum_coverage)
            && self.minimum_coverage > 0.0
    }

    pub fn window(&self, anchor: u64) -> Option<(u64, u64)> {
        if !self.validate() {
            return None;
        }
        let start = anchor.checked_add_signed(self.start_offset_us)?;
        let end = start.checked_add(self.step_us.checked_mul((self.points - 1) as u64)?)?;
        Some((start.saturating_sub(self.max_distance_us), end.checked_add(self.max_distance_us)?))
    }
}

/// Delta is candidate minus baseline. All row samples retain their original
/// elapsed time, source, frame and sequence; the common grid is only alignment.
pub fn compare(baseline: Trial<'_>, candidate: Trial<'_>, field: &str, alignment: Alignment) -> Option<Value> {
    let spec = field_spec(field)?;
    if !matches!(spec.kind, ValueKind::Number | ValueKind::Integer) && !vector_position_field(field) {
        return None;
    }
    alignment.window(baseline.anchor_us)?;
    alignment.window(candidate.anchor_us)?;
    let mut rows = Vec::with_capacity(alignment.points);
    let mut differences = Vec::new();
    let mut sources = Vec::<Source>::new();
    let mut baseline_sequences = std::collections::BTreeSet::new();
    let mut candidate_sequences = std::collections::BTreeSet::new();
    for index in 0..alignment.points {
        let offset = alignment
            .start_offset_us
            .checked_add(i64::try_from(alignment.step_us.checked_mul(index as u64)?).ok()?)?;
        let a = nearest(
            &baseline.window.samples,
            field,
            baseline.anchor_us.checked_add_signed(offset)?,
            alignment.max_distance_us,
            baseline.object_id,
        );
        let b = nearest(
            &candidate.window.samples,
            field,
            candidate.anchor_us.checked_add_signed(offset)?,
            alignment.max_distance_us,
            candidate.object_id,
        );
        let mut row = json!({"offset_us":offset,"baseline":a.as_ref().map(point_value),"candidate":b.as_ref().map(point_value),"delta":null,"status":"missing"});
        if let (Some(a), Some(b)) = (&a, &b) {
            if compatible(a, b)
                && let Some((delta, vector)) = a.value.delta(b.value)
            {
                differences.push(delta);
                baseline_sequences.insert(a.sequence);
                candidate_sequences.insert(b.sequence);
                if let Some(source) = a.observation.source
                    && !sources.contains(&source)
                {
                    sources.push(source);
                }
                row["delta"] = json!(delta);
                if let Some(vector) = vector {
                    row["delta_vector"] = json!(vector);
                }
                row["status"] = json!(if delta.abs() <= alignment.tolerance {
                    "within_tolerance"
                } else {
                    "outside_tolerance"
                });
            } else {
                row["status"] = json!("incompatible_provenance");
            }
        }
        rows.push(row);
    }
    let coverage = differences.len() as f64 / alignment.points as f64;
    let enough = coverage >= alignment.minimum_coverage && !baseline.window.truncated && !candidate.window.truncated;
    let violations = differences.iter().filter(|delta| delta.abs() > alignment.tolerance).count();
    let status = if !enough {
        "inconclusive"
    } else if violations > 0 {
        "fail"
    } else {
        "pass"
    };
    let mean = (!differences.is_empty())
        .then(|| differences.iter().sum::<f64>() / differences.len() as f64)
        .filter(|value| value.is_finite());
    let mean_absolute = (!differences.is_empty())
        .then(|| differences.iter().map(|delta| delta.abs()).sum::<f64>() / differences.len() as f64)
        .filter(|value| value.is_finite());
    let mut result = json!({"schema_version":1,"field":field,"method":"nearest_observed_sample","delta_direction":"candidate_minus_baseline",
        "status":status,"coverage":coverage,"minimum_coverage":alignment.minimum_coverage,"tolerance":alignment.tolerance,
        "matched_points":differences.len(),"outside_tolerance":violations,"sources":sources,
        "baseline_distinct_samples":baseline_sequences.len(),"candidate_distinct_samples":candidate_sequences.len(),
        "baseline_truncated":baseline.window.truncated,"candidate_truncated":candidate.window.truncated,
        "mean_delta":mean,"mean_absolute_delta":mean_absolute,
        "min_delta":differences.iter().copied().reduce(f64::min),"max_delta":differences.iter().copied().reduce(f64::max),
        "max_absolute_delta":differences.iter().map(|delta| delta.abs()).reduce(f64::max),"rows":rows});
    if vector_position_field(field) {
        result["delta_kind"] = json!("vector_magnitude");
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object_properties::{Freshness, Snapshot};
    use crate::recording::Due;
    use std::collections::BTreeMap;

    fn point(time: u64, sequence: u64, value: Option<f64>) -> ReconstructedSample {
        ReconstructedSample {
            timing: Due {
                track_id: "track".into(),
                configuration_revision: 1,
                sequence,
                elapsed_us: time,
                scheduled_us: time,
                missed_intervals: 0,
                source_event: None,
            },
            snapshot: value.map(|value| Snapshot {
                schema_version: 1,
                object_id: "object".into(),
                region_handle: 1,
                sampled_at_unix_ms: time / 1000,
                revision: "rev".into(),
                fields: BTreeMap::from([(
                    "motion.speed".into(),
                    Observation::available(json!(value), Source::Received, Freshness::Cached, None),
                )]),
                faces: BTreeMap::new(),
                extra: BTreeMap::new(),
            }),
            unavailable: value.is_none().then_some(Availability::Unknown),
        }
    }
    #[test]
    fn path_distance_anchors_original_crossing_and_rejects_unobserved_segments() {
        let make = |time, seq, region, coordinates| {
            let mut sample = point(time, seq, Some(0.0));
            let snapshot = sample.snapshot.as_mut().expect("present");
            snapshot.region_handle = region;
            snapshot.fields.insert(
                "transform.region_position".into(),
                Observation::available(json!(coordinates), Source::Calculated, Freshness::Cached, Some(Frame::Region)),
            );
            sample
        };
        let mut samples = [
            make(100_000, 1, 1, [0.0, 0.0, 0.0]),
            make(200_000, 2, 1, [1.0, 0.0, 0.0]),
            make(300_000, 3, 1, [1.0, 2.0, 0.0]),
        ];
        let run = |samples: &[ReconstructedSample], max_gap| {
            let mut search = PathDistanceSearch::new(2.5, 100_000, max_gap);
            for sample in samples {
                search.observe(&sample.timing, sample.snapshot.as_ref(), "object");
            }
            search.anchor
        };
        assert_eq!(run(&samples, 100_000), Some((300_000, 3.0)));
        assert_eq!(run(&samples, 50_000), None);
        samples[1].snapshot.as_mut().expect("present").region_handle = 2;
        assert_eq!(run(&samples, 100_000), None);
        samples[1].snapshot = None;
        assert_eq!(run(&samples, 100_000), None);
    }

    #[test]
    fn independent_target_position_comparison_reports_vector_distance_and_frame_mismatch() {
        let field = "transform.region_position";
        let make = |id: &str, region: u64, coordinates: [f64; 3]| {
            let mut sample = point(100_000, 1, Some(0.0));
            let snapshot = sample.snapshot.as_mut().expect("present");
            snapshot.object_id = id.into();
            snapshot.region_handle = region;
            snapshot.fields.insert(
                field.into(),
                Observation::available(json!(coordinates), Source::Calculated, Freshness::Cached, Some(Frame::Region)),
            );
            Window {
                samples: vec![sample],
                truncated: false,
                retained_start_us: None,
            }
        };
        let baseline = make("base", 1, [1.0, 2.0, 3.0]);
        let candidate = make("candidate", 1, [4.0, 6.0, 3.0]);
        let alignment = Alignment {
            start_offset_us: 0,
            step_us: 100_000,
            points: 1,
            max_distance_us: 0,
            tolerance: 5.0,
            minimum_coverage: 1.0,
        };
        let run = |right: &Window| {
            compare(
                Trial {
                    window: &baseline,
                    object_id: "base",
                    anchor_us: 100_000,
                },
                Trial {
                    window: right,
                    object_id: "candidate",
                    anchor_us: 100_000,
                },
                field,
                alignment,
            )
            .expect("aligned")
        };
        let result = run(&candidate);
        assert_eq!(result["status"], "pass");
        assert_eq!(result["delta_kind"], "vector_magnitude");
        assert_eq!(result["rows"][0]["delta_vector"], json!([3.0, 4.0, 0.0]));
        assert_eq!(result["rows"][0]["delta"], 5.0);
        let wrong_region = make("candidate", 2, [4.0, 6.0, 3.0]);
        assert_eq!(run(&wrong_region)["rows"][0]["status"], "incompatible_provenance");
    }

    #[test]
    fn different_start_times_and_rates_align_actual_samples_and_flag_missing_coverage() {
        let baseline = Window {
            samples: vec![
                point(100_000, 1, Some(1.0)),
                point(200_000, 2, Some(2.0)),
                point(300_000, 3, Some(3.0)),
            ],
            truncated: false,
            retained_start_us: None,
        };
        let mut candidate = Window {
            samples: vec![
                point(500_000, 1, Some(1.5)),
                point(550_000, 2, Some(2.0)),
                point(600_000, 3, Some(2.5)),
                point(650_000, 4, Some(3.0)),
                point(700_000, 5, Some(3.5)),
            ],
            truncated: false,
            retained_start_us: None,
        };
        let alignment = Alignment {
            start_offset_us: 0,
            step_us: 100_000,
            points: 3,
            max_distance_us: 10_000,
            tolerance: 0.4,
            minimum_coverage: 1.0,
        };
        let run = |right: &Window, settings| {
            compare(
                Trial {
                    window: &baseline,
                    object_id: "object",
                    anchor_us: 100_000,
                },
                Trial {
                    window: right,
                    object_id: "object",
                    anchor_us: 500_000,
                },
                "motion.speed",
                settings,
            )
            .expect("aligned")
        };
        let result = run(&candidate, alignment);
        assert_eq!(result["status"], "fail");
        assert_eq!(result["max_absolute_delta"], 0.5);
        assert_eq!(result["coverage"], 1.0);
        assert_eq!(result["rows"][1]["candidate"]["sequence"], 3);
        assert_eq!(
            run(
                &candidate,
                Alignment {
                    tolerance: 0.5,
                    ..alignment
                }
            )["status"],
            "pass"
        );
        candidate.samples[2] = point(600_000, 3, None);
        let result = run(&candidate, alignment);
        assert_eq!(result["status"], "inconclusive");
        assert_eq!(result["rows"][1]["status"], "missing");
        assert!(result["rows"][1]["delta"].is_null());
        candidate.samples[2] = point(600_000, 3, Some(2.5));
        candidate.samples[2]
            .snapshot
            .as_mut()
            .expect("present")
            .fields
            .get_mut("motion.speed")
            .expect("speed")
            .source = Some(Source::Predicted);
        assert_eq!(run(&candidate, alignment)["rows"][1]["status"], "incompatible_provenance");
    }
}
