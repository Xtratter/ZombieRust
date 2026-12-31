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
    [at(0.), at(UPPER), ground_contact(level, p), 0]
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

// std140. Центры подошв, направление и градиент плоскости каждой стопы.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Soles {
    feet: [[f32; 4]; 2],
    frame: [[f32; 4]; 2],
}

impl Soles {
    pub fn from_rig(rig: crate::movement::Rig) -> Self {
        let feet = rig
            .feet
            .map(|foot| foot.sole.extend(f32::from(foot.planted)).to_array());
        let frame = rig.feet.map(|foot| {
            let normal = foot.rotation * glam::Vec3::Y;
            let heading = (foot.rotation * glam::Vec3::Z).xz().normalize_or_zero();
            [
                heading.x,
                heading.y,
                -normal.x / normal.y.max(0.1),
                -normal.z / normal.y.max(0.1),
            ]
        });
        Self { feet, frame }
    }

    pub fn from_pose(level: &Level, pose: crate::sim::Pose) -> Self {
        let (s, c) = pose.yaw.sin_cos();
        let forward = vec2(s, c);
        let right = vec2(c, -s);
        let mut data = Self::default();
        for (i, sign) in [-1., 1.].into_iter().enumerate() {
            let p = pose.feet.xz() + right * (sign * 0.115) + forward * 0.07;
            let mut height = 0.;
            let mut slope = 0.;
            for solid in &level.solids {
                if solid.slope() > crate::level::MAX_SLOPE || !solid.overlaps(p, 0.015) {
                    continue;
                }
                let top = solid.top(p.y);
                if top >= height && top <= pose.feet.y + 0.06 {
                    height = top;
                    slope = solid.rise / (solid.max.z - solid.min.z);
                }
            }
            let gap = (pose.feet.y - height).abs();
            let t = (1. - gap / 0.24).clamp(0., 1.);
            data.feet[i] = [p.x, p.y, height, t * t * (3. - 2. * t)];
            data.frame[i] = [s, c, 0., slope];
        }
        data
    }
}

// Ближний контакт только у реальных опор на полу. Плитки покрытия
// и подвесные детали не создают собственных полос затемнения.
fn ground_contact(level: &Level, p: Vec2) -> u8 {
    let objects = &level.solids[level.workshop..];
    let mut contact = 0.0_f32;
    for (i, object) in objects.iter().enumerate() {
        if object.min.y != 0. || object.max.y <= 0.025 {
            continue;
        }
        let lo = object.min.xz();
        let mut hi = object.max.xz();
        if i == 0 {
            // Передняя грань стойки укорочена при построении меша.
            hi.y = crate::scene::workshop::RACK_FACE;
        }
        if i == 6 {
            // Поддоны опираются на три доски, между ними остаются просветы.
            for x in [lo.x, (lo.x + hi.x) * 0.5, hi.x - 0.1] {
                contact = contact.max(footprint(p, vec2(x, lo.y), vec2(x + 0.1, hi.y)));
            }
        } else {
            contact = contact.max(footprint(p, lo, hi));
        }
    }
    (255. * contact).round() as u8
}

fn footprint(p: Vec2, lo: Vec2, hi: Vec2) -> f32 {
    let distance = p.distance(p.clamp(lo, hi));
    let t = (1. - distance / 0.32).max(0.);
    t * t * (3. - 2. * t)
}

#[test]
fn soles_follow_supports_and_jump() {
    use crate::sim::{Command, Player};
    let level = Level::with_workshop();
    let mut player = Player::new(&level, 20. / 9.);
    let at = |pose| Soles::from_pose(&level, pose);
    assert_eq!(std::mem::size_of::<Soles>(), 64);
    assert_eq!(at(player.pose).feet[0][3], 1.);
    let mut highest = 0.0_f32;
    let mut previous = 1.;
    for i in 0..180 {
        player.step(
            &level,
            Command {
                jump: i == 0,
                ..Default::default()
            },
        );
        let f = at(player.pose).feet[0];
        if player.pose.feet.y > highest {
            highest = player.pose.feet.y;
            assert!(f[3] <= previous);
        }
        if player.pose.feet.y > 0.24 {
            assert_eq!(f[3], 0.);
        }
        previous = f[3];
    }
    assert!(highest > 0.5);
    assert_eq!(previous, 1.);
    player.pose.feet = glam::vec3(11.3, 0.64, 13.5);
    let edge = at(player.pose);
    assert_eq!(edge.feet[0][3], 1.);
    assert_eq!(edge.feet[1][3], 0.);
    player.pose.feet = glam::vec3(10., 0.32, 16.);
    let ramp = at(player.pose);
    assert_eq!(ramp.frame[0][3], -0.16);
    assert!(ramp.feet[0][3] > 0.99);
    assert!(ground_contact(&level, vec2(9.25, -25.58)) > 240);
    assert_eq!(ground_contact(&level, vec2(7., -25.58)), 0);
}
