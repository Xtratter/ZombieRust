use crate::{
    level::Level,
    metrics::{Counts, Sample},
    sim::{Command, Player, Pose},
    sun::Shadows,
};
use glam::{Vec2, vec2, vec3};
use std::{fmt::Write, time::Instant};

const ORDER: [Shadows; 8] = [
    Shadows::Off,
    Shadows::Eco,
    Shadows::Quality,
    Shadows::Ray,
    Shadows::Ray,
    Shadows::Quality,
    Shadows::Eco,
    Shadows::Off,
];
const TICKS: usize = 900;

pub struct Benchmark {
    poses: Vec<Pose>,
    start: Option<Instant>,
    phase: usize,
    sample: Sample,
    results: [(f64, f64); 4],
    report: String,
    reading: crate::monitor::hardware::Reading,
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
            results: [(0., 0.); 4],
            report: String::from("K3 shadow test / SUBMIT / 5s + 30s\n"),
            reading: Default::default(),
        }
    }

    pub fn mode(&self) -> Shadows {
        ORDER[self.phase]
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
        if mode != Shadows::Off && status.starts_with("OFF") {
            return Some(format!("K3 shadow test unavailable / {status}"));
        }
        self.start.get_or_insert(now);
        self.sample.record(now, counts);
        self.results[mode as usize] = self.sample.measured?;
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
        if self.phase == 4 || self.phase == 8 {
            let (fps, p95) = self.results[Shadows::Quality as usize];
            for (name, mode) in [("PCSS", Shadows::Eco), ("RT", Shadows::Ray)] {
                let (rate, tail) = self.results[mode as usize];
                let loss = 100. * (1. - rate / fps);
                let increase = 100. * (tail / p95 - 1.);
                let _ = writeln!(
                    self.report,
                    "vs 007 {name} loss {loss:.2}% / p95 {increase:+.2}%"
                );
            }
            if self.phase == 8 {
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
        for phase in 0..8 {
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
                assert_eq!(report.contains("RT loss 20.00%"), slow);
                assert_eq!(report.matches("Complete").count(), phase + 1);
                break;
            }
            assert_eq!(test.phase, phase + 1);
        }
    }
}
