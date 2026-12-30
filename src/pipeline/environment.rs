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

// Одна статическая проба мастерской. RGB хранит рассеянный свет
// на непрозрачных объектах, A — долю открытого неба, включая mip-уровни.
pub const LOCAL_SIDE: usize = 64;
const LOCAL: Vec3 = vec3(7.5, 1.35, -26.5);
fn local_ray(level: &Level, ray: Vec3) -> [u8; 4] {
    let mut hit = f32::INFINITY;
    let mut color = Vec3::ZERO;
    let inv = ray.recip();
    for (i, b) in level
        .solids
        .iter()
        .chain(std::iter::once(&level.floor))
        .enumerate()
    {
        // Отражающие плиты, образцы и их передняя панель исключены.
        let id = i.checked_sub(level.workshop);
        if matches!(id, Some(8 | 9 | 10 | 11)) {
            continue;
        }
        let a = (b.min - LOCAL) * inv;
        let z = (b.max + Vec3::Y * b.rise.max(0.) - LOCAL) * inv;
        let near = a.min(z);
        let t = near.max_element();
        if t <= 0. || t >= hit || t > a.max(z).min_element() {
            continue;
        }
        let base = if b == &level.floor {
            Vec3::splat(0.54)
        } else {
            b.color
        };
        let axis = if near.y == t {
            Vec3::Y
        } else if near.x == t {
            Vec3::X
        } else {
            Vec3::Z
        };
        let normal = -axis * ray.signum();
        let shade = if id == Some(1) {
            0.37
        } else {
            0.42 + 0.28 * normal.y.max(0.)
        };
        color = base * base * shade + Vec3::splat(0.018);
        hit = t;
    }
    let [r, g, b] = color
        .to_array()
        .map(|x| (255. * x.clamp(0., 1.)).round() as u8);
    [r, g, b, if hit.is_finite() { 0 } else { 255 }]
}

fn build_local(side: usize) -> Vec<u8> {
    let level = Level::with_workshop();
    let mut bytes = Vec::with_capacity(side * side * 32);
    for face in 0..6 {
        for y in 0..side {
            for x in 0..side {
                let coord = |n: usize| (n as f32 + 0.5) * 2. / side as f32 - 1.;
                bytes.extend(local_ray(&level, direction(face, coord(x), coord(y))));
            }
        }
        super::material::mips(&mut bytes, side);
    }
    bytes
}
pub fn workshop() -> (usize, &'static [u8]) {
    static DATA: OnceLock<(usize, Vec<u8>)> = OnceLock::new();
    let (side, bytes) = DATA.get_or_init(|| {
        #[cfg(test)]
        let side = std::env::var("ZR_CUBE_SIDE")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|n| matches!(n, 32 | 64 | 128))
            .unwrap_or(LOCAL_SIDE);
        #[cfg(not(test))]
        let side = LOCAL_SIDE;
        (side, build_local(side))
    });
    (*side, bytes)
}

#[test]
fn workshop_visibility_and_mips() {
    let level = Level::with_workshop();
    let roof = local_ray(&level, Vec3::Y);
    let sky = local_ray(&level, vec3(0., 0.35, 1.).normalize());
    assert_eq!(roof[3], 0);
    assert!(roof[2] > roof[0]);
    assert_eq!(sky, [0, 0, 0, 255]);
    assert_eq!(local_ray(&level, -Vec3::Y)[3], 0);
    let (side, data) = workshop();
    assert_eq!(data.len(), 6 * 4 * (side * side * 4 - 1) / 3);
    assert!(data.chunks_exact(4).any(|p| p[3] > 0 && p[3] < 255));
    assert_eq!(data, build_local(side));
}

#[test]
fn box_exit_and_transition() {
    let min = vec3(3., 0., -29.7);
    let max = vec3(16., 2.55, -22.);
    let project = |p: Vec3, ray: Vec3| {
        let delta = Vec3::select(ray.cmpge(Vec3::ZERO), max - p, p - min);
        let t = (delta / ray.abs().max(Vec3::splat(0.00001)))
            .min_element()
            .max(0.);
        p + ray * t - LOCAL
    };
    for ray in [
        Vec3::X,
        Vec3::Y,
        Vec3::Z,
        -Vec3::X,
        -Vec3::Y,
        -Vec3::Z,
        vec3(1., 0.000001, 1.).normalize(),
    ] {
        let q = project(LOCAL, ray) + LOCAL;
        assert!(q.is_finite() && q.cmpge(min - 0.0001).all() && q.cmple(max + 0.0001).all());
        assert!((q - min).min_element().min((max - q).min_element()) < 0.0001);
    }
    let weight = |p: Vec3| {
        let edge = (p - min).min(max - p);
        let k = (edge.x.min(edge.z) / 1.2).clamp(0., 1.);
        k * k * (3. - 2. * k)
    };
    let mut prev = 0.;
    for i in 0..=160 {
        let p = vec3(2.8 + 0.01 * i as f32, 0.025, -27.);
        let w = weight(p);
        assert!(w >= prev && w - prev < 0.013);
        prev = w;
    }
    assert_eq!(prev, 1.);
    assert_eq!(weight(vec3(16.1, 1., -27.)), 0.);
    assert!(project(vec3(3., 1., -27.), Vec3::Z).is_finite());
}
