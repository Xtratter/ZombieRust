use super::material::mips;
use crate::level::Level;
use glam::{Vec2, Vec3Swizzles, vec2};

pub const SIDE: usize = 128;
const ORIGIN: Vec2 = vec2(0., -32.);
const SPAN: f32 = 16.;
const UPPER: f32 = 1.6;

// Доля косинусно-взвешенной полусферы, закрытая горизонтальным
// прямоугольником. Интеграл по площади вычисляем по четырём углам.
fn coverage(lo: Vec2, hi: Vec2, height: f32) -> f32 {
    let corner = |x: f32, z: f32| {
        let a = x.hypot(height);
        let b = z.hypot(height);
        (x / a * (z / a).atan() + z / b * (x / b).atan()) / std::f32::consts::TAU
    };
    (corner(hi.x, hi.y) + corner(lo.x, lo.y) - corner(hi.x, lo.y) - corner(lo.x, hi.y))
        .clamp(0., 1.)
}

fn sample(level: &Level, p: Vec2) -> [u8; 4] {
    let roof = level.solids[level.workshop + 1];
    let lo = roof.min.xz() - p;
    let hi = roof.max.xz() - p;
    let outside = lo.max(-hi).max(Vec2::ZERO).length();
    let t = (1. - outside / 1.8).clamp(0., 1.);
    let fade = t * t * (3. - 2. * t);
    let at = |y: f32| (255. * fade * coverage(lo, hi, roof.min.y - y)).round() as u8;
    [at(0.), at(UPPER), 0, 0]
}

pub fn bake() -> Vec<u8> {
    let level = Level::with_workshop();
    let mut bytes = Vec::with_capacity(SIDE * SIDE * 6);
    for z in 0..SIDE {
        for x in 0..SIDE {
            let p = ORIGIN + (vec2(x as f32, z as f32) + 0.5) * (SPAN / SIDE as f32);
            bytes.extend_from_slice(&sample(&level, p));
        }
    }
    mips(&mut bytes, SIDE);
    bytes
}

#[test]
fn canopy_coverage_and_boundary() {
    let level = Level::with_workshop();
    let center = sample(&level, vec2(6.5, -27.55));
    assert!(center[1] > center[0] && center[0] > 100);
    assert_eq!(sample(&level, vec2(0., -25.)), [0; 4]);
    let row: Vec<_> = (0..=64)
        .map(|i| sample(&level, vec2(6.5, -27.5 + i as f32 / 16.))[0])
        .collect();
    assert!(row.windows(2).all(|p| p[0] >= p[1] && p[0] - p[1] < 8));
    assert_eq!(row[64], 0);
    let grid = bake();
    assert_eq!(grid.len(), 87380);
    assert_eq!(grid, bake());
}
