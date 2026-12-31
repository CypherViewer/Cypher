//! Derived observations use committed samples and preserve discontinuities.
use folderstorm_mcp_bridge::{
    object_properties::{Availability, Frame, Observation, Snapshot, Source, ValueKind},
    recording::{Due, SourceEvent},
};
use glam::{DQuat, DVec3};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Metric {
    ComponentX,
    ComponentY,
    ComponentZ,
    Magnitude,
    Displacement,
    PathDistance,
    Curvature,
    RelativeSpeed,
    Jerk,
    AngularAcceleration,
    AngularSpeed,
}

impl Metric {
    pub(super) fn temporal(self) -> bool {
        !matches!(self, Self::ComponentX | Self::ComponentY | Self::ComponentZ | Self::Magnitude)
    }

    pub(super) fn accepts(self, field: &str, kind: ValueKind) -> bool {
        match self {
            Self::ComponentX | Self::ComponentY | Self::ComponentZ | Self::Magnitude => kind == ValueKind::Vec3,
            Self::Displacement | Self::PathDistance | Self::Curvature => matches!(
                field,
                "transform.position"
                    | "transform.region_position"
                    | "transform.global_position"
                    | "motion.predicted_position"
                    | "motion.reported_position"
                    | "motion.rendered_position"
            ),
            Self::RelativeSpeed => field == "transform.position",
            Self::Jerk => field == "motion.acceleration",
            Self::AngularAcceleration => field == "motion.angular_velocity",
            Self::AngularSpeed => matches!(
                field,
                "transform.rotation"
                    | "transform.region_rotation"
                    | "motion.predicted_rotation"
                    | "motion.reported_rotation"
                    | "motion.rendered_rotation"
            ),
        }
    }

    pub(super) fn dependencies(self, field: &str) -> &'static [&'static str] {
        match self {
            Self::Jerk | Self::AngularAcceleration => &["object.parent_id", "timing.update_serial", "timing.update_age"],
            _ if self.temporal()
                && matches!(
                    field,
                    "transform.position"
                        | "transform.rotation"
                        | "motion.predicted_position"
                        | "motion.predicted_rotation"
                        | "motion.reported_position"
                        | "motion.reported_rotation"
                ) =>
            {
                &["object.parent_id"]
            }
            _ => &[],
        }
    }

    pub(super) fn units(self, base: &'static str) -> &'static str {
        match self {
            Self::ComponentX | Self::ComponentY | Self::ComponentZ | Self::Magnitude => base,
            Self::Displacement | Self::PathDistance => "m",
            Self::Curvature => "1/m",
            Self::RelativeSpeed => "m/s",
            Self::Jerk => "m/s3",
            Self::AngularAcceleration => "rad/s2",
            Self::AngularSpeed => "rad/s",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Coordinates {
    region: Option<u64>,
    frame: Option<Frame>,
    parent: Option<Uuid>,
    source: Option<Source>,
}

#[derive(Clone, Copy, Debug)]
enum PoseValue {
    Vector(DVec3),
    Rotation(DQuat),
}
impl PoseValue {
    fn vector(self) -> Option<DVec3> {
        if let Self::Vector(v) = self { Some(v) } else { None }
    }
    fn rotation(self) -> Option<DQuat> {
        if let Self::Rotation(q) = self { Some(q) } else { None }
    }
}

#[derive(Clone, Copy, Debug)]
struct Sample {
    elapsed_us: u64,
    measurement_us: i64,
    report: Option<(u64, bool)>,
    coordinates: Coordinates,
    value: PoseValue,
}

fn sample_field<'a>(snapshot: &'a Snapshot, name: &str) -> Option<&'a Observation> {
    snapshot
        .fields
        .get(name)
        .filter(|field| field.availability == Availability::Available)
}

fn report(timing: &Due, snapshot: &Snapshot) -> Option<(i64, u64, bool)> {
    if let Some(SourceEvent::ReceivedUpdate {
        received_offset_us,
        report_serial,
        ..
    }) = &timing.source_event
    {
        return Some((*received_offset_us, *report_serial, true));
    }
    let serial = sample_field(snapshot, "timing.update_serial")?.value.as_ref()?.as_u64()?;
    let age = sample_field(snapshot, "timing.update_age")?.value.as_ref()?.as_f64()?;
    if !age.is_finite() || age < 0.0 || age > 86_400.0 {
        return None;
    }
    let stamp = i64::try_from(timing.elapsed_us)
        .ok()?
        .checked_sub((age * 1_000_000.0).round() as i64)?;
    Some((stamp, serial, false))
}

fn sample(metric: Metric, field: &str, timing: &Due, snapshot: &Snapshot, observation: &Observation) -> Option<Sample> {
    let value = observation.value.as_ref()?;
    let value = if metric == Metric::AngularSpeed {
        let q = DQuat::from_array(serde_json::from_value(value.clone()).ok()?);
        if !q.is_finite() || (q.length_squared() - 1.0).abs() > 0.01 {
            return None;
        }
        PoseValue::Rotation(q.normalize())
    } else {
        let v = DVec3::from_array(serde_json::from_value(value.clone()).ok()?);
        if !v.is_finite() {
            return None;
        }
        PoseValue::Vector(v)
    };
    let parent = if metric.dependencies(field).contains(&"object.parent_id") {
        Some(Uuid::parse_str(sample_field(snapshot, "object.parent_id")?.value.as_ref()?.as_str()?).ok()?)
    } else {
        None
    };
    if metric == Metric::RelativeSpeed && (observation.frame != Some(Frame::Parent) || parent.is_none_or(|id| id.is_nil())) {
        return None;
    }
    let (measurement_us, report) = if matches!(metric, Metric::Jerk | Metric::AngularAcceleration) {
        let (at, serial, native) = report(timing, snapshot)?;
        (at, Some((serial, native)))
    } else if metric.temporal()
        && let Some(SourceEvent::ReceivedUpdate {
            received_offset_us,
            report_serial,
            ..
        }) = &timing.source_event
    {
        let at = if matches!(field, "motion.reported_position" | "motion.reported_rotation") {
            *received_offset_us
        } else {
            i64::try_from(timing.elapsed_us).ok()?
        };
        (at, Some((*report_serial, true)))
    } else {
        (i64::try_from(timing.elapsed_us).ok()?, None)
    };
    Some(Sample {
        elapsed_us: timing.elapsed_us,
        measurement_us,
        report,
        coordinates: Coordinates {
            region: (observation.frame != Some(Frame::Global)).then_some(snapshot.region_handle),
            frame: observation.frame,
            parent,
            source: observation.source,
        },
        value,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Derived {
    pub value: f64,
    pub window_start_us: u64,
    pub measurement_interval_us: u64,
}

#[derive(Default)]
pub(super) struct Analysis {
    first: Option<Sample>,
    previous: Option<Sample>,
    older: Option<Sample>,
    distance: f64,
    pub discontinuities: u64,
    pub repeated_reports: u64,
}

impl Analysis {
    pub(super) fn gap(&mut self) {
        if self.previous.is_some() {
            self.discontinuities = self.discontinuities.saturating_add(1);
        }
        self.first = None;
        self.previous = None;
        self.older = None;
        self.distance = 0.0;
    }

    pub(super) fn observe(
        &mut self,
        metric: Metric,
        field: &str,
        max_gap_us: u64,
        timing: &Due,
        snapshot: &Snapshot,
        observation: &Observation,
    ) -> Option<Derived> {
        let Some(current) = sample(metric, field, timing, snapshot, observation) else {
            self.gap();
            return None;
        };
        if !metric.temporal() {
            let vector = current.value.vector()?;
            let value = match metric {
                Metric::ComponentX => vector.x,
                Metric::ComponentY => vector.y,
                Metric::ComponentZ => vector.z,
                Metric::Magnitude => vector.length(),
                _ => return None,
            };
            return value.is_finite().then_some(Derived {
                value,
                window_start_us: current.elapsed_us,
                measurement_interval_us: 0,
            });
        }
        if timing.missed_intervals > 0 || self.previous.is_some_and(|prior| prior.coordinates != current.coordinates) {
            self.gap();
        }
        if let Some(prior) = self.previous {
            if let (Some((old, was_native)), Some((new, native))) = (prior.report, current.report) {
                if old == new && was_native == native {
                    self.repeated_reports = self.repeated_reports.saturating_add(1);
                    return None;
                }
                // An event-cadence track must not bridge a dropped actual report.
                if new <= old || (was_native && native && new != old.saturating_add(1)) || was_native != native {
                    self.gap();
                }
            }
            if current
                .measurement_us
                .checked_sub(prior.measurement_us)
                .is_none_or(|delta| delta <= 0 || delta as u64 > max_gap_us)
            {
                self.gap();
            }
        }
        let Some(prior) = self.previous else {
            self.previous = Some(current);
            self.first = Some(current);
            return matches!(metric, Metric::Displacement | Metric::PathDistance).then_some(Derived {
                value: 0.0,
                window_start_us: current.elapsed_us,
                measurement_interval_us: 0,
            });
        };
        let first = self.first.unwrap_or(prior);
        let delta_us = (current.measurement_us - prior.measurement_us) as u64;
        let dt = delta_us as f64 / 1_000_000.0;
        let derived = match metric {
            Metric::Displacement => Some(((current.value.vector()? - first.value.vector()?).length(), first)),
            Metric::PathDistance => {
                self.distance += (current.value.vector()? - prior.value.vector()?).length();
                Some((self.distance, first))
            }
            Metric::RelativeSpeed | Metric::Jerk | Metric::AngularAcceleration => {
                Some(((current.value.vector()? - prior.value.vector()?).length() / dt, prior))
            }
            Metric::AngularSpeed => {
                // q and -q describe the same pose; the absolute dot yields the shorter arc.
                let dot = current.value.rotation()?.dot(prior.value.rotation()?).abs().clamp(0.0, 1.0);
                Some((2.0 * dot.acos() / dt, prior))
            }
            Metric::Curvature => self.older.and_then(|older| {
                let a = prior.value.vector()? - older.value.vector()?;
                let b = current.value.vector()? - prior.value.vector()?;
                let c = a + b;
                let denominator = a.length() * b.length() * c.length();
                (denominator > 1e-12).then(|| (2.0 * a.cross(b).length() / denominator, older))
            }),
            _ => None,
        };
        self.older = Some(prior);
        self.previous = Some(current);
        let (value, start) = derived?;
        value.is_finite().then_some(Derived {
            value,
            window_start_us: start.elapsed_us,
            measurement_interval_us: (current.measurement_us - start.measurement_us) as u64,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use folderstorm_mcp_bridge::object_properties::Freshness;
    use serde_json::{Value, json};
    use std::collections::BTreeMap;

    fn due(elapsed_us: u64) -> Due {
        Due {
            track_id: "track".into(),
            configuration_revision: 1,
            sequence: elapsed_us + 1,
            elapsed_us,
            scheduled_us: elapsed_us,
            missed_intervals: 0,
            source_event: None,
        }
    }

    fn snapshot(field: &str, value: Value, frame: Option<Frame>, region: u64, parent: Uuid) -> Snapshot {
        Snapshot {
            schema_version: 1,
            object_id: Uuid::from_u128(10).to_string(),
            region_handle: region,
            sampled_at_unix_ms: 1,
            revision: "snapshot".into(),
            fields: BTreeMap::from([
                (
                    field.into(),
                    Observation::available(value, Source::ViewerState, Freshness::Cached, frame),
                ),
                (
                    "object.parent_id".into(),
                    Observation::available(json!(parent), Source::Calculated, Freshness::Cached, None),
                ),
            ]),
            faces: BTreeMap::new(),
            extra: BTreeMap::new(),
        }
    }

    fn observe(state: &mut Analysis, metric: Metric, field: &str, time: u64, row: &Snapshot) -> Option<Derived> {
        state.observe(metric, field, 500_000, &due(time), row, &row.fields[field])
    }

    #[test]
    fn sampled_trajectory_metrics_preserve_windows_and_do_not_bridge_regions_or_gaps() {
        let field = "transform.region_position";
        let rows = [
            snapshot(field, json!([0, 0, 0]), Some(Frame::Region), 1, Uuid::nil()),
            snapshot(field, json!([3, 0, 0]), Some(Frame::Region), 1, Uuid::nil()),
            snapshot(field, json!([3, 4, 0]), Some(Frame::Region), 1, Uuid::nil()),
        ];
        for (metric, expected) in [(Metric::PathDistance, 7.0), (Metric::Displacement, 5.0), (Metric::Curvature, 0.4)] {
            let mut state = Analysis::default();
            let mut result = None;
            for (index, row) in rows.iter().enumerate() {
                result = observe(&mut state, metric, field, index as u64 * 200_000, row);
            }
            let result = result.expect("observed motion estimate");
            assert!((result.value - expected).abs() < 1e-9);
            assert_eq!(result.window_start_us, 0);
            assert_eq!(result.measurement_interval_us, 400_000);
            let crossed = snapshot(field, json!([1, 1, 0]), Some(Frame::Region), 2, Uuid::nil());
            let next = observe(&mut state, metric, field, 600_000, &crossed);
            assert_eq!(state.discontinuities, 1);
            assert!(next.is_none_or(|point| point.value == 0.0 && point.window_start_us == 600_000));
            observe(&mut state, metric, field, 1_200_000, &crossed);
            assert_eq!(state.discontinuities, 2);
        }
    }

    #[test]
    fn relative_speed_restarts_on_reparent_and_quaternion_sign_is_not_motion() {
        let field = "transform.position";
        let mut state = Analysis::default();
        let a = snapshot(field, json!([0, 0, 0]), Some(Frame::Parent), 1, Uuid::from_u128(1));
        let b = snapshot(field, json!([1, 0, 0]), Some(Frame::Parent), 1, Uuid::from_u128(1));
        let c = snapshot(field, json!([4, 0, 0]), Some(Frame::Parent), 1, Uuid::from_u128(2));
        assert!(observe(&mut state, Metric::RelativeSpeed, field, 0, &a).is_none());
        assert_eq!(observe(&mut state, Metric::RelativeSpeed, field, 200_000, &b).unwrap().value, 5.0);
        assert!(observe(&mut state, Metric::RelativeSpeed, field, 400_000, &c).is_none());
        assert_eq!(state.discontinuities, 1);
        let field = "transform.rotation";
        let mut state = Analysis::default();
        let a = snapshot(field, json!([0, 0, 0, 1]), Some(Frame::Region), 1, Uuid::nil());
        let b = snapshot(field, json!([0, 0, 0, -1]), Some(Frame::Region), 1, Uuid::nil());
        let q = std::f64::consts::FRAC_1_SQRT_2;
        let c = snapshot(field, json!([0, 0, q, q]), Some(Frame::Region), 1, Uuid::nil());
        assert!(observe(&mut state, Metric::AngularSpeed, field, 0, &a).is_none());
        assert_eq!(observe(&mut state, Metric::AngularSpeed, field, 200_000, &b).unwrap().value, 0.0);
        let speed = observe(&mut state, Metric::AngularSpeed, field, 400_000, &c).unwrap().value;
        assert!((speed - std::f64::consts::FRAC_PI_2 / 0.2).abs() < 1e-9);
    }

    #[test]
    fn derivatives_use_real_report_intervals_and_ignore_held_or_missing_events() {
        let field = "motion.acceleration";
        let mut state = Analysis::default();
        let row = |serial, age, acceleration| {
            let mut row = snapshot(field, json!([acceleration, 0, 0]), None, 1, Uuid::nil());
            row.fields.insert(
                "timing.update_serial".into(),
                Observation::available(json!(serial), Source::ViewerState, Freshness::Cached, None),
            );
            row.fields.insert(
                "timing.update_age".into(),
                Observation::available(json!(age), Source::Calculated, Freshness::Cached, None),
            );
            row
        };
        assert!(observe(&mut state, Metric::Jerk, field, 100_000, &row(1, 0.05, 0)).is_none());
        assert!(observe(&mut state, Metric::Jerk, field, 200_000, &row(1, 0.15, 0)).is_none());
        assert_eq!(state.repeated_reports, 1);
        let estimate = observe(&mut state, Metric::Jerk, field, 350_000, &row(3, 0.1, 2)).unwrap();
        assert_eq!(estimate.measurement_interval_us, 200_000);
        assert_eq!(estimate.window_start_us, 100_000);
        assert_eq!(estimate.value, 10.0);
        state.gap();
        for (serial, time) in [(10, 0), (12, 200_000)] {
            let mut t = due(time);
            t.source_event = Some(
                serde_json::from_value(
                    json!({"kind":"received_update","received_offset_us":time,"applied_us":time,"report_serial":serial,"full":false}),
                )
                .unwrap(),
            );
            let row = row(serial, 0.0, serial);
            assert!(state.observe(Metric::Jerk, field, 500_000, &t, &row, &row.fields[field]).is_none());
        }
        assert!(state.discontinuities >= 2);
    }
}
