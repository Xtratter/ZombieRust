use crate::{
    level::Level,
    sim::{Player, Pose},
};
use glam::{Vec3, vec3};

pub const ID: &str = "gi-cubes-v1";
pub const TICKS: usize = 480;

pub fn pose(level: &Level, aspect: f32, tick: f32) -> Pose {
    let keys = [
        (0., vec3(10.15, 1.53, -23.8), vec3(10.85, 0.72, -28.42)),
        (72., vec3(9.70, 0.84, -27.54), vec3(9.85, 0.56, -28.39)),
        (116., vec3(9.56, 0.72, -28.05), vec3(10.20, 0.49, -28.39)),
        (164., vec3(10.62, 0.64, -28.03), vec3(10.20, 0.50, -28.39)),
        (212., vec3(10.64, 0.45, -27.74), vec3(10.56, 0.015, -28.33)),
        (253., vec3(10.64, 0.45, -27.74), vec3(10.56, 0.015, -28.33)),
        (320., vec3(11.62, 0.75, -28.06), vec3(11.87, 0.53, -28.39)),
        (371., vec3(12.36, 0.61, -28.03), vec3(11.92, 0.03, -28.37)),
        (414., vec3(12.36, 0.61, -28.03), vec3(11.92, 0.03, -28.37)),
        (480., vec3(10.15, 1.53, -23.8), vec3(10.85, 0.72, -28.42)),
    ];
    let time = tick.clamp(0., TICKS as f32);
    let [a, b] = keys
        .windows(2)
        .find(|p| time <= p[1].0)
        .map(|pair| [pair[0], pair[1]])
        .unwrap();
    let t = (time - a.0) / (b.0 - a.0);
    let s = t * t * (3. - 2. * t);
    let camera = a.1.lerp(b.1, s);
    let direction = (a.2.lerp(b.2, s) - camera).normalize();
    let mut p = Player::new(level, aspect).pose;
    p.feet = Vec3::new(camera.x, 0., camera.z);
    p.camera = camera;
    p.yaw = direction.x.atan2(direction.z);
    p.pitch = direction.y.asin();
    p.hide_head = true;
    p
}

#[test]
fn cube_replay_holds_camera_without_intersections() {
    use glam::Vec3Swizzles;
    let level = Level::with_workshop();
    for tick in 0..=TICKS {
        let p = pose(&level, 20. / 9., tick as f32);
        assert!(
            level.clear(p.camera.xz(), p.camera.y, 0.01, 0.035),
            "tick {tick}: {:?}",
            p.camera
        );
    }
    assert_eq!(
        pose(&level, 20. / 9., 217.).camera,
        pose(&level, 20. / 9., 241.).camera
    );
}
