use super::{DARK, Level, Material, PALE, STRIPE, Scene, Vec3, vec3};
use crate::sim::{Player, Pose};
#[cfg(test)]
use glam::Vec3Swizzles;
use std::f32::consts::PI;

const FRONT: f32 = -28.698;
pub(crate) const RACK_FACE: f32 = FRONT - 0.1;
const SAMPLES: [(Material, Vec3, &str); 12] = [
    (Material::Concrete, vec3(0.54, 0.53, 0.5), "БЕТОН R82 M0"),
    (Material::Damp, vec3(0.34, 0.36, 0.37), "ВЛАЖНЫЙ R24 M0"),
    (Material::Asphalt, vec3(0.26, 0.27, 0.28), "АСФАЛЬТ R89 M0"),
    (Material::Ribbed, vec3(0.58, 0.64, 0.68), "РИФЛЕНОЕ R44 M1"),
    (Material::Brushed, vec3(0.66, 0.71, 0.75), "СТАЛЬ R27 M1"),
    (Material::Steel, vec3(0.92, 0.33, 0.11), "КРАСКА R46 M0"),
    (Material::Rubber, vec3(0.12, 0.14, 0.16), "РЕЗИНА R80 M0"),
    (Material::Wood, vec3(0.65, 0.40, 0.20), "ДЕРЕВО R68 M0"),
    (Material::Brick, vec3(0.61, 0.28, 0.16), "КИРПИЧ R84 M0"),
    (Material::Polish, vec3(0.65, 0.70, 0.74), "СТАЛЬ R16 M1"),
    (Material::Satin, vec3(0.65, 0.70, 0.74), "СТАЛЬ R40 M1"),
    (Material::Matte, vec3(0.65, 0.70, 0.74), "СТАЛЬ R78 M1"),
];

fn sample(i: usize) -> Vec3 {
    vec3(
        4.5 + (i % 6) as f32 * 0.8,
        1.14 - (i / 6) as f32 * 0.4,
        FRONT,
    )
}

pub fn selected(pose: Pose) -> Option<&'static str> {
    let dir =
        glam::Quat::from_rotation_y(pose.yaw) * glam::Quat::from_rotation_x(-pose.pitch) * Vec3::Z;
    if dir.z >= -0.001 {
        return None;
    }
    let t = (FRONT - pose.camera.z) / dir.z;
    if !(0. ..=9.).contains(&t) {
        return None;
    }
    let p = pose.camera + dir * t;
    SAMPLES
        .iter()
        .enumerate()
        .find(|(i, _)| {
            let delta = (p - sample(*i)).abs();
            delta.x < 0.39 && delta.y < 0.2
        })
        .map(|(_, s)| s.2)
}

pub fn pose(level: &Level, aspect: f32, feet: Vec3, yaw: f32, pitch: f32) -> Pose {
    let mut player = Player::new(level, aspect);
    player.pose.feet = feet;
    player.pose.yaw = yaw;
    player.pose.pitch = pitch;
    player.camera(level);
    player.pose
}

pub fn inspect(level: &Level, aspect: f32, steel: bool) -> Pose {
    let mut view = overview(level, aspect);
    let (eye, aim) = if steel {
        (vec3(8.24, 1.31, -27.44), vec3(7.7, 0.74, FRONT))
    } else {
        (vec3(6.5, 1.1, -26.53), vec3(6.5, 0.94, FRONT))
    };
    let dir = (aim - eye).normalize();
    view.camera = eye;
    view.yaw = dir.x.atan2(dir.z);
    view.pitch = dir.y.asin();
    view
}

pub fn overview(level: &Level, aspect: f32) -> Pose {
    pose(level, aspect, vec3(8.7, 0., -23.), PI, -0.18)
}

pub fn route(level: &Level, aspect: f32) -> Vec<Pose> {
    let mut poses = Vec::with_capacity(900);
    for tick in 0..900 {
        let f = tick as f32;
        let view = match tick {
            0..=119 => overview(level, aspect),
            120..=239 => pose(level, aspect, vec3(10.55, 0.025, -27.), PI, -0.28),
            240..=359 => pose(level, aspect, vec3(12.30, 0.025, -27.), PI, -0.28),
            360..=479 => pose(level, aspect, vec3(12.2, 0., -24.8), PI + 0.16, -0.61),
            480..=779 => pose(
                level,
                aspect,
                vec3(11.4 - (f - 480.) * 0.022, 0., -24.4),
                PI + 0.35,
                -0.23,
            ),
            _ => pose(
                level,
                aspect,
                vec3(4.8, 0., -24.4),
                PI + 0.35 - (f - 780.).min(90.) * 0.008,
                -0.21,
            ),
        };
        poses.push(view);
    }
    poses
}

impl Scene {
    pub(super) fn workshop(&mut self, level: &Level) {
        let objects = &level.solids[level.workshop..];
        let kinds = [
            Material::Steel,
            Material::Steel,
            Material::Steel,
            Material::Steel,
            Material::Steel,
            Material::Brushed,
            Material::Wood,
            Material::Brick,
            Material::Concrete,
            Material::Damp,
            Material::Asphalt,
            Material::Steel,
        ];
        for (i, (&b, kind)) in objects.iter().zip(kinds).enumerate() {
            self.material = kind;
            self.detail = if i == 8 || i == 9 { 35 } else { 0 };
            if i == 0 {
                let mut rack = b;
                rack.max.z = RACK_FACE;
                self.block(rack);
            } else if i == 6 {
                for k in 0..6 {
                    let mut board = b;
                    board.min.z += k as f32 * 0.21;
                    board.max.z = board.min.z + 0.18;
                    board.min.y = 0.22;
                    self.block(board);
                }
                for x in [b.min.x, (b.min.x + b.max.x) * 0.5, b.max.x - 0.1] {
                    let mut support = b;
                    support.min.x = x;
                    support.max.x = x + 0.1;
                    support.max.y = 0.22;
                    self.block(support);
                }
            } else {
                self.block(b);
            }
        }
        self.detail = 0;
        for (i, (kind, color, _)) in SAMPLES.into_iter().enumerate() {
            self.material = kind;
            let center = sample(i);
            let up = Vec3::Y * 0.155;
            let left = center - Vec3::X * 0.34;
            let right = center - Vec3::X * 0.02;
            self.quad(
                [left - up, right - up, right + up, left + up],
                Vec3::Z,
                color,
            );
            let at = |k: usize| {
                let angle = (k as f32 / 10. - 0.5) * PI;
                center + vec3(0.18 + 0.15 * angle.sin(), 0., 0.15 * angle.cos())
            };
            for k in 0..10 {
                let (a, b) = (at(k), at(k + 1));
                let normal = (a + b - center * 2. - Vec3::X * 0.36).normalize();
                self.quad([a - up, b - up, b + up, a + up], normal, color);
            }
        }
        self.material = Material::Rubber;
        self.patch(
            glam::vec2(4., -28.45),
            glam::vec2(8.95, -27.55),
            0.008,
            DARK,
        );
        self.material = Material::Brushed;
        for x in [9.51, 10.88] {
            for y in [0.12, 1.28] {
                let p = vec3(x, y, -28.385);
                let a = Vec3::X * 0.045;
                let b = Vec3::Y * 0.045;
                self.quad([p - a - b, p + a - b, p + a + b, p - a + b], Vec3::Z, PALE);
                for k in 0..5 {
                    let s = p + Vec3::Y * (0.04 * k as f32 - 0.1);
                    let w = Vec3::X * (0.025 + 0.018 * ((k * 7) % 4) as f32);
                    self.quad(
                        [s, s + w, s + w + Vec3::Y * 0.019, s + Vec3::Y * 0.024],
                        Vec3::Z,
                        PALE,
                    );
                }
            }
        }
        self.material = Material::Paint;
        for i in 0..3 {
            let arrow = vec3(1.7 + i as f32 * 0.85, 0.018, -25.7);
            for sign in [-1., 1.] {
                let tail = arrow + vec3(-0.45, 0., sign * 0.31);
                let w = Vec3::X * 0.13;
                self.quad([tail - w, tail + w, arrow + w, arrow - w], Vec3::Y, STRIPE);
            }
        }
        self.material = Material::Steel;
    }
}

#[test]
fn route_is_clear_and_stand_blocks_camera() {
    let level = Level::with_workshop();
    let poses = route(&level, 20. / 9.);
    assert_eq!(poses.len(), 900);
    for p in poses {
        assert!(level.clear(p.feet.xz(), p.feet.y, p.height, 0.29), "{p:?}");
        assert!(level.clear(p.camera.xz(), p.camera.y, 0.01, 0.01), "{p:?}");
    }
    let near = pose(&level, 20. / 9., vec3(6., 0., -28.1), 0., 0.);
    assert!(near.camera.z > FRONT, "{near:?}");
    let target = pose(&level, 20. / 9., vec3(6.7, 0., -26.), PI, -0.27);
    assert!(selected(target).is_some(), "{target:?}");
}

#[test]
fn old_route_and_stand_geometry() {
    let level = Level::with_workshop();
    let scene = Scene::yard(&level);
    let (verts, nodes) = scene.data();
    assert!(verts.len() + 3000 < crate::pipeline::CAPACITY);
    assert!(nodes.len() + 24 < 1024);
    for &(material, _, _) in &SAMPLES {
        assert!(verts.iter().any(|v| v.material & 255 == material as u32));
    }
    for p in crate::level::TRACK {
        assert!(level.clear(p, 0., 1.8, 0.3));
    }
    println!("workshop vertices {} nodes {}", verts.len(), nodes.len());
}

#[test]
fn inspection_all_samples_visible() {
    let level = Level::with_workshop();
    let view = inspect(&level, 20. / 9., false);
    for i in 0..12 {
        let p = view.projection(20. / 9.).project_point3(sample(i));
        assert!(p.x.abs() < 0.9 && p.y.abs() < 0.8);
    }
    let close = inspect(&level, 20. / 9., true);
    for i in 9..12 {
        let p = close.projection(20. / 9.).project_point3(sample(i));
        assert!(p.x.abs() < 1. && p.y.abs() < 1.);
    }
}
