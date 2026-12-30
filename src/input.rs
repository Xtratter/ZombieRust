use crate::sim::Command;
use glam::{Vec2, vec2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Sprint,
    Jump,
    Crouch,
    Reset,
    Info,
}

pub const BUTTONS: [Action; 5] = [
    Action::Sprint,
    Action::Jump,
    Action::Crouch,
    Action::Reset,
    Action::Info,
];

#[derive(Clone, Copy, PartialEq)]
pub struct Layout {
    pub screen: Vec2,
    pub safe_min: Vec2,
    pub safe_max: Vec2,
    pub unit: f32,
    pub dp: f32,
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
        }
    }

    pub fn density(mut self, dp: f32) -> Self {
        self.dp = dp;
        self
    }
    pub fn center(self, action: Action) -> Vec2 {
        let u = self.unit;
        match action {
            Action::Jump => self.safe_max - vec2(0.11, 0.12) * u,
            Action::Crouch => self.safe_max - vec2(0.30, 0.12) * u,
            Action::Sprint => self.safe_max - vec2(0.11, 0.31) * u,
            Action::Reset => self.safe_min + vec2(0.09, 0.085) * u,
            Action::Info => vec2(self.safe_max.x - 0.09 * u, self.safe_min.y + 0.085 * u),
        }
    }

    pub fn radius(self, action: Action) -> f32 {
        (self.unit
            * if matches!(action, Action::Info | Action::Reset) {
                0.065
            } else {
                0.084
            })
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
                if let Some(action) = BUTTONS
                    .into_iter()
                    .find(|&a| pos.distance(layout.center(a)) <= layout.radius(a))
                {
                    if !self.held(action) {
                        self.buttons.push((id, action));
                        match action {
                            Action::Jump => self.pending.jump = true,
                            Action::Reset => self.pending.reset = true,
                            Action::Info => self.info = true,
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
