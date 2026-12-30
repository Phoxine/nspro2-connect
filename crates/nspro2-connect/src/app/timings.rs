use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const MAX_SAMPLES: usize = 100_000;
const MAX_WINDOWS: usize = 1024;

#[derive(Default)]
pub(super) struct Samples {
    minute: u64,
    values: Vec<u64>,
    windows: VecDeque<Summary>,
    evicted: u64,
}

struct Summary {
    minute: u64,
    n: usize,
    total_ns: u128,
    percentiles_ns: [u64; 3],
    max_ns: u64,
}

impl Samples {
    pub(super) fn record(&mut self, since_start: Duration, elapsed: Duration) {
        let minute = since_start.as_secs() / 60;
        if minute != self.minute || self.values.len() == MAX_SAMPLES {
            self.finish_window();
            self.minute = minute;
        }
        self.values.push(elapsed.as_nanos() as u64);
    }

    fn finish_window(&mut self) {
        let n = self.values.len();
        if n == 0 {
            return;
        }
        // Select exact nearest ranks in linear time, without copying or sorting
        // the full window. Reuse its storage throughout this connection.
        let percentiles_ns =
            [50, 95, 99].map(|p| *self.values.select_nth_unstable((n * p).div_ceil(100) - 1).1);
        if self.windows.len() == MAX_WINDOWS {
            self.windows.pop_front();
            self.evicted += 1;
        }
        self.windows.push_back(Summary {
            minute: self.minute,
            n,
            total_ns: self.values.iter().map(|&v| u128::from(v)).sum(),
            percentiles_ns,
            max_ns: *self.values.iter().max().unwrap(),
        });
        self.values.clear();
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.values.len() + self.windows.iter().map(|w| w.n).sum::<usize>()
    }

    fn print(&mut self, label: &str, report_rate: bool) {
        self.finish_window();
        if self.evicted > 0 {
            println!("{label} older windows discarded: {}", self.evicted);
        }
        for window in &self.windows {
            let Summary {
                minute,
                n,
                total_ns,
                percentiles_ns,
                max_ns,
            } = *window;
            let us = |ns: u64| ns as f64 / 1000.0;
            let [p50, p95, p99] = percentiles_ns.map(us);
            let max = us(max_ns);
            println!(
                "{label} (us) n={n} p50={p50:.2} p95={p95:.2} p99={p99:.2} max={max:.2} minute={minute}"
            );
            if report_rate && total_ns > 0 {
                let elapsed = total_ns as f64 / 1e9;
                println!(
                    "BLE sample window {elapsed:.2} s, {:.2} Hz minute={minute}",
                    n as f64 / elapsed
                );
            }
        }
    }
}

pub(super) struct Timings {
    pub(super) start: Instant,
    pub(super) intervals: Samples,
    pub(super) mapping: Samples,
    pub(super) submission: Samples,
    pub(super) input_timeouts: u32,
}

impl Default for Timings {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            intervals: Samples::default(),
            mapping: Samples::default(),
            submission: Samples::default(),
            input_timeouts: 0,
        }
    }
}

impl Timings {
    pub(super) fn print(&mut self) {
        println!("Input timeouts: {}", self.input_timeouts);
        self.intervals.print("BLE interval", true);
        self.mapping.print("Decode + map", false);
        self.submission.print("Xbox submit", false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarizes_nonempty_minutes_and_final_partial_window() {
        let mut samples = Samples::default();
        for n in (1..=100).rev() {
            samples.record(Duration::from_secs(59), Duration::from_nanos(n));
        }
        samples.record(Duration::from_secs(60), Duration::ZERO);
        samples.record(Duration::from_secs(240), Duration::from_nanos(7));
        samples.finish_window();
        assert_eq!(samples.windows.len(), 3);
        let first = &samples.windows[0];
        assert_eq!(first.percentiles_ns, [50, 95, 99]);
        assert_eq!((first.max_ns, first.total_ns), (100, 5050));
        assert_eq!(samples.windows[1].minute, 1);
        assert_eq!(samples.windows[2].minute, 4);
        assert_eq!(samples.windows[2].percentiles_ns, [7; 3]);
    }

    #[test]
    fn splits_full_windows_and_keeps_recent_activity() {
        let mut samples = Samples::default();
        for _ in 0..=MAX_SAMPLES {
            samples.record(Duration::ZERO, Duration::ZERO);
        }
        assert_eq!(samples.windows[0].n, MAX_SAMPLES);
        assert_eq!(samples.len(), MAX_SAMPLES + 1);
        for minute in 1..=MAX_WINDOWS {
            samples.record(Duration::from_secs(minute as u64 * 60), Duration::ZERO);
        }
        samples.finish_window();
        assert_eq!(samples.evicted, 2);
        assert_eq!(samples.windows.len(), MAX_WINDOWS);
        assert_eq!(samples.windows[0].minute, 1);
        assert_eq!(samples.windows.back().unwrap().minute, MAX_WINDOWS as u64);
    }
}
