//! Local frame and transport measurements for authorized object observations.
use aurora_net::{NetStatsSnapshot, RegionHandle, stats::MainPing};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(crate) struct FrameTiming {
    pub at: Instant,
    pub serial: u64,
    pub period_ms: f64,
    pub wall_work_ms: Option<f64>,
    pub cpu_encode_ms: Option<f32>,
    pub gpu_latest: Option<aurora_render::PrimaryGpuTime>,
    pub transport: Option<TransportTiming>,
}

#[derive(Clone, Copy)]
pub(crate) struct TransportTiming {
    pub counters: NetStatsSnapshot,
    pub pending_events: usize,
    pub main_ping: Option<MainPing>,
    pub rates: Option<Rates>,
}

#[derive(Clone, Copy)]
pub(crate) struct Rates {
    pub interval_seconds: f64,
    pub in_kbps: f64,
    pub out_kbps: f64,
    pub confirmed_loss_percent: Option<f64>,
}

#[derive(Default)]
pub(crate) struct Timing {
    pub last: Option<FrameTiming>,
    pub handoff_count: u64,
    pub handoff_at: Option<Instant>,
    pub main_region: Option<RegionHandle>,
    transport_baseline: Option<NetStatsSnapshot>,
}

impl Timing {
    pub fn handoff(&mut self, region: RegionHandle, now: Instant) {
        if self.main_region != Some(region) {
            self.handoff_count = self.handoff_count.saturating_add(1);
            self.main_region = Some(region);
            self.handoff_at = Some(now);
        }
    }

    pub fn frame(&mut self, mut observation: FrameTiming) {
        if let Some(transport) = &mut observation.transport {
            // NetClient's counters may survive a logout. Keep this login's
            // measurements independent from the previous one.
            let baseline = *self.transport_baseline.get_or_insert(transport.counters);
            let current = &mut transport.counters;
            current.packets_in = current.packets_in.saturating_sub(baseline.packets_in);
            current.packets_out = current.packets_out.saturating_sub(baseline.packets_out);
            current.bytes_in = current.bytes_in.saturating_sub(baseline.bytes_in);
            current.bytes_out = current.bytes_out.saturating_sub(baseline.bytes_out);
            current.packets_lost = current.packets_lost.saturating_sub(baseline.packets_lost);
            current.seq_gaps = current.seq_gaps.saturating_sub(baseline.seq_gaps);
            current.seq_late = current.seq_late.saturating_sub(baseline.seq_late);
            transport.rates = self.last.and_then(|last| {
                let previous = last.transport?.counters;
                let interval_seconds = observation.at.checked_duration_since(last.at)?.as_secs_f64();
                if interval_seconds <= 0.0 {
                    return None;
                }
                let current = transport.counters;
                let incoming = current.bytes_in.checked_sub(previous.bytes_in)?;
                let outgoing = current.bytes_out.checked_sub(previous.bytes_out)?;
                let packets = current.packets_in.checked_sub(previous.packets_in)?;
                let lost = current.packets_lost.checked_sub(previous.packets_lost)?;
                let total = packets.saturating_add(lost);
                Some(Rates {
                    interval_seconds,
                    in_kbps: incoming as f64 * 8.0 / 1000.0 / interval_seconds,
                    out_kbps: outgoing as f64 * 8.0 / 1000.0 / interval_seconds,
                    confirmed_loss_percent: (total > 0).then(|| lost as f64 * 100.0 / total as f64),
                })
            });
        }
        self.last = Some(observation);
    }
}

pub(crate) fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}
