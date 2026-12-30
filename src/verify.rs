use crate::{adaptive::compatible_period, metrics::Counts, monitor::hardware::Reading};
use ash::vk;
use std::{
    fmt::Write,
    time::{Duration, Instant},
};

const TARGET: u64 = 16_666_667;

#[derive(Default)]
struct Window {
    first: u32,
    last: u32,
    start: Option<Instant>,
    submit: Vec<Duration>,
    gpu: Vec<Duration>,
    wait: Vec<Duration>,
    acquire: Vec<Duration>,
    present: Vec<Duration>,
    wsi: Counts,
    readings: Reading,
    screen: Option<u64>,
    incompatible: bool,
    extent: vk::Extent2D,
    status: String,
    first_reading: Reading,
}

#[derive(Default)]
pub struct Check {
    start: Option<Instant>,
    long: bool,
    phase: usize,
    window: Window,
    report: String,
    stamps: Vec<u64>,
    errors: u32,
    late: u32,
    id: u32,
    last: Option<Instant>,
    reading: Reading,
    next_log: u64,
    changes: u32,

    last_quality: Option<&'static str>,
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.
}

fn stats(name: &str, values: &mut [Duration]) -> String {
    if values.is_empty() {
        return format!("{name} N/A");
    }
    values.sort_unstable();
    let n = values.len();
    let p = |k: usize| ms(values[(n * k).div_ceil(100) - 1]);
    let low = n.div_ceil(100);
    let tail = values[n - low..].iter().sum::<Duration>().as_secs_f64();
    let total = values.iter().sum::<Duration>().as_secs_f64();
    if total == 0. {
        return format!("{name} {n} zero");
    }
    let mut text = format!(
        "{name} n {n} mean {:.3} p95 {:.3} p99 {:.3} max {:.3} ms",
        total * 1000. / n as f64,
        p(95),
        p(99),
        ms(values[n - 1])
    );
    if matches!(name, "DISPLAY" | "SUBMIT") {
        let _ = write!(
            text,
            " / {:.3}/s 1% Low {:.2}",
            n as f64 / total,
            low as f64 / tail
        );
    }
    text
}

fn sensors(data: Reading) -> String {
    let v = |n: Option<f64>| n.map_or_else(|| "N/A".into(), |x| format!("{x:.1}"));
    format!(
        "CPU {} C GPU {} C RSS {} MB Thermal {}",
        v(data.cpu_temp),
        v(data.gpu_temp),
        v(data.ram),
        data.thermal.unwrap_or("N/A")
    )
}

impl Check {
    pub fn new(long: bool) -> Self {
        Self {
            long,
            report: format!(
                "K3.010 RC3 build 13 / POCO F3 60 / {}\n5s warmup / DISPLAY VK_GOOGLE_display_timing / GPU timestamp / SUBMIT\n",
                if long {
                    "600s adaptive"
                } else {
                    "route 60s + workshop 60s / RT 009 4 rays / fixed"
                }
            ),
            ..Default::default()
        }
    }

    pub fn long(&self) -> bool {
        self.long
    }
    pub fn tick(&self, now: Instant) -> usize {
        let start = if self.long {
            0
        } else if self.workshop(now) {
            66
        } else {
            0
        };
        (self
            .elapsed(now)
            .saturating_sub(Duration::from_secs(start))
            .as_secs_f64()
            * 60.) as usize
            % 900
    }
    pub fn workshop(&self, now: Instant) -> bool {
        let t = self.elapsed(now);
        if self.long {
            t.as_secs() % 30 >= 15
        } else {
            t.as_secs() >= 66
        }
    }
    fn elapsed(&self, now: Instant) -> Duration {
        self.start
            .map_or(Duration::ZERO, |start| now.saturating_duration_since(start))
    }

    pub fn history_error(&mut self) {
        self.errors += 1;
    }
    pub fn history(&mut self, sent: u32, records: &[vk::PastPresentationTimingGOOGLE]) {
        for record in records {
            let id = record.present_id;
            let stamp = record.actual_present_time;
            if id == 0 || id > sent || stamp == 0 || stamp == u64::MAX {
                self.errors += 1;
                continue;
            }
            if self.window.first == 0
                || id < self.window.first
                || (self.window.last != 0 && id > self.window.last)
            {
                continue;
            }
            let i = (id - self.window.first) as usize;
            if i >= self.stamps.len() {
                self.stamps.resize(i + 1, 0);
            }
            let slot = &mut self.stamps[i];
            if *slot != 0 && *slot != stamp {
                self.errors += 1;
            }
            *slot = stamp;
            self.late = self.late.max(sent - id);
        }
    }

    pub fn frame(
        &mut self,
        id: u32,
        period: Option<u64>,
        extent: vk::Extent2D,
        gpu: Option<Duration>,
        acquire: Duration,
        present: Duration,
    ) {
        self.id = id;
        let w = &mut self.window;
        if w.start.is_none() {
            w.screen = period;
            w.extent = extent;
        } else if w.last == 0 {
            if w.screen != period || w.extent != extent {
                w.incompatible = true;
            }
            if let Some(duration) = gpu {
                w.gpu.push(duration);
            }
            w.acquire.push(acquire);
            w.present.push(present);
        }
    }

    pub fn record(
        &mut self,
        now: Instant,
        counts: Counts,
        wait: Duration,
        reading: Reading,
        status: &str,
        quality: &'static str,
        reason: &str,
    ) -> Option<String> {
        self.start.get_or_insert(now);
        self.reading = reading;
        let elapsed = self.elapsed(now);
        let phase_start = Duration::from_secs(self.phase as u64 * 66 + 5);
        let duration = Duration::from_secs(if self.long { 600 } else { 60 });
        if elapsed < phase_start {
            return None;
        }
        if matches!(reading.thermal, Some("CRITICAL" | "EMERGENCY" | "SHUTDOWN"))
            || status.starts_with("OFF")
        {
            return Some(self.interrupt("Thermal stop / mode unavailable"));
        }
        let w = &mut self.window;
        if w.start.is_none() {
            w.start = Some(now);
            w.first = self.id;
            w.first_reading = reading;
            w.wsi = counts;
            w.status = status.to_owned();
            self.last = Some(now);
            self.errors = 0;
            self.late = 0;
            return None;
        }
        let time = now.duration_since(w.start.unwrap());
        if w.last == 0 {
            w.submit
                .push(now.duration_since(self.last.replace(now).unwrap()));
            w.wait.push(wait);
            w.readings = reading;
            if self.long && (self.last_quality != Some(quality) || time.as_secs() >= self.next_log)
            {
                if self.last_quality != Some(quality) && self.last_quality.is_some() {
                    self.changes += 1;
                }
                self.last_quality = Some(quality);
                self.next_log = time.as_secs() + 10;
                let _ = writeln!(
                    self.report,
                    "{:.2}s {quality} {reason} / {}",
                    time.as_secs_f64(),
                    sensors(reading)
                );
            }
            if time >= duration {
                w.last = self.id;
                if self.id == 0 {
                    w.last = u32::MAX;
                }
                let _ = writeln!(
                    self.report,
                    "{}\n{}\n{}",
                    status,
                    counts.acquire.delta(w.wsi.acquire).summary("acquire"),
                    counts.present.delta(w.wsi.present).summary("present")
                );
            }
            return None;
        }
        // Собираем запаздывающие метки ещё секунду. Кадры дренажа
        // исключены из всех выборок. Идентификаторы ограничивают окно.
        if time < duration + Duration::from_secs(1) {
            return None;
        }
        self.finish();
        if self.long || self.phase == 1 {
            self.report.push_str("Complete\n");
            return Some(std::mem::take(&mut self.report));
        }
        self.phase += 1;
        self.window = Window::default();
        self.stamps.clear();
        None
    }

    fn finish(&mut self) {
        let w = &mut self.window;
        let name = if self.long {
            "POCO F3 60"
        } else if self.phase == 0 {
            "Route"
        } else {
            "Workshop"
        };
        let _ = writeln!(
            self.report,
            "\n{name} {}x{} / period {:?} ns / {}\nStart {}\nEnd {}\nChanges {}",
            w.extent.width,
            w.extent.height,
            w.screen,
            w.status,
            sensors(w.first_reading),
            sensors(w.readings),
            self.changes
        );
        let expected = w.submit.len();
        if self.long && expected >= 120 {
            let n = expected.min(3600);
            let mut first = w.submit[..n].to_vec();
            let mut last = w.submit[expected - n..].to_vec();
            let _ = writeln!(
                self.report,
                "First minute {}\nLast minute {}",
                stats("SUBMIT", &mut first),
                stats("SUBMIT", &mut last)
            );
            if w.gpu.len() >= n {
                let mut first = w.gpu[..n].to_vec();
                let mut last = w.gpu[w.gpu.len() - n..].to_vec();
                let _ = writeln!(
                    self.report,
                    "First minute {}\nLast minute {}",
                    stats("GPU", &mut first),
                    stats("GPU", &mut last)
                );
            }
        }
        for (label, data) in [
            ("SUBMIT", &mut w.submit),
            ("GPU", &mut w.gpu),
            ("wait", &mut w.wait),
            ("acquire", &mut w.acquire),
            ("present", &mut w.present),
        ] {
            let _ = writeln!(self.report, "{}", stats(label, data));
        }
        let target = w
            .screen
            .and_then(compatible_period)
            .map_or(TARGET, |v| v.as_nanos() as u64);
        let compatible = w.screen.and_then(compatible_period).is_some()
            && !w.incompatible
            && (
                w.extent.width.max(w.extent.height),
                w.extent.height.min(w.extent.width),
            ) == (2400, 1080);
        let _ = writeln!(
            self.report,
            "{} / target {target} ns / {}",
            if compatible {
                "Compatible"
            } else {
                "Incompatible or unknown screen"
            },
            display(
                &self.stamps,
                expected,
                target,
                compatible && self.errors == 0
            )
        );
        let _ = writeln!(
            self.report,
            "History errors {} / max lag {} frames / 1s drain",
            self.errors, self.late
        );
    }

    pub fn interrupt(&mut self, reason: &str) -> String {
        format!(
            "{}\nIncomplete / {reason} / phase {} / {} samples / {}",
            self.report,
            self.phase + 1,
            self.window.submit.len(),
            sensors(self.reading)
        )
    }

    pub fn snapshot(&self) -> &str {
        &self.report
    }
}

fn display(stamps: &[u64], expected: usize, target: u64, eligible: bool) -> String {
    let mut intervals = Vec::new();
    let mut within = 0;
    let mut missed = 0;
    let mut worst = 0;
    let mut bad = 0;
    for pair in stamps.windows(2) {
        if pair[0] == 0 || pair[1] == 0 {
            continue;
        }
        if pair[1] <= pair[0] {
            bad += 1;
            continue;
        }
        let dt = pair[1] - pair[0];
        intervals.push(Duration::from_nanos(dt));
        within += usize::from(dt.abs_diff(target) <= target / 10);
        let lost = (dt.saturating_add(target / 2) / target).saturating_sub(1);
        missed += lost;
        worst = worst.max(lost);
    }
    let n = intervals.len();
    let total = intervals.iter().sum::<Duration>().as_secs_f64();
    let fps = n as f64 / total;
    let coverage = n as f64 / expected.max(1) as f64;
    let ratio = within as f64 / n.max(1) as f64;
    let verdict = if !eligible || bad != 0 || coverage < 0.99 || n == 0 {
        "PRELIMINARY"
    } else if (59. ..=61.).contains(&fps) && ratio >= 0.99 && worst < 3 {
        "PASS"
    } else {
        "FAIL"
    };
    format!(
        "{}\nValid {n}/{expected} / missing {} / invalid {bad} / coverage {:.2}% / within {:.2}% / missed {missed} / longest {worst} / {verdict}",
        stats("DISPLAY", &mut intervals),
        expected.saturating_sub(n),
        coverage * 100.,
        ratio * 100.
    )
}

#[test]
fn unique_shows_and_missing_deadlines() {
    let mut records: Vec<_> = (0..=600).map(|id| id * TARGET + 1).collect();
    assert!(display(&records, 600, TARGET, true).contains("PASS"));
    records[20] += 100_000;
    assert!(display(&records, 600, TARGET, true).contains("missed 0"));
    for t in &mut records[31..] {
        *t += 3 * TARGET;
    }
    assert!(display(&records, 600, TARGET, true).contains("longest 3 / FAIL"));
    records[30..40].fill(0);
    assert!(display(&records, 600, TARGET, true).contains("PRELIMINARY"));
    assert!(display(&[], 600, TARGET, true).contains("N/A"));
}

#[test]
fn separate_windows_and_delayed_history() {
    let now = Instant::now();
    let mut check = Check::new(false);
    let extent = vk::Extent2D {
        width: 2400,
        height: 1080,
    };
    let mut last = None;
    for id in 1..=8000 {
        let t = now + Duration::from_nanos(u64::from(id) * TARGET);
        if id > 3 {
            let item = vk::PastPresentationTimingGOOGLE {
                present_id: id - 3,
                actual_present_time: u64::from(id - 3) * TARGET,
                ..Default::default()
            };
            check.history(id, &[item, item]);
        }
        check.frame(
            id,
            Some(8_333_333),
            extent,
            Some(Duration::from_millis(10)),
            Duration::ZERO,
            Duration::ZERO,
        );
        last = check.record(
            t,
            Counts::default(),
            Duration::ZERO,
            Reading::default(),
            "RT 009",
            "009",
            "fixed",
        );
        if last.is_some() {
            break;
        }
    }
    let report = last.unwrap();
    assert_eq!(report.matches("PASS").count(), 2, "{report}");
    assert!(report.contains("max lag 3"));
    assert!(report.contains("Workshop"));
}
