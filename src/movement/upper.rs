use super::Rig;
use crate::sim::Pose;
use glam::{Quat, Vec3, vec3};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Upper {
    pub weight: f32,
    chest: Vec3,
    arms: [f32; 2],
    elbows: [f32; 2],
}

impl Upper {
    pub fn tick(
        self,
        rig: Rig,
        pose: Pose,
        motion: (Vec3, Vec3, f32),
        compression: f32,
        power: f32,
    ) -> Self {
        if self.weight == 0. && power == 0. {
            return Self::default();
        }
        let (velocity, acceleration, turn) = motion;
        let heading = Quat::from_rotation_y(pose.yaw).conjugate();
        let v = heading * velocity;
        let a = heading * acceleration;
        let speed = velocity.length();
        let running = ((speed - 2.0) / 4.7).clamp(0., 1.);
        let activity = (speed / 1.4).clamp(0., 1.);
        let lateral = (v.x.abs() / speed.max(0.1)).min(1.);
        let direction = (v.z / speed.max(0.1)).clamp(-1., 1.);
        let support = f32::from(rig.feet[1].planted) - f32::from(rig.feet[0].planted);
        let mut weight = self.weight + (power - self.weight) * 0.20;
        if power == 0. && weight < 0.003 {
            weight = 0.;
        }
        let chest = vec3(
            (v.z * 0.020 + a.z * 0.0025 + compression * 0.86).clamp(-0.12, 0.22),
            (-rig.twist * 0.95 - turn * 0.55).clamp(-0.13, 0.13),
            (-v.x * 0.018 - a.x * 0.002 - support * activity * 0.035).clamp(-0.14, 0.14),
        );
        let relative = (heading * (rig.feet[1].sole - rig.feet[0].sole)).z;
        let cycle = (relative / (0.48 + 0.38 * running)).clamp(-1., 1.);
        let amp = activity * (0.30 + 0.54 * running) * (1. - 0.65 * lateral);
        let arms = [-amp * cycle, amp * cycle];
        Self {
            weight,
            chest: self.chest.lerp(chest, 0.23),
            arms: [0, 1].map(|i| self.arms[i] + (arms[i] - self.arms[i]) * 0.26),
            elbows: [0, 1].map(|i| {
                let target = activity * (0.14 + 0.94 * running + 0.07 * direction.abs())
                    + (-arms[i]).max(0.) * 0.23;
                self.elbows[i] + (target - self.elbows[i]) * 0.23
            }),
        }
    }

    pub fn mix(self, b: Self, alpha: f32) -> Self {
        let lerp = |a, b| a + (b - a) * alpha;
        Self {
            weight: lerp(self.weight, b.weight),
            chest: self.chest.lerp(b.chest, alpha),
            arms: [0, 1].map(|i| lerp(self.arms[i], b.arms[i])),
            elbows: [0, 1].map(|i| lerp(self.elbows[i], b.elbows[i])),
        }
    }

    pub fn rotation(self, heading: Quat, twist: f32) -> Quat {
        let chest = vec3(0., -0.45 * twist, 0.).lerp(self.chest, self.weight);
        heading
            * Quat::from_rotation_y(chest.y)
            * Quat::from_rotation_x(chest.x)
            * Quat::from_rotation_z(chest.z)
    }

    fn arm(self, i: usize, base: f32) -> (f32, f32) {
        (
            base + (self.arms[i] - base) * self.weight,
            self.elbows[i] * self.weight,
        )
    }
}

impl Rig {
    pub(crate) fn arm_parts(
        self,
        torso: Quat,
        shoulder: Vec3,
        i: usize,
    ) -> [Option<super::parts::Part>; 2] {
        use super::{parts::Part, sign};
        let h = self.height / crate::sim::STAND;
        let (pitch, bend) = self.upper.arm(i, self.arm_swing * sign(i));
        let swing = torso * Quat::from_rotation_x(pitch);
        let half = |y| vec3(0.075, y * h, 0.105);
        if self.upper.weight == 0. {
            return [
                Some(Part {
                    center: shoulder - swing * Vec3::Y * (0.29 * h),
                    rotation: swing,
                    half: half(0.31),
                }),
                None,
            ];
        }
        let elbow = shoulder - swing * Vec3::Y * (0.29 * h);
        let forearm = swing * Quat::from_rotation_x(-bend);
        [
            Some(Part {
                center: shoulder - swing * Vec3::Y * (0.135 * h),
                rotation: swing,
                half: half(0.155),
            }),
            Some(Part {
                center: elbow - forearm * Vec3::Y * (0.155 * h),
                rotation: forearm,
                half: half(0.155),
            }),
        ]
    }
}

#[test]
fn arms_keep_clearance_and_settings_fade_without_replacing_support() {
    use super::{Animator, Options, check::span, parts::Part, route::Route, sign};
    use crate::{level::Level, sim::STAND};
    let level = Level::with_workshop();
    let route = Route::Sprint;
    let mut p = route.spawn(&level);
    let mut plain = Animator::default();
    let mut body = Animator::default();
    let no_body = Options {
        body: false,
        ..Options::ON
    };
    let mut last_weight = 0_f32;
    let mut work = 0_f32;
    for t in 0..165 {
        let old = p.pose;
        let y = p.velocity.y;
        p.step(&level, route.command(t));
        plain.step(&level, old, y, &p, no_body, false);
        let options = Options {
            body: (15..120).contains(&t),
            ..Options::ON
        };
        body.step(&level, old, y, &p, options, false);
        let rig = body.sample(&level, p.pose, 1.).unwrap();
        let other = plain.sample(&level, p.pose, 1.).unwrap();
        assert_eq!(rig.feet.map(|f| f.sole), other.feet.map(|f| f.sole));
        assert_eq!(rig.feet.map(|f| f.planted), other.feet.map(|f| f.planted));
        assert!((rig.upper.weight - last_weight).abs() < 0.11);
        last_weight = rig.upper.weight;
        let h = rig.height / STAND;
        let pelvis = rig.pelvis(p.pose);
        let pivot = Vec3::Y * (0.88 * h);
        let torso = rig
            .upper
            .rotation(Quat::from_rotation_y(p.pose.yaw), rig.twist);
        let at = |point| pelvis + pivot + torso * (point - pivot);
        let chest = Part {
            center: at(vec3(0., 1.15 * h, 0.)),
            rotation: torso,
            half: vec3(0.24, 0.32 * h, 0.145),
        };
        for i in 0..2 {
            let (pitch, bend) = rig.upper.arm(i, 0.);
            work = work.max(pitch.abs());
            assert!((0. ..=1.35).contains(&bend));
            let shoulder = at(vec3(sign(i) * 0.32, 1.39 * h, 0.));
            for part in rig.arm_parts(torso, shoulder, i).into_iter().flatten() {
                assert!(span(chest, part) > 0.003);
            }
        }
    }
    assert!(work > 0.10 && last_weight == 0.);
    let before = p.pose;
    p.pose.feet.x += 2.;
    body.step(&level, before, 0., &p, Options::WITH_BODY, true);
    let reset = body.sample(&level, p.pose, 1.).unwrap();
    assert!(reset.upper.chest.x.abs() < 0.05);
}

#[test]
fn body_only_pose_fades_when_disabled() {
    use super::{Animator, Options};
    use crate::{level::Level, sim::Player};
    let level = Level::new();
    let p = Player::new(&level, 20. / 9.);
    let enabled = Options {
        body: true,
        ..Default::default()
    };
    let mut anim = Animator::default();
    for _ in 0..30 {
        anim.step(&level, p.pose, 0., &p, enabled, false);
    }
    let full = anim.sample(&level, p.pose, 1.).unwrap().upper.weight;
    anim.step(&level, p.pose, 0., &p, Options::default(), false);
    let next = anim.sample(&level, p.pose, 1.).unwrap().upper.weight;
    assert!(full > next && next > 0.3);
    for _ in 0..40 {
        anim.step(&level, p.pose, 0., &p, Options::default(), false);
    }
    assert!(anim.sample(&level, p.pose, 1.).is_none());
}
