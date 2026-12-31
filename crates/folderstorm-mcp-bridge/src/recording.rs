//! Bounded monotonic recording schedule and versioned keyframe/delta format.
//! The caller supplies actual viewer observation times; missed deadlines
//! never create artificial simulator samples.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::object_properties::{Availability, Observation, Snapshot, field_spec};

pub const VERSION: u32 = 1;
pub const MAX_TRACKS: usize = 8;
pub const MAX_FIELDS: usize = 16;
pub const MAX_FACES: usize = 8;
pub const MAX_DURATION_MS: u64 = 30 * 60 * 1000;
pub const MAX_DELAY_MS: u64 = 60 * 1000;
pub const MIN_INTERVAL_MS: u64 = 50;
pub const MAX_INTERVAL_MS: u64 = 10_000;
pub const MAX_AGGREGATE_HZ: u64 = 80;
pub const KEYFRAME_INTERVAL: u64 = 30;
pub const MAX_MARKERS: usize = 256;
pub const MAX_MARKER_TEXT: usize = 512;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    #[default]
    Info,
    Warning,
    Error,
}

/// A local timeline annotation. The annotation time may refer to an
/// earlier observation; submitted_us preserves when it was actually added.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    pub sequence: u64,
    pub elapsed_us: u64,
    pub submitted_us: u64,
    pub origin: String,
    pub text: String,
    pub tags: Vec<String>,
    pub severity: Severity,
    pub exclusion_reason: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum Cadence {
    Interval { milliseconds: u64 },
    Hz { hz: u64 },
    OnChange { min_interval_ms: u64 },
}

impl Cadence {
    pub fn interval_us(self) -> Result<u64, &'static str> {
        let millis = match self {
            Self::Interval { milliseconds } => milliseconds,
            Self::OnChange { min_interval_ms } => min_interval_ms,
            Self::Hz { hz } if (1..=20).contains(&hz) => return Ok(1_000_000 / hz),
            Self::Hz { .. } => return Err("hz must be from 1 to 20"),
        };
        if !(MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(&millis) {
            return Err("sample interval must be from 50 to 10000 milliseconds");
        }
        Ok(millis * 1000)
    }

    pub fn on_change(self) -> bool {
        matches!(self, Self::OnChange { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrackConfig {
    pub track_id: String,
    pub object_id: String,
    pub fields: Vec<String>,
    #[serde(default)]
    pub faces: Vec<u8>,
    pub cadence: Cadence,
}

fn valid_token(value: &str) -> bool {
    !value.is_empty() && value.len() <= 64 && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub tracks: Vec<TrackConfig>,
    pub duration_ms: u64,
    #[serde(default)]
    pub start_delay_ms: u64,
}

impl Config {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.tracks.is_empty() || self.tracks.len() > MAX_TRACKS {
            return Err("recording needs 1 to 8 tracks");
        }
        if self.duration_ms == 0 || self.duration_ms > MAX_DURATION_MS || self.start_delay_ms > MAX_DELAY_MS {
            return Err("duration or scheduled delay is outside the recording limits");
        }
        let mut ids = BTreeSet::new();
        let mut rate = 0;
        for track in &self.tracks {
            if !valid_token(&track.track_id) || !ids.insert(&track.track_id) || !valid_token(&track.object_id) {
                return Err("invalid or repeated track selector");
            }
            if track.fields.is_empty()
                || track.fields.len() > MAX_FIELDS
                || track.fields.iter().collect::<BTreeSet<_>>().len() != track.fields.len()
            {
                return Err("each track needs 1 to 16 distinct known fields");
            }
            let mut uses_faces = false;
            for path in &track.fields {
                let spec = field_spec(path).ok_or("unknown property recording path")?;
                uses_faces |= spec.face;
            }
            if track.faces.len() > MAX_FACES
                || track.faces.iter().any(|face| *face >= 64)
                || track.faces.iter().collect::<BTreeSet<_>>().len() != track.faces.len()
                || uses_faces && track.faces.is_empty()
            {
                return Err("recorded face fields require 1 to 8 distinct explicit face indices");
            }
            rate += 1_000_000_u64.div_ceil(track.cadence.interval_us()?);
        }
        if rate > MAX_AGGREGATE_HZ {
            return Err("aggregate requested sample rate exceeds 80 Hz");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Created,
    Scheduled,
    Running,
    Stopped,
    Failed,
    Interrupted,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackStats {
    pub due: u64,
    pub missed: u64,
    pub queued: u64,
    pub dropped: u64,
    pub unchanged: u64,
}

#[derive(Clone, Debug)]
struct Clock {
    period_us: u64,
    next_us: u64,
    stats: TrackStats,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Due {
    pub track_id: String,
    pub configuration_revision: u64,
    pub sequence: u64,
    pub elapsed_us: u64,
    pub scheduled_us: u64,
    pub missed_intervals: u64,
}

/// A deterministic monotonic clock, with no I/O or sleep on the frame thread.
/// All caller times are microseconds since a private viewer clock anchor.
#[derive(Clone, Debug)]
pub struct Timeline {
    pub config: Config,
    pub phase: Phase,
    pub configuration_revision: u64,
    pub started_us: Option<u64>,
    pub stopped_us: Option<u64>,
    pub stop_reason: Option<String>,
    sequence: u64,
    clocks: Vec<Clock>,
}

impl Timeline {
    pub fn new(config: Config) -> Result<Self, &'static str> {
        config.validate()?;
        let clocks = config
            .tracks
            .iter()
            .map(|track| {
                Ok(Clock {
                    period_us: track.cadence.interval_us()?,
                    next_us: 0,
                    stats: TrackStats::default(),
                })
            })
            .collect::<Result<_, &'static str>>()?;
        Ok(Self {
            config,
            phase: Phase::Created,
            configuration_revision: 1,
            started_us: None,
            stopped_us: None,
            stop_reason: None,
            sequence: 0,
            clocks,
        })
    }

    pub fn start(&mut self, now_us: u64) -> Result<(), &'static str> {
        match self.phase {
            Phase::Created => {
                let start = now_us.saturating_add(self.config.start_delay_ms * 1000);
                self.started_us = Some(start);
                self.phase = if start > now_us { Phase::Scheduled } else { Phase::Running };
                for clock in &mut self.clocks {
                    clock.next_us = start;
                }
                Ok(())
            }
            Phase::Scheduled | Phase::Running => Ok(()),
            _ => Err("a terminal recording cannot be restarted"),
        }
    }

    pub fn stop(&mut self, now_us: u64, reason: &str) {
        if matches!(self.phase, Phase::Stopped | Phase::Failed | Phase::Interrupted) {
            return;
        }
        self.phase = Phase::Stopped;
        self.stopped_us = Some(now_us);
        self.stop_reason = Some(reason.to_owned());
    }

    pub fn fail(&mut self, now_us: u64, reason: &str) {
        self.phase = Phase::Failed;
        self.stopped_us = Some(now_us);
        self.stop_reason = Some(reason.to_owned());
    }

    pub fn update_cadence(&mut self, track_id: &str, cadence: Cadence, now_us: u64) -> Result<bool, &'static str> {
        if matches!(self.phase, Phase::Stopped | Phase::Failed | Phase::Interrupted) {
            return Err("recording has ended");
        }
        let index = self
            .config
            .tracks
            .iter()
            .position(|track| track.track_id == track_id)
            .ok_or("unknown recording track")?;
        if self.config.tracks[index].cadence == cadence {
            return Ok(false);
        }
        let mut next = self.config.clone();
        next.tracks[index].cadence = cadence;
        next.validate()?;
        let period = cadence.interval_us()?;
        self.config = next;
        self.configuration_revision = self.configuration_revision.saturating_add(1);
        self.clocks[index].period_us = period;
        self.clocks[index].next_us = if self.phase == Phase::Scheduled {
            self.started_us.unwrap_or(now_us)
        } else {
            now_us.saturating_add(period)
        };
        Ok(true)
    }

    pub fn due(&mut self, now_us: u64) -> Vec<Due> {
        let Some(start) = self.started_us else { return Vec::new() };
        if self.phase == Phase::Scheduled && now_us >= start {
            self.phase = Phase::Running;
        }
        if self.phase != Phase::Running {
            return Vec::new();
        }
        if now_us.saturating_sub(start) >= self.config.duration_ms * 1000 {
            self.stop(now_us, "duration_complete");
            return Vec::new();
        }
        let mut due = Vec::new();
        for (track, clock) in self.config.tracks.iter().zip(&mut self.clocks) {
            if now_us < clock.next_us {
                continue;
            }
            let missed = (now_us - clock.next_us) / clock.period_us;
            let scheduled = clock.next_us.saturating_add(missed.saturating_mul(clock.period_us));
            clock.next_us = scheduled.saturating_add(clock.period_us);
            clock.stats.due = clock.stats.due.saturating_add(1);
            clock.stats.missed = clock.stats.missed.saturating_add(missed);
            self.sequence = self.sequence.saturating_add(1);
            due.push(Due {
                track_id: track.track_id.clone(),
                configuration_revision: self.configuration_revision,
                sequence: self.sequence,
                elapsed_us: now_us - start,
                scheduled_us: scheduled - start,
                missed_intervals: missed,
            });
        }
        due
    }

    pub fn track(&self, id: &str) -> Option<&TrackConfig> {
        self.config.tracks.iter().find(|track| track.track_id == id)
    }

    pub fn stats(&self) -> BTreeMap<String, TrackStats> {
        self.config
            .tracks
            .iter()
            .zip(&self.clocks)
            .map(|(track, clock)| (track.track_id.clone(), clock.stats.clone()))
            .collect()
    }

    pub fn record_result(&mut self, track: &str, result: SampleResult) {
        if let Some(index) = self.config.tracks.iter().position(|entry| entry.track_id == track) {
            let stats = &mut self.clocks[index].stats;
            let count = match result {
                SampleResult::Queued => &mut stats.queued,
                SampleResult::Dropped => &mut stats.dropped,
                SampleResult::Unchanged => &mut stats.unchanged,
            };
            *count = count.saturating_add(1);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleResult {
    Queued,
    Dropped,
    Unchanged,
}

/// Changed field observations and changed face maps. Deletions carry null;
/// a changed face map replaces only that prim-local face.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Delta {
    pub revision: String,
    pub sampled_at_unix_ms: u64,
    pub fields: BTreeMap<String, Option<Observation>>,
    #[serde(deserialize_with = "crate::object_properties::deserialize_face_map")]
    pub faces: BTreeMap<u8, Option<BTreeMap<String, Observation>>>,
}

fn patch<K: Clone + Ord, V: Clone + PartialEq>(old: &BTreeMap<K, V>, new: &BTreeMap<K, V>) -> BTreeMap<K, Option<V>> {
    old.keys()
        .chain(new.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|key| old.get(*key) != new.get(*key))
        .map(|key| (key.clone(), new.get(key).cloned()))
        .collect()
}

impl Delta {
    pub fn between(old: &Snapshot, new: &Snapshot) -> Option<Self> {
        if old.schema_version != new.schema_version
            || old.object_id != new.object_id
            || old.region_handle != new.region_handle
            || old.extra != new.extra
        {
            return None;
        }
        Some(Self {
            revision: new.revision.clone(),
            sampled_at_unix_ms: new.sampled_at_unix_ms,
            fields: patch(&old.fields, &new.fields),
            faces: patch(&old.faces, &new.faces),
        })
    }
    pub fn changed(&self) -> bool {
        !self.fields.is_empty() || !self.faces.is_empty()
    }
    pub fn apply(&self, prior: &Snapshot) -> Snapshot {
        let mut next = prior.clone();
        next.revision.clone_from(&self.revision);
        next.sampled_at_unix_ms = self.sampled_at_unix_ms;
        for (path, value) in &self.fields {
            if let Some(value) = value {
                next.fields.insert(path.clone(), value.clone());
            } else {
                next.fields.remove(path);
            }
        }
        for (face, value) in &self.faces {
            if let Some(value) = value {
                next.faces.insert(*face, value.clone());
            } else {
                next.faces.remove(face);
            }
        }
        next
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Payload {
    Keyframe { snapshot: Snapshot },
    Delta { delta: Delta },
    Unavailable { availability: Availability },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub timing: Due,
    pub payload: Payload,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object_properties::{Frame, Freshness, Source};
    use serde_json::json;

    fn track(id: &str, cadence: Cadence) -> TrackConfig {
        TrackConfig {
            track_id: id.into(),
            object_id: "00000000-0000-0000-0000-000000000001".into(),
            fields: vec!["transform.position".into()],
            faces: vec![],
            cadence,
        }
    }

    #[test]
    fn independent_rates_update_and_skip_missed_deadlines_without_inventing_samples() {
        let mut recorder = Timeline::new(Config {
            tracks: vec![track("a", Cadence::Hz { hz: 10 }), track("b", Cadence::Hz { hz: 2 })],
            duration_ms: 30_000,
            start_delay_ms: 500,
        })
        .expect("config");
        recorder.start(1_000_000).expect("start");
        assert!(recorder.due(1_499_999).is_empty());
        for t in (1_500_000..11_500_000).step_by(50_000) {
            let _ = recorder.due(t);
        }
        assert_eq!(recorder.stats()["a"].due, 100);
        assert_eq!(recorder.stats()["b"].due, 20);
        assert!(recorder.update_cadence("b", Cadence::Hz { hz: 5 }, 11_500_000).expect("update"));
        for t in (11_500_000..31_500_000).step_by(50_000) {
            let _ = recorder.due(t);
        }
        assert_eq!(recorder.stats()["a"].due, 300);
        assert_eq!(recorder.stats()["b"].due, 119);
        assert!(recorder.due(31_500_000).is_empty());
        assert_eq!(recorder.phase, Phase::Stopped);
        let stopped = recorder.stopped_us;
        recorder.stop(32_000_000, "repeat");
        assert_eq!(recorder.stopped_us, stopped);
        let mut delayed = Timeline::new(Config {
            tracks: vec![track("a", Cadence::Hz { hz: 10 })],
            duration_ms: 3000,
            start_delay_ms: 0,
        })
        .expect("config");
        delayed.start(0).expect("start");
        assert_eq!(delayed.due(550_000).len(), 1);
        assert_eq!(delayed.stats()["a"].missed, 5);
    }

    #[test]
    fn budgets_reject_excessive_rates_and_unbounded_face_selection() {
        let tracks = (0..5).map(|i| track(&format!("t-{i}"), Cadence::Hz { hz: 20 })).collect();
        assert!(
            Timeline::new(Config {
                tracks,
                duration_ms: 1000,
                start_delay_ms: 0
            })
            .is_err()
        );
        let mut face = track("face", Cadence::Hz { hz: 1 });
        face.fields = vec!["face.color".into()];
        assert!(
            Timeline::new(Config {
                tracks: vec![face],
                duration_ms: 1000,
                start_delay_ms: 0
            })
            .is_err()
        );
    }

    #[test]
    fn deltas_reconstruct_exact_fields_and_availability_from_keyframe() {
        let mut a = Snapshot {
            schema_version: 1,
            object_id: "object".into(),
            region_handle: 7,
            sampled_at_unix_ms: 100,
            revision: "a".into(),
            fields: BTreeMap::new(),
            faces: BTreeMap::new(),
            extra: BTreeMap::new(),
        };
        a.fields.insert(
            "transform.position".into(),
            Observation::available(json!([1, 2, 3]), Source::ViewerState, Freshness::Cached, Some(Frame::Region)),
        );
        let mut b = a.clone();
        b.revision = "b".into();
        b.sampled_at_unix_ms = 101;
        b.fields.insert(
            "transform.position".into(),
            Observation::available(json!([2, 2, 3]), Source::ViewerState, Freshness::Cached, Some(Frame::Region)),
        );
        b.fields
            .insert("physics.mass".into(), Observation::unavailable(Availability::Unknown));
        let delta = Delta::between(&a, &b).expect("delta");
        assert!(delta.changed());
        let encoded = serde_json::to_string(&delta).expect("serialize");
        let decoded: Delta = serde_json::from_str(&encoded).expect("deserialize");
        assert_eq!(decoded.apply(&a), b);
    }
}
