use super::{
    RenderMethod,
    font::{BG, Font, INK, MUTED},
    settings::Settings,
};
use crate::{
    input::{Layout, Touch},
    sun::{Shadows, Sun},
    vulkan::{
        CaptureInfo,
        presenter::{AFTER, BEFORE, Display, PAUSE},
    },
};
use glam::{Vec2, vec2, vec3};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    pub settings: Settings,
    pub sun: Sun,
    pub preview: bool,
}

impl Look {
    pub fn new(s: Settings, sun: Sun, preview: bool) -> Self {
        Self {
            settings: Settings {
                path_return_hybrid: false,
                particles: s.particles,
                local: s.local,
                bounce: s.bounce,
                contact: s.contact,
                ray_enabled: s.ray_enabled,
                raster_shadows: s.raster_shadows,
                ray_methods: s.ray_methods,
                ray_quality: s.ray_quality,
                pt: s.pt,
                intensity: s.intensity,
                shadows: s.shadows,
                options: s.options,
                pbr: s.pbr,
                normals: s.normals,
                effects: s.effects,
                atmosphere: s.atmosphere,
                ..Settings::default()
            },
            sun,
            preview,
        }
    }

    pub fn method(self) -> RenderMethod {
        self.settings.method()
    }

    pub fn with_method(mut self, method: RenderMethod) -> Self {
        self.settings.use_method(method);
        self
    }

    pub fn shadows(self, choice: Shadows) -> Shadows {
        if choice.ray() && self.method() != RenderMethod::Hybrid {
            self.settings.raster_shadows
        } else {
            choice
        }
    }

    pub fn rays(self) -> crate::pipeline::rt::Options {
        let s = self.settings;
        if self.method() != RenderMethod::Hybrid || !s.pbr {
            return Default::default();
        }
        let mut power = [
            s.contact.strength(),
            if s.local { s.intensity } else { 0 },
            s.bounce.strength(),
        ];
        for (i, p) in power.iter_mut().enumerate() {
            if self.preview {
                *p = 4;
            } else if !s.ray_methods[i] {
                *p = 0;
            }
        }
        if s.effects & 8 == 0 {
            power[1] = 0;
        }
        if !s.atmosphere.enabled {
            power[2] = 0;
        }
        crate::pipeline::rt::Options {
            power,
            quality: s.ray_quality as u8,
        }
    }

    pub fn reflection(self) -> u8 {
        if self.settings.local
            && (self.method() != RenderMethod::Hybrid
                || (!self.settings.ray_methods[1] && !self.preview))
        {
            self.settings.intensity
        } else {
            0
        }
    }

    pub fn indirect(self) -> [u8; 2] {
        let s = self.settings;
        let hybrid = self.method() == RenderMethod::Hybrid;
        [
            if hybrid && (s.ray_methods[2] || self.preview) {
                0
            } else {
                s.bounce.strength()
            },
            if hybrid && (s.ray_methods[0] || self.preview) {
                0
            } else {
                s.contact.strength()
            },
        ]
    }
}

#[derive(Clone, Copy)]
pub struct Shot {
    pub slot: usize,
    pub stamp: u64,
    pub look: Look,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Control {
    Hold,
    Split,
    Perf,
    Anchor,
    Retry,
    Mode,
    Scene,
    Back,
    Divider,
}

pub struct Comparison {
    pub open: bool,
    base: Option<Shot>,
    after: Option<Shot>,
    pause: Option<Shot>,
    reference: Option<RenderMethod>,
    serial: u64,
    split: bool,
    pub demo: bool,
    divider: f32,
    perf: bool,
    press: Option<(i32, Control)>,
    held: bool,
    clock: Option<Instant>,
    pub ready: bool,
    pub failed: Option<String>,
    progress: String,
    stats: [CaptureInfo; 2],
}

impl Default for Comparison {
    fn default() -> Self {
        Self {
            open: false,
            base: None,
            after: None,
            pause: None,
            reference: None,
            serial: 0,
            split: false,
            demo: false,
            divider: 0.5,
            perf: true,
            press: None,
            held: false,
            clock: None,
            ready: false,
            failed: None,
            progress: String::new(),
            stats: [CaptureInfo::default(); 2],
        }
    }
}

impl Comparison {
    fn shot(&mut self, slot: usize, look: Look) -> Shot {
        self.serial = self.serial.wrapping_add(1).max(1);
        Shot {
            slot,
            stamp: self.serial,
            look,
        }
    }

    pub fn start_pause(&mut self) {
        self.pause = None;
        self.failed = None;
        self.base = None;
        self.reference = None;
        self.clock = Some(Instant::now());
    }

    pub fn pause_shot(&mut self, look: Look) -> Shot {
        if let Some(shot) = self.pause
            && shot.look == look
        {
            return shot;
        }
        let shot = self.shot(PAUSE, look);
        self.pause = Some(shot);
        shot
    }

    pub fn reset_pause_shot(&mut self) {
        self.pause = None;
    }

    pub fn anchor(&mut self, look: Look) {
        self.base = Some(self.shot(BEFORE, look));
        self.reference = None;
        self.stats = [CaptureInfo::default(); 2];
        self.ready = false;
    }

    pub fn begin(&mut self, look: Look) {
        if self.base.is_none() {
            self.anchor(look);
        }
        self.after = Some(self.shot(AFTER, look));
        self.failed = None;
        self.ready = false;
        self.open = true;
        self.cancel();
    }

    pub fn end(&mut self) {
        if self.demo {
            self.toggle_demo();
        }
        self.open = false;
        self.cancel();
    }

    pub fn cancel(&mut self) {
        self.press = None;
        self.held = false;
    }

    pub fn pair(&self) -> Option<[Shot; 2]> {
        self.base.zip(self.after).map(|(a, b)| [a, b])
    }

    pub fn different(&self) -> bool {
        self.pair().is_some_and(|[a, b]| a.look != b.look)
    }

    fn set_reference(&mut self, look: Look, method: RenderMethod) {
        self.reference = Some(method);
        self.base = Some(self.shot(BEFORE, look.with_method(method)));
        self.ready = false;
        self.failed = None;
    }

    pub fn baseline(&self) -> Option<Shot> {
        self.base
    }

    pub fn display(&self, shot: Shot, pending: bool, blur: u8, grain: u8) -> Display {
        let capture = pending.then_some((shot.slot, shot.stamp));
        let capture_spp = if shot.look.method() == RenderMethod::Path {
            shot.look.settings.pt.spp()
        } else {
            0
        };
        if !self.open {
            return Display {
                capture,
                capture_spp,
                first: PAUSE,
                second: PAUSE,
                divider: 1.,
                blur,
                grain,
                grain_frame: self
                    .clock
                    .map_or(0, |t| (t.elapsed().as_millis() / 42) as u32),
            };
        }
        if !self.ready {
            return Display {
                capture,
                capture_spp,
                first: shot.slot,
                second: shot.slot,
                divider: 1.,
                ..Default::default()
            };
        }
        let (first, second, divider) = if self.split {
            (BEFORE, AFTER, self.divider)
        } else if self.held {
            (BEFORE, BEFORE, 1.)
        } else {
            (AFTER, AFTER, 1.)
        };
        Display {
            first,
            second,
            divider,
            ..Default::default()
        }
    }

    pub fn update(&mut self, stats: [CaptureInfo; 2], progress: String) {
        self.stats = stats;
        self.progress = progress;
    }

    fn controls(l: Layout) -> [(Control, Vec2, Vec2); 8] {
        let dp = l.dp;
        let h = 48. * dp;
        let width = l.safe_max.x - l.safe_min.x;
        let columns = if width >= 432. * dp { 8 } else { 4 };
        let cell = width / columns as f32;
        [
            Control::Hold,
            Control::Split,
            Control::Scene,
            Control::Mode,
            Control::Perf,
            Control::Anchor,
            Control::Retry,
            Control::Back,
        ]
        .map(|key| {
            let i = match key {
                Control::Hold => 0,
                Control::Split => 1,
                Control::Scene => 2,
                Control::Mode => 3,
                Control::Perf => 4,
                Control::Anchor => 5,
                Control::Retry => 6,
                Control::Back => 7,
                Control::Divider => unreachable!(),
            };
            let x = l.safe_min.x + (i % columns) as f32 * cell;
            let y = l.safe_max.y - (8 / columns - i / columns) as f32 * h;
            (key, vec2(x, y), vec2(x + cell, y + h))
        })
    }

    pub(crate) fn toggle_demo(&mut self) {
        self.demo ^= true;
        self.ready = false;
        self.failed = None;
        self.pause = None;
        if let Some(base) = self.base {
            self.base = Some(self.shot(BEFORE, base.look));
        }
        if let Some(after) = self.after {
            self.after = Some(self.shot(AFTER, after.look));
        }
        self.stats = [CaptureInfo::default(); 2];
    }

    #[cfg(test)]
    pub(crate) fn control_center(l: Layout, control: Control) -> Vec2 {
        let (_, a, b) = Self::controls(l)
            .into_iter()
            .find(|&(key, _, _)| key == control)
            .unwrap();
        (a + b) * 0.5
    }

    pub fn touch(&mut self, l: Layout, event: Touch, id: i32, pos: Vec2, look: Look) {
        let control = || {
            Self::controls(l)
                .into_iter()
                .find(|&(key, a, b)| {
                    (key != Control::Hold || self.ready) && pos.cmpge(a).all() && pos.cmple(b).all()
                })
                .map(|(key, _, _)| key)
        };
        match event {
            Touch::Cancel => self.cancel(),
            Touch::Down if self.press.is_none() => {
                let key = control().unwrap_or(Control::Divider);
                self.press = Some((id, key));
                self.held = key == Control::Hold && !self.split;
                if key == Control::Divider && self.split {
                    self.divider = (pos.x / l.screen.x).clamp(0., 1.);
                }
            }
            Touch::Move if self.press == Some((id, Control::Divider)) && self.split => {
                self.divider = (pos.x / l.screen.x).clamp(0., 1.);
            }
            Touch::Up if self.press.is_some_and(|(owner, _)| owner == id) => {
                let key = self.press.take().unwrap().1;
                self.held = false;
                if control() != Some(key) {
                    return;
                }
                match key {
                    Control::Back => self.end(),
                    Control::Hold => self.split = false,
                    Control::Split => self.split ^= true,
                    Control::Perf => self.perf ^= true,
                    Control::Anchor => {
                        self.anchor(look);
                        self.begin(look);
                    }
                    Control::Retry => {
                        if let Some(base) = self.base {
                            self.base = Some(self.shot(BEFORE, base.look));
                        }
                        self.begin(look);
                    }
                    Control::Scene => self.toggle_demo(),
                    Control::Mode => {
                        let after = look.method();
                        let selected = self
                            .reference
                            .unwrap_or_else(|| self.base.map_or(after, |s| s.look.method()));
                        let candidates = RenderMethod::ALL;
                        let next = (1..=3)
                            .map(|i| candidates[(selected as usize + i) % candidates.len()])
                            .find(|&method| method != after)
                            .unwrap();
                        self.set_reference(look, next);
                    }
                    Control::Divider => {}
                }
            }
            _ => {}
        }
    }

    pub fn render(&self, font: &mut Font, l: Layout) {
        font.vertices.clear();
        let dp = l.dp;
        let accent = vec3(1., 0.70, 0.24);
        let controls = Self::controls(l);
        let footer_top = controls[0].1.y;
        font.rect(
            l,
            vec2(l.safe_min.x, footer_top + 6. * dp),
            vec2(l.safe_max.x, l.safe_max.y - 6. * dp),
            BG,
            6. * dp,
            0.93,
        );
        for (key, a, b) in controls {
            let text = match key {
                Control::Back if self.ready || self.failed.is_some() => "К настройкам",
                Control::Back => "Отмена",
                Control::Mode => "Эталон",
                Control::Scene if self.demo => "Мастерская",
                Control::Scene => "Сцена",
                Control::Anchor => "Взять за исходное",
                Control::Retry => "Повторить",
                Control::Hold => "Удерживать «До»",
                Control::Split => "Граница",
                Control::Perf => "Замеры",
                Control::Divider => unreachable!(),
            };
            let on = key == Control::Split && self.split
                || key == Control::Hold && self.held
                || key == Control::Perf && self.perf
                || key == Control::Scene && self.demo;
            let inset = vec2(3.5, 9.) * dp;
            if on || key == Control::Back {
                font.rect(
                    l,
                    a + inset,
                    b - inset,
                    if key == Control::Back {
                        accent
                    } else {
                        vec3(0.24, 0.187, 0.115)
                    },
                    4. * dp,
                    0.96,
                );
            }
            let sp = (13.5 * dp).min((b.x - a.x - 12. * dp) / (text.chars().count() as f32 * 0.6));
            let x = (a.x + b.x - text.chars().count() as f32 * sp * 0.6) * 0.5;
            font.text(
                l,
                vec2(x, (a.y + b.y) * 0.5),
                sp,
                text,
                if key == Control::Back {
                    BG
                } else if on {
                    accent
                } else {
                    INK
                },
                true,
                1.,
            );
        }

        if let Some([before, after]) = self.pair() {
            let method = |shot: Shot| {
                if before.look.method() == after.look.method()
                    && before.look.settings.shadows != after.look.settings.shadows
                {
                    if shot.look.settings.shadows == Shadows::Off {
                        "Shadows OFF"
                    } else {
                        "Shadows ON"
                    }
                } else {
                    shot.look.method().label()
                }
            };
            for (shot, left, label, active) in [
                (before, true, "ДО", self.held),
                (after, false, "ПОСЛЕ", !self.held),
            ] {
                let text = format!("{label}   /   {}", method(shot));
                let sp = (13.5 * dp).min(
                    (l.safe_max.x - l.safe_min.x) * 0.48 / (text.chars().count() as f32 * 0.6),
                );
                let width = text.chars().count() as f32 * sp * 0.6 + 21. * dp;
                let x = if left {
                    l.safe_min.x
                } else {
                    l.safe_max.x - width
                };
                let a = vec2(x, l.safe_min.y + 3. * dp);
                font.rect(l, a, a + vec2(width, 31. * dp), BG, 4. * dp, 0.96);
                font.text(
                    l,
                    a + vec2(10., 15.5) * dp,
                    sp,
                    &text,
                    if active || self.split { INK } else { MUTED },
                    true,
                    1.,
                );
            }
        }

        let mut status = Vec::new();
        if let Some(error) = &self.failed {
            status.extend(error.lines().take(2).map(str::to_string));
        } else if !self.different() {
            status.push("Выберите другой эталонный метод".into());
        } else if !self.ready {
            if self.progress.is_empty() {
                status.push("Подготовка снимков".into());
            } else {
                status.extend(self.progress.lines().take(2).map(str::to_string));
            }
        }
        if self.perf {
            for (name, sample) in ["До", "После"].into_iter().zip(self.stats) {
                let gpu = sample.gpu.map_or("Нет замера".into(), |t| {
                    format!("{:.2} мс (1 кадр)", t.as_secs_f64() * 1000.)
                });
                let mem = sample.bytes.map_or("Нет данных".into(), |value| {
                    format!("{:.1} МиБ буферов", value as f64 / 1048576.)
                });
                status.push(format!("{name} · GPU {gpu} · {mem}"));
                if let Some((size, spp)) = sample.pt {
                    let seconds = |value: Option<std::time::Duration>| {
                        value.map_or("Нет данных".into(), |x| {
                            format!("{:.2} с", x.as_secs_f32())
                        })
                    };
                    status.push(format!(
                        "{}×{} / {spp} spp · проход {} · всего {}",
                        size.width,
                        size.height,
                        seconds(sample.first_pass),
                        seconds(sample.elapsed)
                    ));
                }
            }
            status.push("FPS · Нет замера".into());
        }
        if !status.is_empty() {
            let width = (l.safe_max.x - l.safe_min.x).min(375. * dp);
            let height = (18. * status.len() as f32 + 8.) * dp;
            let a = vec2(l.safe_min.x, footer_top - height - 4. * dp);
            font.rect(l, a, a + vec2(width, height), BG, 5. * dp, 0.82);
            for (i, line) in status.iter().enumerate() {
                let sp =
                    (12. * dp).min((width - 16. * dp) / (line.chars().count().max(1) as f32 * 0.6));
                font.text(
                    l,
                    a + vec2(8., 13. + i as f32 * 18.) * dp,
                    sp,
                    line,
                    INK,
                    false,
                    1.,
                );
            }
        }
        if self.split && self.ready {
            let x = (self.divider * l.screen.x).clamp(0., l.screen.x);
            let center = l.screen.y * 0.5;
            font.rect(
                l,
                vec2(x - 0.6 * dp, 0.),
                vec2(x + 0.6 * dp, l.screen.y),
                accent,
                0.,
                0.85,
            );
            font.rect(
                l,
                vec2(x - 20. * dp, center - 15. * dp),
                vec2(x + 20. * dp, center + 15. * dp),
                accent,
                6. * dp,
                0.95,
            );
            font.text(l, vec2(x - 12. * dp, center), 14. * dp, "‹ ›", BG, true, 1.);
        }
    }
}

#[test]
fn comparison_modes_divider_and_cancel() {
    let l = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
    let look = Look::new(Settings::default(), Sun::default(), false);
    let mut c = Comparison::default();
    c.begin(look);
    assert!(!c.different());
    for (before, after) in [(0, 1), (1, 2), (0, 2)] {
        let target = look.with_method(RenderMethod::ALL[after]);
        c.begin(target);
        c.set_reference(target, RenderMethod::ALL[before]);
        let [a, b] = c.pair().unwrap();
        assert_ne!(a.look.method(), b.look.method());
        c.ready = true;
        c.split = true;
        for split in [0., 0.5, 1.] {
            c.touch(
                l,
                Touch::Down,
                1,
                vec2(l.screen.x * split, l.screen.y * 0.5),
                target,
            );
            assert_eq!(c.display(a, false, 0, 0).divider, split);
            c.touch(
                l,
                Touch::Up,
                1,
                vec2(l.screen.x * split, l.screen.y * 0.5),
                target,
            );
        }
        c.split = false;
        c.touch(
            l,
            Touch::Down,
            1,
            Comparison::control_center(l, Control::Hold),
            target,
        );
        assert!(c.held);
        c.touch(l, Touch::Cancel, 1, Vec2::ZERO, target);
        assert!(!c.held);
        assert_eq!(c.display(a, false, 0, 0).first, AFTER);
    }
}
