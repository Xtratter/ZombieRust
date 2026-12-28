use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Sample {
    last: Option<Instant>,
    intervals: VecDeque<Duration>,
}

impl Sample {
    pub fn reset(&mut self) {
        self.last = None;
        self.intervals.clear();
    }

    pub fn record(&mut self, now: Instant) {
        if let Some(last) = self.last.replace(now) {
            if self.intervals.len() == 240 {
                self.intervals.pop_front();
            }
            self.intervals.push_back(now.duration_since(last));
        }
    }

    pub fn summary(&self) -> String {
        let mut frames: Vec<_> = self.intervals.iter().copied().collect();
        let seconds = frames.iter().sum::<Duration>().as_secs_f64();
        if seconds == 0. {
            return "Present sample: pending".into();
        }
        frames.sort_unstable();
        let p95 = frames[(frames.len() * 95).div_ceil(100) - 1];
        format!(
            "Present {:.2}s / {:.1} FPS\np95 {:.2} ms",
            seconds,
            frames.len() as f64 / seconds,
            p95.as_secs_f64() * 1000.
        )
    }
}

#[test]
fn interval_sample() {
    let mut sample = Sample::default();
    let now = Instant::now();
    for i in 0..=240 {
        sample.record(now + Duration::from_millis(i * 10));
    }
    assert_eq!(sample.summary(), "Present 2.40s / 100.0 FPS\np95 10.00 ms");
    sample.reset();
    sample.record(now + Duration::from_secs(30));
    assert_eq!(sample.summary(), "Present sample: pending");
}
