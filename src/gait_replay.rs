use crate::{
    level::Level,
    sim::{Command, Player},
};
use glam::{Vec2, vec2, vec3};

pub const ID: &str = "gait-directions-v1";
// Один маршрут для меню, численной проверки и синхронных кадров.
pub(crate) const TICKS: usize = 480;

pub fn origin(level: &Level, aspect: f32) -> Player {
    let mut player = Player::new(level, aspect);
    player.pose.feet = vec3(-6., 0., -23.);
    player.camera(level);
    player
}

pub fn command(tick: usize) -> Command {
    let stick = match tick {
        6..=85 => vec2(0.61, 0.),
        86..=166 => vec2(-0.61, 0.),
        181..=259 => vec2(0., 0.6666),
        260..=332 => vec2(0.44, 0.44),
        338..=403 => vec2(-0.49, -0.36),
        _ => Vec2::ZERO,
    };
    Command {
        stick,
        look: if (373..=398).contains(&tick) {
            vec2(0.022, 0.)
        } else {
            Vec2::ZERO
        },
        jump: tick == 376,
        released: tick == 404,
        ..Default::default()
    }
}
