use crate::sim::Command;
use glam::{Vec2, vec2};

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Sprint,
    Jump,
    Crouch,
    Reset,
    Info,
    Camera,
}

pub const BUTTONS: [Action; 6] = [
    Action::Sprint,
    Action::Jump,
    Action::Crouch,
    Action::Reset,
    Action::Info,
    Action::Camera,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudButton {
    pub origin: [u16; 2],
    pub size: u8,
    pub opacity: u8,
}

impl Default for HudButton {
    fn default() -> Self {
        Self {
            origin: [u16::MAX; 2],
            size: 2,
            opacity: 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HudPreset {
    pub buttons: [HudButton; BUTTONS.len()],
}

impl HudPreset {
    pub fn encode(self) -> String {
        self.buttons
            .into_iter()
            .map(|b| format!("{},{},{},{}", b.origin[0], b.origin[1], b.size, b.opacity))
            .collect::<Vec<_>>()
            .join(";")
    }

    pub fn parse(token: &str) -> Option<Self> {
        let mut preset = Self::default();
        let mut parts = token.split(';');
        for (index, button) in preset.buttons.iter_mut().enumerate() {
            let Some(token) = parts.next() else {
                // Compact HUD v19/v20 stored five buttons.
                return (index == Action::Camera as usize).then_some(preset);
            };
            let mut fields = token.split(',');
            button.origin = [fields.next()?.parse().ok()?, fields.next()?.parse().ok()?];
            button.size = fields.next()?.parse().ok()?;
            button.opacity = fields.next()?.parse().ok()?;
            if (button.origin != [u16::MAX; 2] && button.origin.into_iter().any(|v| v > 1000))
                || button.size > 4
                || button.opacity > 4
                || fields.next().is_some()
            {
                return None;
            }
        }
        parts.next().is_none().then_some(preset)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Layout {
    pub screen: Vec2,
    pub safe_min: Vec2,
    pub safe_max: Vec2,
    pub unit: f32,
    pub dp: f32,
    pub hud: HudPreset,
}

impl Layout {
    pub fn new(screen: Vec2, min: Vec2, max: Vec2) -> Self {
        let unit = screen.min_element();
        let fallback = vec2(0.10, 0.06) * unit;
        let (min, max) = if (max - min).min_element() > unit * 0.55 {
            (min.max(fallback), max.min(screen - fallback))
        } else {
            (fallback, screen - fallback)
        };
        Self {
            screen,
            safe_min: min,
            safe_max: max,
            unit,
            dp: unit / 392.72727,
            hud: HudPreset::default(),
        }
    }

    pub fn density(mut self, dp: f32) -> Self {
        self.dp = dp;
        self
    }
    pub fn with_hud(mut self, preset: HudPreset) -> Self {
        self.hud = preset;
        self
    }

    pub fn opacity(self, action: Action) -> f32 {
        [0.36, 0.48, 0.60, 0.76, 0.92][usize::from(self.hud.buttons[action as usize].opacity)]
    }

    pub fn center(self, action: Action) -> Vec2 {
        let button = self.hud.buttons[action as usize];
        if button.origin == [u16::MAX; 2] && button.size == 2 {
            return self.default_center(action);
        }
        let radius = Vec2::splat(self.radius(action)).min((self.safe_max - self.safe_min) * 0.5);
        let point = if button.origin == [u16::MAX; 2] {
            self.default_center(action)
        } else {
            self.safe_min
                + (self.safe_max - self.safe_min)
                    * vec2(f32::from(button.origin[0]), f32::from(button.origin[1]))
                    * 0.001
        };
        point
            .max(self.safe_min + radius)
            .min(self.safe_max - radius)
    }

    fn default_center(self, action: Action) -> Vec2 {
        let u = self.unit;
        match action {
            Action::Jump => self.safe_max - vec2(0.11, 0.12) * u,
            Action::Crouch => self.safe_max - vec2(0.30, 0.12) * u,
            Action::Sprint => self.safe_max - vec2(0.11, 0.31) * u,
            Action::Reset => self.safe_min + vec2(0.09, 0.085) * u,
            Action::Camera => vec2(self.safe_max.x - 0.09 * u, self.safe_min.y + 0.29 * u),
            Action::Info => vec2(self.safe_max.x - 0.09 * u, self.safe_min.y + 0.085 * u),
        }
    }

    pub fn radius(self, action: Action) -> f32 {
        (self.unit
            * if matches!(action, Action::Info | Action::Reset | Action::Camera) {
                0.065
            } else {
                0.084
            }
            * [0.72, 0.86, 1., 1.14, 1.28][usize::from(self.hud.buttons[action as usize].size)])
        .max(24. * self.dp)
    }

    pub fn stick_radius(self) -> f32 {
        self.unit * 0.135
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Touch {
    Down,
    Move,
    Up,
    Cancel,
}

#[derive(Default)]
pub struct Input {
    pub stick: Option<(i32, Vec2, Vec2)>,
    pub(crate) view: Option<(i32, Vec2)>,
    buttons: Vec<(i32, Action)>,
    pending: Command,
    pub info: bool,
    pub switch_camera: bool,
}

impl Input {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn held(&self, action: Action) -> bool {
        self.buttons.iter().any(|b| b.1 == action)
    }

    pub fn touch(&mut self, layout: Layout, event: Touch, id: i32, pos: Vec2) {
        match event {
            Touch::Cancel => {
                self.clear();
                self.pending.cancelled = true;
            }
            Touch::Up => {
                if self.stick.is_some_and(|s| s.0 == id) {
                    self.stick = None;
                    self.pending.released = true;
                }
                if self.view.is_some_and(|v| v.0 == id) {
                    self.view = None;
                }
                self.buttons.retain(|b| b.0 != id);
            }
            Touch::Move => {
                if let Some((owner, anchor, current)) = &mut self.stick {
                    if *owner == id {
                        *current =
                            *anchor + (pos - *anchor).clamp_length_max(layout.stick_radius());
                    }
                }
                if let Some((owner, last)) = &mut self.view {
                    if *owner == id {
                        let d = (pos - *last) * (2.65 / layout.unit);
                        self.pending.look += vec2(d.x, -d.y);
                        *last = pos;
                    }
                }
            }
            Touch::Down => {
                if pos.cmplt(layout.safe_min).any() || pos.cmpgt(layout.safe_max).any() {
                    return;
                }
                if let Some(action) = std::iter::once(Action::Info)
                    .chain(BUTTONS.into_iter().filter(|&key| key != Action::Info))
                    .find(|&a| pos.distance(layout.center(a)) <= layout.radius(a))
                {
                    if !self.held(action) {
                        self.buttons.push((id, action));
                        match action {
                            Action::Jump => self.pending.jump = true,
                            Action::Reset => self.pending.reset = true,
                            Action::Info => self.info = true,
                            Action::Camera => self.switch_camera = true,
                            _ => {}
                        }
                    }
                } else if pos.y > layout.safe_min.y + layout.unit * 0.17 {
                    if pos.x < layout.screen.x * 0.5 {
                        if self.stick.is_none() {
                            self.stick = Some((id, pos, pos));
                        }
                    } else if self.view.is_none() {
                        self.view = Some((id, pos));
                    }
                }
            }
        }
    }

    pub fn take_look(&mut self) -> Vec2 {
        std::mem::take(&mut self.pending.look)
    }

    pub fn pending_look(&self) -> Vec2 {
        self.pending.look
    }

    pub fn command(&mut self, layout: Layout) -> Command {
        let mut cmd = std::mem::take(&mut self.pending);
        if let Some((_, anchor, current)) = self.stick {
            let raw = (current - anchor) / layout.stick_radius();
            let magnitude = ((raw.length() - 0.09) / 0.91).clamp(0., 1.);
            cmd.stick = vec2(raw.x, -raw.y).normalize_or_zero() * magnitude;
        }
        cmd.sprint = self.held(Action::Sprint);
        cmd.crouch = self.held(Action::Crouch);
        cmd
    }
}
