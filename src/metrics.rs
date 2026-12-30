use ash::vk;
use std::time::{Duration, Instant};

#[derive(Default, Clone, Copy)]
pub struct Stage {
    ok: u64,
    sub: u64,
    retry: u64,
    outdated: u64,
    lost: u64,
    other: u64,
}

impl Stage {
    pub fn record(&mut self, result: Result<bool, vk::Result>) {
        match result {
            Ok(false) => self.ok += 1,
            Ok(true) => self.sub += 1,
            Err(vk::Result::TIMEOUT | vk::Result::NOT_READY) => self.retry += 1,
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => self.outdated += 1,
            Err(vk::Result::ERROR_SURFACE_LOST_KHR) => self.lost += 1,
            Err(_) => self.other += 1,
        }
    }

    pub fn delta(self, first: Self) -> Self {
        Self {
            ok: self.ok - first.ok,
            sub: self.sub - first.sub,
            retry: self.retry - first.retry,
            outdated: self.outdated - first.outdated,
            lost: self.lost - first.lost,
            other: self.other - first.other,
        }
    }
    fn share(self, first: Self) -> f64 {
        let sub = self.sub - first.sub;
        let count = self.ok - first.ok + sub;
        if count == 0 {
            return 0.;
        }
        100. * sub as f64 / count as f64
    }

    pub fn summary(self, name: &str) -> String {
        format!(
            "{name} OK {} sub {} retry {}\nOut {} lost {} other {}",
            self.ok, self.sub, self.retry, self.outdated, self.lost, self.other
        )
    }

    fn errors(self) -> u64 {
        self.outdated + self.lost + self.other
    }
}

#[derive(Default, Clone, Copy)]
pub struct Counts {
    pub acquire: Stage,
    pub present: Stage,
    pub rebuilds: u64,
    pub pause: u64,
    pub window: u64,
    pub resize: u64,
    pub suboptimal: u64,
    pub outdated: u64,
    pub lost: u64,
}

impl Counts {
    pub fn causes(&self) -> String {
        format!(
            "Rebuilds {}: pause {} window {}\nResize {} sub {} out {} lost {}",
            self.rebuilds,
            self.pause,
            self.window,
            self.resize,
            self.suboptimal,
            self.outdated,
            self.lost
        )
    }
}

const WARMUP: Duration = Duration::from_secs(5);
const TARGET: Duration = Duration::from_secs(30);
const LONG_FRAME: Duration = Duration::from_nanos(33_333_333);

fn tail_stats(sorted: &[Duration]) -> (f64, usize) {
    let tail_count = sorted.len().div_ceil(100);
    let tail = &sorted[sorted.len() - tail_count..];
    let slow = tail.iter().sum::<Duration>().as_secs_f64();
    let low = if slow > 0. {
        tail_count as f64 / slow
    } else {
        0.
    };
    (low, sorted.iter().filter(|&&d| d > LONG_FRAME).count())
}

#[derive(Default)]
pub struct Sample {
    pub measured: Option<(f64, f64)>,
    pub tail: Option<(f64, f64)>,
    pub budget: Option<Duration>,
    warmup: Option<Instant>,
    start: Option<Instant>,
    last: Option<Instant>,
    initial: Counts,
    current: Counts,
    intervals: Vec<Duration>,
    frozen: Option<String>,
    interrupted: Option<String>,
}

impl Sample {
    pub fn record(&mut self, now: Instant, counts: Counts) {
        if self.frozen.is_some() {
            return;
        }
        let warmup = *self.warmup.get_or_insert(now);
        if now.duration_since(warmup) < WARMUP {
            return;
        }
        let start = *self.start.get_or_insert(now);
        self.current = counts;
        if let Some(last) = self.last.replace(now) {
            self.intervals.push(now.duration_since(last));
        } else {
            // Отсчёт начинается с первой принятой отправки после прогрева.
            self.initial = counts;
        }
        if now.duration_since(start) >= TARGET {
            self.frozen = Some(self.result(true));
        }
    }

    pub fn interrupt(&mut self, counts: Counts) {
        if self.frozen.is_none() && self.warmup.is_some() {
            self.current = counts;
            self.frozen = Some(self.result(false));
        }
    }

    pub fn last_interval(&self) -> Duration {
        self.intervals.last().copied().unwrap_or_default()
    }

    pub fn remainder(&mut self) -> String {
        if self.intervals.is_empty() {
            return "Empty remainder".to_owned();
        }
        self.result(false).replacen("Incomplete", "Partial", 1)
    }

    pub fn restart(&mut self) {
        self.measured = None;
        self.tail = None;
        // Пока идёт новый прогрев, не теряем причину недавнего прерывания.
        if self
            .frozen
            .as_deref()
            .is_some_and(|s| s.starts_with("Incomplete"))
        {
            self.interrupted = self.frozen.take();
        }
        self.warmup = None;
        self.start = None;
        self.last = None;
        self.intervals.clear();
        self.frozen = None;
    }

    pub fn summary(&self) -> &str {
        self.frozen
            .as_deref()
            .or(self.interrupted.as_deref())
            .unwrap_or("Present sample: pending")
    }

    fn result(&mut self, complete: bool) -> String {
        let state = if complete { "Complete" } else { "Incomplete" };
        let duration = self
            .last
            .zip(self.start)
            .map(|(last, start)| last.duration_since(start).as_secs_f64())
            .unwrap_or_default();
        let count = self.intervals.len();
        if count == 0 || duration == 0. {
            return format!("{state} / warmup or no intervals");
        }
        self.intervals.sort_unstable();
        let (low, long) = tail_stats(&self.intervals);
        let percentile =
            |p: usize| self.intervals[(count * p).div_ceil(100) - 1].as_secs_f64() * 1000.;
        let acq = self.current.acquire.share(self.initial.acquire);
        let pres = self.current.present.share(self.initial.present);
        let exceeded = self
            .budget
            .map(|budget| {
                format!(
                    "\nOver {:.2} ms {:.2}%",
                    budget.as_secs_f64() * 1000.,
                    100. * self.intervals.iter().filter(|v| **v > budget).count() as f64
                        / count as f64
                )
            })
            .unwrap_or_default();
        if complete {
            self.measured = Some((count as f64 / duration, percentile(95)));
            self.tail = Some((low, percentile(99)));
        }
        format!(
            "{state} {:.2}s / {count} presents{exceeded}\n{:.1} sends/s  p95 {:.2} ms  p99 {:.2} ms\n1% Low {:.1} sends/s  Long >33.33ms {}\nSub acq {:.1}% / present {:.1}%\nRebuilds {} / errors acq {} present {}",
            duration,
            count as f64 / duration,
            percentile(95),
            percentile(99),
            low,
            long,
            acq,
            pres,
            self.current.rebuilds - self.initial.rebuilds,
            self.current.acquire.errors() - self.initial.acquire.errors(),
            self.current.present.errors() - self.initial.present.errors()
        )
    }
}

#[test]
fn slowest_one_percent_and_long_frames() {
    let mut frames = vec![Duration::from_millis(10); 198];
    frames.extend([Duration::from_millis(40), Duration::from_millis(60)]);
    let (low, long) = tail_stats(&frames);
    assert_eq!(low, 20.);
    assert_eq!(long, 2);
    assert_eq!(tail_stats(&[LONG_FRAME]).1, 0);
    assert_eq!(tail_stats(&[LONG_FRAME + Duration::from_nanos(1)]).1, 1);
}

#[test]
fn interval_sample() {
    let mut sample = Sample::default();
    let now = Instant::now();
    for i in 0..=3500 {
        sample.record(now + Duration::from_millis(i * 10), Counts::default());
    }
    assert!(sample.summary().contains("Complete 30.00s / 3000 presents"));
    assert!(
        sample
            .summary()
            .contains("100.0 sends/s  p95 10.00 ms  p99 10.00 ms")
    );
    sample.restart();
    sample.record(now + Duration::from_secs(30), Counts::default());
    assert_eq!(sample.summary(), "Present sample: pending");
}

#[test]
fn stage_counts_and_frozen_sample() {
    let mut sample = Sample::default();
    let mut counts = Counts::default();
    let now = Instant::now();
    sample.record(now, counts);
    for i in 0..=300 {
        counts.acquire.record(Ok(i % 2 == 0));
        counts.present.record(Ok(i % 4 == 0));
        if i == 12 {
            counts.rebuilds += 1;
            counts
                .acquire
                .record(Err(vk::Result::ERROR_OUT_OF_DATE_KHR));
        }
        sample.record(now + WARMUP + Duration::from_millis(i * 100), counts);
    }
    sample.interrupt(counts);
    let summary = sample.summary().to_owned();
    println!("{summary}");
    assert!(summary.contains("Sub acq 50.0% / present 25.0%"));
    assert!(summary.contains("Rebuilds 1"));
    assert!(summary.contains("errors acq 1 present 0"));
    sample.record(now + Duration::from_secs(80), Counts::default());
    assert_eq!(sample.summary(), summary);
    sample.restart();
    sample.record(now, counts);
    sample.record(now + WARMUP, counts);
    sample.record(now + WARMUP + Duration::from_secs(2), counts);
    sample.interrupt(counts);
    assert!(sample.summary().contains("Incomplete 2.00s"));
    sample.restart();
    assert!(sample.summary().contains("Incomplete 2.00s"));
}

#[test]
fn different_percentiles_and_stage_errors() {
    let mut sample = Sample::default();
    let mut counts = Counts::default();
    let now = Instant::now();
    sample.record(now, counts);
    let mut time = now + WARMUP;
    sample.record(time, counts);
    for i in 0..100 {
        time += Duration::from_millis(if i < 95 {
            10
        } else if i < 99 {
            30
        } else {
            200
        });
        sample.record(time, counts);
    }
    sample.interrupt(counts);
    assert!(sample.summary().contains("p95 10.00 ms  p99 30.00 ms"));
    counts
        .acquire
        .record(Err(vk::Result::ERROR_OUT_OF_DATE_KHR));
    counts
        .present
        .record(Err(vk::Result::ERROR_SURFACE_LOST_KHR));
    counts.acquire.record(Err(vk::Result::NOT_READY));
    assert_eq!(counts.acquire.outdated, 1);
    assert_eq!(counts.present.lost, 1);
    assert_eq!(counts.acquire.retry, 1);
}
