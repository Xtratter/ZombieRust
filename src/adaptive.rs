use crate::sun::Shadows;
use std::time::{Duration, Instant};

pub const TARGETS: [u32; 5] = [0, 30, 60, 90, 120];
pub const PRIORITIES: [&str; 3] = ["КАЧЕСТВО", "БАЛАНС", "ПЛАВНОСТЬ"];
pub const SENSITIVITY: [&str; 3] = ["НИЗКАЯ", "СРЕДНЯЯ", "ВЫСОКАЯ"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub target: usize,
    pub priority: usize,
    pub load: bool,
    pub thermal: bool,
    pub sensitivity: usize,
    pub min: u8,
    pub max: u8,
    pub allow_pcss: bool,
    pub temporal: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            target: 0,
            priority: 1,
            load: false,
            thermal: false,
            sensitivity: 1,
            min: 0,
            max: 3,
            allow_pcss: false,
            temporal: false,
        }
    }
}

impl Options {
    pub fn poco() -> Self {
        Self {
            target: 2,
            load: true,
            thermal: true,
            min: 1,
            max: 2,
            ..Self::default()
        }
    }

    pub fn hz(self) -> u32 {
        TARGETS[self.target]
    }

    pub fn budget(self, refresh: Option<u32>) -> Duration {
        let hz = match (self.hz(), refresh.filter(|r| *r > 0)) {
            (0, None) => 60,
            (0, Some(r)) => r,
            (v, None) => v,
            (v, Some(r)) => v.min(r),
        };
        Duration::from_secs_f64(1. / hz as f64)
    }
}

pub fn compatible_period(ns: u64) -> Option<Duration> {
    let count = if (16_500_000..=16_835_000).contains(&ns) {
        1
    } else if (8_250_000..=8_417_500).contains(&ns) {
        2
    } else {
        return None;
    };
    Some(Duration::from_nanos(ns * count))
}

#[derive(Default)]
pub struct Pacer {
    next: Option<Instant>,
    period: Duration,
    synchronized: bool,
    waiting: Duration,
    pub last_wait: Duration,
    pub last_work: Duration,
}

impl Pacer {
    pub fn configure(&mut self, hz: u32) {
        let period = if hz == 0 {
            Duration::ZERO
        } else {
            Duration::from_secs_f64(1. / hz as f64)
        };
        if period != self.period || self.synchronized {
            *self = Self {
                last_wait: self.last_wait,
                last_work: self.last_work,
                period,
                ..Default::default()
            };
        }
    }

    pub fn sync(&mut self, hz: u32, refresh: Option<u64>) {
        let period = if hz == 60 {
            refresh.and_then(compatible_period)
        } else {
            None
        };
        if let Some(period) = period {
            if self.period != period || !self.synchronized {
                self.reset();
                self.period = period;
                self.synchronized = true;
            }
        } else {
            self.configure(hz);
        }
    }

    pub fn remaining(&self, now: Instant) -> Duration {
        self.next
            .map_or(Duration::ZERO, |due| due.saturating_duration_since(now))
    }

    pub fn submitted(&mut self, begin: Instant, finish: Instant) {
        self.last_wait = self.waiting;
        self.last_work = finish.saturating_duration_since(begin);
        self.waiting = Duration::ZERO;
        if self.period.is_zero() {
            return;
        }
        let scheduled = self.next.unwrap_or(begin);
        let late = begin.saturating_duration_since(scheduled);
        if !self.synchronized {
            self.next = Some(
                if late >= self.period {
                    begin
                } else {
                    scheduled
                } + self.period,
            );
            return;
        }
        let skipped = (late.as_nanos() / self.period.as_nanos()).min(u32::MAX as u128) as u32;
        let mut next = scheduled + self.period * (skipped + 1);
        // Не догоняем пропущенные сроки пачкой кадров.
        if next.saturating_duration_since(begin) < self.period / 2 {
            next += self.period;
        }
        self.next = Some(next);
    }

    pub fn waited(&mut self, begin: Instant, finish: Instant) {
        self.waiting += finish
            .saturating_duration_since(begin)
            .min(self.remaining(begin));
    }

    pub fn reset(&mut self) {
        *self = Self {
            last_work: self.last_work,
            last_wait: self.last_wait,
            ..Self::default()
        };
    }
}

#[derive(Default)]
pub struct Adaptive {
    last: Option<Instant>,
    window: Option<Instant>,
    frames: u32,
    slow: u32,
    recover: u32,
    pressure: u8,
    heat: u8,
    pcss: bool,
    thermal_ok: u32,
    cooldown: Duration,
    pub level: u8,
    pub reason: &'static str,
    pub times: [Duration; 5],
    pub transitions: u32,
    pub aux_reduced: bool,
    pub last_change: Option<Instant>,
}

impl Adaptive {
    pub fn reset(&mut self, options: Options) {
        *self = Self {
            level: options.max,
            reason: "MANUAL",
            ..Default::default()
        };
    }

    pub fn pause(&mut self) {
        self.last = None;
        self.window = None;
        self.frames = 0;
        self.slow = 0;
        self.recover = 0;
        self.thermal_ok = 0;
    }

    pub fn mode(&self, options: Options, selected: Shadows) -> Shadows {
        if selected != Shadows::Adaptive || !(options.load || options.thermal) {
            return selected;
        }
        if self.pcss && options.allow_pcss && options.min == 0 {
            return Shadows::Eco;
        }
        Shadows::tier(self.level.clamp(options.min, options.max))
    }

    pub fn record(
        &mut self,
        now: Instant,
        work: Duration,
        options: Options,
        refresh: Option<u32>,
        thermal: Option<&str>,
    ) -> bool {
        let dt = self
            .last
            .replace(now)
            .map_or(Duration::ZERO, |last| now.saturating_duration_since(last));
        let current = self.mode(options, Shadows::Adaptive);
        let slot = if current == Shadows::Eco {
            4
        } else {
            current.tier_index() as usize
        };
        self.times[slot] += dt;
        self.cooldown = self.cooldown.saturating_sub(dt);
        if !options.load && !options.thermal {
            return false;
        }
        if !options.load {
            self.pressure = 0;
            self.aux_reduced = false;
        }
        if !options.thermal {
            self.heat = 0;
            self.thermal_ok = 0;
        }
        let w = *self.window.get_or_insert(now);
        self.frames += 1;
        let budget = options.budget(refresh);
        if work.as_secs_f64() > budget.as_secs_f64() * 1.04 {
            self.slow += 1;
        }
        if work.as_secs_f64() < budget.as_secs_f64() * 0.79 {
            self.recover += 1;
        }
        if now.duration_since(w) < Duration::from_secs(2) {
            return false;
        }
        self.window = Some(now);
        let over = self.slow * 100 >= self.frames * 18;
        let clear = self.recover * 100 >= self.frames * 90;
        self.slow = 0;
        self.recover = 0;
        self.frames = 0;
        let mut reason = "FRAME";
        if options.load {
            if over && self.cooldown.is_zero() {
                if options.priority == 0 && !self.aux_reduced {
                    self.aux_reduced = true;
                    self.cooldown = Duration::from_secs(4);
                } else {
                    self.pressure = (self.pressure + 1).min(4);
                }
            } else if clear && self.cooldown.is_zero() {
                self.pressure = self.pressure.saturating_sub(1);
                if self.pressure == 0 && self.level == options.max && !self.pcss && self.heat == 0 {
                    self.aux_reduced = false;
                }
            }
        }
        if options.thermal {
            let demand = match thermal {
                Some("NONE") => Some(0),
                Some("LIGHT") => Some(u8::from(options.sensitivity == 2)),
                Some("MODERATE") => Some([0, 1, 2][options.sensitivity]),
                Some("SEVERE") => Some([2, 3, 4][options.sensitivity]),
                Some("CRITICAL" | "EMERGENCY" | "SHUTDOWN") => Some(4),
                _ => None,
            };
            if let Some(target) = demand {
                if target > self.heat {
                    self.heat = target;
                    self.thermal_ok = 0;
                } else if target < self.heat {
                    self.thermal_ok += 1;
                    if self.thermal_ok >= 5 && self.cooldown.is_zero() {
                        self.heat -= 1;
                        self.thermal_ok = 0;
                    }
                } else {
                    self.thermal_ok = 0;
                }
            } else {
                self.thermal_ok = 0;
            }
            if self.heat > 0 && self.heat >= self.pressure {
                reason = "THERMAL";
            }
        }
        let cut = self.pressure.max(self.heat);
        let next = options.max.saturating_sub(cut).max(options.min);
        let next = if options.priority == 2 && cut >= 2 {
            next.saturating_sub(1).max(options.min)
        } else {
            next
        };
        let pcss = options.allow_pcss && options.min == 0 && cut > options.max;
        let lower = next < self.level || (pcss && !self.pcss);
        if !lower && next == self.level && pcss == self.pcss {
            return false;
        }
        if !self.cooldown.is_zero() && !(lower && reason == "THERMAL") {
            return false;
        }
        if lower {
            self.level = next;
            self.pcss = pcss;
            self.reason = reason;
        } else {
            if !self.pcss {
                self.level += 1;
            }
            self.pcss = false;
            self.reason = "RECOVERY";
        }
        self.cooldown = Duration::from_secs(if lower { 4 } else { 12 });
        self.transitions += 1;
        self.last_change = Some(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(
        a: &mut Adaptive,
        opt: Options,
        time: &mut Instant,
        seconds: u64,
        work: u64,
        heat: Option<&str>,
    ) {
        for _ in 0..seconds * 60 {
            a.record(*time, Duration::from_millis(work), opt, Some(120), heat);
            *time += Duration::from_nanos(16_666_667);
        }
    }

    #[test]
    fn pacing_and_wait_at_four_rates() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        for hz in TARGETS {
            pacer.configure(hz);
            let work = Duration::from_millis(3);
            pacer.submitted(start, start + work);
            let wait = pacer.remaining(start + work);
            if hz == 0 {
                assert!(wait.is_zero());
                continue;
            }
            assert_eq!(wait + work, Duration::from_secs_f64(1. / hz as f64));
            let next = start + work + wait;
            pacer.waited(start + work, next);
            pacer.submitted(next, next + work);
            assert_eq!(pacer.last_wait, wait);
            assert_eq!(pacer.last_work, work);
            let late = next + Duration::from_secs(2);
            pacer.submitted(late, late + work);
            assert_eq!(pacer.remaining(late + work), wait);
            pacer.reset();
            assert!(pacer.remaining(start).is_zero());
        }
        let opt = Options {
            target: 4,
            ..Default::default()
        };
        assert_eq!(opt.budget(Some(60)), Duration::from_secs_f64(1. / 60.));
        assert_eq!(opt.budget(None), Duration::from_secs_f64(1. / 120.));
    }

    #[test]
    fn manual_and_separate_regulators() {
        let mut a = Adaptive::default();
        let mut now = Instant::now();
        let mut opt = Options::default();
        a.reset(opt);
        run(&mut a, opt, &mut now, 6, 40, Some("SEVERE"));
        assert_eq!(a.mode(opt, Shadows::Adaptive), Shadows::Adaptive);
        assert_eq!(a.transitions, 0);
        opt.thermal = true;
        a.reset(opt);
        run(&mut a, opt, &mut now, 5, 40, None);
        assert_eq!(a.level, 3);
        run(&mut a, opt, &mut now, 4, 2, Some("SEVERE"));
        assert_eq!(a.level, 0);
        assert_eq!(a.reason, "THERMAL");
        run(&mut a, opt, &mut now, 30, 2, None);
        assert_eq!(a.level, 0);
        opt.thermal = false;
        opt.load = true;
        a.reset(opt);
        run(&mut a, opt, &mut now, 5, 2, Some("SEVERE"));
        assert_eq!(a.level, 3);
        assert_eq!(a.mode(opt, Shadows::Ray), Shadows::Ray);
        assert_eq!(a.mode(opt, Shadows::Quality), Shadows::Quality);
    }

    #[test]
    fn short_spikes_pause_and_recovery() {
        let mut now = Instant::now();
        let opt = Options {
            load: true,
            ..Default::default()
        };
        let mut a = Adaptive::default();
        a.reset(opt);
        run(&mut a, opt, &mut now, 2, 4, None);
        a.record(now, Duration::from_millis(80), opt, Some(120), None);
        run(&mut a, opt, &mut now, 3, 4, None);
        assert_eq!(a.transitions, 0);
        run(&mut a, opt, &mut now, 5, 16, None);
        assert_eq!(a.transitions, 1);
        a.pause();
        let time = a.times;
        now += Duration::from_secs(100);
        a.record(now, Duration::from_millis(2), opt, Some(120), None);
        assert_eq!(a.times, time);
        run(&mut a, opt, &mut now, 2, 2, None);
        assert_eq!(a.level, 2);
        run(&mut a, opt, &mut now, 5, 2, None);
        assert_eq!(a.level, 3);
        assert_eq!(a.reason, "RECOVERY");
    }

    #[test]
    fn heat_conflict_limits_and_pcss_permission() {
        let mut now = Instant::now();
        let mut a = Adaptive::default();
        let mut opt = Options {
            load: true,
            thermal: true,
            sensitivity: 2,
            ..Default::default()
        };
        a.reset(opt);
        run(&mut a, opt, &mut now, 3, 20, Some("MODERATE"));
        assert_eq!(a.level, 1);
        assert_eq!(a.reason, "THERMAL");
        run(&mut a, opt, &mut now, 10, 20, Some("SEVERE"));
        assert_eq!(a.mode(opt, Shadows::Adaptive), Shadows::Fast);
        opt.allow_pcss = true;
        a.reset(opt);
        run(&mut a, opt, &mut now, 4, 2, Some("SEVERE"));
        assert_eq!(a.mode(opt, Shadows::Adaptive), Shadows::Eco);
        run(&mut a, opt, &mut now, 8, 2, Some("NONE"));
        assert_eq!(a.mode(opt, Shadows::Adaptive), Shadows::Eco);
        run(&mut a, opt, &mut now, 6, 2, Some("NONE"));
        assert_eq!(a.mode(opt, Shadows::Adaptive), Shadows::Fast);
        run(&mut a, opt, &mut now, 60, 2, Some("NONE"));
        assert_eq!(a.level, 3);
        opt.min = 1;
        opt.max = 2;
        a.reset(opt);
        run(&mut a, opt, &mut now, 6, 40, Some("SEVERE"));
        assert_eq!(a.mode(opt, Shadows::Adaptive), Shadows::Low);
    }

    #[test]
    fn priority_changes_order_and_target_changes_budget() {
        let mut now = Instant::now();
        let mut a = Adaptive::default();
        for priority in 0..=2 {
            let opt = Options {
                priority,
                load: true,
                target: 4,
                ..Default::default()
            };
            a.reset(opt);
            run(&mut a, opt, &mut now, 3, 12, None);
            assert_eq!(a.aux_reduced, priority == 0);
            assert_eq!(a.level, if priority == 0 { 3 } else { 2 });
            run(&mut a, opt, &mut now, 4, 12, None);
            assert_eq!(a.level, [2, 1, 0][priority]);
            let opt = Options { target: 1, ..opt };
            a.reset(opt);
            run(&mut a, opt, &mut now, 6, 12, None);
            assert_eq!(a.level, 3);
        }
    }
}

#[test]
fn sync_to_refresh_without_catch_up() {
    let now = Instant::now();
    for period in [8_333_333, 16_666_666] {
        let mut pacer = Pacer::default();
        pacer.sync(60, Some(period));
        let target = compatible_period(period).unwrap();
        pacer.submitted(now, now);
        assert_eq!(pacer.remaining(now), target);
        let late = now + target * 4 + Duration::from_millis(12);
        pacer.submitted(late, late);
        assert!(pacer.remaining(late) >= target / 2);
        assert!(pacer.remaining(late) <= target * 2);
    }
    assert!(compatible_period(11_111_111).is_none());
}
