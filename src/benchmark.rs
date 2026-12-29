use crate::{
    level::Level,
    metrics::{Counts, Sample},
    sim::{Command, Player, Pose},
    sun::Shadows,
};
use glam::{Vec2, vec2, vec3};
use std::{fmt::Write, time::Instant};

const ORDER: [Shadows; 6] = [
    Shadows::Quality,
    Shadows::Ray,
    Shadows::Adaptive,
    Shadows::Adaptive,
    Shadows::Ray,
    Shadows::Quality,
];
const TICKS: usize = 900;

pub struct Benchmark {
    poses: Vec<Pose>,
    start: Option<Instant>,
    phase: usize,
    sample: Sample,
    results: [(f64, f64); 5],
    tails: [(f64, f64); 5],
    report: String,
    reading: crate::monitor::hardware::Reading,
    endurance: bool,
    last_stage: Option<Shadows>,
    log_at: Option<Instant>,
    duration: std::time::Duration,
    current: Shadows,
}

// Один и тот же 15-секундный маршрут на каждом режиме. Игровой персонаж
// сохраняется отдельно. Перестановка между участками задана точными тактами.
fn route(level: &Level, aspect: f32) -> Vec<Pose> {
    let mut player = Player::new(level, aspect);
    let mut poses = Vec::with_capacity(TICKS);
    for tick in 0..TICKS {
        if let Some(feet) = match tick {
            120 => Some(vec3(-9.5, 0., -20.4)),
            360 => Some(vec3(-3.8, 0., -5.)),
            480 => Some(vec3(10., 0., 9.)),
            660 => Some(vec3(10., 0., 18.5)),
            780 => Some(vec3(0., 0., -25.)),
            _ => None,
        } {
            player = Player::new(level, aspect);
            player.pose.feet = feet;
            player.pose.pitch = -0.32;
            player.camera(level);
        }
        let mut cmd = Command::default();
        match tick {
            0..=119 | 480..=659 => cmd.stick = Vec2::Y,
            120..=239 => cmd.stick = vec2(0., 0.22),
            240..=359 => cmd.stick = vec2(0., -0.22),
            360..=479 => cmd.look = vec2(0.012, 0.),
            660..=779 => {
                cmd.stick = vec2(0., 0.45);
                cmd.jump = tick == 670;
            }
            780..=899 => cmd.crouch = tick < 840,
            _ => unreachable!(),
        }
        player.step(level, cmd);
        poses.push(player.pose);
    }
    poses
}

impl Benchmark {
    pub fn new(level: &Level, aspect: f32) -> Self {
        Self {
            poses: route(level, aspect),
            start: None,
            phase: 0,
            sample: Sample::default(),
            results: [(0., 0.); 5],
            tails: [(0., 0.); 5],
            report: String::from("K3 shadow test / SUBMIT / 5s + 30s\n"),
            reading: Default::default(),
            endurance: false,
            last_stage: None,
            log_at: None,
            duration: std::time::Duration::from_secs(600),
            current: Shadows::Adaptive,
        }
    }

    pub fn set_budget(&mut self, budget: std::time::Duration) {
        self.sample.budget = Some(budget);
    }
    pub fn mode(&self) -> Shadows {
        if self.endurance {
            return self.current;
        }
        ORDER[self.phase]
    }

    pub fn endurance(&mut self) {
        self.endurance = true;
        self.report = "K3 adaptive / SUBMIT / 600 s\n".to_owned();
    }

    pub fn long(&self) -> bool {
        self.endurance
    }

    pub fn change_quality(&mut self, mode: Shadows, reason: &str, now: Instant) {
        if self.endurance && self.current != mode {
            let elapsed = self
                .start
                .map_or(0., |t| now.duration_since(t).as_secs_f64());
            let _ = writeln!(
                self.report,
                "{elapsed:.2}s {} -> {} / {reason}",
                self.current.short(),
                mode.short()
            );
            self.current = mode;
        }
    }

    pub fn interrupted(&mut self, counts: Counts) -> String {
        self.sample.interrupt(counts);
        format!(
            "{}\nIncomplete / {}\n{}",
            self.report,
            self.mode().short(),
            self.sample.summary()
        )
    }

    pub fn snapshot(&self) -> &str {
        &self.report
    }

    pub fn pose(&self, now: Instant) -> Pose {
        let seconds = self.start.map_or(0., |start| {
            now.saturating_duration_since(start).as_secs_f64()
        });
        let tick = seconds * 60.;
        let index = tick as usize % TICKS;
        if matches!(index, 119 | 359 | 479 | 659 | 779 | 899) {
            return self.poses[index];
        }
        self.poses[index].interpolate(self.poses[index + 1], tick.fract() as f32)
    }

    pub fn observe(&mut self, data: crate::monitor::hardware::Reading) {
        self.reading = data;
    }

    pub fn record(&mut self, now: Instant, counts: Counts, status: &str) -> Option<String> {
        let mode = self.mode();
        if matches!(
            self.reading.thermal,
            Some("CRITICAL" | "EMERGENCY" | "SHUTDOWN")
        ) {
            return Some(format!(
                "{}\nThermal stop {:?}",
                self.interrupted(counts),
                self.reading.thermal
            ));
        }
        if mode != Shadows::Off && status.starts_with("OFF") {
            return Some(format!(
                "{}\nUnavailable / {status}",
                self.interrupted(counts)
            ));
        }
        self.start.get_or_insert(now);
        self.sample.record(now, counts);
        if self.endurance {
            let elapsed = now.duration_since(self.start.unwrap());
            if self.last_stage != Some(mode)
                || self
                    .log_at
                    .is_none_or(|t| now.duration_since(t) >= std::time::Duration::from_secs(10))
            {
                self.last_stage = Some(mode);
                self.log_at = Some(now);
                let temp =
                    |v: Option<f64>| v.map_or_else(|| "N/A".to_owned(), |v| format!("{v:.1}"));
                let _ = writeln!(
                    self.report,
                    "{:.1}s {} / CPU {} C GPU {} C / {} / RSS {} MB",
                    elapsed.as_secs_f64(),
                    mode.short(),
                    temp(self.reading.cpu_temp),
                    temp(self.reading.gpu_temp),
                    self.reading.thermal.unwrap_or("N/A"),
                    temp(self.reading.ram)
                );
            }
            if self.sample.measured.is_some() {
                let _ = writeln!(self.report, "{}\n{}", status, self.sample.summary());
                self.sample.restart();
            }
            if elapsed >= self.duration {
                self.sample.interrupt(counts);
                return Some(format!(
                    "{}\nEndurance complete {:.1}s\nFinal partial sample\n{}",
                    self.report,
                    elapsed.as_secs_f64(),
                    self.sample.summary()
                ));
            }
            return None;
        }
        self.results[mode as usize] = self.sample.measured?;
        self.tails[mode as usize] = self.sample.tail?;
        let _ = writeln!(self.report, "{}\n{}", status, self.sample.summary());
        self.phase += 1;
        let sensor = |n: Option<f64>| n.map_or_else(|| "N/A".into(), |v| format!("{v:.1}"));
        let _ = writeln!(
            self.report,
            "RSS {} MB CPU {} C GPU {} C thermal {}",
            sensor(self.reading.ram),
            sensor(self.reading.cpu_temp),
            sensor(self.reading.gpu_temp),
            self.reading.thermal.unwrap_or("N/A")
        );
        if self.phase == 3 || self.phase == 6 {
            let (low8, p998) = self.tails[Shadows::Ray as usize];
            let (low9, p999) = self.tails[Shadows::Adaptive as usize];
            let _ = writeln!(
                self.report,
                "009 vs 008 1% Low {:+.2}% p99 {:+.2}%",
                100. * (low9 / low8 - 1.),
                100. * (p999 / p998 - 1.)
            );
            let (fps, p95) = self.results[Shadows::Quality as usize];
            for (name, mode) in [("RT 008", Shadows::Ray), ("RT 009", Shadows::Adaptive)] {
                let (rate, tail) = self.results[mode as usize];
                let loss = 100. * (1. - rate / fps);
                let increase = 100. * (tail / p95 - 1.);
                let criterion = if rate >= fps * 0.9 && tail <= p95 * 1.1 {
                    "PASS"
                } else {
                    "FAIL"
                };
                let _ = writeln!(
                    self.report,
                    "vs 007 {name} loss {loss:.2}% / p95 {increase:+.2}% / limit {:.2} ms / {criterion}",
                    p95 * 1.1
                );
            }
            if self.phase == 6 {
                return Some(std::mem::take(&mut self.report));
            }
            self.report.push_str("Reverse order\n");
        }
        self.sample.restart();
        self.start = None;
        None
    }
}

#[test]
fn endurance_checkpoints_and_stop() {
    use std::time::Duration;
    let start = Instant::now();
    let mut test = Benchmark::new(&Level::new(), 20. / 9.);
    test.endurance();
    let counts = Counts::default();
    let mut result = None;
    for i in 0..=18000 {
        let now = start + Duration::from_secs_f64(i as f64 / 30.);
        if i == 900 {
            test.change_quality(Shadows::Fast, "THERMAL", now);
        }
        result = test.record(now, counts, "test");
        if i < 18000 {
            assert!(result.is_none());
        }
    }
    let report = result.unwrap();
    assert!(report.contains("Endurance complete 600.0s"));
    assert!(report.contains("30.00s 009 -> RT2 / THERMAL"));
    assert!(report.contains("590.0s RT2"));
    assert!(report.contains("p95"));
    for heat in ["CRITICAL", "EMERGENCY", "SHUTDOWN"] {
        let mut test = Benchmark::new(&Level::new(), 20. / 9.);
        test.endurance();
        test.observe(crate::monitor::hardware::Reading {
            thermal: Some(heat),
            ..Default::default()
        });
        let stopped = test.record(start, counts, "test").unwrap();
        assert!(stopped.contains("Incomplete") && stopped.contains("Thermal stop"));
    }
}

#[test]
fn route_is_identical_at_four_rates() {
    use std::time::Duration;
    let level = Level::new();
    let mut test = Benchmark::new(&level, 20. / 9.);
    let start = Instant::now();
    test.start = Some(start);
    let mut reference = Vec::new();
    for hz in [30u64, 60, 90, 120] {
        let mut path = Vec::new();
        for n in 0..15 * hz {
            let p = test.pose(start + Duration::from_nanos(n * 1_000_000_000 / hz));
            assert!(p.feet.is_finite() && p.camera.is_finite());
            if n % (hz / 30) == 0 {
                path.push(p.feet);
            }
        }
        if reference.is_empty() {
            reference = path;
        } else {
            assert_eq!(reference, path);
        }
    }
    let poses = &test.poses;
    assert!(poses[120].feet.z < -20. && poses[239].feet.z > -20. && poses[359].feet.z < -20.);
    assert_eq!(poses[360].feet, poses[479].feet);
    assert!(poses[360].yaw < poses[479].yaw);
    assert!(poses[480..660].iter().any(|p| p.feet.y >= 0.64));
    assert!(poses[659].feet.z > 18.);
    assert!(poses[670..779].iter().any(|p| p.feet.y > 0.6));
    assert_eq!(poses[779].feet.y, 0.);
    assert!(poses[810].height < poses[890].height);
}

#[test]
fn paired_samples_reverse_when_over_limit() {
    use std::time::Duration;
    for slow in [false, true] {
        let mut test = Benchmark::new(&Level::new(), 20. / 9.);
        let mut now = Instant::now();
        for phase in 0..6 {
            assert_eq!(test.mode(), ORDER[phase]);
            let millis = if slow && test.mode() == Shadows::Ray {
                20
            } else {
                16
            };
            let mut result = None;
            for i in 0..=35000 / millis + 2 {
                result = test.record(now, Counts::default(), "test");
                now += Duration::from_millis(millis);
                if result.is_some() || test.phase != phase {
                    break;
                }
                assert!(i * millis < 35000 + millis * 2);
            }
            if let Some(report) = result {
                assert!(report.contains("Reverse order"));
                assert_eq!(report.contains("RT 008 loss 20.00%"), slow);
                assert_eq!(report.matches("Complete").count(), phase + 1);
                break;
            }
            assert_eq!(test.phase, phase + 1);
        }
    }
}
