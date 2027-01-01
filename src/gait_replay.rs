use crate::{
    level::Level,
    sim::{Command, Player},
};
use glam::{Vec2, vec2, vec3};

pub const ID: &str = "gait-directions-v1";
// Один маршрут для меню, численной проверки и синхронных кадров.
pub(crate) const TICKS: usize = 480;

pub fn origin(level: &Level, aspect: f32) -> Player {
    let mut player = Player::new(level, aspect);
    player.pose.feet = vec3(-6., 0., -23.);
    player.camera(level);
    player
}

pub fn command(tick: usize) -> Command {
    let stick = match tick {
        6..=85 => vec2(0.61, 0.),
        86..=166 => vec2(-0.61, 0.),
        181..=259 => vec2(0., 0.6666),
        260..=332 => vec2(0.44, 0.44),
        338..=403 => vec2(-0.49, -0.36),
        _ => Vec2::ZERO,
    };
    Command {
        stick,
        look: if (373..=398).contains(&tick) {
            vec2(0.022, 0.)
        } else {
            Vec2::ZERO
        },
        jump: tick == 376,
        released: tick == 404,
        ..Default::default()
    }
}

use crate::{
    movement::{self, Animator, Options, Rig},
    sim::{DT, Pose, Profile},
};
use glam::Vec3Swizzles;

pub(crate) struct Tape {
    frames: Vec<(Pose, Rig, bool)>,
    options: Options,
    pub status: String,
}

impl Tape {
    pub fn build(level: &Level, aspect: f32, profile: Profile, options: Options) -> Self {
        let options = Options {
            gait: true,
            ..options
        };
        let mut p = origin(level, aspect);
        p.profile = profile;
        let mut anim = Animator::default();
        anim.step(level, p.pose, 0., &p, options, true);
        let mut frames = Vec::with_capacity(TICKS + 1);
        frames.push((p.pose, anim.sample(level, p.pose, 1.).unwrap(), p.grounded));
        let mut distance = 0.;
        let mut steps = 0;
        for tick in 0..TICKS {
            let old = p.pose;
            let y = p.velocity.y;
            p.step(level, command(tick));
            anim.step(level, old, y, &p, options, false);
            let rig = anim.sample(level, p.pose, 1.).unwrap();
            let last = frames.last().unwrap().1.feet;
            steps += (0..2)
                .filter(|&i| !last[i].planted && rig.feet[i].planted)
                .count();
            distance += old.feet.xz().distance(p.pose.feet.xz());
            frames.push((p.pose, rig, p.grounded));
        }
        let status = format!(
            "{ID} / 60 Hz simulation / {} s\nПодстройка стоп {}\nДистанция {distance:.3} м / постановок {steps}\n",
            TICKS as f32 * DT,
            if options.feet { "вкл." } else { "выкл." }
        );
        Self {
            frames,
            options,
            status,
        }
    }

    pub fn sample(&self, level: &Level, tick: f32) -> (Pose, Rig) {
        let index = tick.clamp(0., TICKS as f32);
        let i = index as usize;
        let (old_pose, old_rig, _) = self.frames[i];
        let (new_pose, new_rig, ground) = self.frames[(i + 1).min(TICKS)];
        let alpha = index.fract();
        let pose = old_pose.interpolate(new_pose, alpha);
        let rig = movement::sample_pair(level, pose, old_rig, new_rig, alpha, self.options, ground);
        (pose, rig)
    }

    pub fn pose(&self, tick: f32) -> Pose {
        let i = tick.clamp(0., TICKS as f32);
        self.frames[i as usize]
            .0
            .interpolate(self.frames[(i as usize + 1).min(TICKS)].0, i.fract())
    }
}
