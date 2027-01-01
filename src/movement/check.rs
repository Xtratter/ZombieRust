use super::{parts::Part, *};
use crate::{
    gait_replay,
    replay::scenarios,
    sim::{Command, Profile},
};

pub(crate) const TOLERANCE: f32 = 0.001;
const NAMES: [&str; 3] = ["бедро", "голень", "ботинок"];

pub(super) fn span(a: Part, b: Part) -> f32 {
    let ax = a.axes();
    let bx = b.axes();
    let between = b.center - a.center;
    let project = |axis: Vec3, frame: [Vec3; 3], half: Vec3| {
        vec3(axis.dot(frame[0]), axis.dot(frame[1]), axis.dot(frame[2]))
            .abs()
            .dot(half)
    };
    let mut best = f32::NEG_INFINITY;
    for axis in ax
        .into_iter()
        .chain(bx)
        .chain(ax.into_iter().flat_map(|x| bx.map(|y| x.cross(y))))
    {
        if let Some(axis) = axis.try_normalize() {
            if axis.is_finite() {
                let separation =
                    between.dot(axis).abs() - project(axis, ax, a.half) - project(axis, bx, b.half);
                best = best.max(separation);
            }
        }
    }
    best
}

pub(crate) fn overlap(rig: Rig, pose: Pose) -> (f32, usize, usize) {
    let pelvis = rig.pelvis(pose);
    let [left, right] = [0, 1].map(|i| rig.leg_parts(pose, pelvis, i));
    let mut minimum = (f32::INFINITY, 0, 0);
    for (i, a) in left.into_iter().enumerate() {
        for (j, b) in right.into_iter().enumerate() {
            let gap = span(a, b);
            if gap < minimum.0 {
                minimum = (gap, i, j);
            }
        }
    }
    minimum
}

#[derive(Default)]
struct ContactStats {
    peaks: Vec<f32>,
    bends: Vec<f32>,
    knee_window: Vec<f32>,
    bend_window: Vec<f32>,
    knee_peak: Option<(f32, usize, usize, bool)>,
    inversions: usize,
    cycles: Vec<f32>,
    stance_ms: Vec<f32>,
    swing_ms: Vec<f32>,
    last: Option<([Vec3; 2], [f32; 2])>,
    gap: Option<(f32, usize, usize, usize, f32)>,
    overlap: usize,
    crossing: usize,
    airborne_walk: usize,
    travel: f32,
    touches: usize,
    stance: [usize; 2],
    ticks: usize,
    slip: f32,
    ground: f32,
    reach: f32,
    hash: u64,
}

fn p95(values: &mut [f32]) -> f32 {
    if values.is_empty() {
        return 0.;
    }
    values.sort_unstable_by(f32::total_cmp);
    values[(values.len() * 95).div_ceil(100) - 1]
}

fn run(
    name: &str,
    level: &Level,
    mut game: Player,
    command: impl Fn(usize) -> Command,
    steps: usize,
    feet: bool,
    steady: bool,
    strafe: bool,
) -> ContactStats {
    let mut stats = ContactStats::default();
    let mut touched = [false; 2];
    let mut previous = None::<Rig>;
    let mut last_contact = [None::<(usize, Vec2)>; 2];
    let mut last_lift = [None::<usize>; 2];
    let mut old_support = [false; 2];
    let mut animator = Animator::default();
    let options = Options {
        gait: true,
        feet,
        ..Options::ON
    };
    game.profile = Profile::B;
    for t in 0..steps {
        let past = game.pose;
        let y = game.velocity.y;
        let command = command(t);
        game.step(level, command);
        stats.hash = scenarios::trace(stats.hash, &game);
        animator.step(level, past, y, &game, options, false);
        let rig = animator.sample(level, game.pose, 1.).unwrap();
        let walking = game.grounded && game.velocity.xz().length() < 1.65;
        if walking && t > 8 && rig.feet.iter().all(|f| !f.planted) {
            stats.airborne_walk += 1;
        }
        if t >= 60 || !steady {
            stats.ticks += 1;
            stats.travel += (game.pose.feet - past.feet).xz().length();
            for ((f, old), i) in rig.feet.into_iter().zip(touched).zip(0..2) {
                if f.planted {
                    stats.stance[i] += 1;
                    if !old {
                        stats.touches += 1;
                        if let Some((_, point)) = last_contact[i] {
                            stats.cycles.push(game.pose.feet.xz().distance(point));
                        }
                        if let Some(lift) = last_lift[i] {
                            stats.swing_ms.push((t - lift) as f32 * DT * 1000.);
                        }
                        last_contact[i] = Some((t, game.pose.feet.xz()));
                    }
                    if let Some(prev) = previous
                        && prev.feet[i].planted
                    {
                        stats.slip = stats.slip.max(f.sole.distance(prev.feet[i].sole));
                    }
                } else if old {
                    if let Some((land, _)) = last_contact[i] {
                        stats.stance_ms.push((t - land) as f32 * DT * 1000.);
                    }
                    last_lift[i] = Some(t);
                }
            }
        }
        touched = rig.feet.map(|f| f.planted);
        previous = Some(rig);
        let pelvis = rig.pelvis(game.pose);
        let leg = [0, 1].map(|i| rig.leg(game.pose, pelvis, i));
        let knees = leg.map(|v| v[1] - pelvis);
        let bends = leg.map(|[h, k, a]| (k - h).angle_between(a - k));
        if let Some((old, angles)) = stats.last {
            let distances = [knees[0].distance(old[0]), knees[1].distance(old[1])];
            let bends = (angles[0] - bends[0])
                .abs()
                .max((angles[1] - bends[1]).abs());
            let i = usize::from(distances[1] > distances[0]);
            let change = distances[i];
            stats.peaks.push(change);
            stats.bends.push(bends);
            if name == "sprint"
                || (name == "floor" && (229..270).contains(&t))
                || (name == "steps" && t < 60)
            {
                stats.knee_window.push(change);
                stats.bend_window.push(bends);
                if stats.knee_peak.is_none_or(|peak| change > peak.0) {
                    stats.knee_peak = Some((change, t, i, old_support[i] != touched[i]));
                }
            }
        }
        old_support = touched;
        stats.last = Some((knees, bends));
        for alpha in [0.25, 0.5, 0.75, 1.] {
            let pose = past.interpolate(game.pose, alpha);
            let rig = animator.sample(level, pose, alpha).unwrap();
            let (gap, i, j) = overlap(rig, pose);
            if gap < -TOLERANCE {
                stats.overlap += 1;
            }
            if stats.gap.is_none_or(|peak| gap < peak.0) {
                stats.gap = Some((gap, i, j, t, alpha));
            }
            for (i, f) in rig.feet.into_iter().enumerate() {
                let side = (f.sole - rig.pelvis(pose)).dot(sideways(pose.yaw));
                if strafe && side * (i as f32 * 2. - 1.) < -TOLERANCE {
                    stats.crossing += 1;
                }
                let [h, k, a] = rig.leg(pose, rig.pelvis(pose), i);
                let facing = Quat::from_rotation_y(pose.yaw) * Vec3::Z;
                if (k - (h + a) * 0.5).dot(facing) < -0.003 {
                    stats.inversions += 1;
                }
                let length = LEG * rig.height / STAND;
                stats.reach = stats.reach.max(
                    (h.distance(k) - length)
                        .abs()
                        .max((k.distance(a) - length).abs()),
                );
                for q in corners() {
                    let p = f.sole + f.rotation * q;
                    if let Some((floor, _)) = top(level, p.xz(), pose.feet.y + UP) {
                        stats.ground = stats.ground.max((floor - p.y).max(0.));
                    }
                }
            }
        }
    }
    let (near, a, b, tick, alpha) = stats.gap.unwrap();
    let time = DT * stats.ticks as f32;
    let max = stats.peaks.iter().copied().fold(0., f32::max);
    let bend = stats.bends.iter().copied().fold(0., f32::max);
    let knee_p95 = p95(&mut stats.peaks);
    println!(
        "GAIT {name} feet={feet} trace={:016x} dist={:.3} speed={:.3} steps={} m_per_step={:.3} spm={:.1} stance={:.2}/{:.2} gap={:.2}mm pair={}/{} tick={tick}/{alpha} hits={} crosses={} walk_air={} slip={:.2}mm ground={:.2}mm reach={:.2}mm knee={:.2}/{:.2}mm bend_max={:.2}deg",
        stats.hash,
        stats.travel,
        stats.travel / time,
        stats.touches,
        stats.travel / stats.touches.max(1) as f32,
        stats.touches as f32 * 60. / time,
        stats.stance[0] as f32 / stats.ticks as f32,
        stats.stance[1] as f32 / stats.ticks as f32,
        near * 1000.,
        NAMES[a],
        NAMES[b],
        stats.overlap,
        stats.crossing,
        stats.airborne_walk,
        stats.slip * 1000.,
        stats.ground * 1000.,
        stats.reach * 1000.,
        knee_p95 * 1000.,
        max * 1000.,
        bend.to_degrees()
    );
    let avg = |items: &[f32]| items.iter().sum::<f32>() / items.len().max(1) as f32;
    println!(
        "SUPPORT {name} feet={feet} cycle={:.3}m stance={:.0}ms swing={:.0}ms inversions={}",
        avg(&stats.cycles),
        avg(&stats.stance_ms),
        avg(&stats.swing_ms),
        stats.inversions
    );
    if let Some((value, tick, side, changed)) = stats.knee_peak {
        let p = p95(&mut stats.knee_window);
        let bmax = stats.bend_window.iter().copied().fold(0., f32::max);
        let b = p95(&mut stats.bend_window);
        println!(
            "KNEE_WINDOW {name} feet={feet} p95={:.2}mm max={:.2}mm angle={:.2}/{:.2}deg tick={tick} side={side} switched={changed}",
            p * 1000.,
            value * 1000.,
            b.to_degrees(),
            bmax.to_degrees()
        );
    }
    stats
}

#[test]
#[ignore = "Численный аудит финальных объёмов К3.018 на фиксированном маршруте"]
fn gait_audit() {
    let level = Level::with_workshop();
    let accept = std::env::var_os("ZR_GAIT_ALLOW_FAILURE").is_none();
    for feet in [false, true] {
        let mut results = Vec::new();
        for (name, dir) in [
            ("forward", Vec2::Y),
            ("back", -Vec2::Y),
            ("right", Vec2::X),
            ("left", -Vec2::X),
            ("forward_right", Vec2::ONE.normalize()),
            ("forward_left", Vec2::new(-1., 1.).normalize()),
            ("back_right", Vec2::new(1., -1.).normalize()),
            ("back_left", -Vec2::ONE.normalize()),
        ] {
            let stats = run(
                name,
                &level,
                gait_replay::origin(&level, 20. / 9.),
                |_| Command {
                    stick: dir * 0.6666,
                    ..Default::default()
                },
                300,
                feet,
                true,
                dir.y == 0.,
            );
            results.push((name, stats));
        }
        for (name, magnitude, sprint) in [
            ("slow", 0.24, false),
            ("run", 0.86, false),
            ("sprint", 1., true),
            ("fast_strafe", 0.98, false),
        ] {
            let direction = if name == "fast_strafe" {
                Vec2::X
            } else {
                Vec2::Y
            };
            let stats = run(
                name,
                &level,
                gait_replay::origin(&level, 20. / 9.),
                |_| Command {
                    stick: direction * magnitude,
                    sprint,
                    ..Default::default()
                },
                if sprint { 220 } else { 300 },
                feet,
                true,
                direction == Vec2::X,
            );
            results.push((name, stats));
        }
        for (i, name) in scenarios::NAMES.into_iter().enumerate() {
            let stats = run(
                name,
                &level,
                scenarios::spawn(&level, i),
                |t| scenarios::command(i, t as u64),
                420,
                feet,
                false,
                false,
            );
            results.push((name, stats));
        }
        results.push((
            "reversal",
            run(
                "reversal",
                &level,
                gait_replay::origin(&level, 20. / 9.),
                gait_replay::command,
                gait_replay::TICKS,
                feet,
                false,
                false,
            ),
        ));
        results.push((
            "circle",
            run(
                "circle",
                &level,
                gait_replay::origin(&level, 20. / 9.),
                |t| Command {
                    stick: Vec2::from_angle(t as f32 * 0.036) * 0.63,
                    look: Vec2::new(if t > 150 { 0.037 } else { 0. }, 0.),
                    ..Default::default()
                },
                380,
                feet,
                false,
                false,
            ),
        ));
        if accept {
            for (name, s) in results {
                assert_eq!(s.overlap, 0, "{name}/{feet} {:?}", s.gap);
                assert_eq!(s.crossing, 0, "{name}/{feet}");
                assert_eq!(s.inversions, 0, "{name}/{feet}");
                assert!(
                    s.reach <= TOLERANCE && s.slip <= TOLERANCE,
                    "{name}/{feet} length or anchor"
                );
                assert!(s.ground <= TOLERANCE, "{name}/{feet} ground");
                if matches!(name, "forward" | "back" | "left" | "right" | "slow") {
                    assert_eq!(s.airborne_walk, 0, "{name}/{feet} no support");
                }
                if name == "steps" {
                    assert!(s.knee_peak.unwrap().0 < 0.100, "first step");
                }
            }
        }
    }
}
