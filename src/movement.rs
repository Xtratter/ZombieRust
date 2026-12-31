//! Визуальная поза на фиксированном шаге. В симуляцию данные не возвращаются.
use crate::{
    level::{Level, MAX_SLOPE},
    sim::{DT, Player, Pose, STAND},
};
mod parts;
pub(crate) use parts::Part;
#[cfg(test)]
mod check;

use glam::{Quat, Vec2, Vec3, Vec3Swizzles, vec3};

const WIDTH: f32 = 0.095;
const LENGTH: f32 = 0.18;
const ANKLE: f32 = 0.10;
const HIP: f32 = 0.86;
const LEG: f32 = 0.398;
const UP: f32 = 0.18;
const DOWN: f32 = 0.19;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Options {
    pub gait: bool,
    pub feet: bool,
}

impl Options {
    #[cfg(test)]
    pub const ON: Self = Self {
        gait: true,
        feet: true,
    };
    pub fn enabled(self) -> bool {
        self.gait || self.feet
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
    pub hip_drop: f32,
    pub arm_swing: f32,
    pub sway: f32,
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

#[derive(Clone, Copy, Debug)]
struct Swing {
    side: usize,
    origin: Foot,
    progress: f32,
    distance: f32,
    target: Vec3,
    lift: f32,
}

#[derive(Default)]
pub struct Animator {
    current: Option<Rig>,
    previous: Option<Rig>,
    swing: Option<Swing>,
    next: usize,
    grounded: bool,
    stopped: u8,
    compression: f32,
    spring: f32,
    options: Options,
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
        if !options.enabled() {
            if self.current.is_some() {
                self.reset();
            }
            return;
        }
        let pose = p.pose;
        let delta = pose.feet - old.feet;
        let travel = delta.xz().length();
        let yaw_delta = (pose.yaw - old.yaw).abs();
        if reset || options != self.options || delta.length_squared() > 0.6 * 0.6 {
            self.reset();
        }
        self.options = options;
        let fresh = self.current.is_none();
        let mut rig = self.current.unwrap_or(Rig {
            feet: [0, 1].map(|i| rest(level, neutral(pose, i), pose.yaw, options.feet)),
            hip_drop: 0.,
            arm_swing: 0.,
            sway: 0.,
        });
        self.previous = Some(rig);
        let landed = p.grounded && !self.grounded && !fresh;
        self.grounded = p.grounded;
        if landed {
            self.swing = None;
            self.spring += (-velocity_y * 0.37).clamp(0., 1.95);
        }
        self.spring -= (124. * self.compression + 19. * self.spring) * DT;
        self.compression = (self.compression + self.spring * DT).clamp(0., 0.105);
        rig.hip_drop = (if options.gait { 0.012 } else { 0. }) + self.compression;
        if fresh && p.grounded {
            self.stopped = 0;
        } else if !p.grounded {
            self.swing = None;
            for (i, f) in rig.feet.iter_mut().enumerate() {
                let tuck = if options.gait {
                    let rise = (p.velocity.y * 0.018).clamp(-0.02, 0.12);
                    let lead = if i == 0 { 0.09 } else { -0.06 };
                    Quat::from_rotation_y(pose.yaw) * vec3(0., rise.max(0.), lead)
                } else {
                    Vec3::ZERO
                };
                let mut air = Foot::flat(neutral(pose, i) + tuck, pose.yaw);
                if fresh {
                    air.sole = neutral(pose, i);
                } else {
                    // Сначала переносим стопу с телом, затем плавно убираем остаток шага.
                    air.sole = (f.sole + delta).lerp(air.sole, 0.35);
                }
                *f = air;
            }
        } else if options.gait {
            self.walk(level, pose, delta, yaw_delta, &mut rig);
        } else {
            rig.feet = [0, 1].map(|i| rest(level, neutral(pose, i), pose.yaw, true));
        }
        let step = self.swing.map_or(0., |s| {
            (s.progress * std::f32::consts::PI).sin() * (1. - 2. * s.side as f32)
        });
        rig.arm_swing += (step * 0.22 - rig.arm_swing) * 0.28;
        rig.sway += (-step * 0.026 - rig.sway) * 0.24;
        if travel > 0.001 {
            rig.hip_drop += step.abs() * 0.02;
        }
        if fresh || reset {
            self.previous = Some(rig);
        }
        self.current = Some(rig);
    }

    fn walk(&mut self, level: &Level, pose: Pose, delta: Vec3, yaw_delta: f32, rig: &mut Rig) {
        let travel = delta.xz().length();
        let angular = yaw_delta.min(0.35) * 0.18;
        let moving = travel > 0.0015 || angular > 0.003;
        self.stopped = if moving {
            0
        } else {
            self.stopped.saturating_add(1)
        };
        let direction = delta.with_y(0.).normalize_or_zero();
        let speed = travel / DT;
        let stride = (0.32 + speed * 0.043).clamp(0.33, 0.59);
        if self.swing.is_none() {
            let error = [0, 1].map(|i| rig.feet[i].sole.xz().distance(neutral(pose, i).xz()));
            let lagging = usize::from(error[1] > error[0]);
            let replant = (0..2).find(|&i| {
                !rig.feet[i].planted
                    && rest(level, neutral(pose, i), pose.yaw, self.options.feet).planted
            });
            let settle = self.stopped == 4 && error[lagging] > 0.12;
            if moving || replant.is_some() || settle {
                let side = if let Some(i) = replant {
                    i
                } else if error[lagging] > 0.26 || settle {
                    lagging
                } else {
                    self.next
                };
                self.swing = Some(Swing {
                    side,
                    origin: rig.feet[side],
                    progress: 0.,
                    distance: stride,
                    target: neutral(pose, side) + direction * (stride * 0.68),
                    lift: (0.105 + speed * 0.008).min(0.16),
                });
            }
        }
        if let Some(s) = &mut self.swing {
            let other = 1 - s.side;
            let reach = (0.50 * pose.height / STAND).max(0.30);
            let near = neutral(pose, other);
            let support_foot = &mut rig.feet[other];
            if support_foot.sole.xz().distance(near.xz()) > reach {
                // На быстром ходу начинается перенос второй ноги до постановки первой.
                support_foot.planted = false;
            }
            // После прыжка первая опора ставится сразу только при достижении поверхности.
            if !rig.feet[other].planted {
                let target = rest(
                    level,
                    near + direction * (travel * 3.).min(0.20),
                    pose.yaw,
                    self.options.feet,
                );
                if rig.feet[other].sole.distance(target.sole) < 0.022 {
                    rig.feet[other] = target;
                } else {
                    let offset = target.sole - rig.feet[other].sole;
                    let travel_step = (travel + 0.057).max(offset.length() * 0.16);
                    rig.feet[other].sole += offset.clamp_length_max(travel_step);
                    rig.feet[other].sole.y = rig.feet[other]
                        .sole
                        .y
                        .max(target.sole.y + 0.030 * (offset.length() / 0.18).clamp(0., 1.));
                    rig.feet[other].rotation =
                        rig.feet[other].rotation.slerp(target.rotation, 0.34);
                }
            }
            let progress = if self.stopped >= 3 {
                0.14
            } else {
                ((travel + angular) / s.distance).min(0.3)
            };
            s.progress = (s.progress + progress).min(1.);
            let t = s.progress;
            let smooth = t * t * (3. - 2. * t);
            let remaining = (1. - t) * 0.10;
            let lead = if self.stopped >= 3 {
                0.
            } else {
                (s.distance * 0.47 + remaining).min(0.37)
            };
            let desired = neutral(pose, s.side) + direction * lead;
            s.target += (desired - s.target).clamp_length_max(0.037 + travel * 0.44);
            let target = rest(level, s.target, pose.yaw, self.options.feet);
            let lift = 4. * smooth * (1. - smooth) * s.lift;
            let foot = &mut rig.feet[s.side];
            let desired = s.origin.sole.lerp(target.sole, smooth) + Vec3::Y * lift;
            let max_stride = 0.075 + 1.31 * travel;
            let shift = desired - foot.sole;
            foot.sole += shift.clamp_length_max(max_stride);
            foot.rotation = foot
                .rotation
                .slerp(s.origin.rotation.slerp(target.rotation, smooth), 0.65);
            foot.planted = false;
            if t >= 1. && shift.length_squared() <= max_stride * max_stride {
                // На последнем шаге доводим только малый остаток поворота.
                if foot.rotation.dot(target.rotation).abs() > 0.9988 {
                    *foot = target;
                    self.next = other;
                    self.swing = None;
                }
            }
        }
    }

    pub fn sample(&self, level: &Level, pose: Pose, alpha: f32) -> Option<Rig> {
        let now = self.current?;
        let old = self.previous.unwrap_or(now);
        let mut rig = Rig {
            feet: [0, 1].map(|i| Foot {
                sole: old.feet[i].sole.lerp(now.feet[i].sole, alpha),
                rotation: old.feet[i].rotation.slerp(now.feet[i].rotation, alpha),
                planted: now.feet[i].planted && (old.feet[i].planted || alpha >= 0.999),
            }),
            hip_drop: old.hip_drop + (now.hip_drop - old.hip_drop) * alpha,
            arm_swing: old.arm_swing + (now.arm_swing - old.arm_swing) * alpha,
            sway: old.sway + (now.sway - old.sway) * alpha,
        };
        if self.options.feet {
            for foot in &mut rig.feet {
                // Интерполяция перехода может пересекать кромку ступени.
                // Поднятие углов не изменяет мировой якорь установленной стопы.
                if !foot.planted {
                    for q in corners() {
                        let corner = foot.sole + foot.rotation * q;
                        let ceiling = if self.grounded {
                            pose.feet.y + UP
                        } else {
                            foot.sole.y + 0.07
                        };
                        if let Some((y, _)) = top(level, corner.xz(), ceiling) {
                            foot.sole.y += (y - corner.y).clamp(0., 0.18);
                        }
                    }
                }
            }
        }
        Some(rig)
    }
}

pub fn knee(hip: Vec3, ankle: Vec3, forward: Vec3, length: f32) -> Vec3 {
    let n = (ankle - hip).normalize_or_zero();
    let distance = hip.distance(ankle);
    let bend = (forward - n * forward.dot(n)).normalize_or_zero();
    let height = (length * length - distance * distance * 0.25)
        .max(0.)
        .sqrt();
    (hip + ankle) * 0.5 + bend * height
}

impl Rig {
    pub fn pelvis(self, pose: Pose) -> Vec3 {
        let scale = pose.height / STAND;
        let mut pelvis = pose.feet + sideways(pose.yaw) * self.sway;
        let hip_height = HIP * scale;
        let mut drop = self.hip_drop;
        for (i, foot) in self.feet.into_iter().enumerate() {
            let hip = pelvis + sideways(pose.yaw) * ((i as f32 * 2. - 1.) * 0.115);
            let ankle = foot.ankle(pose.height);
            let horizontal = hip.xz().distance_squared(ankle.xz());
            let reach = (((2. * LEG - 0.017) * scale).powi(2) - horizontal)
                .max(0.04)
                .sqrt();
            drop = drop.max(hip.y + hip_height - ankle.y - reach);
        }
        pelvis.y -= drop.min(0.20 * scale);
        pelvis
    }

    pub fn leg(self, pose: Pose, pelvis: Vec3, i: usize) -> [Vec3; 3] {
        let hip = pelvis
            + sideways(pose.yaw) * ((i as f32 * 2. - 1.) * 0.115)
            + Vec3::Y * (HIP * pose.height / STAND);
        let ankle = self.feet[i].ankle(pose.height);
        let forward = Quat::from_rotation_y(pose.yaw) * Vec3::Z;
        [
            hip,
            knee(hip, ankle, forward, LEG * pose.height / STAND),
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
                for hz in [30, 60, 120] {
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
                            motion.step(&level, last_pose, vy, &p, Options::ON, false);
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
                                    if !a.planted && b.planted && hz == 60 {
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
                                        - LEG * p.pose.height / STAND)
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
