use super::{route::Route, *};
use crate::replay::scenarios;
use glam::vec2;

#[derive(Clone, Copy)]
struct Sample {
    knee: [Vec3; 2],
    angle: [f32; 2],
    foot: [Vec3; 2],
    root: Vec3,
    stance: [bool; 2],
    phase: [f32; 2],
    height: f32,
}

fn p95(samples: &mut [f32]) -> f32 {
    samples.sort_unstable_by(f32::total_cmp);
    samples[(samples.len() * 95).div_ceil(100) - 1]
}

#[test]
#[ignore = "Аудит коленей и ширины диагонали по принятым физическим траекториям"]
fn body_audit() {
    let level = Level::with_workshop();
    for feet in [false, true] {
        for (name, route, ticks) in Route::cases() {
            let mut p = route.spawn(&level);
            let mut anim = Animator::default();
            let opts = Options {
                gait: true,
                feet,
                ..Options::WITH_BODY
            };
            let mut poses = Vec::<Sample>::new();
            let mut trace = 0;
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            let mut measures = [Vec::new(), Vec::new(), Vec::new()];
            let mut touchdown = Vec::new();
            let mut gap = f32::INFINITY;
            let mut reach = 0_f32;
            let mut ground = 0_f32;
            let mut slip = 0_f32;
            let mut last_feet = None::<[Foot; 2]>;
            for t in 0..ticks {
                let old = p.pose;
                let vy = p.velocity.y;
                p.step(&level, route.command(t));
                trace = scenarios::trace(trace, &p);
                anim.step(&level, old, vy, &p, opts, false);
                let r = anim.sample(&level, p.pose, 1.).unwrap();
                let root = r.pelvis(p.pose);
                let leg = [0, 1].map(|i| r.leg(p.pose, root, i));
                let feet = r.feet.map(|f| f.sole);
                let heading = p.velocity.xz();
                if heading.length() > 0.2 && t >= 45 {
                    let across = vec2(heading.y, -heading.x).normalize();
                    let measured = feet.map(|f| (f - root).xz().dot(across));
                    measures[0].push((measured[1] - measured[0]).abs());
                    measures[1].push(measured[0].abs());
                    measures[2].push(measured[1].abs());
                    if let Some(last) = last_feet
                        && (0..2).any(|i| r.feet[i].planted && !last[i].planted)
                    {
                        touchdown.push((measured[1] - measured[0]).abs());
                    }
                }
                if let Some(last) = last_feet {
                    for i in 0..2 {
                        if r.feet[i].planted && last[i].planted {
                            slip = slip.max(r.feet[i].sole.distance(last[i].sole));
                        }
                    }
                }
                last_feet = Some(r.feet);
                for alpha in [0.25, 0.5, 0.75, 1.] {
                    let pose = old.interpolate(p.pose, alpha);
                    let rig = anim.sample(&level, pose, alpha).unwrap();
                    gap = gap.min(super::check::overlap(rig, pose).0);
                    let pelvis = rig.pelvis(pose);
                    let length = LEG * rig.height / STAND;
                    for i in 0..2 {
                        let [a, b, c] = rig.leg(pose, pelvis, i);
                        reach = reach
                            .max((a.distance(b) - length).abs())
                            .max((b.distance(c) - length).abs());
                        let foot = rig.feet[i];
                        for corner in corners() {
                            let q = foot.sole + foot.rotation * corner;
                            if let Some((floor, _)) = top(&level, q.xz(), pose.feet.y + UP) {
                                ground = ground.max(floor - q.y);
                            }
                        }
                    }
                }
                min_y = min_y.min(p.pose.feet.y);
                max_y = max_y.max(p.pose.feet.y);
                poses.push(Sample {
                    knee: leg.map(|v| v[1] - root),
                    angle: leg.map(|[h, k, a]| (k - h).angle_between(a - k)),
                    foot: feet.map(|f| f - root),
                    stance: r.feet.map(|f| f.planted),
                    phase: anim.swing.map(|s| s.map_or(-1., |s| s.progress())),
                    root,
                    height: r.height,
                });
            }
            let mut motion = Vec::new();
            let mut angles = Vec::new();
            let mut acceleration = Vec::new();
            let mut worst = (0., 1, 0);
            let mut jump = (0., 2, 0);
            for t in 1..poses.len() {
                let a = poses[t - 1];
                let b = poses[t];
                for i in 0..2 {
                    let velocity = b.knee[i] - a.knee[i];
                    motion.push(velocity.length() * 1000.);
                    angles.push((b.angle[i] - a.angle[i]).abs().to_degrees());
                    if velocity.length() > worst.0 {
                        worst = (velocity.length(), t, i);
                    }
                    if t >= 2 {
                        let j = (velocity - (a.knee[i] - poses[t - 2].knee[i])).length();
                        acceleration.push(j * 1000.);
                        if j > jump.0 {
                            jump = (j, t, i);
                        }
                    }
                }
            }
            let max_angle = angles.iter().copied().fold(0., f32::max);
            let widths = measures.map(|mut m| {
                if m.is_empty() {
                    0.
                } else {
                    p95(&mut m) * 1000.
                }
            });
            println!(
                "BODY {name} feet={feet} trace={trace:016x} y={min_y:.3}/{max_y:.3} knee={:.2}/{:.2} angle={:.2}/{max_angle:.2} delta_v={:.2}/{:.2} width={:.2} left={:.2} right={:.2} worst={}/{} jump={}/{}",
                p95(&mut motion),
                worst.0 * 1000.,
                p95(&mut angles),
                p95(&mut acceleration),
                jump.0 * 1000.,
                widths[0],
                widths[1],
                widths[2],
                worst.1,
                worst.2,
                jump.1,
                jump.2
            );
            let (_, tick, side) = worst;
            let at_peak = poses[tick];
            println!(
                "PEAK_PHASE {name} feet={feet} tick={tick} side={side} planted={}->{} swing={:.2}",
                poses[tick - 1].stance[side],
                at_peak.stance[side],
                at_peak.phase[side]
            );
            let contact_width = if touchdown.is_empty() {
                0.
            } else {
                p95(&mut touchdown) * 1000.
            };
            println!(
                "CONTACT {name} feet={feet} touchdown={contact_width:.2} gap={:.2} reach={:.2} ground={:.2} slip={:.2}",
                gap * 1000.,
                reach * 1000.,
                ground * 1000.,
                slip * 1000.
            );
            if std::env::var_os("ZR_BODY_ALLOW_FAILURE").is_none() {
                assert!(
                    gap >= -0.001 && reach <= 0.001 && ground <= 0.001 && slip <= 0.001,
                    "{name}/{feet}"
                );
            }
            if matches!(route, Route::Sprint | Route::Up | Route::Down) {
                for (event, (_, tick, side)) in [("peak", worst), ("delta", jump)] {
                    for (t, s) in poses
                        .iter()
                        .enumerate()
                        .skip(tick.saturating_sub(2))
                        .take(5)
                    {
                        println!(
                            "JOINT {name} feet={feet} {event} t={t} i={side} root={:?} ankle={:?} knee={:?} ground={} phase={:.2} bend={:.1} h={:.3}",
                            s.root,
                            s.foot[side],
                            s.knee[side],
                            s.stance[side],
                            s.phase[side],
                            s.angle[side].to_degrees(),
                            s.height
                        );
                    }
                }
            }
        }
    }
}
