//! Opt-in, bounded observations of native primary frame handoffs and results.
//! These are CPU monotonic handoff/acknowledgment instants, never GPU fences or
//! display scanout times. Hardware-generated presents have no primary packet.
use crate::packet::Capture;
use crate::types::RenderStats;
use std::collections::VecDeque;
use std::time::Instant;

const MAX_QUEUED: usize = 120;
// There is ordinarily one active render job, plus the previous result being
// collected by the owner. Bound this independently to handle worker failure.
const MAX_PENDING: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrimaryFrameSubmission {
    pub index: u64,
    pub submitted_at: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrimaryFrameAck {
    pub index: u64,
    pub submitted_at: Instant,
    /// Backend finished the frame result, without an additional GPU wait.
    pub acknowledged_at: Instant,
    /// Main thread accepted that result (may be later than the backend).
    pub received_at: Instant,
    pub presented: bool,
    pub unshown: bool,
    pub window_refused: bool,
}

#[derive(Debug, Default)]
pub struct PrimaryFrameSubmissions {
    pub frames: Vec<PrimaryFrameSubmission>,
    /// Older submission notifications evicted since the previous drain.
    pub dropped: u64,
}

#[derive(Debug, Default)]
pub struct PrimaryFrameBatch {
    pub frames: Vec<PrimaryFrameAck>,
    /// Older completed results evicted since the previous drain.
    pub dropped: u64,
    /// Submitted native frames whose backend result was lost.
    pub missing: u64,
    /// Submitted native frames still awaiting a backend result.
    pub pending: usize,
}

#[derive(Default)]
pub(crate) struct PrimaryFrames {
    enabled: bool,
    pending: VecDeque<PrimaryFrameSubmission>,
    submissions: VecDeque<PrimaryFrameSubmission>,
    acks: VecDeque<PrimaryFrameAck>,
    submission_drops: u64,
    ack_drops: u64,
    missing: u64,
}

/// Only a primary window packet qualifies, including its ordinary screen or
/// world capture. Snapshots, offscreen films and caller-owned textures do not.
pub(crate) fn is_primary(native_window: bool, external_output: bool, capture: Option<Capture>) -> bool {
    native_window && !external_output && !matches!(capture, Some(Capture::Snapshot(_) | Capture::Film(_, Some(_), _)))
}

impl PrimaryFrames {
    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn set_enabled(&mut self, enabled: bool) {
        if self.enabled != enabled {
            *self = Self {
                enabled,
                ..Default::default()
            };
        }
    }

    pub(crate) fn submit(&mut self, index: u64, submitted_at: Instant) {
        if !self.enabled {
            return;
        }
        let submission = PrimaryFrameSubmission { index, submitted_at };
        if self.pending.len() == MAX_PENDING {
            self.pending.pop_front();
            self.missing = self.missing.saturating_add(1);
        }
        self.pending.push_back(submission);
        if self.submissions.len() == MAX_QUEUED {
            self.submissions.pop_front();
            self.submission_drops = self.submission_drops.saturating_add(1);
        }
        self.submissions.push_back(submission);
    }

    pub(crate) fn acknowledge(&mut self, index: u64, acknowledged_at: Instant, received_at: Instant, stats: RenderStats) {
        // Match the actual submitted index. A duplicate or late result from
        // disabled capture cannot create a new observation.
        let Some(i) = self.pending.iter().position(|entry| entry.index == index) else {
            return;
        };
        let Some(submission) = self.pending.remove(i) else {
            return;
        };
        if self.acks.len() == MAX_QUEUED {
            self.acks.pop_front();
            self.ack_drops = self.ack_drops.saturating_add(1);
        }
        self.acks.push_back(PrimaryFrameAck {
            index,
            submitted_at: submission.submitted_at,
            acknowledged_at,
            received_at,
            presented: stats.presented,
            unshown: stats.unshown,
            window_refused: stats.window_refused,
        });
    }

    pub(crate) fn failed(&mut self) {
        self.missing = self.missing.saturating_add(self.pending.len() as u64);
        self.pending.clear();
    }

    pub(crate) fn take_submissions(&mut self) -> PrimaryFrameSubmissions {
        PrimaryFrameSubmissions {
            frames: self.submissions.drain(..).collect(),
            dropped: std::mem::take(&mut self.submission_drops),
        }
    }

    pub(crate) fn take_acks(&mut self) -> PrimaryFrameBatch {
        PrimaryFrameBatch {
            frames: self.acks.drain(..).collect(),
            dropped: std::mem::take(&mut self.ack_drops),
            missing: std::mem::take(&mut self.missing),
            pending: self.pending.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn primary_frames_include_native_window_captures_only() {
        assert!(is_primary(true, false, None));
        assert!(is_primary(true, false, Some(Capture::Scene)));
        assert!(is_primary(true, false, Some(Capture::Full)));
        assert!(is_primary(true, false, Some(Capture::Film(1, None, None))));
        assert!(!is_primary(false, false, None));
        assert!(!is_primary(true, true, None));
        let photo = crate::SnapshotSpec {
            width: 64,
            height: 64,
            interface: false,
            huds: false,
            photo: (64, 64),
            cube: None,
            id: 1,
        };
        assert!(!is_primary(true, false, Some(Capture::Snapshot(photo))));
        assert!(!is_primary(true, false, Some(Capture::Film(1, Some(photo), None))));
    }

    #[test]
    fn separate_acknowledgments_preserve_indexes_times_and_native_status() {
        let now = Instant::now();
        let mut trace = PrimaryFrames::default();
        trace.submit(1, now);
        trace.set_enabled(true);
        trace.submit(2, now);
        trace.submit(3, now + Duration::from_millis(5));
        let handoffs = trace.take_submissions();
        assert_eq!(handoffs.frames.iter().map(|s| s.index).collect::<Vec<_>>(), vec![2, 3]);
        assert_eq!(handoffs.frames[1].submitted_at, now + Duration::from_millis(5));
        assert!(trace.take_submissions().frames.is_empty());
        let first = now + Duration::from_millis(7);
        let last = now + Duration::from_millis(9);
        trace.acknowledge(
            2,
            first,
            last,
            RenderStats {
                presented: true,
                ..Default::default()
            },
        );
        trace.acknowledge(
            3,
            last,
            last,
            RenderStats {
                unshown: true,
                window_refused: true,
                ..Default::default()
            },
        );
        trace.acknowledge(3, last, last, RenderStats::default());
        let batch = trace.take_acks();
        assert_eq!(batch.frames.len(), 2);
        assert_eq!(batch.frames[0].index, 2);
        assert_eq!(batch.frames[0].submitted_at, now);
        assert_eq!(batch.frames[0].acknowledged_at, first);
        assert_eq!(batch.frames[0].received_at, last);
        assert!(batch.frames[0].presented);
        assert_eq!(batch.frames[1].index, 3);
        assert!(batch.frames[1].unshown && batch.frames[1].window_refused);
        assert!(!batch.frames[1].presented);
        assert_eq!(batch.pending, 0);
        assert!(trace.take_acks().frames.is_empty());
    }

    #[test]
    fn bounded_queues_count_eviction_and_worker_loss_without_reusing_old_results() {
        let now = Instant::now();
        let mut trace = PrimaryFrames::default();
        trace.set_enabled(true);
        for index in 0..(MAX_QUEUED as u64 + 3) {
            trace.submit(index, now);
            trace.acknowledge(index, now, now, RenderStats::default());
        }
        let submissions = trace.take_submissions();
        assert_eq!(submissions.frames.len(), MAX_QUEUED);
        assert_eq!(submissions.dropped, 3);
        assert_eq!(submissions.frames[0].index, 3);
        let acks = trace.take_acks();
        assert_eq!(acks.frames.len(), MAX_QUEUED);
        assert_eq!(acks.dropped, 3);
        assert_eq!(acks.frames[0].index, 3);
        assert_eq!(acks.missing, 0);
        for index in 200..(200 + MAX_PENDING as u64 + 1) {
            trace.submit(index, now);
        }
        trace.failed();
        let acks = trace.take_acks();
        assert_eq!(acks.missing, MAX_PENDING as u64 + 1);
        assert_eq!(acks.pending, 0);
        assert!(acks.frames.is_empty());
        trace.set_enabled(false);
        trace.set_enabled(true);
        trace.acknowledge(200, now, now, RenderStats::default());
        assert!(trace.take_acks().frames.is_empty());
        assert!(trace.take_submissions().frames.is_empty());
    }
}
