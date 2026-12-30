use crate::{level::Level, sun::Sun};
use glam::{Vec3, vec3};
use std::sync::OnceLock;

pub const SIDE: usize = 64;
const CENTER: Vec3 = vec3(5., 1.65, -19.);

fn direction(face: usize, u: f32, v: f32) -> Vec3 {
    match face {
        0 => vec3(1., -v, -u),
        1 => vec3(-1., -v, u),
        2 => vec3(u, 1., v),
        3 => vec3(u, -1., -v),
        4 => vec3(u, -v, 1.),
        _ => vec3(-u, -v, -1.),
    }
    .normalize()
}

// Статические объёмы двора. Для наклонных поверхностей используется
// охватывающий параллелепипед. В пробе нет игрока и интерфейса.
fn radiance(level: &Level, ray: Vec3) -> Vec3 {
    let light = Sun::default().direction();
    let mut distance = f32::INFINITY;
    let mut result =
        vec3(0.12, 0.31, 0.57).lerp(vec3(0.56, 0.66, 0.73), (1. - ray.y).clamp(0., 1.));
    let inv = ray.recip();
    for b in level
        .solids
        .iter()
        .chain(&level.pads)
        .chain(std::iter::once(&level.floor))
    {
        let a = (b.min - CENTER) * inv;
        let z = (b.max + Vec3::Y * b.rise.max(0.) - CENTER) * inv;
        let near = a.min(z);
        let t = near.max_element();
        if t <= 0. || t >= distance || t > a.max(z).min_element() {
            continue;
        }
        let axis = if t == near.x {
            Vec3::X
        } else if t == near.y {
            Vec3::Y
        } else {
            Vec3::Z
        };
        let normal = -axis * ray.signum();
        let base = if b == &level.floor {
            Vec3::splat(0.54)
        } else {
            b.color
        };
        let lighted = Vec3::splat(0.24) + vec3(0.85, 0.77, 0.65) * normal.dot(light).max(0.);
        result = base * base * lighted;
        distance = t;
    }
    result
}

pub fn bake() -> &'static [u8] {
    static DATA: OnceLock<Vec<u8>> = OnceLock::new();
    DATA.get_or_init(|| {
        let level = Level::with_workshop();
        let mut bytes = Vec::new();
        for face in 0..6 {
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let coord = |n: usize| (n as f32 + 0.5) * 2. / SIDE as f32 - 1.;
                    let color = radiance(&level, direction(face, coord(x), coord(y)));
                    bytes.extend(
                        color
                            .to_array()
                            .map(|v| (v.clamp(0., 1.) * 255.).round() as u8),
                    );
                    bytes.push(255);
                }
            }
            super::material::mips(&mut bytes, SIDE);
        }
        bytes
    })
}

#[test]
fn cube_faces_and_mips() {
    let bytes = bake();
    assert_eq!(bytes.len(), 6 * 4 * (SIDE * SIDE * 4 - 1) / 3);
    assert_eq!(direction(2, 0., 0.), Vec3::Y);
    assert_eq!(direction(5, 0., 0.), -Vec3::Z);
    assert_ne!(bytes[0..4], bytes[bytes.len() - 4..]);
    assert!(bytes.chunks_exact(4).all(|p| p[3] == 255));
}
