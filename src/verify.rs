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
    min_t: u64,
    max_t: u64,
    sum_t: u128,
    periods: u64,
    split: Vec<bool>,
    times: [Duration; 5],
    limits: Counts,
    active: Duration,
    ring: crate::timing::Ring,
    requests: usize,
    queue: Vec<Duration>,
    lag: Vec<u32>,
    starts: Vec<u64>,
    max_queue: u32,
    last_stamp: u32,
    reconfigured: u32,
    first_refresh: Option<f32>,
    mode_events: usize,
    extent: vk::Extent2D,
    status: String,
    first_reading: Reading,
}

#[derive(Default)]
pub struct Check {
    start: Option<Instant>,
    long: bool,
    quick: bool,
    phase_start: Option<Instant>,
    duration: Duration,
    window_info: crate::dialog::WindowInfo,
    no_input: Option<Instant>,
    events: u32,
    last_input: Option<Instant>,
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
            duration: Duration::from_secs(if long { 600 } else { 60 }),
            report: format!(
                "K3.010 RC4 build 14 / POCO F3 60 / {}\n5s warmup / DISPLAY VK_GOOGLE_display_timing / GPU timestamp / SUBMIT\n",
                if long {
                    "600s adaptive"
                } else {
                    "route 60s + workshop 60s / RT 009 4 rays / fixed"
                }
            ),
            ..Default::default()
        }
    }

    pub fn quick(&mut self) {
        self.quick = true;
        self.duration = Duration::from_secs(10);
        self.report =
            "K3.010 RC4 build 14 / quick timing A/B / route / 5s + 10s per window\n".to_owned();
    }
    pub fn planned(&self) -> bool {
        !self.quick || self.phase == 1
    }
    pub fn trace(&mut self, frame: crate::timing::Trace) {
        if self.window.start.is_some() && self.window.last == 0 {
            self.window.ring.push(frame);
            self.window.starts.push(frame.begin);
            self.window.max_queue = self
                .window
                .max_queue
                .max(frame.id.saturating_sub(self.window.last_stamp));
            self.window.requests += usize::from(frame.desired != 0);
        }
    }
    pub fn input(&mut self, now: Instant) {
        self.events += 1;
        self.last_input = Some(now);
    }
    pub fn timeline(&mut self, changes: u32) {
        self.window.reconfigured = changes;
    }
    pub fn info(&mut self, info: crate::dialog::WindowInfo) {
        self.window_info = info;
        if self.window.start.is_none() {
            self.window.first_refresh = info.refresh;
        }
    }
    pub fn remaining(&self, now: Instant) -> Duration {
        let elapsed = self
            .phase_start
            .map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
        let phase = self.duration + Duration::from_secs(6);
        let extra = if self.long || self.phase == 1 {
            Duration::ZERO
        } else {
            phase
        };
        phase.saturating_sub(elapsed) + extra
    }
    pub fn long(&self) -> bool {
        self.long
    }
    pub fn tick(&self, now: Instant) -> usize {
        let elapsed = self
            .phase_start
            .map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
        (elapsed.as_secs_f64() * 60.) as usize % 900
    }
    pub fn workshop(&self, now: Instant) -> bool {
        if self.long {
            let t = self
                .window
                .start
                .map_or(Duration::ZERO, |start| now.saturating_duration_since(start));
            t.as_secs() % 30 >= 15
        } else {
            self.phase == 1 && !self.quick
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
            if *slot == 0 {
                self.window.ring.stamp(id, stamp);
                self.window.last_stamp = self.window.last_stamp.max(id);
                self.window.lag.push(sent - id);
                if let Some(&begin) = self
                    .window
                    .starts
                    .get(i.saturating_sub(1))
                    .filter(|_| i > 0)
                {
                    if stamp >= begin && begin > 0 {
                        self.window.queue.push(Duration::from_nanos(stamp - begin));
                    }
                }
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
            if w.extent != extent || period.and_then(compatible_period).is_none() {
                w.incompatible = true;
            }
            if let Some(t) = period {
                w.min_t = if w.min_t == 0 { t } else { w.min_t.min(t) };
                w.max_t = w.max_t.max(t);
                w.sum_t += u128::from(t);
                w.periods += 1;
                if w.max_t - w.min_t > w.min_t / 100 {
                    if !w.incompatible {
                        w.mode_events += 1;
                    }
                    w.incompatible = true;
                }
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
        self.no_input.get_or_insert(now);
        let phase_start = *self.phase_start.get_or_insert(now);
        self.reading = reading;
        let duration = self.duration;
        if now.duration_since(phase_start) < Duration::from_secs(5) {
            return None;
        }
        if matches!(reading.thermal, Some("CRITICAL" | "EMERGENCY" | "SHUTDOWN"))
            || status.starts_with("OFF")
        {
            return Some(self.stop(
                now,
                if status.starts_with("OFF") {
                    "mode unavailable"
                } else {
                    "thermal protection"
                },
            ));
        }
        let workshop = self.workshop(now);
        let w = &mut self.window;
        w.limits = counts;
        if w.start.is_none() {
            w.start = Some(now);
            w.first = self.id;
            w.last_stamp = self.id;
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
            let dt = now.duration_since(self.last.replace(now).unwrap());
            w.active = time;
            w.submit.push(dt);
            w.split.push(workshop);
            let tier = match quality {
                "RT2" => 0,
                "RT4" => 1,
                "009" => 2,
                "RT8" => 3,
                _ => 4,
            };
            w.times[tier] += dt;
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
            self.report.push_str("Complete / normal end\n");
            return Some(std::mem::take(&mut self.report));
        }
        self.phase += 1;
        self.phase_start = Some(now);
        self.window = Window::default();
        self.stamps.clear();
        None
    }

    fn finish(&mut self) {
        let w = &mut self.window;
        let name = if self.long {
            "POCO F3 60"
        } else if self.quick {
            if self.phase == 0 {
                "Quick FIFO"
            } else {
                "Quick planned"
            }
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
        let _ = writeln!(
            self.report,
            "{} / unmatched id span max {} / history lag mean {:.2} frames",
            stats("begin-to-display", &mut w.queue),
            w.max_queue,
            w.lag.iter().sum::<u32>() as f64 / w.lag.len().max(1) as f64
        );
        let _ = writeln!(
            self.report,
            "No touch interval vs system timeout: {}",
            match self.window_info.timeout {
                Some(ms) if self.events == 0 && w.active >= Duration::from_millis(ms as u64) =>
                    "longer or equal",
                Some(_) if self.events == 0 => "shorter",
                Some(_) => "input detected",
                None => "N/A",
            }
        );
        let _ = writeln!(
            self.report,
            "Screen mode changes {} / Android initial {:?} Hz / schedule changes {}",
            w.mode_events, w.first_refresh, w.reconfigured
        );
        let _ = writeln!(
            self.report,
            "Regulators load {} thermal {} min 1 max 2 (RT4..009) / temporal OFF / all PBR effects / profiles {}",
            self.long,
            self.long,
            if self.long { "AUTO" } else { "FIXED" }
        );
        let _ = writeln!(
            self.report,
            "Phase {} {name} / measured {:.3}s / remaining {:.3}s / {} / input events {} / idle {:.3}s",
            self.phase + 1,
            w.active.as_secs_f64(),
            self.duration.saturating_sub(w.active).as_secs_f64(),
            self.window_info.summary(),
            self.events,
            self.last
                .unwrap_or_else(Instant::now)
                .saturating_duration_since(
                    self.last_input
                        .or(self.no_input)
                        .unwrap_or_else(Instant::now)
                )
                .as_secs_f64()
        );
        let _ = writeln!(
            self.report,
            "RT2 RT4 009 RT8 PCSS seconds {:?} / requests {} / acquire {} / present {}",
            w.times.map(|d| d.as_secs_f64()),
            w.requests,
            w.limits.acquire.delta(w.wsi.acquire).summary(""),
            w.limits.present.delta(w.wsi.present).summary("")
        );
        if self.long {
            for (value, label) in [(false, "Route"), (true, "Workshop")] {
                let mut sends = Vec::new();
                let mut gpu = Vec::new();
                let mut shown = Vec::new();
                for (i, &side) in w.split.iter().enumerate() {
                    if side != value || i > 0 && w.split[i - 1] != side {
                        continue;
                    }
                    sends.push(w.submit[i]);
                    if w.gpu.len() == expected {
                        gpu.push(w.gpu[i]);
                    }
                    if let Some(pair) = self.stamps.get(i..i + 2) {
                        if pair[0] > 0 && pair[1] > pair[0] {
                            shown.push(Duration::from_nanos(pair[1] - pair[0]));
                        }
                    }
                }
                let _ = writeln!(
                    self.report,
                    "{label} / {} / {} / {}",
                    stats("SUBMIT", &mut sends),
                    stats("GPU", &mut gpu),
                    stats("DISPLAY", &mut shown)
                );
            }
        }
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
        let period = if w.periods > 0 {
            Some((w.sum_t / u128::from(w.periods)) as u64)
        } else {
            w.screen
        };
        let _ = writeln!(
            self.report,
            "T min {} max {} mean {:?} ns / {} samples",
            w.min_t, w.max_t, period, w.periods
        );
        let target = period
            .and_then(compatible_period)
            .map_or(TARGET, |v| v.as_nanos() as u64);
        let compatible = w.active >= self.duration
            && period.and_then(compatible_period).is_some()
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
            histogram(
                &self.stamps,
                expected,
                target,
                period.unwrap_or(0),
                compatible && self.errors == 0
            )
        );
        w.ring.write(&mut self.report);
        let _ = writeln!(
            self.report,
            "History errors {} / max lag {} frames / 1s drain",
            self.errors, self.late
        );
    }

    pub fn interrupt(&mut self, reason: &str) -> String {
        self.stop(Instant::now(), reason)
    }
    pub fn stop(&mut self, now: Instant, reason: &str) -> String {
        let state = if self.window.start.is_none() {
            "warmup"
        } else if self.window.last != 0 {
            "history"
        } else {
            "measure"
        };
        let elapsed = self
            .window
            .start
            .map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
        let _ = writeln!(
            self.report,
            "Stop {reason} / {state} / elapsed {:.3}s / residual {:.3}s / run {:.3}s",
            elapsed.as_secs_f64(),
            self.duration.saturating_sub(elapsed).as_secs_f64(),
            self.elapsed(now).as_secs_f64()
        );
        if self.window.start.is_some() {
            if elapsed >= self.duration {
                self.window.active = elapsed;
            }
            self.finish();
        } else {
            let _ = writeln!(self.report, "{}", self.window_info.summary());
        }
        format!(
            "{}\nIncomplete / {reason} / phase {} / {} samples / {}",
            self.report,
            self.phase + 1,
            self.window.submit.len(),
            sensors(self.reading)
        )
    }

    pub fn checkpoint(&self, now: Instant) -> String {
        let w = &self.window;
        let dt = w
            .start
            .map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
        let mut text = format!(
            "{}\nIncomplete / checkpoint / phase {} / {:.2}s / left {:.2}s / {}\n",
            self.report,
            self.phase + 1,
            dt.as_secs_f64(),
            self.remaining(now).as_secs_f64(),
            sensors(self.reading)
        );
        let mut gpu = w.gpu.clone();
        let mut sent = w.submit.clone();
        let period = w.screen.unwrap_or(0);
        let target = compatible_period(period).map_or(TARGET, |d| d.as_nanos() as u64);
        let _ = writeln!(
            text,
            "{}\n{}\n{}\n{}\n{}",
            stats("GPU", &mut gpu),
            stats("SUBMIT", &mut sent),
            histogram(&self.stamps, w.submit.len(), target, period, false),
            w.limits.acquire.delta(w.wsi.acquire).summary("acquire"),
            w.limits.present.delta(w.wsi.present).summary("present")
        );
        text
    }

    pub fn snapshot(&self) -> &str {
        &self.report
    }
}

#[cfg(test)]
fn display(stamps: &[u64], expected: usize, target: u64, eligible: bool) -> String {
    histogram(stamps, expected, target, target / 2, eligible)
}

fn histogram(stamps: &[u64], expected: usize, target: u64, t: u64, eligible: bool) -> String {
    let mut intervals = Vec::with_capacity(expected);
    let mut speed = [0usize; 3];
    let mut grid = [0usize; 5];
    let mut missed = 0;
    let mut worst = 0;
    let mut bad = 0;
    let mut early = 0;
    let mut late = 0;
    let mut net = 0i64;
    let k = if t > 0 { (target + t / 2) / t } else { 0 };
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
        if dt.abs_diff(target) <= target / 10 {
            speed[1] += 1;
        } else if dt < target {
            speed[0] += 1;
        } else {
            speed[2] += 1;
        }
        let ticks = if t > 0 {
            dt.saturating_add(t / 2) / t
        } else {
            0
        };
        if ticks == 0 || dt.abs_diff(ticks.saturating_mul(t)) > t / 10 {
            grid[4] += 1;
        } else {
            grid[(ticks.min(4) - 1) as usize] += 1;
            early += u64::from(ticks < k);
            late += u64::from(ticks > k);
            net += ticks as i64 - k as i64;
        }
        let lost = (dt.saturating_add(target / 2) / target).saturating_sub(1);
        missed += lost;
        worst = worst.max(lost);
    }
    let n = intervals.len();
    let marks = stamps.iter().filter(|&&t| t != 0).count();
    let total = intervals.iter().sum::<Duration>().as_secs_f64();
    let fps = if n > 0 { n as f64 / total } else { 0. };
    let coverage = n as f64 / expected.max(1) as f64;
    let ratio = speed[1] as f64 / n.max(1) as f64;
    let reliable = eligible && bad == 0 && coverage >= 0.99 && n > 0 && grid[4] * 100 <= n;
    let verdict = if !reliable {
        "PRELIMINARY"
    } else if (59. ..=61.).contains(&fps) && ratio >= 0.99 && worst < 3 {
        "PASS"
    } else {
        "FAIL"
    };
    let result = |ok: bool| if ok { "OK" } else { "FAIL" };
    let pct = |count: usize| format!("{count} ({:.2}%)", 100. * count as f64 / n.max(1) as f64);
    format!(
        "{}\nMarks {marks} / Valid {n}/{expected} / missing {} / invalid {bad} / coverage {:.2}% / within {:.2}% / missed {missed} / longest {worst} / {verdict}\nCoverage {} / 59-61 {} / within 99% {} / streak <3 {} / source {}\nFast {} / normal {} / slow {}\nGrid 1 {} / 2 {} / 3 {} / 4+ {} / off {}\nGrid early {early} late {late} net {net} ticks / k {k}",
        stats("DISPLAY", &mut intervals),
        expected.saturating_sub(n),
        coverage * 100.,
        ratio * 100.,
        result(coverage >= 0.99),
        result((59. ..=61.).contains(&fps)),
        result(ratio >= 0.99),
        result(worst < 3),
        result(eligible && bad == 0 && grid[4] * 100 <= n),
        pct(speed[0]),
        pct(speed[1]),
        pct(speed[2]),
        pct(grid[0]),
        pct(grid[1]),
        pct(grid[2]),
        pct(grid[3]),
        pct(grid[4])
    )
}

#[test]
fn early_and_late_display_never_cancel_out() {
    let t = 8_262_855;
    let mut marks = vec![1];
    for i in 0..1000 {
        let ticks = match i % 20 {
            0 => 1,
            1 => 3,
            _ => 2,
        };
        marks.push(marks.last().unwrap() + t * ticks);
    }
    let report = histogram(&marks, 1000, 2 * t, t, true);
    assert!(report.contains("59-61 OK / within 99% FAIL"));
    assert!(report.contains("early 50 late 50 net 0"));
    assert!(report.contains("missed 50 / longest 1 / FAIL"));
    let below = histogram(&[1, 3 * t], 1, 2 * t, t, true);
    assert!(below.contains("missed 0"));
    let exact = histogram(&[1, 3 * t + 1], 1, 2 * t, t, true);
    assert!(exact.contains("missed 1"));
    let off = histogram(&[1, t + t / 2], 1, 2 * t, t, true);
    assert!(off.contains("off 1 (100.00%)"));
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

#[test]
fn boundary_stop_and_thermal_signal() {
    let now = Instant::now();
    for (seconds, expected) in [
        (599, "residual 1.000s"),
        (600, "residual 0.000s"),
        (601, "residual 0.000s"),
    ] {
        let mut check = Check::new(true);
        let opts = Counts::default();
        let feed = |check: &mut Check, t: u64| {
            check.record(
                now + Duration::from_secs(t),
                opts,
                Duration::ZERO,
                Reading::default(),
                "RT 009",
                "009",
                "AUTO",
            )
        };
        feed(&mut check, 0);
        feed(&mut check, 5);
        feed(&mut check, 604);
        if seconds == 601 {
            feed(&mut check, 605);
        }
        let report = check.stop(now + Duration::from_secs(5 + seconds), "Pause");
        assert!(report.contains(expected));
        assert!(report.contains("Incomplete / Pause"));
        assert_eq!(report.contains("/ history /"), seconds == 601);
    }
    let mut check = Check::new(true);
    check.record(
        now,
        Counts::default(),
        Duration::ZERO,
        Reading::default(),
        "RT 009",
        "009",
        "AUTO",
    );
    let reading = Reading {
        thermal: Some("CRITICAL"),
        ..Default::default()
    };
    let text = check
        .record(
            now + Duration::from_secs(6),
            Counts::default(),
            Duration::ZERO,
            reading,
            "RT 009",
            "009",
            "AUTO",
        )
        .unwrap();
    assert!(text.contains("thermal protection"));
}

#[test]
fn full_elapsed_long_run_and_partial_history() {
    let mut check = Check::new(true);
    let now = Instant::now();
    let mut result = None;
    for second in 0..=606 {
        result = check.record(
            now + Duration::from_secs(second),
            Counts::default(),
            Duration::ZERO,
            Reading::default(),
            "RT 009",
            "009",
            "AUTO START",
        );
        if second < 606 {
            assert!(result.is_none());
        }
    }
    let result = result.unwrap();
    assert!(result.contains("measured 600.000s"));
    assert!(result.contains("PRELIMINARY"));
    assert!(result.contains("Complete / normal end"));
}

#[test]
fn unstable_mode_and_baseline_vs_planned() {
    let mut check = Check::new(false);
    check.quick();
    assert!(!check.planned());
    let start = Instant::now();
    let mut result = None;
    for n in 0..2000 {
        let time = start + Duration::from_nanos(n * TARGET);
        let extent = vk::Extent2D {
            width: 2400,
            height: 1080,
        };
        let id = n as u32 + 1;
        let period = if n < 600 { 8_262_855 } else { 8_261_790 };
        check.frame(
            id,
            Some(period),
            extent,
            None,
            Duration::ZERO,
            Duration::ZERO,
        );
        check.history(
            id,
            &[vk::PastPresentationTimingGOOGLE {
                present_id: id,
                actual_present_time: n * TARGET + 1,
                ..Default::default()
            }],
        );
        result = check.record(
            time,
            Counts::default(),
            Duration::ZERO,
            Reading::default(),
            "RT 009",
            "009",
            "FIXED",
        );
        if result.is_some() {
            break;
        }
    }
    let text = result.unwrap();
    assert!(text.contains("Quick FIFO") && text.contains("Quick planned"));
    assert!(check.planned());
    let t = 8_261_790;
    let marks: Vec<_> = (0..1001).map(|i| 1 + i * t * 2).collect();
    assert!(histogram(&marks, 1000, t * 2, t, true).contains("PASS"));
    assert!(histogram(&marks, 1000, t * 2, t, false).contains("PRELIMINARY"));
}
