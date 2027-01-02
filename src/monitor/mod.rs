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
pub(crate) mod comparison;
mod editor;
use crate::vulkan::{Renderer, presenter};
pub(crate) use comparison::Look;
pub use menu::Choice;
use menu::Navigation;
pub(crate) use menu::TESTS;
pub(crate) use menu::{Action, Page};
pub(crate) use settings::RenderMethod;
use settings::{RATES, Settings};
use std::{
    fmt::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

const VERSION: &str = "0.3.18-K3 #022 RC1";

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
    pt_status: Option<crate::pipeline::pt::Status>,
    pt_feedback: Option<(Instant, String)>,
    path_candidate: Option<(RenderMethod, crate::pipeline::pt::Options)>,
    pub(crate) comparison: comparison::Comparison,
    editor: Option<editor::Editor>,
    pt_surface: Option<[u32; 2]>,
    path: Option<PathBuf>,
    worker: Option<Worker>,
    reading: Reading,
    rate: Rate,
    font: Font,
    text: String,
    screen: Option<(Vec2, Vec2, Vec2, f32)>,
    dirty: bool,
    active: bool,
    pub menu: bool,
    nav: Navigation,
    mode: Mode,
    profile: Profile,
    resting: bool,
    layout: Option<Layout>,
    pub save_error: bool,
    pub sun: Sun,

    hud: (Shadows, Shadows, u32, bool),
    mask: u16,
    aim: Option<Option<&'static str>>,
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
            pt_status: None,
            pt_feedback: None,
            path_candidate: None,
            comparison: comparison::Comparison::default(),
            editor: None,
            pt_surface: None,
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
            nav: Navigation::default(),
            mode: Mode::K3,
            profile: Profile::B,
            resting: true,
            layout: None,
            save_error: false,
            sun: Sun::default(),

            hud: (
                settings.shadows,
                settings.shadows,
                settings.options.hz(),
                false,
            ),
            mask: 0,
            aim: None,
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

    pub fn context(&mut self, layout: Layout, mode: Mode, profile: Profile, resting: bool) {
        if self.mode != mode
            || self.profile != profile
            || self.resting != resting
            || self.layout != Some(layout)
        {
            self.dirty = true;
            self.mode = mode;
            self.profile = profile;
            self.resting = resting;
            self.layout = Some(layout);
        }
    }
    fn state(&self) -> menu::State {
        menu::State {
            settings: self.settings,
            mode: self.mode,
            profile: self.profile,
            resting: self.resting,
            error: self.save_error,
            pt_surface: self.pt_surface,
            sun: self.sun,
        }
    }
    pub fn open(&mut self) {
        self.comparison.start_pause();
        self.menu = true;
        self.nav.open(
            self.layout
                .unwrap_or_else(|| Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO)),
        );
        self.set_active(false);
        self.dirty = true;
    }
    pub fn close(&mut self) {
        self.comparison.end();
        self.editor = None;
        self.menu = false;
        self.cancel_gesture();
        self.dirty = true;
    }
    pub fn back(&mut self) -> bool {
        self.dirty = true;
        if self.editor.take().is_some() {
            return true;
        }
        if self.comparison.open {
            self.comparison.end();
            return true;
        }
        self.nav.back()
    }
    pub fn material_wall(&mut self, open: bool) {
        self.nav.material_wall = open;
        self.comparison.reset_pause_shot();
        self.dirty = true;
    }

    #[cfg(test)]
    pub(crate) fn enable_runner(&mut self) {
        self.nav.enable_runner();
        self.dirty = true;
    }

    pub fn diagnostics_open(&self) -> bool {
        self.menu && self.nav.page() == Page::Diagnostics
    }
    pub fn summary(&mut self, text: String) {
        if self.nav.device != text {
            self.nav.device = text;
            self.dirty = true;
        }
    }
    pub fn report(&mut self, text: String) {
        self.nav.show(text);
        self.dirty = true;
    }
    pub fn report_text(&self) -> &str {
        &self.nav.report
    }
    pub fn copied(&mut self) {
        self.nav.copied = true;
        self.dirty = true;
    }
    pub fn remember(&mut self, key: Choice, text: &str) {
        self.nav.remember(key, text);
        self.dirty = true;
    }
    #[cfg(test)]
    pub(crate) fn advance_menu(&mut self, now: Instant) {
        self.dirty |= self.nav.advance(now);
    }
    pub fn cancel_gesture(&mut self) {
        self.nav.cancel();
        self.comparison.cancel();
        if let Some(editor) = &mut self.editor {
            editor.cancel_touch();
        }
        self.dirty = true;
    }
    #[cfg(test)]
    pub fn touch(&mut self, layout: Layout, action: Touch, id: i32, pos: Vec2) -> Option<Choice> {
        self.touch_at(layout, action, id, pos, Instant::now())
    }
    pub fn touch_at(
        &mut self,
        layout: Layout,
        action: Touch,
        id: i32,
        pos: Vec2,
        now: Instant,
    ) -> Option<Choice> {
        if let Some(editor) = self.editor.as_mut() {
            match editor.touch(layout, action, id, pos) {
                editor::Result::Pending => {}
                editor::Result::Saved(preset) => {
                    self.settings.hud_layout = preset;
                    self.editor = None;
                    self.save();
                }
                editor::Result::Cancelled => self.editor = None,
            }
            self.dirty = true;
            return None;
        }
        if self.comparison.open {
            self.comparison.touch(layout, action, id, pos, self.look());
            self.dirty = true;
            return None;
        }
        if self.dirty {
            let state = self.state();
            self.nav.render(&mut self.font, layout, state);
        }
        if matches!(action, Touch::Up) && self.nav.hold_on_release(layout, id, pos, now) {
            self.dirty = true;
            return None;
        }
        let result = self
            .nav
            .touch_at(layout, action, id, pos, now, self.settings.inertia);
        self.dirty = true;
        let (key, step) = match result? {
            Action::Open(page) => {
                if page == Page::Graphics && !self.nav.in_graphics() {
                    self.comparison.anchor(self.look());
                }
                self.nav.go(page);
                return None;
            }
            Action::Close => return Some(Choice::Close),
            Action::Back => {
                return if self.nav.back() {
                    None
                } else {
                    Some(Choice::Close)
                };
            }
            Action::Copy => return Some(Choice::CopyReport),
            Action::Apply(Choice::EditHud) => {
                self.editor = Some(editor::Editor::new(self.settings.hud_layout));
                return None;
            }
            Action::Apply(Choice::Compare) => {
                self.comparison.begin(self.look());
                return None;
            }
            Action::Apply(key) => {
                if self.nav.page() == Page::Confirm(key) {
                    let shadow = self.nav.shadow_warning.take();
                    let scale = self.nav.pt_warning.take();
                    self.nav.back();
                    if let Some(scale) = scale {
                        self.settings.pt.resolution = scale;
                        self.nav.back();
                        self.save();
                        return Some(key);
                    }
                    if let Some(shadow) = shadow {
                        self.settings.shadows = shadow;
                        self.nav.back();
                        self.save();
                        return Some(key);
                    }
                } else if self.ray_warning(key) {
                    self.nav.warning = Some(key);
                    self.nav.go(Page::Confirm(key));
                    return None;
                }
                (key, 0)
            }
            Action::Step(key, step) => (key, step),
            Action::Slide(key, value) => {
                let value = value as u8;
                match key {
                    Choice::Camera(item) => item.set(&mut self.settings.camera, value.into()),
                    Choice::RowSize => self.settings.ui.rows = value,
                    Choice::Blur => self.settings.ui.blur = value,
                    Choice::Grain => self.settings.ui.grain = value,
                    Choice::BodyPower => self.settings.movement.body_power = value + 1,
                    Choice::SmokePower => self.settings.particles.smoke_power = value + 1,
                    Choice::DustPower => self.settings.particles.dust_power = value + 1,
                    _ => return None,
                }
                self.save();
                return Some(key);
            }
            Action::Select(key, value) if key == Choice::RenderChoice => {
                self.select_method(*RenderMethod::ALL.get(value)?);
                return Some(key);
            }
            Action::Select(key, value) => {
                let from_list = self.nav.page() == Page::Pick(key);
                let method = self.settings.method();
                if (key == Choice::PtPreviewResolution
                    && value != usize::from(self.settings.pt.preview.resolution))
                    || (key == Choice::PtResolution
                        && !self.nav.legacy()
                        && value != usize::from(self.settings.pt.resolution))
                {
                    self.stage_path_allocation();
                }
                let options = &mut self.settings.options;
                match key {
                    Choice::QualityPreset => {
                        if method == RenderMethod::Hybrid {
                            self.settings.ray_quality = value;
                            options.max = [1, 2, 3][value];
                            options.min = options.min.min(options.max);
                        } else {
                            self.settings.raster_shadows =
                                [Shadows::Eco, Shadows::Quality, Shadows::Quality][value];
                            if !self.settings.shadows.ray() {
                                self.settings.shadows = self.settings.raster_shadows;
                            }
                            self.settings.normals = value == 2;
                        }
                    }
                    Choice::Shadows => {
                        let selected = [Shadows::Off, Shadows::Eco, Shadows::Quality][value];
                        self.settings.raster_shadows = selected;
                        if !self.settings.shadows.ray() {
                            self.settings.shadows = selected;
                        }
                    }
                    Choice::RayShadow => {
                        let selected = [
                            self.settings.raster_shadows,
                            Shadows::Ray,
                            Shadows::Adaptive,
                        ][value];
                        if self.nav.legacy()
                            && selected.ray()
                            && self.settings.shadows != selected
                            && self.rt_enabled()
                        {
                            self.nav.warning = Some(key);
                            self.nav.shadow_warning = Some(selected);
                            self.nav.go(Page::Confirm(key));
                            return None;
                        }
                        self.settings.shadows = selected;
                    }
                    Choice::Azimuth => self.sun.quarter = value as u8,
                    Choice::Radius => self.sun.radius = value as u8,
                    Choice::Target => options.target = value,
                    Choice::Priority => options.priority = value,
                    Choice::Sensitivity => options.sensitivity = value,
                    Choice::Scale => self.settings.scale = value,
                    Choice::CursorSize => self.settings.cursor_size = value,
                    Choice::CursorLabels => self.settings.cursor_labels = value,
                    Choice::RayQuality => self.settings.ray_quality = value,
                    Choice::PtResolution => {
                        let scale = value as u8;
                        if self.nav.legacy() && scale >= 3 && scale != self.settings.pt.resolution {
                            self.nav.warning = Some(key);
                            self.nav.pt_warning = Some(scale);
                            self.nav.go(Page::Confirm(key));
                            return None;
                        }
                        self.settings.pt.resolution = scale;
                    }
                    Choice::PtSamples => self.settings.pt.samples = value as u8,
                    Choice::PtPreviewResolution => {
                        self.settings.pt.preview.resolution = value as u8
                    }
                    Choice::PtPreviewSamples => self.settings.pt.preview.samples = value as u8,
                    Choice::PtPreviewDelay => self.settings.pt.preview.settle = value as u8,
                    Choice::PtBounces => self.settings.pt.bounces = value as u8,
                    Choice::PtLimit => self.settings.pt.limit = value as u8,
                    Choice::BodyPower => self.settings.movement.body_power = value as u8 + 1,
                    Choice::ParticleQuality => self.settings.particles.quality = value,
                    Choice::Setting(10) => self.settings.size = value,
                    Choice::Setting(11) => self.settings.opacity = value,
                    Choice::Setting(12) => self.settings.position = value,
                    Choice::Setting(13) => self.settings.rate = value,
                    _ => return None,
                }
                if from_list {
                    self.nav.back();
                }
                self.save();
                return Some(key);
            }
            Action::Dismiss | Action::Ignore => return None,
        };
        if key == Choice::PtPreviewOn {
            self.stage_path_allocation();
        }
        let options = &mut self.settings.options;
        let adjust = |value: &mut u8, min: u8, max: u8| {
            *value = (*value as i8 + step).clamp(min as i8, max as i8) as u8
        };
        match key {
            Choice::Camera(item) => {
                let value = 1 - item.value(self.settings.camera).min(1);
                item.set(&mut self.settings.camera, value);
            }
            Choice::Atmosphere => self.settings.atmosphere.enabled ^= true,
            Choice::Clouds => adjust(&mut self.settings.atmosphere.coverage, 0, 4),
            Choice::Haze => adjust(&mut self.settings.atmosphere.haze, 0, 4),
            Choice::Ambient => adjust(&mut self.settings.atmosphere.ambient, 0, 4),
            Choice::Wind => self.settings.atmosphere.moving ^= true,
            Choice::ResetSky => self.settings.atmosphere = Default::default(),
            Choice::ResetUi => {
                let orig = Settings::default();
                self.settings.hud_layout = orig.hud_layout;
                self.settings.ui = orig.ui;
                self.settings.enabled = orig.enabled;
                self.settings.mask = orig.mask;
                self.settings.size = orig.size;
                self.settings.opacity = orig.opacity;
                self.settings.position = orig.position;
                self.settings.rate = orig.rate;
                self.settings.scale = orig.scale;
                self.settings.inertia = orig.inertia;
                self.settings.cursor = orig.cursor;
                self.settings.cursor_size = orig.cursor_size;
                self.settings.cursor_labels = orig.cursor_labels;
            }
            Choice::Cursor => self.settings.cursor ^= true,
            Choice::Animations => self.settings.ui.animations ^= true,
            Choice::Inertia => self.settings.inertia ^= true,
            Choice::Smoke => self.settings.particles.smoke ^= true,
            Choice::Dust => self.settings.particles.dust ^= true,
            Choice::SmokePower => adjust(&mut self.settings.particles.smoke_power, 1, 4),
            Choice::DustPower => adjust(&mut self.settings.particles.dust_power, 1, 4),
            Choice::RasterShadowSwitch => {
                let current = self.settings.raster_shadows;
                let next = if current == Shadows::Off {
                    self.nav.raster_restore.unwrap_or(Shadows::Quality)
                } else {
                    self.nav.raster_restore = Some(current);
                    Shadows::Off
                };
                self.settings.raster_shadows = next;
                if !self.settings.shadows.ray() {
                    self.settings.shadows = next;
                }
            }
            Choice::RayEnable => {
                self.settings.ray_enabled ^= true;
                if !self.settings.ray_enabled {
                    self.stop_path();
                }
            }
            Choice::PtOn => self.settings.pt.enabled = self.settings.ray_enabled,
            Choice::PtExit => self.stop_path(),
            Choice::PtDenoise => self.settings.pt.denoise ^= true,
            Choice::PtAccumulate => self.settings.pt.accumulate ^= true,
            Choice::PtPixels => self.settings.pt.pixels ^= true,
            Choice::PtFreeze => self.settings.pt.frozen ^= true,
            Choice::PtPaused => self.settings.pt.paused ^= true,
            Choice::PtStats => self.settings.pt_stats ^= true,
            Choice::PtPreviewOn => self.settings.pt.preview.enabled ^= true,
            Choice::PtPreviewAuto => self.settings.pt.preview.auto ^= true,
            Choice::PtReset => self.settings.pt.reset = self.settings.pt.reset.wrapping_add(1),
            Choice::RayAo => {
                self.settings.ray_methods[0] =
                    !(self.settings.ray_methods[0] && self.settings.contact.enabled);
                self.settings.contact.enabled |= self.settings.ray_methods[0];
            }
            Choice::RayReflection => {
                self.settings.ray_methods[1] =
                    !(self.settings.ray_methods[1] && self.settings.local);
                self.settings.local |= self.settings.ray_methods[1];
            }
            Choice::RayGi => {
                self.settings.ray_methods[2] =
                    !(self.settings.ray_methods[2] && self.settings.bounce.enabled);
                self.settings.bounce.enabled |= self.settings.ray_methods[2];
            }
            Choice::RayPreview => {
                self.nav.ray_preview ^= true;
            }
            Choice::Poco => {
                let enabled = self.settings.ray_enabled;
                let camera = self.settings.camera;
                self.settings = Settings::poco();
                self.settings.camera = camera;
                self.settings.ray_enabled = enabled;
            }
            Choice::Materials => self.settings.pbr ^= true,
            Choice::Normals => self.settings.normals ^= true,
            Choice::Effect(bit) => self.settings.effects ^= bit,
            Choice::Gait => self.settings.movement.gait ^= true,
            Choice::FootPlacement => self.settings.movement.feet ^= true,
            Choice::BodyMotion => self.settings.movement.body ^= true,
            Choice::Bounce => self.settings.bounce.enabled ^= true,
            Choice::Contact => self.settings.contact.enabled ^= true,
            Choice::BouncePower => adjust(&mut self.settings.bounce.power, 1, 4),
            Choice::ContactPower => adjust(&mut self.settings.contact.power, 1, 4),
            Choice::ResetLight => {
                self.settings.bounce = Default::default();
                self.settings.contact = Default::default();
                self.settings.ray_methods[0] = false;
                self.settings.ray_methods[2] = false;
            }
            Choice::Local => self.settings.local ^= true,
            Choice::Intensity => adjust(&mut self.settings.intensity, 1, 4),
            Choice::ResetLocal => {
                self.settings.local = false;
                self.settings.intensity = 4;
                self.settings.ray_methods[1] = false;
            }
            Choice::Load => options.load ^= true,
            Choice::Thermal => options.thermal ^= true,
            Choice::Min => adjust(&mut options.min, 0, options.max),
            Choice::Max => adjust(&mut options.max, options.min, 3),
            Choice::Pcss => options.allow_pcss ^= true,
            Choice::Temporal => options.temporal ^= true,
            Choice::Reset => {
                self.settings = Settings::default();
                self.sun = Sun::default();
            }
            Choice::Setting(row) => self.settings.change(row),
            Choice::Elevation => self.sun.low ^= true,
            _ => return Some(key),
        }
        self.save();
        Some(key)
    }
    fn ray_warning(&self, key: Choice) -> bool {
        use Choice::*;
        let s = self.settings;
        let [ao, reflection, gi] = s.ray_methods;
        if key == RayEnable {
            return !s.ray_enabled
                && (s.shadows.ray() || s.ray_methods.contains(&true) || self.nav.ray_preview);
        }
        if !self.rt_enabled() {
            return false;
        }
        match key {
            RayAo => !ao || !s.contact.enabled,
            RayReflection => !reflection || !s.local,
            RayGi => !gi || !s.bounce.enabled,
            Contact => ao && !s.contact.enabled,
            Local => reflection && !s.local,
            Bounce => gi && !s.bounce.enabled,
            RayPreview => !self.nav.ray_preview,
            PtOn => !s.pt.enabled,
            _ => false,
        }
    }
    fn save(&mut self) {
        let mut settings = self.settings;
        if let Some((method, previous)) = self.path_candidate {
            settings.use_method(method);
            settings.pt = previous;
        }
        self.save_error = self
            .path
            .as_deref()
            .is_some_and(|path| settings.save(path).is_err());
    }
    pub fn countdown(&mut self, remaining: Option<u64>) {
        if remaining != self.remaining {
            self.remaining = remaining;
            self.dirty = true;
        }
    }
    pub fn cycle_camera(&mut self) {
        let item = crate::camera::Item::View;
        let value = 1 - item.value(self.settings.camera);
        item.set(&mut self.settings.camera, value);
        self.dirty = true;
        self.save();
    }

    pub fn camera(&self) -> crate::camera::Settings {
        self.settings.camera
    }

    #[cfg(test)]
    pub fn aim(
        &mut self,
        scene: &crate::scene::Scene,
        pose: crate::sim::Pose,
        matrix: glam::Mat4,
        active: bool,
    ) {
        let direction = (matrix.inverse().project_point3(glam::Vec3::Z) - pose.camera).normalize();
        self.aim_ray(scene, pose.camera, direction, crate::sim::NEAR, active);
    }

    pub fn aim_view(
        &mut self,
        scene: &crate::scene::Scene,
        view: crate::camera::View,
        active: bool,
    ) {
        self.aim_ray(scene, view.eye, view.direction(), view.near, active);
    }

    fn aim_ray(
        &mut self,
        scene: &crate::scene::Scene,
        eye: glam::Vec3,
        direction: glam::Vec3,
        near: f32,
        active: bool,
    ) {
        let aim = (active && !self.menu && self.settings.cursor).then(|| {
            (self.settings.cursor_labels != 0)
                .then(|| scene.pick_ray(eye, direction, near, self.settings.cursor_labels == 2))
                .flatten()
        });
        if self.aim != aim {
            self.aim = aim;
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
        self.context(layout, mode, profile, resting);
        let view = (layout.screen, layout.safe_min, layout.safe_max, layout.dp);
        if self.screen != Some(view) {
            self.screen = Some(view);
            self.dirty = true;
        }
        if let Some(data) = self.worker.as_ref().and_then(Worker::read) {
            if self.reading != data {
                self.reading = data;
                self.nav.thermal_status = data.thermal.or(self.nav.thermal_status);
                self.dirty = true;
            }
        }
        if !self.active
            && !self.menu
            && self.aim.is_none()
            && self.remaining.is_none()
            && self.pt_status.is_none()
            && self.pt_feedback.is_none()
        {
            return &[];
        }
        if self.menu && self.nav.advance(Instant::now()) {
            self.dirty = true;
        }
        if let Some(editor) = &self.editor {
            if self.dirty {
                editor.draw(&mut self.font, layout);
                self.dirty = false;
            }
            return &self.font.vertices;
        }
        if self
            .pt_feedback
            .as_ref()
            .is_some_and(|(deadline, _)| Instant::now() >= *deadline)
        {
            self.pt_feedback = None;
            self.dirty = true;
        }
        if self.comparison.open {
            if self.dirty {
                self.comparison.render(&mut self.font, layout);
                self.dirty = false;
            }
            return &self.font.vertices;
        }
        if self.dirty {
            if self.menu {
                let state = self.state();
                self.nav.render(&mut self.font, layout, state);
            } else {
                format_reading(&mut self.text, self.settings, &self.rate, self.reading);
                if let Some(Some(label)) = self.aim {
                    let _ = write!(self.text, "\n{label}");
                }
                let compact_pt = self
                    .pt_status
                    .filter(|s| self.settings.pt_stats || s.slow());
                if let Some(status) = compact_pt {
                    let _ = writeln!(self.text, "\nPT · {}", status.label());
                    if let Some(elapsed) = status.elapsed {
                        let time = elapsed.as_secs_f64();
                        if let Some(interval) = status.refresh {
                            let _ = writeln!(
                                self.text,
                                "Кадр {:.2} с · PT {:.1} Гц",
                                time,
                                1. / interval.as_secs_f64().max(0.000001)
                            );
                        } else {
                            let _ = writeln!(self.text, "Кадр {:.2} с", time);
                        }
                    }
                    if status.slow() {
                        self.text.push_str("Медленное обновление PT\n");
                    } else if status.frozen {
                        self.text.push_str("Симуляция заморожена\n");
                    }
                }
                if self.active
                    || self.aim.is_some_and(|label| label.is_some())
                    || compact_pt.is_some()
                {
                    self.font.render(layout, self.settings, self.text.trim());
                } else {
                    self.font.vertices.clear();
                }
                if let Some(status) = self.pt_status.filter(|status| status.busy) {
                    let (a, b) = self.pt_box(layout);
                    let text = format!("{} · {}% · Отмена", status.phase.label(), status.progress);
                    let sp = (14. * layout.dp).min(
                        (b.x - a.x - 12. * layout.dp) / (0.6 * text.chars().count().max(1) as f32),
                    );
                    self.font
                        .rect(layout, a, b, font::PANEL, 5. * layout.dp, 0.88);
                    self.font.text(
                        layout,
                        vec2(a.x + 6. * layout.dp, (a.y + b.y) * 0.5),
                        sp,
                        &text,
                        font::INK,
                        false,
                        1.,
                    );
                    let fraction = status.progress as f32 * 0.01;
                    self.font.rect(
                        layout,
                        vec2(a.x, b.y - 2. * layout.dp),
                        vec2(a.x + (b.x - a.x) * fraction.clamp(0., 1.), b.y),
                        glam::vec3(1., 0.70, 0.24),
                        0.,
                        1.,
                    );
                }
                if let Some((_, notice)) = &self.pt_feedback {
                    let (mut a, mut b) = self.pt_box(layout);
                    let shift = vec2(0., 52. * layout.dp);
                    a += shift;
                    b += shift;
                    let sp = (14. * layout.dp).min(
                        (b.x - a.x - 12. * layout.dp)
                            / (0.6 * notice.chars().count().max(1) as f32),
                    );
                    self.font
                        .rect(layout, a, b, font::PANEL, 5. * layout.dp, 0.90);
                    self.font.text(
                        layout,
                        vec2(a.x + 6. * layout.dp, (a.y + b.y) * 0.5),
                        sp,
                        notice,
                        font::INK,
                        false,
                        1.,
                    );
                }
                let countdown = self
                    .remaining
                    .map(|s| format!("Тест {:02}:{:02} · Отмена справа", s / 60, s % 60));
                if let Some(label) = countdown.as_deref() {
                    let center = vec2(
                        layout.screen.x * 0.5,
                        layout.safe_min.y + layout.unit * 0.07,
                    );
                    let half = vec2(0.28, 0.05) * layout.unit;
                    self.font
                        .button(layout, center - half, center + half, label, font::PANEL);
                }
                if self.aim.is_some() {
                    self.font.cursor(
                        layout,
                        [3., 4., 6.][self.settings.cursor_size],
                        None,
                        self.settings.scale,
                    );
                }
            }
            self.dirty = false;
        }
        &self.font.vertices
    }

    pub fn cursor_status(&self) -> String {
        [
            (Choice::Cursor, usize::from(self.settings.cursor)),
            (Choice::CursorSize, self.settings.cursor_size),
            (Choice::CursorLabels, self.settings.cursor_labels),
        ]
        .map(|(choice, value)| format!("{}={value}", choice.stable_id().unwrap()))
        .join(" ")
    }

    pub fn status(&self) -> &'static str {
        if self.settings.enabled { "ON" } else { "OFF" }
    }

    pub fn reading(&self) -> Reading {
        self.reading
    }

    pub fn hud_layout(&self) -> crate::input::HudPreset {
        self.settings.hud_layout
    }

    fn pt_box(&self, layout: Layout) -> (Vec2, Vec2) {
        let w = (layout.safe_max.x - layout.safe_min.x) * 0.60;
        let x = (layout.safe_min.x + layout.safe_max.x) * 0.5;
        (
            vec2(x - w * 0.5, layout.safe_min.y),
            vec2(x + w * 0.5, layout.safe_min.y + 48. * layout.dp),
        )
    }

    pub fn pt_cancel_hit(&self, layout: Layout, pos: Vec2) -> bool {
        if self.menu
            || !self.pt_status.is_some_and(|status| status.busy)
            || !self.path_tracing().enabled
        {
            return false;
        }
        let (a, b) = self.pt_box(layout);
        pos.cmpge(a).all() && pos.cmple(b).all()
    }

    pub fn look(&self) -> Look {
        Look::new(self.settings, self.sun, self.nav.ray_preview)
    }

    pub fn presentation(&mut self, renderer: &Renderer) -> Option<(presenter::Display, Look)> {
        if !self.menu {
            return None;
        }
        let current = self.look();
        let comparison = &mut self.comparison;
        if comparison.failed.is_some() {
            return None;
        }
        let missing = |shot: comparison::Shot| !renderer.has_snapshot(shot.slot, shot.stamp);
        if comparison.open {
            let pair = comparison.pair()?;
            if !comparison.different() {
                let shot = pair[0];
                comparison.ready = false;
                comparison.update(
                    [renderer.capture_info(shot.slot), Default::default()],
                    renderer.path_status(),
                );
                self.dirty = true;
                return Some((comparison.display(shot, missing(shot), 0, 0), shot.look));
            }
            comparison.ready = !pair.into_iter().any(missing);
            let shot = pair
                .into_iter()
                .find(|shot| missing(*shot))
                .unwrap_or(pair[1]);
            comparison.update(
                pair.map(|s| {
                    let info = renderer.capture_info(s.slot);
                    if info.stamp == s.stamp {
                        info
                    } else {
                        Default::default()
                    }
                }),
                renderer.path_status(),
            );
            self.dirty = true;
            return Some((comparison.display(shot, !comparison.ready, 0, 0), shot.look));
        }
        let baseline = comparison
            .baseline()
            .filter(|shot| self.nav.in_graphics() && missing(*shot));
        let shot = baseline.unwrap_or_else(|| comparison.pause_shot(current));
        let blur = if self.nav.material_wall || self.editor.is_some() {
            0
        } else {
            self.settings.ui.blur
        };
        let grain = if self.nav.material_wall || self.editor.is_some() {
            0
        } else {
            self.settings.ui.grain
        };
        let mut display = comparison.display(shot, missing(shot), blur, grain);
        if shot.slot == presenter::BEFORE {
            display.first = presenter::BEFORE;
            display.second = presenter::BEFORE;
            display.blur = 0;
        }
        Some((display, shot.look))
    }

    pub fn shadows(&self) -> Shadows {
        self.effective_shadows(self.settings.shadows)
    }

    pub fn rt_enabled(&self) -> bool {
        self.mode == Mode::K3 && self.settings.method() == RenderMethod::Hybrid
    }

    pub fn effective_shadows(&self, choice: Shadows) -> Shadows {
        if choice.ray() && !self.rt_enabled() {
            self.settings.raster_shadows
        } else {
            choice
        }
    }

    pub fn raster_shadows(&self) -> Shadows {
        self.settings.raster_shadows
    }

    pub fn options(&self) -> crate::adaptive::Options {
        self.settings.options
    }

    pub fn materials(&self) -> (bool, bool) {
        (self.settings.pbr, self.settings.normals)
    }

    pub fn particles(&self) -> crate::particles::Options {
        self.settings.particles
    }
    pub fn atmosphere(&self) -> crate::atmosphere::Atmosphere {
        self.settings.atmosphere
    }

    pub fn movement(&self) -> crate::movement::Options {
        self.settings.movement
    }

    pub fn indirect(&self) -> [u8; 2] {
        self.look().indirect()
    }

    pub fn path_tracing(&self) -> crate::pipeline::pt::Options {
        self.settings.pt
    }

    pub fn select_method(&mut self, method: RenderMethod) {
        let old = self.settings.method();
        if self.mode != Mode::K3 || method == old {
            return;
        }
        self.nav.ray_preview = false;
        self.nav.go(Page::Graphics);
        self.nav.active_method = None;
        self.nav.render_notice.clear();
        if method == RenderMethod::Path {
            self.path_candidate = Some((old, self.settings.pt));
            self.nav.active_method = Some(old);
            self.nav.render_notice = "Подготовка Path Tracing".into();
        } else {
            self.path_candidate = None;
        }
        self.settings.use_method(method);
        self.dirty = true;
        self.save();
    }

    fn stage_path_allocation(&mut self) {
        let method = self.settings.method();
        if method == RenderMethod::Path {
            self.path_candidate
                .get_or_insert((method, self.settings.pt));
            self.nav.render_notice = "Подготовка сетки Path Tracing".into();
        }
    }

    pub fn path_candidate_result(&mut self, status: Result<(), &str>) {
        if let Some((method, previous)) = self.path_candidate.take() {
            if let Err(message) = status {
                self.settings.use_method(method);
                self.settings.pt = previous;
                self.path_restore_notice(message);
            } else {
                self.nav.render_notice.clear();
            }
            self.nav.active_method = None;
            self.dirty = true;
            self.save();
        } else if let Err(message) = status
            && !self.nav.legacy()
            && self.settings.method() == RenderMethod::Path
        {
            self.stop_path();
            self.path_restore_notice(message);
        }
    }

    fn path_restore_notice(&mut self, message: &str) {
        self.nav.render_notice = format!("{message} · рабочий режим восстановлен");
        self.pt_feedback = Some((
            Instant::now() + Duration::from_secs(8),
            self.nav.render_notice.clone(),
        ));
        self.dirty = true;
    }

    pub fn stop_path(&mut self) {
        if self.nav.legacy() {
            self.settings.pt.enabled = false;
            self.settings.pt.frozen = false;
        } else {
            let fallback = if self.settings.path_return_hybrid {
                RenderMethod::Hybrid
            } else {
                RenderMethod::Rasterization
            };
            self.path_candidate = None;
            self.settings.use_method(fallback);
            self.nav.active_method = None;
            self.nav.render_notice.clear();
            self.save();
        }
        self.pt_status = None;
        self.dirty = true;
    }

    pub fn path_surface(&mut self, width: u32, height: u32) {
        let surface = Some([width, height]);
        if self.pt_surface != surface {
            self.pt_surface = surface;
            self.dirty = true;
        }
    }

    pub fn path_status(&mut self, status: Option<crate::pipeline::pt::Status>) {
        if self.pt_status != status {
            self.pt_status = status;
            self.dirty = true;
        }
        if self.menu && self.nav.page() == Page::PtAdvanced {
            self.nav.path_details = status.map_or_else(String::new, |s| {
                let preview = s
                    .preview_requested
                    .map_or_else(|| "Выкл.".into(), |e| format!("{}×{}", e.width, e.height));
                format!(
                    "{}\nОсновная {}×{} · расчёт {}×{}\nПредпросмотр {}\nБуфер {}×{} / {:.1} МиБ",
                    s.label(),
                    s.requested.width,
                    s.requested.height,
                    s.working.width,
                    s.working.height,
                    preview,
                    s.capacity.width,
                    s.capacity.height,
                    s.bytes as f64 / 1048576.
                )
            });
        }
    }

    pub fn ray_effects(&self) -> crate::pipeline::rt::Options {
        if self.mode == Mode::K3 {
            self.look().rays()
        } else {
            Default::default()
        }
    }

    pub fn reflection(&self) -> u8 {
        self.look().reflection()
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
        Settings {
            mask: 0x1ff,
            ..Default::default()
        },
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
        Settings {
            mask: 0x1ff,
            ..Default::default()
        },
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
    m.enable_runner();
    let l = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO).density(2.25);
    let before = m.settings;
    m.open();
    for a in [
        Action::Open(Page::Graphics),
        Action::Open(Page::Sky),
        Action::Apply(Choice::Atmosphere),
        Action::Apply(Choice::Wind),
        Action::Step(Choice::Haze, 1),
        Action::Step(Choice::Clouds, 1),
        Action::Step(Choice::Ambient, 1),
        Action::Open(Page::Confirm(Choice::ResetSky)),
        Action::Apply(Choice::ResetSky),
    ] {
        let p = m.center(l, a);
        m.touch(l, Touch::Down, 1, p);
        m.touch(l, Touch::Up, 1, p);
        if a == Action::Step(Choice::Ambient, 1) {
            assert!(!m.atmosphere().enabled && !m.atmosphere().moving);
            assert_eq!(m.atmosphere().coverage, 3);
            assert_eq!(m.atmosphere().haze, 3);
            assert_eq!(m.atmosphere().ambient, 3);
        }
    }
    assert_eq!(m.settings, before);
}

#[cfg(test)]
impl Monitor {
    pub(crate) fn path(&mut self, key: Choice) -> Vec<Action> {
        self.nav.enable_runner();
        use Action::{Apply, Open, Select, Step};
        use Choice::*;
        let (page, section) = match key {
            Close => return vec![Action::Close],
            Camera(_) => (Page::Game, Some(Page::Camera)),
            Gait | FootPlacement | BodyMotion | BodyPower => (Page::Game, Some(Page::Movement)),
            Cursor | CursorSize | CursorLabels => (Page::Interface, Some(Page::Aim)),
            View | Brake | Inspect | Steel | Workshop => (Page::Game, None),
            Setting(_) | Scale | Inertia | Reset | ResetUi => (Page::Interface, None),
            Diagnostics | Last | Short | Long | Journal => (Page::Diagnostics, None),
            RayEnable | RayQuality => (Page::Ray, None),
            RayShadow => (Page::Ray, Some(Page::RayShadows)),
            RayReflection => (Page::Ray, Some(Page::RayReflections)),
            RayAo => (Page::Ray, Some(Page::RayContact)),
            RayGi => (Page::Ray, Some(Page::RayLight)),
            PtOn | PtExit | PtDenoise | PtAccumulate | PtFreeze | PtReset | PtPixels
            | PtResolution | PtSamples | PtBounces | PtLimit => {
                (Page::Ray, Some(Page::RenderMethod))
            }
            Min | Max | Pcss | Temporal | RayPreview => (Page::Ray, Some(Page::RayAdvanced)),
            Shadows | Azimuth | Radius | Elevation => (Page::Graphics, Some(Page::Shadows)),
            Materials | Normals | Effect(_) | Local | Intensity | ResetLocal => {
                (Page::Graphics, Some(Page::Materials))
            }
            Bounce | BouncePower | Contact | ContactPower | ResetLight => {
                (Page::Graphics, Some(Page::Lighting))
            }
            Atmosphere | Wind | Clouds | Haze | Ambient | ResetSky => {
                (Page::Graphics, Some(Page::Sky))
            }
            Smoke | Dust | SmokePower | DustPower | ParticleQuality => {
                (Page::Graphics, Some(Page::Particles))
            }
            Options | Target | Priority | Load | Thermal | Poco | Sensitivity => {
                (Page::Graphics, Some(Page::Quality))
            }
            Back => return vec![Action::Back],
            _ => (Page::Tests, None),
        };
        let mut path = self.nav.test_root_prefix();
        path.push(Open(page));
        if let Some(sub) = section {
            path.push(Open(sub));
        }
        match key {
            Setting(1..=9) => path.push(Open(Page::Metrics)),
            Load | Thermal | Sensitivity => path.push(Open(Page::Advanced)),
            _ => {}
        }
        if matches!(key, Setting(_)) {
            path.insert(1, Open(Page::Hud));
        }
        match key {
            Options => {}

            Reset | ResetSky | ResetUi | ResetLocal | ResetLight | Poco => {
                path.push(Open(Page::Confirm(key)));
                path.push(Apply(key));
            }
            Target | Priority | Sensitivity | Shadows | Azimuth | Radius | Scale
            | Setting(10..=13) | CursorSize | CursorLabels | RayQuality | RayShadow
            | ParticleQuality | PtResolution | PtSamples | PtBounces | PtLimit | BodyPower => {
                let state = self.state();
                let index = (state.selected(key) + 1) % state.options(key).len();
                path.push(Open(Page::Pick(key)));
                path.push(Select(key, index));
                if (key == RayShadow && index > 0 && self.rt_enabled())
                    || (key == PtResolution && index >= 3)
                {
                    path.push(Apply(key));
                }
            }
            Min | Max | Clouds | Haze | Ambient | Intensity | BouncePower | ContactPower
            | SmokePower | DustPower => path.push(Step(key, if key == Max { -1 } else { 1 })),
            WallReplay | GaitReplay | GiReplay => path.push(Apply(key)),
            _ if TESTS.contains(&key) => {
                path.push(Open(Page::TestGroup(Navigation::long_test(key))));
                path.push(Open(Page::Test(key)));
                path.push(Apply(key));
            }
            _ => {
                path.push(Apply(key));
                if self.ray_warning(key) {
                    path.push(Apply(key));
                }
            }
        }
        path
    }
    pub(crate) fn center(&mut self, l: Layout, a: Action) -> Vec2 {
        self.vertices(l, self.mode, self.profile, self.resting);
        if let Some(p) = self.nav.center(a) {
            return p;
        }
        self.nav.reveal(a, self.state());
        self.dirty = true;
        self.vertices(l, self.mode, self.profile, self.resting);
        self.nav
            .center(a)
            .unwrap_or_else(|| panic!("missing {a:?} at {:?}", self.nav.page()))
    }
}

#[test]
fn lighting_menu_steps_and_reset_at_both_scales() {
    use Action::{Apply, Open, Step};
    use Choice::*;
    for scale in [0, 2] {
        let mut m = Monitor::new(None);
        m.enable_runner();
        m.settings.scale = scale;
        m.settings.local = true;
        m.settings.intensity = 2;
        m.settings.atmosphere.haze = 3;
        let before = m.settings;
        let l = Layout::new(vec2(2400., 1080.), vec2(80., 16.), vec2(48., 24.)).density(2.);
        m.open();
        let press = |m: &mut Monitor, a| {
            let p = m.center(l, a);
            m.touch(l, Touch::Down, 1, p);
            m.touch(l, Touch::Up, 1, p)
        };
        press(&mut m, Open(Page::Graphics));
        press(&mut m, Open(Page::Lighting));
        for (a, expected) in [
            (Apply(Bounce), [4, 0]),
            (Step(BouncePower, -1), [3, 0]),
            (Apply(Contact), [3, 4]),
            (Step(ContactPower, -1), [3, 3]),
            (Apply(Bounce), [0, 3]),
            (Apply(Bounce), [3, 3]),
            (Apply(Contact), [3, 0]),
            (Open(Page::Confirm(ResetLight)), [3, 0]),
            (Apply(ResetLight), [0, 0]),
        ] {
            press(&mut m, a);
            assert_eq!(m.indirect(), expected);
        }
        assert_eq!(m.settings, before);
    }
}

#[test]
fn movement_menu_keeps_independent_settings() {
    for scale in [0, 2] {
        let mut m = Monitor::new(None);
        m.enable_runner();
        m.settings.scale = scale;
        let l = Layout::new(vec2(2400., 1080.), vec2(80., 16.), vec2(48., 24.)).density(2.);
        m.open();
        for action in [
            Action::Open(Page::Game),
            Action::Open(Page::Movement),
            Action::Apply(Choice::Gait),
            Action::Apply(Choice::FootPlacement),
        ] {
            let at = m.center(l, action);
            m.touch(l, Touch::Down, 1, at);
            m.touch(l, Touch::Up, 1, at);
            if action == Action::Apply(Choice::Gait) {
                assert_ne!(m.movement().gait, m.movement().feet);
            }
        }
        let current = m.movement();
        assert_eq!(current.gait, current.feet);
        assert_ne!(current, Settings::default().movement);
        assert_eq!(m.settings.scale, scale);
    }
}

#[test]
fn cursor_uses_view_center_and_hides_in_menu() {
    let level = crate::level::Level::with_workshop();
    let scene = crate::scene::Scene::yard(&level);
    let l = Layout::new(vec2(2400., 1080.), vec2(148., 72.), vec2(2340., 1050.)).density(2.);
    let p = crate::sim::Player::new(&level, 20. / 9.).pose;
    let mvp = p.projection(20. / 9.);
    for scale in [0, 2] {
        let mut m = Monitor::new(None);
        m.enable_runner();
        m.settings.scale = scale;
        m.settings.cursor_labels = 0;
        m.aim(&scene, p, mvp, true);
        let v = m.vertices(l, Mode::K3, Profile::B, true);
        assert_eq!(v.len(), 12);
        let a = Vec2::from_slice(&v[0].position);
        let b = Vec2::from_slice(&v[2].position);
        assert!((a + b).length() < 1e-6);
        for rotation in [
            glam::Mat2::IDENTITY,
            glam::Mat2::from_angle(std::f32::consts::FRAC_PI_2),
        ] {
            let at = (rotation * ((a + b) * 0.5) + Vec2::ONE) * l.screen * 0.5;
            assert!(at.distance(l.screen * 0.5) < 0.001);
        }
        assert_ne!(l.screen * 0.5, (l.safe_min + l.safe_max) * 0.5);
        assert!((b - a).cmpgt(Vec2::ZERO).all());
        m.settings.cursor_labels = 1;
        let mut sample = p;
        sample.camera = glam::vec3(7.54, 0.74, -27.5);
        sample.yaw = std::f32::consts::PI;
        sample.pitch = 0.;
        m.aim(&scene, sample, sample.projection(20. / 9.), true);
        assert_eq!(m.aim, Some(Some("Сталь · сатинированная")));
        sample.yaw = 0.;
        m.aim(&scene, sample, sample.projection(20. / 9.), true);
        assert_eq!(m.aim, Some(None));
        m.aim(&scene, p, mvp, false);
        assert!(m.vertices(l, Mode::K3, Profile::B, true).is_empty());
        m.open();
        m.aim(&scene, p, mvp, true);
        assert!(m.aim.is_none());
        for c in [Choice::Cursor, Choice::CursorSize, Choice::CursorLabels] {
            assert!(c.stable_id().unwrap().starts_with("interface.cursor."));
        }
    }
}

#[test]
fn ray_controls_keep_previous_choice_when_preview_ends() {
    let mut m = Monitor::new(None);
    m.enable_runner();
    let l = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO).density(2.25);
    let press = |m: &mut Monitor, a| {
        let p = m.center(l, a);
        m.touch(l, Touch::Down, 1, p);
        m.touch(l, Touch::Up, 1, p);
    };
    m.open();
    press(&mut m, Action::Open(Page::Graphics));
    press(&mut m, Action::Open(Page::Lighting));
    press(&mut m, Action::Apply(Choice::Contact));
    assert_eq!(m.indirect()[1], 4);
    press(&mut m, Action::Open(Page::Ray));
    press(&mut m, Action::Apply(Choice::RayEnable));
    press(&mut m, Action::Open(Page::RayContact));
    press(&mut m, Action::Apply(Choice::RayAo));
    assert_eq!(m.ray_effects().power, [0; 3]);
    press(&mut m, Action::Apply(Choice::RayAo));
    assert_eq!(m.ray_effects().power, [4, 0, 0]);
    assert_eq!(m.indirect()[1], 0);
    press(&mut m, Action::Back);
    press(&mut m, Action::Open(Page::RayAdvanced));
    press(&mut m, Action::Apply(Choice::RayPreview));
    press(&mut m, Action::Apply(Choice::RayPreview));
    assert_eq!(m.ray_effects().power, [4; 3]);
    press(&mut m, Action::Apply(Choice::RayPreview));
    assert_eq!(m.ray_effects().power, [4, 0, 0]);
    press(&mut m, Action::Back);
    press(&mut m, Action::Open(Page::Graphics));
    press(&mut m, Action::Open(Page::Lighting));
    press(&mut m, Action::Apply(Choice::Contact));
    assert_eq!(m.ray_effects().power, [0; 3]);
}

#[test]
fn ray_shadow_warning_must_be_confirmed() {
    let mut menu = Monitor::new(None);
    menu.enable_runner();
    let layout = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO).density(2.25);
    let tap = |menu: &mut Monitor, a| {
        let p = menu.center(layout, a);
        menu.touch(layout, Touch::Down, 1, p);
        menu.touch(layout, Touch::Up, 1, p)
    };
    menu.open();
    tap(&mut menu, Action::Open(Page::Ray));
    tap(&mut menu, Action::Apply(Choice::RayEnable));
    tap(&mut menu, Action::Open(Page::RayShadows));
    tap(&mut menu, Action::Open(Page::Pick(Choice::RayShadow)));
    let before = menu.shadows();
    tap(&mut menu, Action::Select(Choice::RayShadow, 1));
    assert_eq!(menu.shadows(), before);
    tap(&mut menu, Action::Back);
    assert_eq!(menu.shadows(), before);
    tap(&mut menu, Action::Select(Choice::RayShadow, 1));
    assert_eq!(
        tap(&mut menu, Action::Apply(Choice::RayShadow)),
        Some(Choice::RayShadow)
    );
    assert_eq!(menu.shadows(), Shadows::Ray);
}

#[test]
fn native_path_resolution_requires_confirmation_and_keeps_path_options() {
    let l = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO).density(2.25);
    let mut m = Monitor::new(None);
    m.enable_runner();
    m.path_surface(2400, 1080);
    m.open();
    let press = |m: &mut Monitor, a| {
        let p = m.center(l, a);
        m.touch(l, Touch::Down, 1, p);
        m.touch(l, Touch::Up, 1, p);
    };
    press(&mut m, Action::Open(Page::Ray));
    press(&mut m, Action::Open(Page::RenderMethod));
    press(&mut m, Action::Open(Page::Pick(Choice::PtResolution)));
    assert_eq!(m.state().options(Choice::PtResolution)[9], "1× · 2400×1080");
    m.settings.pt.denoise = true;
    m.settings.pt.accumulate = true;
    let original = m.settings.pt;
    press(&mut m, Action::Select(Choice::PtResolution, 9));
    assert_eq!(m.settings.pt, original);
    press(&mut m, Action::Back);
    assert_eq!(m.settings.pt, original);
    press(&mut m, Action::Select(Choice::PtResolution, 9));
    press(&mut m, Action::Apply(Choice::PtResolution));
    assert_eq!(
        m.settings.pt,
        crate::pipeline::pt::Options {
            resolution: 9,
            ..original
        }
    );
    m.path_surface(2411, 1081);
    assert_eq!(m.state().options(Choice::PtResolution)[9], "1× · 2411×1081");
}

#[test]
fn variant_method_transitions_visibility_and_failed_allocation() {
    let path = std::env::temp_dir().join(format!("zr-method-{}.prefs", std::process::id()));
    let mut m = Monitor::new(Some(path.clone()));
    let l = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
    let touch = |m: &mut Monitor, action| {
        let p = m.center(l, action);
        m.touch(l, Touch::Down, 1, p);
        m.touch(l, Touch::Up, 1, p)
    };
    m.open();
    touch(&mut m, Action::Open(Page::Graphics));
    let render = Choice::RenderChoice;
    for (from, to) in [(0, 1), (1, 2), (2, 0), (0, 2), (2, 1), (1, 0)] {
        assert_eq!(m.settings.method() as usize, from);
        touch(&mut m, Action::Select(render, to));
        if to == 2 {
            assert_eq!(Settings::load(&path).method() as usize, from);
            m.path_candidate_result(Ok(()));
        }
        assert_eq!(Settings::load(&path).method() as usize, to);
        assert_eq!(m.rt_enabled(), to == 1);
        assert_eq!(m.path_tracing().enabled, to == 2);
        m.vertices(l, Mode::K3, Profile::B, true);
        let state = m.state();
        assert_eq!(m.nav.reveal(Action::Open(Page::Ray), state), to == 1);
        assert_eq!(
            m.nav.reveal(Action::Open(Page::RenderMethod), state),
            to == 2
        );
    }
    touch(&mut m, Action::Select(render, 2));
    m.path_candidate_result(Err("Недостаточно памяти"));
    assert!(!m.path_tracing().enabled);
    assert_eq!(m.settings.method(), RenderMethod::Rasterization);
    assert_eq!(Settings::load(&path).method(), RenderMethod::Rasterization);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn completed_preview_hides_cancel_and_failed_grid_restores_preferences() {
    use crate::pipeline::pt::{Phase, Status};
    let mut monitor = Monitor::new(None);
    monitor.select_method(RenderMethod::Path);
    monitor.path_candidate_result(Ok(()));
    monitor.settings.pt.resolution = 6;
    let l = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
    let (a, b) = monitor.pt_box(l);
    let tap = (a + b) * 0.5;
    let status = Status {
        phase: Phase::Preview,
        busy: false,
        progress: 100,
        requested: ash::vk::Extent2D {
            width: 1200,
            height: 540,
        },
        preview_requested: Some(ash::vk::Extent2D {
            width: 150,
            height: 68,
        }),
        working: ash::vk::Extent2D {
            width: 150,
            height: 68,
        },
        capacity: ash::vk::Extent2D {
            width: 1200,
            height: 540,
        },
        displayed: Some((
            ash::vk::Extent2D {
                width: 150,
                height: 68,
            },
            1,
        )),
        displayed_preview: true,
        elapsed: Some(Duration::from_millis(32)),
        refresh: None,
        frozen: false,
        bytes: 42_000_000,
    };
    monitor.path_status(Some(status));
    assert!(!monitor.pt_cancel_hit(l, tap));
    monitor.path_status(Some(Status {
        phase: Phase::Tracing,
        busy: true,
        progress: 30,
        ..status
    }));
    assert!(monitor.pt_cancel_hit(l, tap));
    let before = monitor.settings.pt;
    monitor.stage_path_allocation();
    monitor.settings.pt.preview.resolution = 9;
    monitor.path_candidate_result(Err("Недостаточно памяти"));
    assert_eq!(monitor.settings.pt, before);
    assert_eq!(monitor.settings.method(), RenderMethod::Path);
    assert!(monitor.pt_feedback.is_some());
}

#[test]
fn variant_pt_preview_controls_change_only_the_preview() {
    let l = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO).density(2.75);
    let mut m = Monitor::new(None);
    m.path_surface(2400, 1080);
    m.open();
    let tap = |m: &mut Monitor, action| {
        let p = m.center(l, action);
        m.touch(l, Touch::Down, 1, p);
        m.touch(l, Touch::Up, 1, p)
    };
    tap(&mut m, Action::Open(Page::Graphics));
    tap(&mut m, Action::Select(Choice::RenderChoice, 2));
    m.path_candidate_result(Ok(()));
    tap(&mut m, Action::Open(Page::RenderMethod));
    tap(&mut m, Action::Open(Page::Pick(Choice::PtResolution)));
    tap(&mut m, Action::Select(Choice::PtResolution, 9));
    m.path_candidate_result(Ok(()));
    tap(&mut m, Action::Open(Page::PtAdvanced));
    tap(&mut m, Action::Open(Page::PtPreview));
    tap(
        &mut m,
        Action::Open(Page::Pick(Choice::PtPreviewResolution)),
    );
    tap(&mut m, Action::Select(Choice::PtPreviewResolution, 4));
    m.path_candidate_result(Ok(()));
    tap(&mut m, Action::Select(Choice::PtPreviewSamples, 2));
    tap(&mut m, Action::Apply(Choice::PtPreviewAuto));
    tap(&mut m, Action::Open(Page::Pick(Choice::PtPreviewDelay)));
    tap(&mut m, Action::Select(Choice::PtPreviewDelay, 4));
    tap(&mut m, Action::Apply(Choice::PtPreviewOn));
    m.path_candidate_result(Ok(()));
    let path = m.path_tracing();
    assert_eq!(path.resolution, 9);
    assert_eq!(path.samples, 0);
    assert_eq!(path.preview.resolution, 4);
    assert_eq!(path.preview.samples, 2);
    assert_eq!(path.preview.settle, 4);
    assert!(!path.preview.enabled && !path.preview.auto);
}
