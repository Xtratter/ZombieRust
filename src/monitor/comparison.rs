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
enum Control {
    Hold,
    Split,
    Perf,
    Anchor,
    Retry,
    Mode,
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

    fn controls(l: Layout) -> [(Control, Vec2, Vec2); 7] {
        let h = 50. * l.dp;
        let gap = 6. * l.dp;
        let width = (l.safe_max.x - l.safe_min.x - 3. * gap) / 4.;
        let rect = |c, col: usize, bottom| {
            let x = l.safe_min.x + col as f32 * (width + gap);
            let y = if bottom {
                l.safe_max.y - h
            } else {
                l.safe_min.y
            };
            (c, vec2(x, y), vec2(x + width, y + h))
        };
        [
            rect(Control::Back, 0, false),
            rect(Control::Mode, 1, false),
            rect(Control::Anchor, 2, false),
            rect(Control::Retry, 3, false),
            rect(Control::Hold, 0, true),
            rect(Control::Split, 1, true),
            rect(Control::Perf, 3, true),
        ]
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
        for (key, a, b) in Self::controls(l) {
            let text = match key {
                Control::Back if self.ready || self.failed.is_some() => "К настройкам",
                Control::Back => "Отменить / назад",
                Control::Mode => "Эталон: метод",
                Control::Anchor => "Взять за исходное",
                Control::Retry => "Повторить",
                Control::Hold => "Удерживать «До»",
                Control::Split => "Граница",
                Control::Perf => "Производительность",
                Control::Divider => unreachable!(),
            };
            let on = matches!(key, Control::Split) && self.split
                || matches!(key, Control::Hold) && self.held;
            font.rect(l, a, b, if on { accent } else { BG }, 6. * dp, 0.90);
            let sp = (14. * dp).min((b.x - a.x - 12. * dp) / (text.chars().count() as f32 * 0.6));
            font.text(
                l,
                a + vec2(6. * dp, 25. * dp),
                sp,
                text,
                if on { BG } else { INK },
                true,
                1.,
            );
        }
        let a = l.safe_min + vec2(0., 54.) * dp;
        let width = (l.safe_max.x - l.safe_min.x).min(490. * dp);
        let mut status = Vec::new();
        if let Some([before, after]) = self.pair() {
            status.push(format!(
                "До · {}  /  После · {}",
                before.look.method().label(),
                after.look.method().label()
            ));
        }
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
                status.push(format!("{name}: GPU {gpu} · {mem}"));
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
            font.rect(
                l,
                a,
                a + vec2(width, (22. * status.len() as f32 + 8.) * dp),
                BG,
                6. * dp,
                0.85,
            );
            for (i, line) in status.iter().enumerate() {
                let sp =
                    (13. * dp).min((width - 18. * dp) / (line.chars().count().max(1) as f32 * 0.6));
                font.text(
                    l,
                    a + vec2(9., 16. + i as f32 * 22.) * dp,
                    sp,
                    line,
                    if i == 0 { INK } else { MUTED },
                    i == 0,
                    1.,
                );
            }
        }
        if self.split && self.ready {
            let x = (self.divider * l.screen.x).clamp(0., l.screen.x);
            let center = l.screen.y * 0.5;
            font.rect(
                l,
                vec2(x - dp, 0.),
                vec2(x + dp, l.screen.y),
                accent,
                0.,
                0.85,
            );
            font.rect(
                l,
                vec2(x - 15. * dp, center - 13. * dp),
                vec2(x + 15. * dp, center + 13. * dp),
                accent,
                6. * dp,
                0.95,
            );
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
        let (_, a0, a1) = Comparison::controls(l)[4];
        c.touch(l, Touch::Down, 1, (a0 + a1) * 0.5, target);
        assert!(c.held);
        c.touch(l, Touch::Cancel, 1, Vec2::ZERO, target);
        assert!(!c.held);
        assert_eq!(c.display(a, false, 0, 0).first, AFTER);
    }
}
