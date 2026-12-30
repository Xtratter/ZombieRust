mod font;
pub(crate) mod hardware;
mod menu;
mod settings;

use crate::sun::{Shadows, Sun};
use crate::{
    input::{Layout, Touch},
    scene::{Mode, Vertex},
    sim::Profile,
};
use font::Font;
use glam::{Vec2, vec2};
use hardware::{HARDWARE, Reading, Worker};
pub use menu::Choice;
#[cfg(test)]
pub use menu::center as menu_center;
use settings::{RATES, Settings};
use std::{
    fmt::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

const VERSION: &str = "0.3.6-K3 #011";

#[derive(Default)]
struct Rate {
    start: Option<Instant>,
    intervals: u32,
    fps: Option<f64>,
    ms: Option<f64>,
    display: Option<(f64, f64)>,
}

impl Rate {
    fn present(&mut self, now: Instant, period: Duration) -> bool {
        let start = *self.start.get_or_insert(now);
        if start == now {
            return false;
        }
        let Some(elapsed) = now.checked_duration_since(start) else {
            *self = Self::default();
            return false;
        };
        self.intervals += 1;
        if elapsed < period {
            return false;
        }
        let seconds = elapsed.as_secs_f64();
        self.fps = Some(self.intervals as f64 / seconds);
        self.ms = Some(seconds * 1000. / self.intervals as f64);
        self.intervals = 0;
        self.start = Some(now);
        true
    }
}

fn number(text: &mut String, label: &str, value: Option<f64>, unit: &str) {
    let checked = value.filter(|n| n.is_finite() && *n >= -40. && *n < 99999.95);
    if let Some(n) = checked {
        let _ = writeln!(text, "{label:<11}{n:>8.1}{unit}");
    } else {
        let _ = writeln!(text, "{label:<11}{:>8}{unit}", "N/A");
    }
}

fn format_reading(text: &mut String, settings: Settings, rate: &Rate, data: Reading) {
    text.clear();
    if settings.active(1) {
        let _ = writeln!(text, "ZR {VERSION}");
    }
    let (fps_label, fps, ms_label, ms) = match rate.display {
        Some((fps, ms)) => ("FPS DISPLAY", Some(fps), "MS DISPLAY", Some(ms)),
        None => ("FPS SUBMIT", rate.fps, "MS SUBMIT", rate.ms),
    };
    for (bit, label, value, units) in [
        (2, fps_label, fps, ""),
        (4, ms_label, ms, ""),
        (hardware::CPU, "CPU APP", data.cpu, "%"),
        (hardware::CPU_TEMP, "CPU TEMP", data.cpu_temp, " °C"),
        (hardware::GPU, "GPU LOAD", data.gpu, "%"),
        (hardware::GPU_TEMP, "GPU TEMP", data.gpu_temp, " °C"),
        (hardware::RAM, "RAM RSS", data.ram, " MB"),
    ] {
        if settings.active(bit) {
            number(text, label, value, units);
        }
    }
    if settings.active(hardware::THERMAL) {
        let _ = writeln!(text, "THERMAL  {:>10}", data.thermal.unwrap_or("N/A"));
    }
}

pub struct Monitor {
    settings: Settings,
    path: Option<PathBuf>,
    worker: Option<Worker>,
    reading: Reading,
    rate: Rate,
    font: Font,
    text: String,
    screen: Option<(Vec2, Vec2, Vec2)>,
    dirty: bool,
    active: bool,
    pub menu: bool,
    pressed: Option<(i32, Choice)>,
    pub save_error: bool,
    pub sun: Sun,
    tuning: bool,
    hud: (Shadows, Shadows, u32, bool),
    mask: u16,
    label: Option<&'static str>,
    remaining: Option<u64>,
}

impl Monitor {
    pub fn new(path: Option<PathBuf>) -> Self {
        let settings = path
            .as_deref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|raw| Settings::parse(&raw))
            .unwrap_or_else(|| {
                if path.is_some() && poco_f3() {
                    Settings::poco()
                } else {
                    Settings::default()
                }
            });
        Self {
            settings,
            path,
            worker: None,
            reading: Reading::default(),
            rate: Rate::default(),
            font: Font::default(),
            text: String::with_capacity(512),
            screen: None,
            dirty: true,
            active: false,
            menu: false,
            pressed: None,
            save_error: false,
            sun: Sun::default(),
            tuning: false,
            hud: (
                settings.shadows,
                settings.shadows,
                settings.options.hz(),
                false,
            ),
            mask: 0,
            label: None,
            remaining: None,
        }
    }

    pub fn set_active(&mut self, active: bool) {
        self.set_active_for(active, false);
    }

    pub fn set_active_for(&mut self, active: bool, test: bool) {
        let enabled = active && self.settings.enabled && !self.menu;
        let mut mask = if enabled {
            self.settings.mask & HARDWARE
        } else {
            0
        };
        if active && !self.menu && test {
            mask |= hardware::THERMAL | hardware::RAM | hardware::CPU_TEMP | hardware::GPU_TEMP;
        } else if active
            && !self.menu
            && self.settings.options.thermal
            && self.settings.shadows == Shadows::Adaptive
        {
            mask |= hardware::THERMAL;
        }
        if enabled == self.active && mask == self.mask {
            return;
        }
        self.mask = mask;
        self.worker = Worker::start(mask);
        self.reading = Reading::default();
        self.active = enabled;
        self.rate = Rate::default();
        self.dirty = true;
    }

    pub fn track_frames(&self) -> bool {
        self.active && self.settings.mask & 6 != 0
    }

    pub fn present(&mut self, now: Instant) -> Option<Duration> {
        let period = Duration::from_millis(if self.hud.3 {
            1000
        } else {
            RATES[self.settings.rate]
        });
        if self.track_frames() && self.rate.present(now, period) {
            self.dirty = true;
            self.rate.display = None;
            return Some(period);
        }
        None
    }

    pub fn display_rate(&mut self, value: Option<(f64, f64)>) {
        self.rate.display = value;
    }

    pub fn open(&mut self) {
        self.tuning = false;
        self.menu = true;
        self.pressed = None;
        self.set_active(false);
        self.dirty = true;
    }

    pub fn close(&mut self) {
        self.menu = false;
        self.pressed = None;
        self.dirty = true;
    }

    pub fn touch(&mut self, layout: Layout, action: Touch, id: i32, pos: Vec2) -> Option<Choice> {
        match action {
            Touch::Down if self.pressed.is_none() => {
                self.pressed = menu::hit(layout, pos, self.tuning).map(|key| (id, key))
            }
            Touch::Cancel => self.pressed = None,
            Touch::Up if self.pressed.is_some_and(|(owner, _)| owner == id) => {
                let (_, key) = self.pressed.take()?;
                if menu::hit(layout, pos, self.tuning) == Some(key) {
                    let options = &mut self.settings.options;
                    match key {
                        Choice::Atmosphere => self.settings.atmosphere.enabled ^= true,
                        Choice::Clouds => {
                            self.settings.atmosphere.coverage =
                                (self.settings.atmosphere.coverage + 1) % 5
                        }
                        Choice::Wind => self.settings.atmosphere.moving ^= true,
                        Choice::Haze => {
                            self.settings.atmosphere.haze = (self.settings.atmosphere.haze + 1) % 5
                        }
                        Choice::Ambient => {
                            self.settings.atmosphere.ambient =
                                (self.settings.atmosphere.ambient + 1) % 5
                        }
                        Choice::ResetSky => self.settings.atmosphere = Default::default(),
                        Choice::Labels => self.settings.labels = !self.settings.labels,
                        Choice::Poco => self.settings = Settings::poco(),
                        Choice::Options => self.tuning = true,
                        Choice::Materials => self.settings.pbr = !self.settings.pbr,
                        Choice::Normals => self.settings.normals = !self.settings.normals,
                        Choice::Effect(bit) => self.settings.effects ^= bit,
                        Choice::Back => self.tuning = false,
                        Choice::Target => options.target = (options.target + 1) % 5,
                        Choice::Priority => options.priority = (options.priority + 1) % 3,
                        Choice::Load => options.load = !options.load,
                        Choice::Thermal => options.thermal = !options.thermal,
                        Choice::Sensitivity => options.sensitivity = (options.sensitivity + 1) % 3,
                        Choice::Min => options.min = (options.min + 1) % (options.max + 1),
                        Choice::Max => {
                            options.max = if options.max == 3 {
                                options.min
                            } else {
                                options.max + 1
                            }
                        }
                        Choice::Pcss => options.allow_pcss = !options.allow_pcss,
                        Choice::Temporal => options.temporal = !options.temporal,
                        Choice::Reset => {
                            self.settings = Settings::default();
                            self.sun = Sun::default();
                        }
                        Choice::Setting(row) => self.settings.change(row),
                        Choice::Shadows => self.settings.shadows = self.settings.shadows.next(),
                        Choice::Azimuth => self.sun.quarter = (self.sun.quarter + 1) % 4,
                        Choice::Elevation => self.sun.low = !self.sun.low,
                        Choice::Radius => self.sun.radius = (self.sun.radius + 1) % 3,
                        _ => {}
                    }
                    if matches!(
                        key,
                        Choice::Setting(_)
                            | Choice::Atmosphere
                            | Choice::Clouds
                            | Choice::Wind
                            | Choice::Haze
                            | Choice::Ambient
                            | Choice::ResetSky
                            | Choice::Labels
                            | Choice::Poco
                            | Choice::Shadows
                            | Choice::Materials
                            | Choice::Normals
                            | Choice::Effect(_)
                            | Choice::Target
                            | Choice::Priority
                            | Choice::Load
                            | Choice::Thermal
                            | Choice::Sensitivity
                            | Choice::Min
                            | Choice::Max
                            | Choice::Pcss
                            | Choice::Temporal
                            | Choice::Reset
                    ) {
                        self.save_error = self
                            .path
                            .as_deref()
                            .is_none_or(|path| self.settings.save(path).is_err());
                    }
                    self.dirty = true;
                    return Some(key);
                }
            }
            _ => {}
        }
        None
    }

    pub fn countdown(&mut self, remaining: Option<u64>) {
        if remaining != self.remaining {
            self.remaining = remaining;
            self.dirty = true;
        }
    }
    pub fn selected(&mut self, pose: crate::sim::Pose, mode: Mode) {
        let label = if self.settings.labels && mode == Mode::K3 && self.settings.pbr {
            crate::scene::workshop::selected(pose)
        } else {
            None
        };
        if self.label != label {
            self.label = label;
            self.dirty = true;
        }
    }

    pub fn vertices(
        &mut self,
        layout: Layout,
        mode: Mode,
        profile: Profile,
        resting: bool,
    ) -> &[Vertex] {
        let view = (layout.screen, layout.safe_min, layout.safe_max);
        if self.screen != Some(view) {
            self.screen = Some(view);
            self.dirty = true;
        }
        if let Some(data) = self.worker.as_ref().and_then(Worker::read) {
            if self.reading != data {
                self.reading = data;
                self.dirty = true;
            }
        }
        if !self.active && !self.menu && self.label.is_none() && self.remaining.is_none() {
            return &[];
        }
        if self.dirty {
            if self.menu {
                menu::render(
                    &mut self.font,
                    layout,
                    self.settings,
                    mode,
                    profile,
                    resting,
                    self.save_error,
                    self.sun,
                    self.tuning,
                );
            } else {
                format_reading(&mut self.text, self.settings, &self.rate, self.reading);
                let selected = if mode == Mode::K2 {
                    "K2"
                } else {
                    self.hud.1.short()
                };
                let actual = if mode == Mode::K2 {
                    "K2"
                } else {
                    self.hud.0.short()
                };
                let hz = self.hud.2;
                let _ = write!(self.text, "{selected}>{actual} ");
                if hz == 0 {
                    self.text.push_str("MAX");
                } else {
                    let _ = write!(self.text, "{hz}");
                }
                if self.rate.display.is_some() {
                    self.text.push_str(" DISP");
                } else {
                    self.text.push_str(" SUB");
                }
                self.font.render(layout, self.settings, &self.text);
                if !self.active {
                    self.font.vertices.clear();
                }
                let countdown = self
                    .remaining
                    .map(|s| format!("ТЕСТ {:02}:{:02}", s / 60, s % 60));
                if let Some(label) = countdown.as_deref().or(self.label) {
                    let center = vec2(
                        layout.screen.x * 0.5,
                        layout.safe_min.y + layout.unit * 0.07,
                    );
                    let half = vec2(0.23, 0.04) * layout.unit;
                    self.font.button(
                        layout,
                        center - half,
                        center + half,
                        label,
                        glam::vec3(0.09, 0.25, 0.31),
                    );
                }
            }
            self.dirty = false;
        }
        &self.font.vertices
    }

    pub fn status(&self) -> &'static str {
        if self.settings.enabled { "ON" } else { "OFF" }
    }

    pub fn reading(&self) -> Reading {
        self.reading
    }

    pub fn shadows(&self) -> Shadows {
        self.settings.shadows
    }

    pub fn options(&self) -> crate::adaptive::Options {
        self.settings.options
    }

    pub fn materials(&self) -> (bool, bool) {
        (self.settings.pbr, self.settings.normals)
    }

    pub fn atmosphere(&self) -> crate::atmosphere::Atmosphere {
        self.settings.atmosphere
    }

    pub fn effects(&self) -> u32 {
        self.settings.effects.into()
    }

    pub fn actual(&mut self, actual: Shadows, selected: Shadows, hz: u32, reduced: bool) {
        let hud = (actual, selected, hz, reduced);
        if self.hud != hud {
            self.hud = hud;
            self.dirty = true;
        }
    }
}

#[test]
fn test_sensors_independent_of_monitor() {
    let mut monitor = Monitor::new(None);
    monitor.settings.enabled = false;
    monitor.set_active_for(true, true);
    assert!(monitor.worker.is_some() && monitor.mask & hardware::THERMAL != 0);
    monitor.set_active(true);
    assert!(monitor.worker.is_none());
    monitor.settings.options.thermal = true;
    monitor.settings.shadows = Shadows::Adaptive;
    monitor.set_active(true);
    assert_eq!(monitor.mask, hardware::THERMAL);
    monitor.set_active(false);
    assert!(monitor.worker.is_none());
}

#[test]
fn frame_time_and_fps_at_four_rates() {
    for hz in [30u64, 60, 90, 120] {
        let mut rate = Rate::default();
        let now = Instant::now();
        for n in 0..=hz * 2 {
            rate.present(
                now + Duration::from_nanos(n * 1_000_000_000 / hz),
                Duration::from_millis(250),
            );
        }
        assert!((rate.fps.unwrap() - hz as f64).abs() < 0.0001);
        assert!((rate.ms.unwrap() - 1000. / hz as f64).abs() < 0.0001);
    }
}

#[test]
fn fixed_width_and_missing_values() {
    let mut text = String::new();
    format_reading(
        &mut text,
        Settings::default(),
        &Rate::default(),
        Reading::default(),
    );
    assert_eq!(text.matches("N/A").count(), 8);
    let widths = text
        .lines()
        .map(|line| line.chars().count())
        .collect::<Vec<_>>();
    let data = Reading {
        cpu: Some(1.3),
        cpu_temp: Some(63.),
        gpu: Some(100.),
        gpu_temp: Some(53.),
        ram: Some(123.4),
        thermal: Some("EMERGENCY"),
    };
    format_reading(
        &mut text,
        Settings::default(),
        &Rate {
            fps: Some(119.99),
            ms: Some(8.33),
            ..Default::default()
        },
        data,
    );
    assert_eq!(
        widths,
        text.lines()
            .map(|line| line.chars().count())
            .collect::<Vec<_>>()
    );
    assert!(text.contains("FPS SUBMIT") && text.contains("CPU APP"));
    assert!(text.contains("120.0") && text.contains("8.3"));
    text.clear();
    number(&mut text, "CPU APP", Some(f64::NAN), "%");
    assert!(text.contains("N/A"));
}

#[test]
fn disabling_stops_sampling_and_pause_resets_rate() {
    let mut monitor = Monitor::new(None);
    monitor.settings.mask = hardware::RAM | 2;
    monitor.set_active(true);
    assert!(monitor.worker.is_some());
    let now = Instant::now();
    monitor.present(now);
    monitor.present(now + Duration::from_millis(250));
    assert!(monitor.rate.fps.is_some());
    monitor.set_active(false);
    assert!(monitor.worker.is_none() && monitor.rate.fps.is_none());
    monitor.set_active(true);
    monitor.present(now + Duration::from_secs(30));
    assert!(monitor.rate.fps.is_none());
    monitor.settings.enabled = false;
    monitor.set_active(true);
    assert!(monitor.worker.is_none() && !monitor.active);
    monitor.present(now + Duration::from_secs(31));
    assert!(monitor.rate.fps.is_none());
}

#[test]
fn live_rate_counts_only_intervals_and_keeps_stalls() {
    let start = Instant::now();
    for period in RATES {
        let mut rate = Rate::default();
        let window = Duration::from_millis(period);
        assert!(!rate.present(start, window));
        assert!(!rate.present(start, window));
        assert!(!rate.present(start + window / 2, window));
        assert!(rate.present(start + window * 2, window));
        assert_eq!(rate.ms, Some(period as f64));
        assert_eq!(rate.fps, Some(1000. / period as f64));
    }
}

#[test]
fn display_values_need_fresh_confirmations() {
    let mut monitor = Monitor::new(None);
    monitor.settings.mask = 6;
    monitor.set_active(true);
    let now = Instant::now();
    monitor.present(now);
    assert!(monitor.present(now + Duration::from_millis(250)).is_some());
    monitor.display_rate(Some((60., 1000. / 60.)));
    let layout = Layout::new(Vec2::new(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
    monitor.vertices(layout, Mode::K3, Profile::B, true);
    assert!(monitor.text.contains("FPS DISPLAY") && monitor.text.contains("MS DISPLAY"));
    monitor.present(now + Duration::from_millis(500));
    monitor.vertices(layout, Mode::K3, Profile::B, true);
    assert!(monitor.text.contains("FPS SUBMIT") && monitor.text.contains("MS SUBMIT"));
    monitor.set_active(false);
    assert!(!monitor.track_frames());
}

#[test]
#[ignore = "Сравнительный замер CPU на устройстве, запуск отдельно"]
fn monitor_cpu_cost() {
    use crate::{input::Input, level::Level, scene::Scene, sim::Player};
    use std::hint::black_box;
    let level = Level::new();
    let pose = Player::new(&level, 20. / 9.).pose;
    let layout = Layout::new(Vec2::new(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
    let input = Input::default();
    let mut scene = Scene::yard(&level);
    let mut monitor = Monitor::new(None);
    let mut totals = [Duration::ZERO; 2];
    let frames = 1000;
    let rounds = 8;
    for round in 0..=rounds {
        for enabled in [round % 2, 1 - round % 2] {
            monitor.set_active(enabled == 1);
            let start = Instant::now();
            for frame in 0..frames {
                monitor.present(start + Duration::from_nanos(frame * 1_000_000_000 / 60));
                scene.update(&level, black_box(pose), &input, layout);
                let overlay = monitor.vertices(layout, Mode::K3, Profile::B, true);
                black_box(scene.add_overlay(overlay));
            }
            let elapsed = start.elapsed();
            if round > 0 {
                totals[enabled] += elapsed;
                println!(
                    "round {round} enabled {enabled} {:.3} us",
                    elapsed.as_secs_f64() * 1e6 / frames as f64
                );
            }
        }
    }
    let average = totals.map(|v| v.as_secs_f64() * 1e6 / (rounds as u64 * frames) as f64);
    println!(
        "mean us/frame OFF {:.4} ON {:.4} delta {:+.4} us {:+.2}%",
        average[0],
        average[1],
        average[1] - average[0],
        100. * (average[1] / average[0] - 1.)
    );
}

fn poco_f3() -> bool {
    unsafe extern "C" {
        fn __system_property_get(
            name: *const std::ffi::c_char,
            value: *mut std::ffi::c_char,
        ) -> i32;
    }
    let mut buffer = [0u8; 92];
    let length =
        unsafe { __system_property_get(c"ro.product.model".as_ptr(), buffer.as_mut_ptr().cast()) };
    length > 0 && matches!(&buffer[..length as usize], b"M2012K11AG" | b"POCO F3")
}

#[test]
fn reset_sky_keeps_other_preferences() {
    let mut m = Monitor::new(None);
    let layout = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
    let before = m.settings;
    m.open();
    for choice in [
        Choice::Options,
        Choice::Atmosphere,
        Choice::Wind,
        Choice::Haze,
        Choice::Clouds,
        Choice::Ambient,
        Choice::ResetSky,
    ] {
        let p = menu::center(layout, choice);
        m.touch(layout, Touch::Down, 1, p);
        assert_eq!(m.touch(layout, Touch::Up, 1, p), Some(choice));
        if choice == Choice::Ambient {
            assert_ne!(m.atmosphere(), before.atmosphere);
            assert!(!m.atmosphere().enabled && !m.atmosphere().moving);
            assert_eq!(m.atmosphere().coverage, 3);
            assert_eq!(m.atmosphere().haze, 3);
            assert_eq!(m.atmosphere().ambient, 3);
        }
    }
    assert_eq!(m.settings, before);
}
