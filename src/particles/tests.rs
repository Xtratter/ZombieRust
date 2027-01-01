use super::*;
use crate::{movement::Foot, sim::Player};

fn frame(
    player: &Player,
    old: Vec3,
    grounded: bool,
    was_grounded: bool,
    rig: Option<Rig>,
) -> Contact {
    Contact {
        before: Pose {
            feet: old,
            ..player.pose
        },
        pose: player.pose,
        grounded,
        was_grounded,
        fall_speed: if was_grounded { 0. } else { -4. },
        rig,
    }
}

#[test]
fn dust_contacts_respect_ground_speed_surface_and_pose() {
    let level = Level::with_workshop();
    let mut player = Player::new(&level, 20. / 9.);
    let mut fx = System::default();
    let settings = Options {
        dust: true,
        ..Default::default()
    };
    let air = Sun::default();
    let dry = level.pads[0];
    let wet = level.pads[1];
    let steel = level.solids[level.workshop + 4];
    let landing = |fx: &mut System, player: &mut Player, point, grounded| {
        player.pose.feet = point;
        fx.tick(
            &level,
            frame(player, point + Vec3::Y * 0.05, grounded, false, None),
            air,
            0.25,
            settings,
        );
    };
    landing(&mut fx, &mut player, dry.min + Vec3::ONE, false);
    assert!(fx.dust.is_empty());
    landing(&mut fx, &mut player, wet.min + vec3(1., 0.01, 1.), true);
    assert!(fx.dust.is_empty());
    landing(
        &mut fx,
        &mut player,
        vec3(steel.min.x + 0.3, steel.max.y, steel.min.z + 0.3),
        true,
    );
    assert!(fx.dust.is_empty());
    let pos = dry.min + vec3(1., 0.01, 1.);
    landing(&mut fx, &mut player, pos, true);
    let count = fx.dust.len();
    assert!(count >= 5);
    for _ in 0..10 {
        fx.tick(
            &level,
            frame(&player, pos, true, true, None),
            air,
            0.25,
            settings,
        );
    }
    assert!(fx.dust.len() <= count);
    fx.reset();
    let mut rig = Rig {
        feet: [Foot {
            sole: pos,
            rotation: Quat::IDENTITY,
            planted: false,
        }; 2],
        height: player.pose.height,
        hip_drop: 0.,
        arm_swing: 0.,
        sway: 0.,
        twist: 0.,
        knee_out: 0.13,
        hip_span: 0.115,
        lateral_guard: false,
        upper: Default::default(),
        pelvis_y: None,
        follow: 0.,
    };
    let recent = pos - Vec3::Z * 0.06;
    fx.tick(
        &level,
        frame(&player, recent, true, true, Some(rig)),
        air,
        0.25,
        settings,
    );
    assert!(fx.dust.is_empty());
    rig.feet[0].planted = true;
    fx.tick(
        &level,
        frame(&player, recent, true, true, Some(rig)),
        air,
        0.25,
        settings,
    );
    let count = fx.dust.len();
    assert!(count >= 5);
    fx.tick(
        &level,
        frame(&player, recent, true, true, Some(rig)),
        air,
        0.25,
        settings,
    );
    assert!(
        fx.dust.len() <= count,
        "одну постановку стопы обработали повторно"
    );

    fx.reset();
    player.pose.feet = pos;
    for _ in 0..15 {
        let past = player.pose.feet;
        player.pose.feet += Vec3::Z * 0.065;
        fx.tick(
            &level,
            frame(&player, past, true, true, None),
            air,
            0.25,
            settings,
        );
    }
    assert!(
        !fx.dust.is_empty(),
        "стандартная поза должна поднимать пыль"
    );
}

#[test]
fn particle_pause_reset_and_render_quality_have_independent_state() {
    let level = Level::with_workshop();
    let mut player = Player::new(&level, 20. / 9.);
    player.pose.feet = SOURCE + Vec3::Z * 5.;
    player.pose.camera = SOURCE + Vec3::Z * 4.;
    player.pose.yaw = std::f32::consts::PI;
    let frame = frame(&player, player.pose.feet, true, true, None);
    let options = Options {
        smoke: true,
        smoke_power: 4,
        ..Default::default()
    };
    let mut fx = System::default();
    let run = |fx: &mut System| {
        for _ in 0..400 {
            fx.tick(&level, frame, Sun::default(), 0.25, options);
        }
    };
    run(&mut fx);
    assert!(fx.smoke.parts.len() > 5 && fx.smoke.parts.len() <= smoke::MAX_PUFFS);
    let puffs = fx.smoke.parts.len();
    let position = fx.smoke.parts[0].pos;
    let t = fx.time;
    let mut count = 0;
    for quality in 0..=2 {
        let vertices = fx.build(player.pose, Options { quality, ..options });
        assert!(!vertices.is_empty() && vertices.len() <= [36, 76, 144][quality] * 6);
        assert!(vertices.len() >= count);
        count = vertices.len();
    }
    assert_eq!(fx.time, t);
    assert_eq!(fx.smoke.parts.len(), puffs);
    assert_eq!(fx.smoke.parts[0].pos, position);
    let capacities = (
        fx.smoke.parts.capacity(),
        fx.gather.capacity(),
        fx.vertices.capacity(),
    );
    fx.reset();
    assert!(fx.smoke.parts.is_empty() && fx.dust.is_empty() && fx.vertices.is_empty());
    run(&mut fx);
    fx.build(
        player.pose,
        Options {
            quality: 2,
            ..options
        },
    );
    assert_eq!(fx.smoke.parts[0].pos, position);
    assert_eq!(
        (
            fx.smoke.parts.capacity(),
            fx.gather.capacity(),
            fx.vertices.capacity()
        ),
        capacities
    );
    fx.tick(&level, frame, Sun::default(), 0.25, Options::default());
    assert!(fx.smoke.parts.is_empty() && fx.build(player.pose, Options::default()).is_empty());
}

#[test]
fn rallynvx_reference_clouds_at_five_times() {
    // Эталон снят с исходных smoke.rs и CPU dust.rs/dust_ref.rs RallyNVX
    // ea2bbf7 при dt=1/60. Поля: число, центр, среднеквадратичный разброс и сумма альфа.
    let reference = [
        (
            (18, [0.0035, 0.6002, 0.3003], 0.1284, 3.4678),
            (32, [-0.0347, 0.3723, -0.1383], 0.1953, 11.3586),
        ),
        (
            (90, [0.0274, 0.6451, 0.8149], 0.3345, 16.6547),
            (32, [0.0162, 0.9436, -0.0239], 0.5535, 10.0392),
        ),
        (
            (90, [0.1168, 0.7719, 1.3569], 0.1676, 3.3307),
            (23, [0.2578, 1.0136, 1.2738], 0.3321, 5.2662),
        ),
        (
            (62, [0.3222, 0.9084, 1.3941], 0.1738, 0.4927),
            (15, [0.6067, 1.1605, 1.8337], 0.2916, 0.6388),
        ),
        ((0, [0.; 3], 0., 0.), (0, [0.; 3], 0., 0.)),
    ];
    let check = |items: &[Billboard],
                 (count, center, spread, alpha): (usize, [f32; 3], f32, f32)| {
        assert_eq!(items.len(), count);
        let divisor = count.max(1) as f32;
        let mean = items.iter().map(|p| p.pos).sum::<Vec3>() / divisor;
        let rms = (items
            .iter()
            .map(|p| p.pos.distance_squared(mean))
            .sum::<f32>()
            / divisor)
            .sqrt();
        let sum = items.iter().map(|p| p.alpha).sum::<f32>();
        assert!(mean.distance(Vec3::from_array(center)) < 0.00015);
        assert!((rms - spread).abs() < 0.0001);
        assert!((sum - alpha).abs() < 0.0001);
    };
    let air = smoke::Air::from_sky(0.45, 0.4, 0., 0.);
    let wind = vec3(0.22, 0., -0.13);
    let mut haze = Smoke::new();
    let mut grains = (0..32)
        .map(|i| {
            dust::emit(
                Vec3::ZERO,
                0.6,
                vec3(0.2, 0., 4.),
                Vec3::X,
                &DIRT,
                &mut 0x932B_8881_u32.wrapping_add(i * 1231),
            )
        })
        .collect::<Vec<_>>();
    let mut measure = Vec::new();
    for tick in 1..=180 {
        if tick <= 30 {
            let flow = 0.17 * DT;
            haze.emit(
                vec3(0., 0.6, 0.),
                Vec3::Z,
                flow,
                720.,
                flow * 0.024,
                DT,
                Vec3::ZERO,
                air,
            );
        }
        haze.update(DT, wind, air);
        let flow = Air {
            wind,
            car_pos: vec3(0., 0.85, 1.),
            car_vel: vec3(0.2, 0., 4.),
            fwd: Vec3::Z,
            right: Vec3::X,
            half: vec3(0.32, 0.85, 0.22),
            time: tick as f32 * DT,
        };
        grains.retain_mut(|p| {
            dust::step(
                p,
                dust::air_velocity(p.pos, &flow, 0., &PHYS),
                |_, _| 0.,
                &PHYS,
                DT,
            )
        });
        if let Some(i) = [6, 30, 60, 120, 180].iter().position(|&n| n == tick) {
            measure.clear();
            haze.collect(&mut measure);
            check(&measure, reference[i].0);
            measure.clear();
            measure.extend(grains.iter().map(dust::render));
            check(&measure, reference[i].1);
        }
    }
}
