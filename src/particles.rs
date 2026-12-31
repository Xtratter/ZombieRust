mod dust;
mod smoke;
#[cfg(test)]
mod tests;

use crate::{
    level::{Level, MAX_SLOPE},
    movement::Rig,
    scene::Vertex,
    sim::{DT, Pose},
    sun::Sun,
};
use dust::{Air, DIRT, GP, GRAVEL, PHYS};
use glam::{Quat, Vec3, Vec3Swizzles, vec2, vec3};
use smoke::Smoke;

const WORLD_SEED: u64 = 0x375A_4D1B;
const DUST_CAP: usize = 400;
pub(crate) const MATERIAL: u32 = 22;
pub(crate) const SOURCE: Vec3 = vec3(7.25, 0.62, -27.15);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    pub smoke: bool,
    pub dust: bool,
    pub smoke_power: u8,
    pub dust_power: u8,
    pub quality: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Options {
    pub const DEFAULT: Self = Self {
        smoke: false,
        dust: false,
        smoke_power: 2,
        dust_power: 2,
        quality: 1,
    };

    pub fn enabled(self) -> bool {
        self.smoke || self.dust
    }
}

#[derive(Clone, Copy, Debug)]
struct Billboard {
    pos: Vec3,
    size: f32,
    color: [f32; 3],
    alpha: f32,
    seed: f32,
    age: f32,
    kind: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct Contact {
    pub before: Pose,
    pub pose: Pose,
    pub grounded: bool,
    pub was_grounded: bool,
    pub fall_speed: f32,
    pub rig: Option<Rig>,
}

#[derive(Default)]
struct Contacts {
    planted: Option<[bool; 2]>,
    stride: f32,
    side: f32,
}

impl Contacts {
    fn sample(&mut self, frame: Contact) -> ([Option<Vec3>; 2], f32, Vec3) {
        let travel = (frame.pose.feet - frame.before.feet).xz();
        let speed = travel.length() / DT;
        let heading = Quat::from_rotation_y(frame.pose.yaw);
        let right = heading * Vec3::X;
        let old = self.planted;
        self.planted = frame.rig.map(|rig| rig.feet.map(|f| f.planted));
        let mut positions = [None; 2];
        if !frame.grounded {
            self.stride = 0.;
        } else if !frame.was_grounded {
            self.stride = 0.;
            if frame.fall_speed < -0.8 {
                positions[0] = Some(frame.pose.feet);
            }
        } else if speed > 0.24 {
            if let Some(rig) = frame.rig {
                self.stride = 0.;
                if let Some(previous) = old {
                    for (i, foot) in rig.feet.iter().enumerate() {
                        if foot.planted && !previous[i] {
                            positions[i] = Some(foot.sole);
                        }
                    }
                }
            } else {
                // Стандартная поза не хранит события опоры. Шаг считаем по
                // пройденному пути корпуса, а высоту уточняем по геометрии.
                let step = (0.32 + speed * 0.065).min(0.75);
                self.stride += travel.length();
                if self.stride >= step {
                    self.stride -= step;
                    self.side = if self.side > 0. { -1. } else { 1. };
                    positions[0] = Some(frame.pose.feet + right * (0.115 * self.side));
                }
            }
        }
        let impact = if frame.was_grounded {
            speed
        } else {
            speed.max(-frame.fall_speed)
        };
        (positions, impact, right)
    }
}

pub(crate) struct System {
    smoke: Smoke,
    dust: Vec<GP>,
    dust_head: usize,
    rng: u32,
    contacts: Contacts,
    gather: Vec<Billboard>,
    pub(crate) vertices: Vec<Vertex>,
    time: f32,
}

impl Default for System {
    fn default() -> Self {
        Self {
            smoke: Smoke::new(),
            dust: Vec::new(),
            dust_head: 0,
            rng: Self::seed(),
            contacts: Contacts::default(),
            gather: Vec::new(),
            vertices: Vec::new(),
            time: 0.,
        }
    }
}

fn support(level: &Level, p: Vec3) -> Option<(Vec3, Option<usize>)> {
    let area = level.floor;
    if p.xz().cmplt(area.min.xz()).any() || p.xz().cmpgt(area.max.xz()).any() {
        return None;
    }
    let mut y = area.top(p.z);
    let mut on = None;
    for (index, solid) in level.solids.iter().enumerate() {
        let top = solid.top(p.z);
        if solid.slope() <= MAX_SLOPE
            && solid.overlaps(p.xz(), 0.003)
            && top <= p.y + 0.045
            && top >= y
        {
            y = top;
            on = Some(index);
        }
    }
    (p.y - y <= 0.13).then_some((vec3(p.x, y, p.z), on))
}

fn surface(level: &Level, p: Vec3, on: Option<usize>) -> Option<(&'static dust::DustSpec, f32)> {
    if on.is_none() && level.pads[1].overlaps(p.xz(), 0.001) {
        return None;
    }
    if on.is_some_and(|i| i >= level.workshop || level.solids[i].rise == 0.) {
        // Стенды, стальные образцы, ступени и чистые покрытия.
        return None;
    }
    if on.is_none() && level.pads[0].overlaps(p.xz(), 0.001) {
        Some((&DIRT, 1.))
    } else {
        Some((&GRAVEL, 0.45))
    }
}

impl System {
    const fn seed() -> u32 {
        (WORLD_SEED as u32) ^ 0x9E37_79B9 | 1
    }

    pub(crate) fn reset(&mut self) {
        self.reset_smoke();
        self.reset_dust();
        self.contacts = Contacts::default();
        self.rng = Self::seed();
        self.time = 0.;
        self.vertices.clear();
        self.gather.clear();
    }

    pub(crate) fn apply(&mut self, options: Options) {
        if !options.smoke {
            self.reset_smoke();
        }
        if !options.dust {
            self.reset_dust();
        }
    }

    fn reset_smoke(&mut self) {
        self.smoke.reset();
    }

    fn reset_dust(&mut self) {
        self.dust.clear();
        self.dust_head = 0;
        self.contacts = Contacts::default();
        self.rng = Self::seed();
    }

    pub(crate) fn tick(
        &mut self,
        level: &Level,
        frame: Contact,
        sun: Sun,
        cloud: f32,
        options: Options,
    ) {
        if !options.enabled() {
            if self.time != 0. {
                self.reset();
            }
            return;
        }
        self.time += DT;
        let wind = dust::wind_now(WORLD_SEED, self.time);
        if options.smoke && frame.pose.feet.distance_squared(SOURCE) < 24. * 24. {
            let air = smoke::Air::from_sky(sun.direction().y, cloud, 0., 0.);
            let flow = 0.085 * options.smoke_power as f32 * DT;
            self.smoke.emit(
                SOURCE,
                vec3(0., 0.2, 1.).normalize(),
                flow,
                720.,
                flow * 0.024,
                DT,
                Vec3::ZERO,
                air,
            );
            self.smoke.update(DT, wind, air);
        } else if !self.smoke.parts.is_empty() {
            self.reset_smoke();
        }
        if !options.dust {
            if !self.dust.is_empty()
                || self.contacts.planted.is_some()
                || self.contacts.stride != 0.
            {
                self.reset_dust();
            }
            return;
        }
        let (positions, impact, right) = self.contacts.sample(frame);
        let v = (frame.pose.feet - frame.before.feet).xz() / DT;
        let velocity = vec3(v.x, 0., v.y);
        let height = frame.pose.height * 0.5;
        let air = Air {
            wind,
            car_pos: frame.pose.feet + Vec3::Y * height,
            car_vel: velocity,
            fwd: vec3(-right.z, 0., right.x),
            right,
            half: vec3(0.32, height, 0.22),
            time: self.time,
        };
        let mut i = 0;
        while i < self.dust.len() {
            let p = &mut self.dust[i];
            let ground = |x, z| level.ground(vec2(x, z), 0.003, p.pos.y + 0.08, MAX_SLOPE);
            let u = dust::air_velocity(p.pos, &air, ground(p.pos.x, p.pos.z), &PHYS);
            let ceiling = p.pos.y + 0.08;
            if dust::step(
                p,
                u,
                |x, z| level.ground(vec2(x, z), 0.003, ceiling, MAX_SLOPE),
                &PHYS,
                DT,
            ) {
                i += 1;
            } else {
                self.dust.swap_remove(i);
                if self.dust_head >= self.dust.len() {
                    self.dust_head = 0;
                }
            }
        }
        for point in positions.into_iter().flatten() {
            if let Some((point, on)) = support(level, point)
                && let Some((spec, density)) = surface(level, point, on)
            {
                let amount = ((1. + impact * 0.62) * density * options.dust_power as f32)
                    .round()
                    .clamp(1., 18.) as usize;
                // Отношение силы контакта к бегу подано в параметр начального
                // разброса RallyNVX. Уравнения движения после выброса общие.
                let slide = (impact / 9.).min(1.5);
                for _ in 0..amount {
                    let p = dust::emit(point, slide, velocity, right, spec, &mut self.rng);
                    if self.dust.len() < DUST_CAP {
                        self.dust.push(p);
                    } else {
                        self.dust[self.dust_head] = p;
                        self.dust_head = (self.dust_head + 1) % DUST_CAP;
                    }
                }
            }
        }
    }

    pub(crate) fn build(&mut self, pose: Pose, options: Options) -> &[Vertex] {
        self.vertices.clear();
        self.gather.clear();
        if options.smoke {
            self.smoke.collect(&mut self.gather);
        }
        if options.dust {
            self.gather.extend(
                self.dust
                    .iter()
                    .map(|grain| {
                        let mut puff = dust::render(grain);
                        // Отпечаток ботинка меньше следа колеса. Масштаб применяется
                        // только к видимому билборду, size0 и шаг взяты из эталона.
                        puff.size *= 0.52;
                        puff
                    })
                    .filter(|p| p.alpha > 0.004),
            );
        }
        let cap = [36, 76, 144][options.quality];
        let heading = Quat::from_rotation_y(pose.yaw) * Quat::from_rotation_x(-pose.pitch);
        let right = heading * Vec3::X;
        let up = heading * Vec3::Y;
        let view = heading * Vec3::Z;
        let coverage = |p: &Billboard| {
            let depth = (p.pos - pose.camera).dot(view).max(0.35);
            (p.size / depth).powi(2)
        };
        self.gather
            .retain(|p| (p.pos - pose.camera).dot(view) + p.size > 0.08);
        let budget = [0.26, 0.50, 1.10][options.quality];
        if self.gather.len() > cap || self.gather.iter().map(coverage).sum::<f32>() > budget {
            let rank = |p: &Billboard| p.alpha / (0.25 + coverage(p));
            self.gather
                .sort_unstable_by(|a, b| rank(b).total_cmp(&rank(a)));
            // Дым и пыль конкурируют только внутри одного типа. Прозрачный
            // слой ограничен по покрытию, а модель продолжает считать все частицы.
            let mut used = [0.; 2];
            let mut visible = 0;
            let share = if options.smoke && options.dust {
                0.5
            } else {
                1.
            };
            self.gather.retain(|p| {
                let key = usize::from(p.kind == 2.);
                let area = coverage(p);
                if visible >= cap || (used[key] > 0. && used[key] + area > budget * share) {
                    return false;
                }
                used[key] += area;
                visible += 1;
                true
            });
        }
        self.gather.sort_unstable_by(|a, b| {
            (b.pos - pose.camera)
                .dot(view)
                .total_cmp(&(a.pos - pose.camera).dot(view))
        });
        for p in &self.gather {
            let seed = (p.seed * 65535.) as u32;
            let turn = p.seed * std::f32::consts::TAU + p.age * 0.6;
            let (s, c) = turn.sin_cos();
            let x = (right * c + up * s) * (p.size * 0.5);
            let y = (up * c - right * s) * (p.size * 0.5);
            let alpha = p.alpha;
            let quad = [
                vec2(-1., -1.),
                vec2(1., -1.),
                vec2(1., 1.),
                vec2(-1., -1.),
                vec2(1., 1.),
                vec2(-1., 1.),
            ];
            for uv in quad {
                self.vertices.push(Vertex {
                    position: (p.pos + x * uv.x + y * uv.y).to_array(),
                    normal: uv.extend(alpha).to_array(),
                    color: p.color,
                    material: MATERIAL | (seed << 8) | ((p.kind as u32) << 24),
                });
            }
        }
        &self.vertices
    }
}
