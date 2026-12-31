// RallyNVX, Xtratter, Apache-2.0. Источник и изменения описаны в licenses/RallyNVX/README.md.
use super::Billboard;
use glam::{Vec3, vec3};

// Значения CPU-ветки surfaces.json / dust_physics.
#[derive(Clone, Copy)]
pub struct Phys {
    pub tau_fine: f32,
    pub tau_coarse: f32,
    pub settle_fine: f32,
    pub settle_coarse: f32,
    pub coarse_share: f32,
    pub wake_gain: f32,
    pub wake_len: f32,
    pub turbulence: f32,
    pub throw: f32,
}
pub const PHYS: Phys = Phys {
    tau_fine: 0.25,
    tau_coarse: 0.8,
    settle_fine: 0.06,
    settle_coarse: 1.1,
    coarse_share: 0.22,
    wake_gain: 0.9,
    wake_len: 9.,
    turbulence: 0.55,
    throw: 0.5,
};

pub struct DustSpec {
    pub color: [f32; 3],
    pub size: f32,
    pub life: f32,
}
pub const DIRT: DustSpec = DustSpec {
    color: [0.55, 0.43, 0.30],
    size: 1.,
    life: 2.2,
};
pub const GRAVEL: DustSpec = DustSpec {
    color: [0.72, 0.64, 0.52],
    size: 1.,
    life: 2.6,
};

/// The car as the air sees it.
#[derive(Clone, Copy, Debug)]
pub struct Air {
    pub wind: Vec3,
    pub car_pos: Vec3,
    pub car_vel: Vec3,
    pub fwd: Vec3,
    pub right: Vec3,
    pub half: Vec3,
    pub time: f32,
}

fn horizontal(v: Vec3) -> Vec3 {
    vec3(v.x, 0.0, v.z)
}

/// The air velocity at `p`: the wind (weaker near the ground), the car's wake and the turbulence.
pub fn air_velocity(p: Vec3, a: &Air, ground_y: f32, ph: &Phys) -> Vec3 {
    let h = (p.y - ground_y).max(0.0);
    let mut u = a.wind * (0.35 + 0.65 * (h / 4.0).min(1.0));
    let q = p - a.car_pos;
    let (lz, lx, ly) = (q.dot(a.fwd), q.dot(a.right), q.y);
    let cv = horizontal(a.car_vel);
    let speed = cv.length();
    // the wake behind the rear bumper: the air is dragged along, drawn in towards the centre line and lifted
    let behind = -lz - a.half.z;
    let reach = ph.wake_len * (0.35 + (speed / 20.0).min(1.2));
    let mut w = 0.0;
    if behind > -1.5 && speed > 1.0 {
        let b = behind.max(0.0);
        let sx = a.half.x * (1.0 + 0.12 * b) + 0.2;
        let sy = a.half.y * 1.1 + 0.12 * b + 0.2;
        let (gx, gy) = (lx / sx, (ly - a.half.y * 0.3) / sy);
        w = ph.wake_gain
            * (-b / reach).exp()
            * (-(gx * gx)).exp()
            * (-(gy * gy)).exp()
            * (1.0 + behind.min(0.0) / 1.5).clamp(0.0, 1.0);
        u = u
            + cv * (0.85 * w)
            + a.right * (-lx.signum() * speed * 0.12 * w)
            + vec3(0.0, speed * 0.08 * w, 0.0);
    }
    // the body pushes the air aside as it passes
    if lz.abs() < a.half.z + 2.0 && lx.abs() < a.half.x + 2.5 && speed > 1.0 {
        let k = (-((lx.abs() - a.half.x).max(0.0) / 1.2).powi(2)).exp()
            * (1.0 - (lz.abs() / (a.half.z + 2.0)).min(1.0));
        u = u + a.right * (lx.signum() * speed * 0.12 * k);
    }
    // turbulence: grows with the speed and in the wake
    let t = a.time;
    let amp = ph.turbulence * (0.35 + 0.05 * speed + 0.25 * w.min(1.0) * speed * 0.2);
    let n = vec3(
        (p.y * 0.9 + t * 1.7 + p.z * 0.35).sin() + 0.5 * (p.z * 1.9 - t * 2.3).sin(),
        0.6 * (p.x * 0.8 + t * 1.1 + p.z * 0.5).sin(),
        (p.y * 1.1 - t * 1.5 + p.x * 0.4).sin() + 0.5 * (p.x * 2.1 + t * 2.9).sin(),
    );
    u + n * amp
}

/// A dust particle: `life` in seconds, `size0` the size when it is born, `coarse` heavy grit (else fine dust), `seed` a stable random number.
#[derive(Clone, Copy, Debug)]
pub struct GP {
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: f32,
    pub life: f32,
    pub size0: f32,
    pub color: [f32; 3],
    pub coarse: bool,
    pub seed: f32,
}

/// Moves `p` for `dt` seconds in the air velocity `air` (Stokes drag: the exact relaxation towards it with the response time of its class, the settling
/// speed of its class on top) and meets the ground (`ground(x, z)`): grit is deposited, fine dust slides and slows. False when the particle is gone
/// (too old or deposited). A non-finite `air` counts as still air.
pub fn step(p: &mut GP, air: Vec3, ground: impl Fn(f32, f32) -> f32, ph: &Phys, dt: f32) -> bool {
    p.age += dt;
    if p.age >= p.life {
        return false;
    }
    let u = if air.is_finite() { air } else { Vec3::ZERO };
    let (tau, settle) = if p.coarse {
        (ph.tau_coarse, ph.settle_coarse)
    } else {
        (ph.tau_fine, ph.settle_fine)
    };
    let target = vec3(u.x, u.y - settle, u.z);
    let k = 1.0 - (-dt / tau).exp(); // stable at any step
    p.vel = p.vel + (target - p.vel) * k;
    p.pos = p.pos + p.vel * dt;
    let g = ground(p.pos.x, p.pos.z) + 0.04;
    if p.pos.y < g {
        if p.coarse {
            return false;
        }
        p.pos.y = g;
        if p.vel.y < 0.0 {
            p.vel.y = 0.0;
        }
        let s = 1.0 - (2.5 * dt).min(1.0);
        p.vel.x *= s;
        p.vel.z *= s;
    }
    true
}

/// What the renderer needs of a particle: it grows as it spreads, fades in over the first 8 % of its life and out at the end.
pub fn render(p: &GP) -> Billboard {
    let x = (p.age / p.life).clamp(0.0, 1.0);
    let fade_in = (x / 0.08).min(1.0);
    // turbulent diffusion spreads a puff like the square root of its age
    let size = p.size0 * (1.0 + if p.coarse { 0.8 } else { 1.7 } * p.age.sqrt() + 1.2 * x);
    Billboard {
        pos: p.pos,
        size,
        color: p.color,
        alpha: (if p.coarse { 0.6 } else { 0.55 }) * fade_in * (1.0 - x).powf(1.4),
        seed: p.seed,
        age: x,
        kind: if p.coarse { 1.0 } else { 0.0 },
    }
}

// Исходный CPU-выброс Dust::update без зависимости от модели шасси.
pub fn emit(
    contact: Vec3,
    slide: f32,
    velocity: Vec3,
    right: Vec3,
    d: &DustSpec,
    rng: &mut u32,
) -> GP {
    let (a, b, c, e, f, g2, h2) = (
        rand(rng),
        rand(rng),
        rand(rng),
        rand(rng),
        rand(rng),
        rand(rng),
        rand(rng),
    );
    let ph = PHYS;
    let vh = horizontal(velocity);
    let lateral = velocity.dot(right);
    let coarse = h2 < (ph.coarse_share + 0.3 * slide.min(1.0)).min(0.9);
    let pos = vec3(
        contact.x + (a - 0.5) * 0.4,
        contact.y + 0.1,
        contact.z + (b - 0.5) * 0.4,
    );
    // the tyre throws the dust back and up, and away from the direction of a slide
    let kick = if coarse { 1.35 } else { 0.8 };
    let spray = right * (-lateral * 0.5 * (slide.min(1.0) + 0.2));
    let vel = vec3(
        -vh.x * ph.throw * kick + spray.x + (c - 0.5) * 1.5,
        (1.0 + 3.0 * slide.min(1.5) + e * 1.2) * if coarse { 1.1 } else { 0.9 },
        -vh.z * ph.throw * kick + spray.z + (f - 0.5) * 1.5,
    );
    let shade = 0.9 + 0.2 * g2;
    let tone = if coarse { 0.82 } else { 1.0 };
    GP {
        pos,
        vel,
        age: 0.0,
        life: d.life * (0.75 + 0.5 * a) * if coarse { 0.4 } else { 1.0 },
        size0: d.size * if coarse { 1.0 } else { 1.3 },
        color: [
            d.color[0] * shade * tone,
            d.color[1] * shade * tone,
            d.color[2] * shade * tone,
        ],
        coarse,
        seed: g2,
    }
}

fn rand(rng: &mut u32) -> f32 {
    *rng ^= *rng << 13;
    *rng ^= *rng >> 17;
    *rng ^= *rng << 5;
    (*rng >> 8) as f32 / 16_777_216.0
}
// terrain::hash01, используется wind_at и gust из wind.rs.
fn hash01(seed: u64, x: i32, z: i32) -> f32 {
    let mut h = seed
        ^ (x as u32 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ ((z as u32 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).rotate_left(21);
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    (h >> 40) as f32 / 16_777_216.0
}
/// The mean wind (horizontal, m/s): a direction from the seed that wanders over minutes and a speed between 0.6 and 1.0
/// of the table's `speed`.
pub fn wind_at(seed: u64, time: f32) -> Vec3 {
    let t = if time.is_finite() { time } else { 0.0 };
    let a = hash01(seed ^ 0x71D, 1, 2) * std::f32::consts::TAU
        + 0.6 * (t * 0.011).sin()
        + 0.4 * (t * 0.0043 + 1.0).sin();
    let k = 0.7 + 0.3 * (t * 0.037 + 2.0).sin();
    let speed = 2.5 * (0.6 + 0.4 * (0.5 + 0.5 * k)).min(1.0);
    vec3(a.cos() * speed, 0.0, a.sin() * speed)
}

/// The gust factor: 1 +- `gust` varying over a few seconds to a quarter of a minute.
pub fn gust(seed: u64, time: f32) -> f32 {
    let t = if time.is_finite() { time } else { 0.0 };
    let g = 0.35;
    let s = hash01(seed ^ 0x6057, 3, 4) * 10.0;
    let w = 0.5 * (t * 0.43 + s).sin()
        + 0.3 * (t * 0.97 + 2.0 * s).sin()
        + 0.2 * (t * 0.23 + 3.0 * s).sin();
    1.0 + g * w
}

/// The wind the world feels now: the mean wind times the gust factor.
pub fn wind_now(seed: u64, time: f32) -> Vec3 {
    wind_at(seed, time) * gust(seed, time)
}
