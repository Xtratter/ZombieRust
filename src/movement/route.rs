use crate::{
    gait_replay,
    level::Level,
    sim::{Command, Player},
};
use glam::{Vec2, vec2, vec3};

#[derive(Clone, Copy)]
pub(crate) enum Route {
    Sprint,
    Up,
    Down,
    Diagonal(Vec2),
    Reversal,
}

impl Route {
    pub fn spawn(self, level: &Level) -> Player {
        let mut p = gait_replay::origin(level, 20. / 9.);
        let at = match self {
            Self::Up => vec3(10., 0., 9.60),
            Self::Down => vec3(10., 0.64, 13.8),
            _ => return p,
        };
        p.pose.feet = at;
        p.camera(level);
        p
    }

    pub fn command(self, t: usize) -> Command {
        let stick = match self {
            Self::Sprint => Vec2::Y,
            Self::Up if t < 236 => Vec2::Y * 0.57,
            Self::Down if t < 230 => -Vec2::Y * 0.57,
            Self::Diagonal(direction) => direction * 0.6666,
            Self::Reversal => return gait_replay::command(t),
            _ => Vec2::ZERO,
        };
        Command {
            stick,
            sprint: matches!(self, Self::Sprint),
            released: matches!(self, Self::Up) && t == 236
                || matches!(self, Self::Down) && t == 230,
            ..Default::default()
        }
    }

    pub fn cases() -> [(&'static str, Self, usize); 8] {
        [
            ("sprint", Self::Sprint, 220),
            ("up", Self::Up, 300),
            ("down", Self::Down, 300),
            ("forward_right", Self::Diagonal(Vec2::ONE.normalize()), 300),
            (
                "forward_left",
                Self::Diagonal(vec2(-1., 1.).normalize()),
                300,
            ),
            ("back_right", Self::Diagonal(vec2(1., -1.).normalize()), 300),
            ("back_left", Self::Diagonal(-Vec2::ONE.normalize()), 300),
            ("reversal", Self::Reversal, gait_replay::TICKS),
        ]
    }
}
