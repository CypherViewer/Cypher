//! Bounded scalar statistics over committed, reconstructed observations.
use super::*;
use folderstorm_mcp_bridge::{
    object_properties::{Freshness, Source, ValueKind, field_spec},
    recording::TrackConfig,
    recording_store::{MAX_SUMMARY_SAMPLES, WindowRequest, visit_track_window_with_retention},
};
use serde::Serialize;
use std::{io, path::Path};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Exclusion {
    start_us: u64,
    end_us: u64,
    reason: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Request {
    pub field: String,
    pub face: Option<u8>,
    source: Option<Source>,
    freshness: Option<Freshness>,
    #[serde(default = "default_buckets")]
    buckets: usize,
    #[serde(default)]
    exclude: Vec<Exclusion>,
}

fn default_buckets() -> usize {
    16
}

impl Request {
    pub(super) fn validate(&self, track: &TrackConfig, start: u64, end: u64) -> Result<(), ToolError> {
        let field = field_spec(&self.field).ok_or_else(|| invalid("unknown recording summary field"))?;
        if !matches!(field.kind, ValueKind::Number | ValueKind::Integer)
            || !track.fields.contains(&self.field)
            || field.face != self.face.is_some()
            || self.face.is_some_and(|face| !track.faces.contains(&face))
            || !(1..=64).contains(&self.buckets)
            || self.exclude.len() > 16
            || self.exclude.iter().any(|range| {
                range.start_us < start
                    || range.end_us > end
                    || range.start_us > range.end_us
                    || range.reason.trim().is_empty()
                    || range.reason.len() > 256
                    || range.reason.chars().any(char::is_control)
            })
        {
            return Err(invalid(
                "summary needs a recorded scalar field, its face if applicable, 1 to 64 buckets, and valid reasoned exclusion intervals within the query",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
struct Point {
    elapsed_us: u64,
    sequence: u64,
    value: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
struct Bucket {
    count: usize,
    first: Option<Point>,
    minimum: Option<Point>,
    maximum: Option<Point>,
    last: Option<Point>,
}
impl Bucket {
    fn push(&mut self, point: Point) {
        self.count += 1;
        self.first.get_or_insert(point);
        if self.minimum.is_none_or(|prior| point.value < prior.value) {
            self.minimum = Some(point);
        }
        if self.maximum.is_none_or(|prior| point.value > prior.value) {
            self.maximum = Some(point);
        }
        self.last = Some(point);
    }
}

fn percentile(sorted: &[f64], fraction: f64) -> Option<f64> {
    let last = sorted.len().checked_sub(1)?;
    let index = last as f64 * fraction;
    let lower = sorted[index.floor() as usize];
    let upper = sorted[index.ceil() as usize];
    let part = index.fract();
    Some(lower * (1.0 - part) + upper * part)
}

#[derive(Default)]
struct Coverage {
    observed: u64,
    excluded: u64,
    unavailable: u64,
    filtered: u64,
    missed_intervals: u64,
    first_us: Option<u64>,
    last_us: Option<u64>,
}

pub(super) fn read(
    root: &Path,
    recording_id: &str,
    track: &TrackConfig,
    start: u64,
    end: u64,
    request: &Request,
    finalized: bool,
) -> io::Result<Value> {
    let object = Uuid::parse_str(&track.object_id).map_err(io::Error::other)?;
    let mut coverage = Coverage::default();
    let mut values = Vec::new();
    let mut buckets = vec![Bucket::default(); request.buckets];
    let mut extrema = Bucket::default();
    let span = end.saturating_sub(start).max(1);
    let visit = visit_track_window_with_retention(
        root,
        recording_id,
        &track.track_id,
        WindowRequest {
            start_us: start,
            end_us: end,
            limit: MAX_SUMMARY_SAMPLES,
            after_sequence: None,
        },
        |timing, snapshot, _| {
            coverage.observed += 1;
            coverage.first_us.get_or_insert(timing.elapsed_us);
            coverage.last_us = Some(timing.elapsed_us);
            coverage.missed_intervals = coverage.missed_intervals.saturating_add(timing.missed_intervals);
            if let Some(snapshot) = snapshot
                && Uuid::parse_str(&snapshot.object_id).ok() != Some(object)
            {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "recording object mismatch"));
            }
            if request
                .exclude
                .iter()
                .any(|range| (range.start_us..=range.end_us).contains(&timing.elapsed_us))
            {
                coverage.excluded += 1;
                return Ok(());
            }
            let observation = snapshot.and_then(|snapshot| match request.face {
                Some(face) => snapshot.faces.get(&face)?.get(&request.field),
                None => snapshot.fields.get(&request.field),
            });
            let Some(observation) = observation.filter(|observation| observation.availability == Availability::Available) else {
                coverage.unavailable += 1;
                return Ok(());
            };
            if request.source.is_some_and(|source| observation.source != Some(source))
                || request.freshness.is_some_and(|freshness| observation.freshness != freshness)
            {
                coverage.filtered += 1;
                return Ok(());
            }
            let Some(value) = observation.value.as_ref().and_then(Value::as_f64).filter(|value| value.is_finite()) else {
                coverage.unavailable += 1;
                return Ok(());
            };
            let point = Point {
                elapsed_us: timing.elapsed_us,
                sequence: timing.sequence,
                value,
            };
            let index = ((timing.elapsed_us.saturating_sub(start) * request.buckets as u64 / span) as usize).min(request.buckets - 1);
            buckets[index].push(point);
            extrema.push(point);
            values.push(value);
            Ok(())
        },
    )?;
    values.sort_unstable_by(f64::total_cmp);
    let mean = (!values.is_empty())
        .then(|| values.iter().map(|value| *value / values.len() as f64).sum::<f64>())
        .filter(|value| value.is_finite());
    let scheduled = coverage.observed.saturating_add(coverage.missed_intervals);
    Ok(
        json!({"recording_id":recording_id,"track_id":track.track_id,"start_us":start,"end_us":end,"storage_finalized_at_request":finalized,"truncated":visit.truncated,"retained_start_us":visit.retained_start_us,"history_evicted":visit.retained_start_us.is_some_and(|cutoff|start<cutoff),"summary":{"selection":request,"units":field_spec(&request.field).map(|field|field.units),"count":values.len(),"mean":mean,"minimum":extrema.minimum,"maximum":extrema.maximum,"first":extrema.first,"last":extrema.last,"percentiles":{"p05":percentile(&values,0.05),"p50":percentile(&values,0.5),"p95":percentile(&values,0.95)},"buckets":buckets,"coverage":{"observed":coverage.observed,"excluded":coverage.excluded,"unavailable":coverage.unavailable,"filtered":coverage.filtered,"missed_intervals":coverage.missed_intervals,"first_observed_us":coverage.first_us,"last_observed_us":coverage.last_us,"observed_schedule_fraction":(scheduled>0).then(||coverage.observed as f64 / scheduled as f64)},"raw_evidence_retained":visit.retained_start_us.is_none_or(|cutoff|start>=cutoff)}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn buckets_keep_extrema_and_original_time_and_percentiles_are_exact() {
        let mut bucket = Bucket::default();
        for (sequence, value) in [3.0, -1.0, 8.0, 4.0].into_iter().enumerate() {
            bucket.push(Point {
                elapsed_us: sequence as u64 * 200,
                sequence: sequence as u64,
                value,
            });
        }
        assert_eq!(bucket.minimum.unwrap().elapsed_us, 200);
        assert_eq!(bucket.maximum.unwrap().elapsed_us, 400);
        assert_eq!(bucket.first.unwrap().value, 3.0);
        assert_eq!(bucket.last.unwrap().value, 4.0);
        assert_eq!(percentile(&[-1.0, 3.0, 4.0, 8.0], 0.5), Some(3.5));
        assert_eq!(percentile(&[], 0.5), None);
    }
}
