use crate::{
    level::Level,
    sim::{Player, Pose},
};
use glam::vec3;

pub const ID: &str = "walls-start-v1";
pub const TICKS: usize = 480;

fn swing(a: f32, b: f32, t: f32) -> f32 {
    let x = t.clamp(0., 1.);
    a + (b - a) * x * x * (3. - 2. * x)
}

pub fn pose(level: &Level, aspect: f32, tick: f32) -> Pose {
    let mut body = Player::new(level, aspect);
    let time = (tick / 60.).clamp(0., 8.);
    let yaw = if time < 1. {
        0.
    } else if time < 2.5 {
        swing(0., -0.22, (time - 1.) / 1.5)
    } else if time < 4.5 {
        swing(-0.22, 0.22, (time - 2.5) / 2.)
    } else {
        swing(0.22, 0., time - 4.5)
    };
    let shift = if time < 5.5 {
        0.
    } else if time < 6.5 {
        swing(0., 0.64, time - 5.5)
    } else {
        swing(0.64, 0., time - 6.5)
    };
    body.pose.yaw = yaw;
    body.pose.feet += vec3(shift * 0.65, 0., shift);
    body.camera(level);
    body.pose
}

#[test]
fn original_pose_and_exact_return() {
    let level = Level::with_workshop();
    let aspect = 20. / 9.;
    let start = Player::new(&level, aspect).pose;
    assert_eq!(pose(&level, aspect, 0.), start);
    assert_eq!(pose(&level, aspect, 60.), start);
    assert!(pose(&level, aspect, 150.).yaw < 0.);
    assert!(pose(&level, aspect, 270.).yaw > 0.);
    assert!(pose(&level, aspect, 390.).feet.distance(start.feet) > 0.55);
    assert_eq!(pose(&level, aspect, TICKS as f32), start);
}
