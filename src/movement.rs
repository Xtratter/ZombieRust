//! Визуальная поза на фиксированном шаге. В симуляцию данные не возвращаются.
use crate::{
    level::{Level, MAX_SLOPE},
    sim::{DT, Player, Pose, STAND},
};
#[cfg(test)]
mod body_check;
#[cfg(test)]
mod check;
mod parts;
#[cfg(test)]
pub(crate) mod route;
pub(crate) mod upper;

use glam::{Quat, Vec2, Vec3, Vec3Swizzles, vec3};

const WIDTH: f32 = 0.095;
const LENGTH: f32 = 0.18;
const ANKLE: f32 = 0.10;
const HIP: f32 = 0.86;
const LEG: f32 = 0.398;
const UP: f32 = 0.18;
const DOWN: f32 = 0.19;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub gait: bool,
    pub feet: bool,
    pub body: bool,
    pub body_power: u8,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            gait: false,
            feet: false,
            body: false,
            body_power: 2,
        }
    }
}

impl Options {
    #[cfg(test)]
    pub const ON: Self = Self {
        gait: true,
        feet: true,
        body: false,
        body_power: 2,
    };
    #[cfg(test)]
    pub(crate) const WITH_BODY: Self = Self {
        body: true,
        ..Self::ON
    };

    pub fn for_camera(mut self, mode: crate::camera::Mode) -> Self {
        // Камере у глаз нужен базовый шаг, чтобы видимые ступни не скользили.
        self.gait |= mode == crate::camera::Mode::First;
        self
    }

    pub fn enabled(self) -> bool {
        self.gait || self.feet || self.body
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Foot {
    pub sole: Vec3,
    pub rotation: Quat,
    pub planted: bool,
}

impl Foot {
    pub fn ankle(self, height: f32) -> Vec3 {
        self.sole + self.rotation * Vec3::Y * (ANKLE * height / STAND)
    }

    fn flat(sole: Vec3, yaw: f32) -> Self {
        Self {
            sole,
            rotation: Quat::from_rotation_y(yaw),
            planted: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Rig {
    pub feet: [Foot; 2],
    pub height: f32,
    pub hip_drop: f32,
    pub arm_swing: f32,
    pub sway: f32,
    pub twist: f32,
    pub knee_out: f32,
    pub hip_span: f32,
    pub lateral_guard: bool,
    pub(crate) upper: upper::Upper,
    pub(crate) pelvis_y: Option<f32>,
    pub(crate) follow: f32,
}

fn sideways(yaw: f32) -> Vec3 {
    let (s, c) = yaw.sin_cos();
    vec3(c, 0., -s)
}

fn neutral(pose: Pose, i: usize) -> Vec3 {
    let sign = i as f32 * 2. - 1.;
    pose.feet
        + sideways(pose.yaw) * (sign * 0.115)
        + Quat::from_rotation_y(pose.yaw) * Vec3::Z * 0.07
}

fn top(level: &Level, p: Vec2, ceiling: f32) -> Option<(f32, Vec3)> {
    let mut support = None;
    for b in std::iter::once(&level.floor)
        .chain(&level.pads)
        .chain(&level.solids)
    {
        if p.cmplt(b.min.xz()).any() || p.cmpgt(b.max.xz()).any() || b.slope() > MAX_SLOPE {
            continue;
        }
        let y = b.top(p.y);
        if y <= ceiling && support.is_none_or(|(h, _)| y >= h) {
            support = Some((y, vec3(0., 1., -b.rise / (b.max.z - b.min.z)).normalize()));
        }
    }
    support
}

fn corners() -> [Vec3; 4] {
    [
        vec3(-WIDTH, 0., -LENGTH),
        vec3(WIDTH, 0., -LENGTH),
        vec3(-WIDTH, 0., LENGTH),
        vec3(WIDTH, 0., LENGTH),
    ]
}

fn support(level: &Level, p: Vec3, yaw: f32) -> Option<Foot> {
    let ceiling = p.y + UP;
    let heading = Quat::from_rotation_y(yaw);
    let at = |q: Vec3| top(level, q.xz(), ceiling).filter(|(y, _)| *y >= p.y - DOWN);
    let main = at(p);
    let (height, normal) = main.or_else(|| {
        corners()
            .into_iter()
            .filter_map(|q| at(p + heading * q))
            .max_by(|a, b| a.0.total_cmp(&b.0))
    })?;
    let forward = heading * Vec3::Z;
    let right = normal.cross(forward).normalize();
    let rotation = Quat::from_mat3(&glam::Mat3::from_cols(right, normal, right.cross(normal)));
    let mut y = height;
    for q in corners() {
        let q = rotation * q;
        if let Some((floor, _)) = at(p + q) {
            y = y.max(floor - q.y);
        }
    }
    Some(Foot {
        sole: p.with_y(y),
        rotation,
        planted: true,
    })
}

fn rest(level: &Level, p: Vec3, yaw: f32, exact: bool) -> Foot {
    if exact {
        return support(level, p, yaw).unwrap_or_else(|| Foot::flat(p, yaw));
    }
    Foot {
        planted: true,
        ..Foot::flat(p, yaw)
    }
}

fn contact(level: &Level, p: Vec3, yaw: f32, aligned: bool) -> Foot {
    let Some(mut foot) = support(level, p, yaw) else {
        return Foot::flat(p, yaw);
    };
    if !aligned {
        foot.rotation = Quat::from_rotation_y(yaw);
        foot.sole.y = corners()
            .into_iter()
            .filter_map(|q| top(level, (p + foot.rotation * q).xz(), p.y + UP).map(|v| v.0))
            .fold(foot.sole.y.min(p.y + UP), f32::max);
    }
    foot
}

fn clear_foot(level: &Level, foot: &mut Foot, ceiling: f32) {
    let floor = corners()
        .into_iter()
        .filter_map(|corner| {
            let q = foot.rotation * corner;
            top(level, (foot.sole + q).xz(), ceiling).map(|(height, _)| height - q.y)
        })
        .fold(foot.sole.y, f32::max);
    foot.sole.y = floor;
}

#[derive(Clone, Copy)]
struct Swing {
    origin: Foot,
    target: Foot,
    elapsed: f32,
    duration: f32,
    lift: f32,
}

impl Swing {
    fn progress(self) -> f32 {
        (self.elapsed / self.duration).min(1.)
    }
}

#[derive(Clone, Copy)]
struct Cadence {
    interval: f32,
    stance: f32,
    running: bool,
}

impl Cadence {
    fn new(speed: f32, local: Vec2, lateral: bool, height: f32) -> Self {
        let stride = if speed <= 1.65 {
            (0.32 + speed * 0.27)
                * if lateral {
                    0.72
                } else if local.y < 0. {
                    0.86
                } else {
                    1.
                }
        } else {
            (0.66 + speed * 0.125) * if lateral { 0.79 } else { 1. }
        };
        let interval = (stride * (height / STAND).sqrt() / speed.max(0.35)).clamp(0.185, 0.69);
        let running = speed > 1.65;
        let stance = if running {
            (0.46 - 0.035 * (speed - 1.65) - if lateral { 0.06 } else { 0. }).clamp(0.24, 0.45)
        } else {
            0.56
        };
        Self {
            interval,
            stance,
            running,
        }
    }
}

#[derive(Default)]
pub struct Animator {
    current: Option<Rig>,
    previous: Option<Rig>,
    swing: [Option<Swing>; 2],
    next: usize,
    delay: f32,
    lateral: bool,
    grounded: bool,
    stopped: u8,
    compression: f32,
    spring: f32,
    options: Options,
    previous_speed: f32,
    visual_ground: Option<f32>,
    body_velocity: Vec3,
}

impl Animator {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn sync(&mut self) {
        self.previous = self.current;
    }

    pub fn step(
        &mut self,
        level: &Level,
        old: Pose,
        velocity_y: f32,
        p: &Player,
        options: Options,
        reset: bool,
    ) {
        if !options.enabled() && !self.body_fading() {
            if self.current.is_some() {
                self.reset();
            }
            return;
        }
        let mut pose = p.pose;
        let delta = pose.feet - old.feet;
        let discontinuity = reset || delta.length_squared() > 0.6 * 0.6;
        if discontinuity || options.gait != self.options.gait || options.feet != self.options.feet {
            self.reset();
        }
        self.options = options;
        let fresh = self.current.is_none();
        let mut rig = self.current.unwrap_or(Rig {
            feet: [0, 1].map(|i| {
                let p = neutral(pose, i);
                if options.gait {
                    contact(level, p, pose.yaw, options.feet)
                } else {
                    rest(level, p, pose.yaw, options.feet)
                }
            }),
            height: if options.gait {
                old.height
            } else {
                pose.height
            },
            hip_drop: 0.,
            arm_swing: 0.,
            sway: 0.,
            twist: 0.,
            knee_out: if options.gait { 0.13 } else { 0. },
            hip_span: 0.115,
            lateral_guard: false,
            upper: upper::Upper::default(),
            pelvis_y: None,
            follow: 0.,
        });
        self.previous = Some(rig);
        // Коллизия может присесть на один такт у ступени. Размеры меша
        // переходят к новой высоте с конечной скоростью, независимо от камеры.
        rig.height += if options.gait {
            (pose.height - rig.height).clamp(-0.055, 0.055)
        } else {
            pose.height - rig.height
        };
        pose.height = rig.height;
        let landed = p.grounded && !self.grounded && !fresh;
        self.grounded = p.grounded;
        if landed {
            self.swing = [None; 2];
            self.delay = 0.;
            self.spring += (-velocity_y * 0.37).clamp(0., 1.55);
        }
        self.spring -= (124. * self.compression + 19. * self.spring) * DT;
        self.compression = (self.compression + self.spring * DT).clamp(0., 0.105);
        let base = self.visual_ground.get_or_insert(pose.feet.y);
        if p.grounded && options.gait {
            *base += (pose.feet.y - *base).clamp(-0.034, 0.024);
        } else {
            *base = pose.feet.y;
        }
        rig.hip_drop = if options.gait {
            pose.feet.y - *base + 0.034
        } else {
            0.
        };
        rig.hip_drop += self.compression;
        let velocity = if discontinuity {
            Vec3::ZERO
        } else {
            delta.with_y(0.) / DT
        };
        let cadence_blend =
            ((velocity.length() - 2.5) / 4.2).clamp(0., 1.) * f32::from(options.gait);
        if options.gait {
            rig.follow += (cadence_blend * 0.52 - rig.follow) * 0.20;
            rig.hip_drop += rig.follow * 0.13;
            // Подготавливаем сгибание до спуска передней стопы с края.
            if p.grounded && pose.feet.y > 0.075 && (0.18..2.5).contains(&velocity.length()) {
                let ahead = pose.feet + velocity * 0.16;
                if let Some((floor, _)) = top(level, ahead.xz(), pose.feet.y + UP) {
                    rig.hip_drop += (pose.feet.y - floor).clamp(0., 0.17) * 0.40;
                }
            }
            let target = pose.feet.y - rig.hip_drop;
            let flight = if !p.grounded && p.velocity.y.abs() > 0.35 {
                delta.y
            } else {
                0.
            };
            let last = rig.pelvis_y.map_or(target, |last| last + flight);
            rig.pelvis_y = Some(last + (target - last).clamp(-0.043, 0.030));
        }
        let knee_target = (0.13 + 0.18 * cadence_blend) * f32::from(options.gait);
        rig.knee_out += (knee_target - rig.knee_out) * 0.16;
        rig.hip_span += (0.115 + 0.009 * cadence_blend - rig.hip_span) * 0.20;
        let mut planting = [false; 2];
        if !p.grounded {
            self.swing = [None; 2];
            self.delay = 0.;
            for (i, foot) in rig.feet.iter_mut().enumerate() {
                let tuck = if options.gait {
                    let rise = (p.velocity.y * 0.019).clamp(0., 0.12);
                    let lead = if i == 0 { 0.09 } else { -0.06 };
                    Quat::from_rotation_y(pose.yaw) * vec3(0., rise, lead)
                } else {
                    Vec3::ZERO
                };
                let goal = neutral(pose, i) + tuck;
                *foot = Foot::flat(
                    (foot.sole + delta).lerp(goal, if fresh { 1. } else { 0.28 }),
                    pose.yaw,
                );
            }
        } else if options.gait {
            if !fresh {
                planting = self.walk(level, pose, delta, (pose.yaw - old.yaw).abs(), &mut rig);
            }
        } else {
            rig.feet = [0, 1].map(|i| rest(level, neutral(pose, i), pose.yaw, options.feet));
        }
        let phase = self
            .swing
            .into_iter()
            .enumerate()
            .fold(0., |sum, (i, swing)| {
                sum + swing.map_or(0., |s| {
                    s.progress().mul_add(std::f32::consts::PI, 0.).sin() * sign(i)
                })
            });
        rig.arm_swing += (phase * 0.20 - rig.arm_swing) * 0.22;
        rig.sway += (-phase * 0.022 - rig.sway) * 0.24;
        rig.twist += (phase * 0.053 - rig.twist) * 0.20;
        if options.gait {
            stabilize(&mut rig, level, pose, p.grounded);
            for i in 0..2 {
                if planting[i] {
                    rig.feet[i].planted = true;
                }
            }
        }
        if options.gait {
            rig.pelvis_y = Some(rig.pelvis(pose).y);
        }
        let acceleration = if fresh {
            Vec3::ZERO
        } else {
            (velocity - self.body_velocity) / DT
        };
        self.body_velocity = velocity;
        let turn = if discontinuity {
            0.
        } else {
            pose.yaw - old.yaw
        };
        let turn = turn.sin().atan2(turn.cos()).clamp(-0.26, 0.26);
        let power = if options.body {
            f32::from(options.body_power) * 0.25
        } else {
            0.
        };
        rig.upper = rig.upper.tick(
            rig,
            pose,
            (velocity, acceleration, turn),
            self.compression,
            power,
        );
        if fresh || reset {
            self.previous = Some(rig);
        }
        self.current = Some(rig);
    }

    fn walk(
        &mut self,
        level: &Level,
        pose: Pose,
        delta: Vec3,
        yaw_step: f32,
        rig: &mut Rig,
    ) -> [bool; 2] {
        let velocity = delta.with_y(0.) / DT;
        let speed = velocity.length();
        let moving = speed > 0.10;
        let heading = Quat::from_rotation_y(pose.yaw);
        let local = (heading.conjugate() * velocity).xz();
        self.lateral = local.x.abs() > local.y.abs() * if self.lateral { 1.08 } else { 1.32 };
        rig.lateral_guard = local.x.abs()
            > local.y.abs() * if rig.lateral_guard { 0.55 } else { 0.70 }
            && local.x.abs() > 0.18
            && yaw_step < 0.019;
        let accelerating = (speed - self.previous_speed) / DT;
        let starting = self.stopped > 3 || self.previous_speed < 0.12;
        self.previous_speed = speed;
        self.stopped = if moving {
            0
        } else {
            self.stopped.saturating_add(1)
        };
        let gait = Cadence::new(speed, local, self.lateral, pose.height);
        self.delay = (self.delay - DT).max(0.).min(gait.interval);
        if starting && moving && rig.lateral_guard && self.swing.iter().all(Option::is_none) {
            self.next = usize::from(local.x > 0.);
        }
        let twist = |f: Foot| (f.rotation * Vec3::Z).dot(heading * Vec3::Z) < 0.95;
        let settle = (0..2).find(|&i| {
            self.swing[i].is_none()
                && (!rig.feet[i].planted
                    || twist(rig.feet[i])
                    || (self.stopped == 6
                        && rig.feet[i].sole.xz().distance(neutral(pose, i).xz()) > 0.13))
        });
        let early = moving
            .then(|| {
                (0..2)
                    .filter(|&i| self.swing[i].is_none() && rig.feet[i].planted)
                    .map(|i| (i, rig.feet[i].sole.xz().distance(neutral(pose, i).xz())))
                    .filter(|&(_, distance)| distance > 0.52 * pose.height / STAND)
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(i, _)| i)
            })
            .flatten();
        if let Some(i) = early
            && !gait.running
            && let Some(swing) = &mut self.swing[1 - i]
        {
            swing.duration = swing.duration.min(swing.elapsed + 0.095);
        }
        let side = if moving {
            early.unwrap_or(self.next)
        } else {
            settle.unwrap_or(self.next)
        };
        let free = self.swing[side].is_none();
        if free
            && (self.delay <= 0.0001 || early.is_some())
            && (moving || settle.is_some())
            && (gait.running || self.swing[1 - side].is_none())
        {
            let duration = if !rig.feet[side].planted && !rig.feet[1 - side].planted {
                0.09
            } else if moving {
                (2. * gait.interval * (1. - gait.stance)).max(0.12)
            } else {
                0.22
            };
            let origin = rig.feet[side];
            self.swing[side] = Some(Swing {
                origin,
                target: origin,
                elapsed: 0.,
                duration,
                lift: if moving {
                    (0.09 + speed * 0.010).min(0.18)
                } else {
                    0.064
                },
            });
            self.delay = if moving {
                gait.interval
            } else {
                duration + 0.025
            };
            self.next = 1 - side;
        }
        let mut recovering = None;
        if !gait.running && rig.feet.iter().all(|f| !f.planted) {
            let at = [0, 1].map(|i| contact(level, rig.feet[i].sole, pose.yaw, self.options.feet));
            let lift = [0, 1].map(|i| {
                if at[i].planted {
                    rig.feet[i].sole.distance(at[i].sole)
                } else {
                    f32::INFINITY
                }
            });
            let i = usize::from(lift[1] < lift[0]);
            if lift[i].is_finite() {
                recovering = Some((i, at[i]));
            }
        }
        let previous = rig.feet;
        let mut plant = [false; 2];
        for i in 0..2 {
            if let Some((index, goal)) = recovering
                && index == i
            {
                let mut foot = rig.feet[i];
                let shift = goal.sole - foot.sole;
                foot.sole += shift.clamp_length_max(0.030);
                foot.rotation = foot.rotation.slerp(goal.rotation, 0.42);
                plant[i] = shift.length_squared() <= 0.0009
                    && foot.rotation.dot(goal.rotation).abs() >= 0.998;
                if plant[i] {
                    self.swing[i] = None;
                }
                rig.feet[i] = foot;
                continue;
            }
            let Some(mut swing) = self.swing[i] else {
                continue;
            };
            swing.elapsed += DT;
            let phase = swing.progress();
            let remaining = (swing.duration - swing.elapsed).max(0.);
            let direction = velocity.normalize_or_zero();
            let deceleration = if accelerating < -0.6 {
                accelerating.max(-29.)
            } else {
                0.
            };
            let horizon = remaining + gait.interval * gait.stance;
            let travel_time = if deceleration < 0. {
                horizon.min(speed / -deceleration)
            } else {
                horizon
            };
            let reach = (speed * travel_time + 0.5 * deceleration * travel_time.powi(2)).max(0.);
            let mut goal = neutral(pose, i)
                + direction * reach.min(speed * remaining + 0.44 * pose.height / STAND);
            // При приставном шаге ведомая стопа остаётся по свою сторону опоры.
            // Это ограничение цели, а не сдвиг уже поставленной ноги.
            if rig.lateral_guard && phase > 0.40 {
                let axis = sideways(pose.yaw) * sign(i);
                let separation = (goal - previous[1 - i].sole).dot(axis);
                // На диагонали часть поправки идёт вдоль пути, сохраняя
                // минимальную ширину по корпусу без лишнего бокового выноса.
                let along = direction * axis.dot(direction).signum();
                let diagonal = (1. - local.x.abs() / speed.max(0.1)) * 1.5;
                let correction = axis.lerp(along, diagonal.clamp(0., 0.53));
                goal += correction
                    * ((0.228 - separation).max(0.) / correction.dot(axis).max(0.45))
                    * ((phase - 0.40) / 0.28).min(1.);
            }
            let target = contact(level, goal, pose.yaw, self.options.feet);
            if swing.elapsed <= DT {
                swing.target = target;
            } else {
                swing.target.sole +=
                    (target.sole - swing.target.sole).clamp_length_max(0.063 + speed * DT * 0.5);
                swing.target.rotation = swing.target.rotation.slerp(target.rotation, 0.28);
                swing.target.planted = target.planted;
            }
            let smooth = phase * phase * (3. - 2. * phase);
            let mut foot = Foot {
                sole: swing.origin.sole.lerp(swing.target.sole, smooth),
                rotation: swing.origin.rotation.slerp(swing.target.rotation, smooth),
                planted: false,
            };
            let lift_phase = ((phase - 0.045) / 0.955).max(0.);
            let arc = (std::f32::consts::PI * lift_phase).sin().max(0.);
            foot.sole.y += swing.lift * arc;
            // При подъёме первым освобождается носок. К контакту подошва
            // возвращается к плоскости опоры.
            let roll = (0.18 * arc * (0.75 - phase)).clamp(-0.035, 0.093);
            let pivot = if roll >= 0. { -LENGTH } else { LENGTH };
            let edge = foot.sole + foot.rotation * vec3(0., 0., pivot);
            foot.rotation *= Quat::from_rotation_x(-roll);
            foot.sole = edge - foot.rotation * vec3(0., 0., pivot);
            let max_motion = 0.040 + 1.52 * speed * DT;
            let intended = (foot.sole - previous[i].sole).clamp_length_max(max_motion);
            foot.sole = previous[i].sole + intended;
            if !gait.running && pose.feet.y > 0.075 {
                let descent = 0.034 + speed * DT * 0.38;
                foot.sole.y = foot.sole.y.max(previous[i].sole.y - descent);
            }
            foot.rotation = previous[i].rotation.slerp(foot.rotation, 0.50);
            restrict_swing(&mut foot, pose, i, 0.027 + speed * DT * 0.55);
            clear_foot(level, &mut foot, pose.feet.y + UP);
            let final_contact = if phase >= 1. {
                Some(contact(
                    level,
                    foot.sole.with_y(pose.feet.y),
                    pose.yaw,
                    self.options.feet,
                ))
            } else {
                None
            };
            if let Some(landing) = final_contact
                && landing.planted
                && foot.sole.y - landing.sole.y <= 0.031
            {
                foot.sole.y = landing.sole.y;
                foot.rotation = landing.rotation;
                plant[i] = true;
                self.swing[i] = None;
            } else {
                if phase >= 1. && swing.elapsed > swing.duration + 0.1 {
                    swing.origin = foot;
                    swing.target = final_contact.unwrap_or(swing.target);
                    swing.elapsed = 0.;
                    swing.duration = 0.12;
                    swing.lift = 0.02;
                }
                self.swing[i] = Some(swing);
            }
            rig.feet[i] = foot;
        }
        plant
    }

    pub fn body_fading(&self) -> bool {
        self.current.is_some_and(|r| r.upper.weight > 0.)
    }

    pub fn sample(&self, level: &Level, pose: Pose, alpha: f32) -> Option<Rig> {
        let now = self.current?;
        let old = self.previous.unwrap_or(now);
        Some(sample_pair(
            level,
            pose,
            old,
            now,
            alpha,
            self.options,
            self.grounded,
        ))
    }
}

pub(crate) fn sample_pair(
    level: &Level,
    pose: Pose,
    old: Rig,
    now: Rig,
    alpha: f32,
    options: Options,
    grounded: bool,
) -> Rig {
    let mut rig = Rig {
        feet: [0, 1].map(|i| Foot {
            sole: old.feet[i].sole.lerp(now.feet[i].sole, alpha),
            rotation: old.feet[i].rotation.slerp(now.feet[i].rotation, alpha),
            planted: now.feet[i].planted && (old.feet[i].planted || alpha >= 0.999),
        }),
        height: old.height + (now.height - old.height) * alpha,
        hip_drop: old.hip_drop + (now.hip_drop - old.hip_drop) * alpha,
        arm_swing: old.arm_swing + (now.arm_swing - old.arm_swing) * alpha,
        sway: old.sway + (now.sway - old.sway) * alpha,
        twist: old.twist + (now.twist - old.twist) * alpha,
        knee_out: old.knee_out + (now.knee_out - old.knee_out) * alpha,
        hip_span: old.hip_span + (now.hip_span - old.hip_span) * alpha,
        lateral_guard: old.lateral_guard && now.lateral_guard,
        upper: old.upper.mix(now.upper, alpha),
        pelvis_y: match (old.pelvis_y, now.pelvis_y) {
            (Some(a), Some(b)) => Some(a + (b - a) * alpha),
            (_, b) => b,
        },
        follow: old.follow + (now.follow - old.follow) * alpha,
    };
    if options.gait {
        if alpha < 0.999 {
            let dimensions = Pose {
                height: rig.height,
                ..pose
            };
            stabilize(&mut rig, level, dimensions, grounded);
        }
    } else if options.feet {
        for foot in &mut rig.feet {
            if !foot.planted {
                clear_foot(
                    level,
                    foot,
                    if grounded {
                        pose.feet.y + UP
                    } else {
                        foot.sole.y + 0.07
                    },
                );
            }
        }
    }
    rig
}

fn sign(i: usize) -> f32 {
    i as f32 * 2. - 1.
}

fn restrict_swing(foot: &mut Foot, pose: Pose, side: usize, correction: f32) {
    let point = neutral(pose, side).xz();
    let delta = foot.sole.xz() - point;
    let q = point
        + delta
        + (delta.clamp_length_max(0.54 * (pose.height / STAND)) - delta)
            .clamp_length_max(correction);
    foot.sole.x = q.x;
    foot.sole.z = q.y;
}

fn stabilize(rig: &mut Rig, level: &Level, pose: Pose, grounded: bool) {
    let right = sideways(pose.yaw);
    let one = [!rig.feet[0].planted, !rig.feet[1].planted];
    let movable = one.into_iter().filter(|v| *v).count();
    let lateral = (rig.feet[1].sole - rig.feet[0].sole).dot(right);
    if movable != 0 && rig.lateral_guard {
        let shift = right * (0.222 - lateral).max(0.) / movable as f32;
        for (i, foot) in rig.feet.iter_mut().enumerate() {
            if one[i] {
                foot.sole += shift * sign(i);
            }
        }
    }
    if grounded {
        for (i, foot) in rig.feet.iter_mut().enumerate() {
            if one[i] {
                clear_foot(level, foot, pose.feet.y + UP);
            }
        }
    }
    if !parts::intersect(*rig, pose) {
        return;
    }
    let base = *rig;
    for (outward, bend) in [
        (0.017_f32, 0.28),
        (0.035, 0.42),
        (0.060, 0.60),
        (0.10, 0.78),
        (0.17, 0.92),
    ] {
        let mut candidate = base;
        candidate.knee_out = candidate.knee_out.max(bend);
        candidate.hip_span = candidate.hip_span.max((0.115 + outward * 0.35).min(0.151));
        candidate.twist *= 0.5;
        for (i, foot) in candidate.feet.iter_mut().enumerate() {
            if one[i] {
                foot.sole += right * (sign(i) * outward);
                if grounded {
                    clear_foot(level, foot, pose.feet.y + UP);
                }
            }
        }
        *rig = candidate;
        if !parts::intersect(candidate, pose) {
            break;
        }
    }
}

fn knee(hip: Vec3, ankle: Vec3, forward: Vec3, outward: Vec3, bias: f32, length: f32) -> Vec3 {
    let n = (ankle - hip).normalize_or_zero();
    let distance = hip.distance(ankle);
    let primary = (forward - n * forward.dot(n)).normalize_or_zero();
    // Боковая поправка ортогональна основной плоскости сгиба.
    // Держим её длину у вырожденных осей, чтобы направление не переворачивалось.
    let side = outward - n * outward.dot(n) - primary * outward.dot(primary);
    let bend = (primary + side * bias).normalize_or_zero();
    let height = (length * length - distance * distance * 0.25)
        .max(0.)
        .sqrt();
    (hip + ankle) * 0.5 + bend * height
}

impl Rig {
    pub fn pelvis(self, pose: Pose) -> Vec3 {
        let scale = self.height / STAND;
        let right = sideways(pose.yaw);
        let hips = sideways(pose.yaw + self.twist) * self.hip_span;
        let ankles = self.feet.map(|foot| foot.ankle(self.height));
        let mut center = (pose.feet + right * self.sway).xz();
        let centers = [ankles[0].xz() + hips.xz(), ankles[1].xz() - hips.xz()];
        let midpoint = (centers[0] + centers[1]) * 0.5;
        center += (midpoint - center).clamp_length_max(0.29) * self.follow;
        let limit = (2. * LEG - 0.025) * scale;
        let radius = limit * 0.82;
        // Выбираем центр в области досягаемости обеих опор. Горизонтальная
        // поправка применяется к визуальному тазу.
        for _ in 0..2 {
            for target in centers {
                center = target + (center - target).clamp_length_max(radius);
            }
        }
        let axis = right.xz();
        let left = self.feet[0].sole.xz().dot(axis) + 0.028;
        let right = self.feet[1].sole.xz().dot(axis) - 0.028;
        if self.lateral_guard && left <= right {
            let at = center.dot(axis);
            center += axis * (at.clamp(left, right) - at);
        }
        let mut highest = f32::INFINITY;
        let mut lowest = f32::NEG_INFINITY;
        for i in 0..2 {
            let horizontal = center.distance_squared(centers[i]);
            let vertical = (limit * limit - horizontal).max(0.).sqrt();
            highest = highest.min(ankles[i].y + vertical);
            lowest = lowest.max(ankles[i].y - vertical);
        }
        let wanted = self.pelvis_y.unwrap_or(pose.feet.y - self.hip_drop) + HIP * scale;
        let y = wanted.min(highest).max(lowest.min(highest));
        vec3(center.x, y - HIP * scale, center.y)
    }

    pub fn leg(self, pose: Pose, pelvis: Vec3, i: usize) -> [Vec3; 3] {
        let side = sideways(pose.yaw + self.twist);
        let hip = pelvis + side * (sign(i) * self.hip_span) + Vec3::Y * (HIP * self.height / STAND);
        let ankle = self.feet[i].ankle(self.height);
        let forward = Quat::from_rotation_y(pose.yaw) * Vec3::Z;
        [
            hip,
            knee(
                hip,
                ankle,
                forward,
                side * sign(i),
                self.knee_out,
                LEG * self.height / STAND,
            ),
            ankle,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        replay::scenarios,
        sim::{Clock, Command, Profile},
    };
    use std::time::Duration;

    #[test]
    fn movement_matches_input_replay_at_three_rates() {
        let level = Level::with_workshop();
        for profile in [Profile::A, Profile::B] {
            for (case, name) in scenarios::NAMES.into_iter().enumerate() {
                let mut reference = scenarios::spawn(&level, case);
                reference.profile = profile;
                let mut trace = 0;
                for t in 0..420 {
                    reference.step(&level, scenarios::command(case, t));
                    trace = scenarios::trace(trace, &reference);
                }
                let mut peak_slip = 0.0_f32;
                let mut peak_inside = 0.0_f32;
                let mut peak_knee = 0.0_f32;
                let mut peak_extension = 0.0_f32;
                let mut knee_tick = 0;
                let mut steps = 0;
                for (hz, options) in [30, 60, 120].into_iter().flat_map(|hz| {
                    [Options::ON, Options::WITH_BODY]
                        .into_iter()
                        .map(move |options| (hz, options))
                }) {
                    let mut motion = Animator::default();
                    let mut clock = Clock::default();
                    let mut p = scenarios::spawn(&level, case);
                    p.profile = profile;
                    let mut sum = 0;
                    let mut last_pose = p.pose;
                    let mut last = None::<Rig>;
                    let mut last_knee = None::<[Vec3; 2]>;
                    for frame in 1..=7 * hz {
                        let time = |f| f * 1_000_000_000u64 / hz;
                        let n = clock.advance(Duration::from_nanos(time(frame) - time(frame - 1)));
                        for tick in clock.tick - n as u64..clock.tick {
                            last_pose = p.pose;
                            let vy = p.velocity.y;
                            p.step(&level, scenarios::command(case, tick));
                            motion.step(&level, last_pose, vy, &p, options, false);
                            sum = scenarios::trace(sum, &p);
                            let rig = motion.sample(&level, p.pose, 1.).unwrap();
                            if !p.grounded {
                                assert!(rig.feet.iter().all(|f| !f.planted));
                            }
                            if let Some(prev) = last {
                                for (a, b) in prev.feet.into_iter().zip(rig.feet) {
                                    if a.planted && b.planted {
                                        peak_slip =
                                            peak_slip.max(a.sole.xz().distance(b.sole.xz()));
                                    }
                                    if !a.planted && b.planted && hz == 60 && !options.body {
                                        steps += 1;
                                    }
                                }
                            }
                            last = Some(rig);
                            let pelvis = rig.pelvis(p.pose);
                            let knees = [0, 1].map(|i| {
                                let [hip, knee, ankle] = rig.leg(p.pose, pelvis, i);
                                assert!(knee.is_finite());
                                peak_extension = peak_extension.max(
                                    (hip.distance(knee).max(knee.distance(ankle))
                                        - LEG * rig.height / STAND)
                                        .max(0.),
                                );
                                knee
                            });
                            if let Some(before) = last_knee {
                                let change = knees[0]
                                    .distance(before[0])
                                    .max(knees[1].distance(before[1]));
                                if change > peak_knee {
                                    peak_knee = change;
                                    knee_tick = tick;
                                }
                            }
                            last_knee = Some(knees);
                        }
                        let pose = last_pose.interpolate(p.pose, clock.alpha());
                        if let Some(rig) = motion.sample(&level, pose, clock.alpha()) {
                            for foot in rig.feet {
                                for corner in corners() {
                                    let q = foot.sole + foot.rotation * corner;
                                    if let Some((y, _)) = top(&level, q.xz(), pose.feet.y + UP) {
                                        peak_inside = peak_inside.max((y - q.y).max(0.));
                                    }
                                }
                            }
                        }
                    }
                    assert_eq!(clock.tick, 420);
                    assert_eq!(sum, trace, "{profile:?} {name} {hz}Hz");
                    assert_eq!(last.unwrap().upper.weight > 0., options.body);
                }
                println!(
                    "{profile:?} {name}: trace {trace:016x} steps {steps} slip {:.3}mm ground {:.3}mm knee {:.3}mm tick {knee_tick} reach {:.3}mm",
                    peak_slip * 1000.,
                    peak_inside * 1000.,
                    peak_knee * 1000.,
                    peak_extension * 1000.
                );
                assert!(
                    peak_extension < 0.02,
                    "{name} extends segment {peak_extension}"
                );
                assert!(peak_slip <= 0.02, "{name} support slips {peak_slip}");
                if case == 0 || case == 5 {
                    assert!(peak_inside <= 0.01, "{name} penetrates floor {peak_inside}");
                }
                if case == 4 {
                    assert!(steps < 6, "steps when blocked: {steps}");
                }
            }
        }
    }

    #[test]
    fn movement_support_release_and_reset() {
        let level = Level::with_workshop();
        let incline = support(&level, vec3(10., 0.32, 16.), 0.).unwrap();
        assert!(((incline.rotation * Vec3::Y).z - 0.158).abs() < 0.001);
        assert!(support(&level, vec3(11.62, 0.64, 13.4), 0.).is_none());
        let mut edge = Player::new(&level, 20. / 9.);
        edge.pose.feet = vec3(8.81, 0.64, 13.55);
        let mut edge_anim = Animator::default();
        for _ in 0..50 {
            let prev = edge.pose;
            let vy = edge.velocity.y;
            edge.step(
                &level,
                Command {
                    stick: -Vec2::X * 0.52,
                    ..Default::default()
                },
            );
            edge_anim.step(&level, prev, vy, &edge, Options::ON, false);
            if !edge.grounded {
                assert!(edge_anim.current.unwrap().feet.iter().all(|f| !f.planted));
            }
        }
        assert!(edge.pose.feet.x < 8.4 && edge.pose.feet.y < 0.03);
        let mut p = scenarios::spawn(&level, 5);
        let mut anim = Animator::default();
        for i in 0..145 {
            let old = p.pose;
            let vy = p.velocity.y;
            p.step(
                &level,
                Command {
                    jump: i == 1,
                    ..Default::default()
                },
            );
            anim.step(&level, old, vy, &p, Options::ON, false);
            if !p.grounded {
                assert!(anim.current.unwrap().feet.iter().all(|f| !f.planted));
            }
        }
        let old = p.pose;
        p.step(
            &level,
            Command {
                reset: true,
                ..Default::default()
            },
        );
        anim.step(&level, old, 0., &p, Options::ON, true);
        let rig = anim.sample(&level, p.pose, 0.).unwrap();
        assert!(
            rig.feet
                .iter()
                .all(|f| f.sole.distance(p.pose.feet) < 0.2 && f.planted)
        );
        anim.step(&level, p.pose, 0., &p, Options::default(), false);
        assert!(anim.sample(&level, p.pose, 1.).is_none());
    }
}

#[test]
fn knee_relative_to_pelvis_during_support_switch() {
    use crate::replay::scenarios;
    let level = Level::with_workshop();
    for (case, ticks) in [(0, 229..270), (2, 0..60)] {
        let mut player = scenarios::spawn(&level, case);
        let mut motion = Animator::default();
        let mut previous = None;
        let mut maximum = (0.0_f32, 0, false);
        for t in 0..ticks.end {
            let old = player.pose;
            let vy = player.velocity.y;
            player.step(&level, scenarios::command(case, t));
            motion.step(&level, old, vy, &player, Options::ON, false);
            let rig = motion.sample(&level, player.pose, 1.).unwrap();
            let pelvis = rig.pelvis(player.pose);
            let current = [0, 1].map(|i| {
                (
                    rig.leg(player.pose, pelvis, i)[1] - pelvis,
                    rig.feet[i].planted,
                )
            });
            if let Some(last) = previous {
                let last: [(Vec3, bool); 2] = last;
                if ticks.contains(&t) {
                    for (cur, prev) in current.into_iter().zip(last) {
                        let shift = cur.0.distance(prev.0);
                        if shift > maximum.0 {
                            maximum = (shift, t, cur.1 != prev.1);
                        }
                    }
                }
            }
            previous = Some(current);
        }
        println!(
            "KNEE {} {:.2} mm tick {} switched {}",
            scenarios::NAMES[case],
            maximum.0 * 1000.,
            maximum.1,
            maximum.2
        );
        assert!(maximum.0.is_finite());
    }
}
