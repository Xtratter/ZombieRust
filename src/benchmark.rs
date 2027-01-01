use crate::{
    level::Level,
    metrics::{Counts, Sample},
    sim::{Command, Player, Pose},
    sun::Shadows,
};
use glam::{Vec2, vec2, vec3};
use std::{
    fmt::Write,
    time::{Duration, Instant},
};

const ORDER: [Shadows; 6] = [
    Shadows::Quality,
    Shadows::Ray,
    Shadows::Adaptive,
    Shadows::Adaptive,
    Shadows::Ray,
    Shadows::Quality,
];
const TICKS: usize = 900;
const MATERIAL_ORDER: [bool; 4] = [false, true, true, false];

pub struct Benchmark {
    poses: Vec<Pose>,
    workshop: Vec<Pose>,
    pub check: Option<crate::verify::Check>,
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
    materials: bool,
    stages: [Duration; 5],
    last_frame: Option<Instant>,
    raster_only: Option<Shadows>,
    fixed_replay: Option<FixedReplay>,
    gait: Option<crate::gait_replay::Tape>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FixedReplay {
    Walls,
    Cubes,
}

// Один и тот же 15-секундный маршрут на каждом режиме. Игровой персонаж
// сохраняется отдельно. Перестановка между участками задана точными тактами.
pub(crate) fn route(level: &Level, aspect: f32) -> Vec<Pose> {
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
            workshop: Vec::new(),
            check: None,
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
            materials: false,
            stages: [Duration::ZERO; 5],
            last_frame: None,
            raster_only: None,
            fixed_replay: None,
            gait: None,
        }
    }

    pub fn walls(&mut self, level: &Level, aspect: f32, mode: Shadows) {
        self.poses = (0..=crate::wall_replay::TICKS)
            .map(|t| crate::wall_replay::pose(level, aspect, t as f32))
            .collect();
        self.fixed_replay = Some(FixedReplay::Walls);
        self.current = mode;
        self.duration = Duration::from_secs_f32(crate::wall_replay::TICKS as f32 / 60.);
        self.report = format!(
            "{} / PBR and live settings / requested {}\n",
            crate::wall_replay::ID,
            mode.short()
        );
    }

    pub fn cubes(&mut self, level: &Level, aspect: f32) {
        use crate::gi_replay;
        self.poses = (0..=gi_replay::TICKS)
            .map(|t| gi_replay::pose(level, aspect, t as f32))
            .collect();
        self.fixed_replay = Some(FixedReplay::Cubes);
        self.current = Shadows::Eco;
        self.duration = Duration::from_secs_f32(gi_replay::TICKS as f32 / 60.);
        self.report = format!(
            "{} / PBR / fixed light / GI and AO Balance / fixed camera path\n",
            gi_replay::ID
        );
    }

    pub fn is_cubes(&self) -> bool {
        self.fixed_replay == Some(FixedReplay::Cubes)
    }

    #[cfg(test)]
    pub fn is_walls(&self) -> bool {
        self.fixed_replay == Some(FixedReplay::Walls)
    }

    pub fn is_replay(&self) -> bool {
        self.fixed_replay.is_some() || self.gait.is_some()
    }

    pub fn gait(&mut self, tape: crate::gait_replay::Tape, mode: Shadows) {
        self.current = mode;
        self.duration = Duration::from_secs_f32(crate::gait_replay::TICKS as f32 / 60.);
        self.report = tape.status.clone();
        self.gait = Some(tape);
    }

    pub fn gait_sample(&self, level: &Level, now: Instant) -> Option<(Pose, crate::movement::Rig)> {
        let t = self.start.map_or(0., |start| {
            now.saturating_duration_since(start).as_secs_f32() * 60.
        });
        self.gait.as_ref().map(|tape| tape.sample(level, t))
    }

    pub fn rt_gate(&mut self, enabled: bool, raster: Shadows) {
        self.raster_only = (!enabled).then_some(raster);
    }

    pub fn verify(&mut self, level: &Level, aspect: f32, long: bool) {
        self.workshop = crate::scene::workshop::route(level, aspect);
        self.check = Some(crate::verify::Check::new(long));
        self.endurance = long;
        self.current = Shadows::Adaptive;
    }
    pub fn continue_long(&mut self) {
        self.check = Some(crate::verify::Check::new(true));
        self.endurance = true;
        self.current = Shadows::Adaptive;
    }

    pub fn set_budget(&mut self, budget: std::time::Duration) {
        self.sample.budget = Some(budget);
    }
    pub fn remaining(&self, now: Instant) -> Duration {
        if let Some(check) = &self.check {
            return check.remaining(now);
        }
        let elapsed = self
            .start
            .map_or(Duration::ZERO, |start| now.saturating_duration_since(start));
        let duration = if self.endurance || self.is_replay() {
            self.duration
        } else {
            Duration::from_secs(35 * (if self.materials { 4 } else { 6 } - self.phase) as u64)
        };
        duration.saturating_sub(elapsed)
    }
    pub fn mode(&self) -> Shadows {
        let selected =
            if self.is_replay() || self.endurance || self.materials || self.check.is_some() {
                self.current
            } else {
                ORDER[self.phase]
            };
        if selected.ray() {
            self.raster_only.unwrap_or(selected)
        } else {
            selected
        }
    }

    pub fn endurance(&mut self) {
        self.endurance = true;
        self.report = "K3 adaptive / SUBMIT / 600 s\n".to_owned();
    }

    pub fn materials(&mut self) {
        self.materials = true;
        self.report = "K3.012 / build 16 / material test / SUBMIT / RT 009 / 5s + 30s\n".to_owned();
    }

    pub fn pbr(&self) -> Option<bool> {
        self.materials.then(|| MATERIAL_ORDER[self.phase])
    }

    fn stage_share(&self) -> String {
        let all: Duration = self.stages.iter().sum();
        let mut text = String::new();
        if !all.is_zero() {
            text.push_str("Time share");
            for (name, time) in ["RT2", "RT4", "009", "RT8", "PCSS"].iter().zip(self.stages) {
                let _ = write!(
                    text,
                    " {name} {:.2}%",
                    100. * time.as_secs_f64() / all.as_secs_f64()
                );
            }
        }
        text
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
        if let Some(check) = &mut self.check {
            return check.interrupt("cancel / pause / surface");
        }
        self.sample.interrupt(counts);
        format!(
            "{}\nIncomplete / {}\n{}\n{}",
            self.report,
            self.mode().short(),
            self.sample.summary(),
            self.stage_share()
        )
    }

    pub fn snapshot(&self) -> &str {
        self.check.as_ref().map_or(&self.report, |c| c.snapshot())
    }

    pub fn pose(&self, now: Instant) -> Pose {
        if let Some(check) = &self.check {
            let index = check.tick(now);
            if check.workshop(now) {
                return self.workshop[index];
            }
            return self.poses[index];
        }
        let seconds = self.start.map_or(0., |start| {
            now.saturating_duration_since(start).as_secs_f64()
        });
        let tick = seconds * 60.;
        if let Some(tape) = &self.gait {
            return tape.pose(tick as f32);
        }
        if self.fixed_replay.is_some() {
            let last = self.poses.len() - 1;
            let frame = tick.min(last as f64);
            let i = frame as usize;
            return self.poses[i].interpolate(self.poses[(i + 1).min(last)], frame.fract() as f32);
        }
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
        let interval = self
            .last_frame
            .replace(now)
            .map_or(Duration::ZERO, |t| now.duration_since(t));
        self.sample.record(now, counts);
        if self.is_replay() {
            let elapsed = now.saturating_duration_since(self.start.unwrap());
            if elapsed >= self.duration {
                return Some(format!(
                    "{}Complete / {} / {:.2}s\n{}\n{}",
                    self.report,
                    mode.short(),
                    elapsed.as_secs_f32(),
                    self.sample.summary(),
                    status
                ));
            }
            return None;
        }
        if self.endurance {
            let slot = if mode == Shadows::Eco {
                4
            } else {
                mode.tier_index() as usize
            };
            if !self.sample.last_interval().is_zero() {
                self.stages[slot] += interval;
            }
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
                let _ = writeln!(
                    self.report,
                    "{}\n{}",
                    self.stage_share(),
                    self.sample.summary()
                );
                self.stages.fill(Duration::ZERO);
                self.sample.restart();
            }
            if elapsed >= self.duration {
                let remainder = self.sample.remainder();
                return Some(format!(
                    "{}\nEndurance complete {:.1}s\n{}\n{}",
                    self.report,
                    elapsed.as_secs_f64(),
                    self.stage_share(),
                    remainder
                ));
            }
            return None;
        }
        let index = self.pbr().map_or(mode as usize, usize::from);
        self.results[index] = self.sample.measured?;
        self.tails[index] = self.sample.tail?;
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
        if self.materials && self.phase % 2 == 0 {
            let (base, p95) = self.results[0];
            let (rate, tail) = self.results[1];
            let loss = 100. * (1. - rate / base);
            let increase = 100. * (tail / p95 - 1.);
            let criterion = if rate >= base * 0.9 && tail <= p95 * 1.1 {
                "PASS"
            } else {
                "FAIL"
            };
            let _ = writeln!(
                self.report,
                "PBR vs classic loss {loss:.2}% / p95 {increase:+.2}% / min {:.2} sends/s / max {:.2} ms / {criterion}",
                base * 0.9,
                p95 * 1.1
            );
            if self.phase == MATERIAL_ORDER.len() {
                return Some(std::mem::take(&mut self.report));
            }
            self.report.push_str("Reverse order\n");
        } else if !self.materials && (self.phase == 3 || self.phase == 6) {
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
fn material_orders_and_window_shares() {
    let start = Instant::now();
    let counts = Counts::default();
    let mut test = Benchmark::new(&Level::new(), 20. / 9.);
    test.materials();
    let mut now = start;
    for (phase, expected) in MATERIAL_ORDER.into_iter().enumerate() {
        assert_eq!(test.pbr(), Some(expected));
        assert_eq!(test.mode(), Shadows::Adaptive);
        let mut result = None;
        for _ in 0..=350 {
            result = test.record(now, counts, "test");
            now += Duration::from_millis(100);
        }
        if phase == 3 {
            let result = result.unwrap();
            assert_eq!(result.matches("PASS").count(), 2);
            assert_eq!(result.matches("Complete").count(), 4);
        }
    }
    let mut test = Benchmark::new(&Level::new(), 20. / 9.);
    test.endurance();
    test.duration = Duration::from_secs(35);
    for i in 0..=35 {
        let now = start + Duration::from_secs(i);
        if let Some(result) = test.record(now, counts, "test") {
            assert!(result.contains("009 50.00% RT8 50.00%"));
            assert!(result.contains("Empty remainder") && !result.contains("Incomplete"));
        }
        if i == 20 {
            test.change_quality(Shadows::Detail, "RECOVERY", now);
        }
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

#[test]
fn seventeen_route_points_with_workshop() {
    let level = Level::with_workshop();
    let new = route(&level, 20. / 9.);
    let control = route(&Level::new(), 20. / 9.);
    for i in [
        0, 60, 119, 120, 150, 210, 270, 330, 360, 450, 510, 570, 630, 686, 756, 810, 899,
    ] {
        assert_eq!(new[i], control[i], "{i}");
    }
    assert_eq!(new, control);
}
