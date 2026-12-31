use crate::{
    input::{Action, Input, Layout, Touch},
    level::{Level, MAX_SLOPE, START},
    sim::*,
};
use glam::{Vec2, Vec3Swizzles, vec2, vec3};
use std::time::Duration;

fn failure(tick: u64, cmd: Command, p: &Player, expected: &str) -> ! {
    panic!("tick={tick} input={cmd:?} actual={p:?} expected={expected}")
}

fn start(level: &Level, x: f32, z: f32) -> Player {
    let mut p = Player::new(level, 20. / 9.);
    p.pose.feet = vec3(x, 0., z);
    p.camera(level);
    p
}

fn drive(level: &Level, p: &mut Player, ticks: u64, cmd: Command) {
    for tick in 1..=ticks {
        p.step(level, cmd);
        if !p.pose.feet.is_finite()
            || !level.clear(p.pose.feet.xz(), p.pose.feet.y, p.pose.height, RADIUS)
        {
            failure(tick, cmd, p, "finite position outside solid objects");
        }
    }
}

fn command(tick: u64) -> Command {
    let mut c = Command::default();
    match tick {
        0..=89 => c.stick = Vec2::Y * 0.45,
        90..=180 => {
            c.stick = Vec2::Y;
            c.sprint = true;
        }
        181..=299 => {
            c.stick = vec2(0.6, 0.8);
            c.look.x = 0.006;
            c.jump = tick == 211;
        }
        300..=429 => {
            c.crouch = true;
            c.stick = Vec2::X;
        }
        430..=499 => {
            c.stick = -Vec2::Y;
            c.look.x = -0.02;
        }
        _ => {}
    }
    c
}

#[test]
fn same_commands_four_schedules() {
    for profile in [Profile::A, Profile::B] {
        compare_schedules(profile);
    }
}

fn compare_schedules(profile: Profile) {
    let level = Level::new();
    let mut base = None;
    for hz in [30, 60, 90, 120] {
        let mut p = Player::new(&level, 20. / 9.);
        p.profile = profile;
        let mut clock = Clock::default();
        for frame in 1..=hz * 10 {
            let time = |f| f * 1_000_000_000u64 / hz;
            let steps = clock.advance(Duration::from_nanos(time(frame) - time(frame - 1)));
            for t in clock.tick - steps as u64..clock.tick {
                p.step(&level, command(t));
            }
        }
        let reference = *base.get_or_insert(p.pose.feet);
        let distance = p.pose.feet.distance(reference);
        println!(
            "profile={profile:?} hz={hz} ticks={} feet={:?} difference={distance}m",
            clock.tick, p.pose.feet
        );
        if clock.tick != 600 || distance > 0.02 {
            failure(
                clock.tick,
                command(599),
                &p,
                "600 steps, difference <= 0.02m",
            );
        }
    }
}

#[test]
fn clock_limits_and_pause() {
    let mut c = Clock::default();
    assert_eq!(c.advance(Duration::from_secs(8)), 6);
    assert_eq!(c.advance(Duration::from_millis(12)), 0);
    c.pause();
    assert_eq!(c.alpha(), 0.);
    assert_eq!(c.advance(Duration::from_millis(9)), 0);
}

#[test]
fn diagonal_and_hysteresis() {
    let l = Level::new();
    let mut a = Player::new(&l, 2.);
    let mut b = Player::new(&l, 2.);
    drive(
        &l,
        &mut a,
        45,
        Command {
            stick: Vec2::Y,
            ..Default::default()
        },
    );
    drive(
        &l,
        &mut b,
        45,
        Command {
            stick: Vec2::ONE,
            ..Default::default()
        },
    );
    assert!((a.velocity.length() - b.velocity.length()).abs() < 0.001);
    for (m, running) in [(0.60, true), (0.51, false), (0.60, false), (0.7, true)] {
        a.step(
            &l,
            Command {
                stick: Vec2::Y * m,
                ..Default::default()
            },
        );
        assert_eq!(a.running, running);
    }
}

#[test]
fn braking_on_two_surfaces() {
    let l = Level::new();
    let stop = |z| {
        let mut p = start(&l, -10., z);
        p.velocity.z = -RUN;
        drive(&l, &mut p, 60, Command::default());
        assert!(p.velocity.length() < 0.001);
        z - p.pose.feet.z
    };
    let (dry, wet) = (stop(-7.), stop(-16.));
    println!("stop dry={dry}m wet={wet}m");
    assert!(dry > 0. && wet > 2. * dry);
}

#[test]
fn wall_corner_and_sprint() {
    let l = Level::new();
    let mut p = start(&l, 18., 18.);
    let cmd = Command {
        stick: Vec2::ONE,
        sprint: true,
        ..Default::default()
    };
    drive(&l, &mut p, 90, cmd);
    assert!(p.pose.feet.x <= 19.49 && p.pose.feet.z > 23.);
    drive(&l, &mut p, 100, cmd);
    assert!(p.pose.feet.x <= 19.49 && p.pose.feet.z <= 29.49 && p.pose.feet.z > 29.);
    let mut p = start(&l, -10., 11.);
    drive(
        &l,
        &mut p,
        80,
        Command {
            stick: -Vec2::Y,
            sprint: true,
            ..Default::default()
        },
    );
    assert!(p.pose.feet.z > 8.38 && p.pose.feet.z < 8.5);
}

#[test]
fn steps_and_slopes() {
    let l = Level::new();
    let mut p = start(&l, 10., 9.);
    let cmd = Command {
        stick: Vec2::Y,
        ..Default::default()
    };
    drive(&l, &mut p, 75, cmd);
    assert!(p.pose.feet.y > 0.5 && p.pose.feet.y <= 0.64);
    drive(&l, &mut p, 70, cmd);
    assert!(p.pose.feet.z > 18. && p.pose.feet.y == 0.);
    let mut p = start(&l, 14., 16.);
    drive(&l, &mut p, 70, cmd);
    assert!(p.pose.feet.z < 19.);
    for height in [STEP, STEP + 0.01] {
        let mut l = Level::new();
        l.solids.clear();
        let mut b = l.floor;
        b.min.z = 0.;
        b.max.y = height;
        l.solids.push(b);
        let mut p = start(&l, 0., -2.);
        drive(&l, &mut p, 60, cmd);
        assert_eq!(p.pose.feet.z > 0., height <= STEP);
    }
    for slope in [MAX_SLOPE, MAX_SLOPE + 0.01] {
        let mut l = Level::new();
        l.solids.clear();
        let mut b = l.floor;
        b.min.z = 0.;
        b.max.z = 2.;
        b.rise = slope * 2.;
        l.solids.push(b);
        let mut p = start(&l, 0., -2.);
        drive(&l, &mut p, 50, cmd);
        assert_eq!(p.pose.feet.z > 0., slope <= MAX_SLOPE);
    }
}

#[test]
fn jump_ceiling_and_crouch() {
    let l = Level::new();
    let mut p = start(&l, 0., -15.);
    p.step(
        &l,
        Command {
            jump: true,
            ..Default::default()
        },
    );
    let speed = p.velocity.y;
    p.step(
        &l,
        Command {
            jump: true,
            ..Default::default()
        },
    );
    assert!(p.velocity.y < speed);
    drive(&l, &mut p, 50, Command::default());
    assert!(p.grounded && p.pose.feet.y == 0.);
    let mut p = start(&l, -10., 2.8);
    let mut cmd = Command {
        stick: -Vec2::Y,
        crouch: true,
        ..Default::default()
    };
    drive(&l, &mut p, 72, cmd);
    cmd.crouch = false;
    p.step(&l, cmd);
    assert!(p.crouched && p.pose.height == CROUCH);
    drive(&l, &mut p, 60, cmd);
    assert!(!p.crouched && p.pose.height == STAND);
}

#[test]
fn camera_volume_and_recovery() {
    let l = Level::new();
    let mut p = start(&l, 0., -29.);
    let near = p.pose.camera.z;
    assert!(near > -29.8 && near < -29.);
    p.pose.feet.z = -20.;
    p.camera(&l);
    assert!(p.pose.camera.z > -21.);
    drive(&l, &mut p, 60, Command::default());
    assert!(p.pose.camera.z < -23.);
    p.pose.feet.z = -29.;
    p.camera(&l);
    assert!(p.pose.camera.z > -29.8);
}

#[test]
fn pointer_ids_and_cancel() {
    let layout = Layout::new(vec2(2400., 1080.), vec2(150., 50.), vec2(2250., 1000.));
    let mut input = Input::default();
    let a = vec2(500., 700.);
    let b = vec2(1700., 500.);
    let c = layout.center(Action::Jump);
    for (id, pos) in [(12, a), (5, b), (17, c)] {
        input.touch(layout, Touch::Down, id, pos);
    }
    for (id, pos) in [(5, b + vec2(55., 20.)), (17, c), (12, a - Vec2::Y * 140.)] {
        input.touch(layout, Touch::Move, id, pos);
    }
    let cmd = input.command(layout);
    assert!(cmd.stick.y > 0.9 && cmd.look.x > 0. && cmd.jump);
    input.touch(layout, Touch::Up, 5, b);
    let cmd = input.command(layout);
    assert!(cmd.stick.y > 0.9 && !cmd.jump && cmd.look == Vec2::ZERO);
    input.touch(layout, Touch::Cancel, 12, a);
    assert_eq!(input.command(layout).stick, Vec2::ZERO);
    assert!(!input.held(Action::Jump));
    input.touch(layout, Touch::Down, 42, layout.center(Action::Info));
    assert!(input.info && !input.command(layout).jump);
}

#[test]
fn ten_laps() {
    for profile in [Profile::A, Profile::B] {
        run_laps(profile);
    }
}

fn run_laps(profile: Profile) {
    let l = Level::new();
    let mut player = Player::new(&l, 20. / 9.);
    player.profile = profile;
    let mut classic = crate::scene::Scene::new(&l);
    let mut yard = crate::scene::Scene::yard(&l);
    let layout = Layout::new(vec2(2400., 1080.), Vec2::ZERO, vec2(2400., 1080.));
    let input = Input::default();
    let points = [
        vec2(0., -20.),
        vec2(0., -15.),
        vec2(0., -5.),
        vec2(0., 9.),
        vec2(10., 9.),
        vec2(10., 14.),
        vec2(10., 18.),
        vec2(10., 25.),
        vec2(-10., 25.),
        vec2(-10., 9.6),
        vec2(-10., 5.),
        vec2(-10., 2.4),
        vec2(-10., -1.),
        vec2(-10., -8.),
        vec2(-10., -17.),
        vec2(-10., -25.),
        START.xz(),
    ];
    let mut baseline = None;
    for lap in 1..=10 {
        player.step(
            &l,
            Command {
                reset: true,
                ..Default::default()
            },
        );
        assert_eq!(player.pose.feet, START);
        let mut tick = 0;
        for (i, target) in points.iter().enumerate() {
            let mut first = true;
            loop {
                let to = *target - player.pose.feet.xz();
                if to.length() < 0.26 {
                    // Одна и та же физическая поза подаётся в оба вида.
                    // Сравниваем проекцию и проверяем предел буфера в каждой зоне.
                    let camera = player.pose.projection(player.aspect);
                    for scene in [&mut classic, &mut yard] {
                        let data = scene.update(&l, player.pose, &input, layout);
                        assert!(data.len() <= crate::pipeline::CAPACITY);
                        assert_eq!(camera, player.pose.projection(player.aspect));
                    }
                    break;
                }
                let cmd = Command {
                    stick: to.normalize_or_zero() * (to.length() * 1.7).min(1.),
                    jump: i == 10 && first,
                    crouch: i == 12,
                    sprint: i == 10,
                    ..Default::default()
                };
                first = false;
                tick += 1;
                player.step(&l, cmd);
                if tick > 3400
                    || !l.clear(
                        player.pose.feet.xz(),
                        player.pose.feet.y,
                        player.pose.height,
                        RADIUS,
                    )
                {
                    failure(
                        tick,
                        cmd,
                        &player,
                        &format!("lap {lap}, point {i} {target:?}"),
                    );
                }
            }
        }
        println!(
            "profile={profile:?} lap={lap} checkpoints={} ticks={tick} end={:?}",
            points.len(),
            player.pose.feet
        );
        assert_eq!(tick, *baseline.get_or_insert(tick));
    }
}

#[test]
fn focus_reset_clears_all_owners_and_pending_actions() {
    let l = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
    let mut input = Input::default();
    let a = vec2(580., 620.);
    let b = vec2(1700., 430.);
    input.touch(l, Touch::Down, 11, a);
    input.touch(l, Touch::Down, 7, b);
    input.touch(l, Touch::Down, 25, l.center(Action::Jump));
    input.touch(l, Touch::Move, 11, a - Vec2::Y * 100.);
    input.touch(l, Touch::Move, 7, b + Vec2::X * 90.);
    input.clear();
    let cmd = input.command(l);
    assert_eq!(cmd.stick, Vec2::ZERO);
    assert_eq!(cmd.look, Vec2::ZERO);
    assert!(!cmd.jump && !cmd.sprint && !cmd.crouch);
    input.touch(l, Touch::Down, 12, a);
    input.touch(l, Touch::Move, 11, a - Vec2::Y * 90.);
    assert_eq!(input.command(l).stick, Vec2::ZERO);
}

#[test]
fn camera_relative_motion_and_interpolation() {
    let level = Level::new();
    let mut p = Player::new(&level, 20. / 9.);
    let before = p.pose;
    let cmd = Command {
        stick: Vec2::Y,
        look: vec2(std::f32::consts::FRAC_PI_2, 0.),
        ..Default::default()
    };
    p.step(&level, cmd);
    let after = p.pose;
    let half = before.interpolate(after, 0.5);
    assert!(after.feet.x > 0. && (after.feet.z - before.feet.z).abs() < 0.0001);
    assert!(half.feet.distance((before.feet + after.feet) * 0.5) < 0.0001);
    assert!((half.yaw - std::f32::consts::FRAC_PI_4).abs() < 0.0001);
    assert!(half.camera.is_finite());
}

#[test]
fn jump_hits_overhead_and_lands() {
    let mut l = Level::new();
    let mut b = l.floor;
    b.min.y = 2.;
    b.max.y = 2.5;
    l.solids.push(b);
    let mut p = Player::new(&l, 2.);
    let cmd = Command {
        jump: true,
        ..Default::default()
    };
    p.step(&l, cmd);
    let mut max: f32 = 0.;
    for t in 1..60 {
        p.step(&l, Command::default());
        max = max.max(p.pose.feet.y);
        if p.pose.feet.y + p.pose.height > 2.0001 {
            failure(t, cmd, &p, "head <= 2m");
        }
    }
    assert!(max > 0.1 && p.grounded && p.pose.feet.y == 0.);
}

#[test]
fn reset_restores_initial_pose() {
    let level = Level::new();
    let mut p = Player::new(&level, 2.);
    let start = p.pose;
    p.step(
        &level,
        Command {
            stick: Vec2::Y,
            look: vec2(0.7, 0.5),
            jump: true,
            ..Default::default()
        },
    );
    p.step(
        &level,
        Command {
            reset: true,
            ..Default::default()
        },
    );
    assert_eq!(p.pose.feet, start.feet);
    assert_eq!(p.pose.camera, start.camera);
    assert_eq!(p.velocity, glam::Vec3::ZERO);
    assert_eq!(p.pose.yaw, start.yaw);
    assert_eq!(p.pose.pitch, start.pitch);
}

fn run_to_release(
    level: &Level,
    profile: Profile,
    x: f32,
    z: f32,
    dir: Vec2,
) -> (Player, Input, Layout) {
    let mut p = start(level, x, z);
    p.profile = profile;
    let layout = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
    let mut input = Input::default();
    let anchor = vec2(350., 800.);
    input.touch(layout, Touch::Down, 11, anchor);
    input.touch(layout, Touch::Move, 11, anchor + vec2(dir.x, -dir.y) * 190.);
    for _ in 0..60 {
        p.step(level, input.command(layout));
    }
    assert!((p.velocity.length() - RUN).abs() < 0.0001);
    input.touch(layout, Touch::Up, 11, anchor);
    (p, input, layout)
}

#[test]
fn brake_profiles_from_touch_release() {
    let level = Level::new();
    for profile in [Profile::A, Profile::B] {
        for (x, z, dir, expected, ticks) in [
            (
                0.,
                -25.,
                Vec2::Y,
                if profile == Profile::A {
                    0.2975
                } else {
                    0.4477778
                },
                if profile == Profile::A { 10 } else { 14 },
            ),
            (-10., -10.5, -Vec2::Y, 1.0068, 29),
        ] {
            let (mut p, mut input, l) = run_to_release(&level, profile, x, z, dir);
            let before = p.pose;
            let mut first_speed = 0.;
            for t in 1..=ticks {
                let cmd = input.command(l);
                assert_eq!(cmd.stick, Vec2::ZERO);
                let old = p.pose.camera;
                p.step(&level, cmd);
                if t == 1 {
                    first_speed = p.velocity.length();
                }
                let camera_speed = old.distance(p.pose.camera) / DT;
                if (camera_speed - p.velocity.length()).abs() > 0.001 {
                    failure(t, cmd, &p, "same camera and body speed on level ground");
                }
            }
            let stop = p.last_stop.unwrap();
            println!(
                "release {profile:?} x={x} first={first_speed:.6} speed={:.6} ticks={} path={:.6} camera={:.6}",
                stop.speed,
                stop.ticks,
                stop.distance,
                p.pose.camera.distance(before.camera)
            );
            assert_eq!(stop.ticks, ticks as u32);
            assert!((stop.distance - expected).abs() < 0.0001);
            assert!((p.pose.camera.distance(before.camera) - stop.distance).abs() < 0.0001);
            assert!(p.at_rest());
            let rest = p.pose.feet;
            drive(&level, &mut p, 120, Command::default());
            assert_eq!(rest, p.pose.feet);
        }
    }
}

#[test]
fn brake_same_schedules() {
    let level = Level::new();
    for profile in [Profile::A, Profile::B] {
        let mut reference = None;
        for hz in [30, 60, 90, 120] {
            let (mut p, mut input, l) = run_to_release(&level, profile, 0., -25., Vec2::Y);
            let mut clock = Clock::default();
            for frame in 1..=hz {
                let ns = |n| n * 1_000_000_000u64 / hz;
                for _ in 0..clock.advance(Duration::from_nanos(ns(frame) - ns(frame - 1))) {
                    p.step(&level, input.command(l));
                }
            }
            let stop = p.last_stop.unwrap();
            let baseline = *reference.get_or_insert((stop.ticks, stop.distance, p.pose.feet));
            println!(
                "brake {profile:?} hz={hz} ticks={} time={:.6} distance={:.6}",
                stop.ticks,
                stop.ticks as f32 * DT,
                stop.distance
            );
            assert_eq!(clock.tick, 60);
            assert_eq!(stop.ticks, baseline.0);
            assert!((stop.distance - baseline.1).abs() < 0.00001);
            assert!(p.pose.feet.distance(baseline.2) < 0.02);
        }
    }
}

#[test]
fn stop_interruptions_and_reversal() {
    let level = Level::new();
    for profile in [Profile::A, Profile::B] {
        let (mut p, mut input, l) = run_to_release(&level, profile, 0., -25., Vec2::Y);
        p.step(&level, input.command(l));
        let v = p.velocity.z;
        let cmd = Command {
            stick: -Vec2::Y,
            ..Default::default()
        };
        p.step(&level, cmd);
        assert!((v - p.velocity.z - ACCEL * DT).abs() < 0.0001);
        drive(&level, &mut p, 30, cmd);
        assert!(p.velocity.z < -4.3 && p.last_stop.is_none());
        let (mut p, mut input, l) = run_to_release(&level, profile, 0., -25., Vec2::Y);
        p.step(&level, input.command(l));
        p.interrupt();
        drive(&level, &mut p, 30, Command::default());
        assert!(p.last_stop.is_none());
        let (mut p, mut input, l) = run_to_release(&level, profile, 0., -25., Vec2::Y);
        input.touch(l, Touch::Cancel, 11, Vec2::ZERO);
        p.step(&level, input.command(l));
        assert!((p.velocity.z - (RUN - BRAKE * DT)).abs() < 0.0001);
        assert!(p.last_stop.is_none());
        for z in [29.3, -13.95] {
            let (mut p, mut input, l) = run_to_release(&level, profile, 0., -25., Vec2::Y);
            p.pose.feet = if z > 0. {
                vec3(0., 0., z)
            } else {
                vec3(-10., 0., z)
            };
            p.velocity.z = if z > 0. { RUN } else { -RUN };
            p.step(&level, input.command(l));
            drive(&level, &mut p, 60, Command::default());
            assert!(p.last_stop.is_none());
        }
        let (mut p, mut input, l) = run_to_release(&level, profile, 0., -25., Vec2::Y);
        p.pose.feet.z = 28.9;
        p.step(&level, input.command(l));
        drive(&level, &mut p, 60, Command::default());
        assert!(p.pose.feet.z < 29.48 && p.last_stop.is_some());
        p.step(
            &level,
            Command {
                reset: true,
                ..Default::default()
            },
        );
        assert_eq!(p.profile, profile);
        assert!(p.last_stop.is_none());
    }
}

#[test]
fn other_modes_keep_original_braking() {
    let l = Level::new();
    for cmd in [
        Command {
            stick: Vec2::Y * 0.45,
            ..Default::default()
        },
        Command {
            stick: Vec2::Y,
            sprint: true,
            ..Default::default()
        },
        Command {
            stick: Vec2::Y,
            crouch: true,
            ..Default::default()
        },
        Command {
            stick: Vec2::Y,
            jump: true,
            ..Default::default()
        },
    ] {
        let mut a = Player::new(&l, 2.);
        a.profile = Profile::A;
        let mut b = Player::new(&l, 2.);
        b.profile = Profile::B;
        let ticks = if cmd.jump { 8 } else { 30 };
        for p in [&mut a, &mut b] {
            drive(&l, p, ticks, cmd);
            p.step(
                &l,
                Command {
                    released: true,
                    ..Default::default()
                },
            );
            drive(&l, p, 40, Command::default());
        }
        assert_eq!(a.pose.feet, b.pose.feet);
        assert_eq!(a.velocity, b.velocity);
        assert!(b.last_stop.is_none());
    }
}

#[test]
fn camera_orbit_and_near_plane_clearance() {
    let l = Level::new();
    for (name, x, z) in [
        ("open", 0., -20.),
        ("wall", 0., -29.4),
        ("column", -1.6, -3.0),
        ("ramp", 10., 16.),
        ("corner", 19.4, 29.4),
    ] {
        let mut p = start(&l, x, z);
        p.pose.feet.y = l.ground(p.pose.feet.xz(), RADIUS, 1., MAX_SLOPE);
        let mut hidden = 0;
        let mut nearest: f32 = 100.;
        for pitch in [-0.9, -0.13, 0.0, 0.65] {
            p.pose.pitch = pitch;
            for step in 0..360 {
                p.pose.yaw = (step as f32).to_radians();
                p.camera(&l);
                let pose = p.pose;
                nearest = nearest.min(pose.pivot().distance(pose.camera));
                if name == "open" && pitch == -0.13 {
                    assert!(pose.pivot().distance(pose.camera) > 3.1);
                }
                hidden += pose.hide_head as u32;
                let half = NEAR * (FOV * 0.5).tan();
                let q = glam::Quat::from_rotation_y(pose.yaw) * glam::Quat::from_rotation_x(-pitch);
                for dx in [-1., 1.] {
                    for dy in [-1., 1.] {
                        let corner = pose.camera + q * vec3(dx * half * p.aspect, dy * half, NEAR);
                        for point in [corner, pose.camera, pose.pivot().lerp(pose.camera, 0.5)] {
                            if point.y < 0.
                                || l.solids.iter().any(|b| {
                                    point.x > b.min.x
                                        && point.x < b.max.x
                                        && point.z > b.min.z
                                        && point.z < b.max.z
                                        && point.y > b.min.y
                                        && point.y < b.top(point.z)
                                })
                            {
                                failure(
                                    step,
                                    Command::default(),
                                    &p,
                                    &format!("clear near plane at {name} {point:?}"),
                                );
                            }
                        }
                    }
                }
            }
        }
        println!("orbit {name}: min={nearest:.4}m hidden={hidden}/1440");
        if name == "open" {
            assert_eq!(hidden, 0);
            let floor = NEAR * (FOV * 0.5).tan();
            let radius = vec3(floor * p.aspect, floor, NEAR).length() + 0.04;
            let max_tilt = 0.65f32;
            let expected = vec3(0.61, 0.28, -3.1).length() * (STAND - 0.16 - radius)
                / (3.1 * max_tilt.sin() - 0.28 * max_tilt.cos());
            assert!((nearest - expected).abs() < 0.0001);
        }
        if name == "wall" || name == "column" || name == "corner" {
            assert!(hidden > 0);
        }
    }
}

#[test]
fn head_hysteresis_and_repeated_recovery() {
    let level = Level::new();
    let mut p = start(&level, 0., -25.);
    let normal = p.pose.camera.distance(p.pose.pivot());
    for cycle in 0..4 {
        let before = p.pose;
        p.pose.feet.z = -29.4;
        p.camera(&level);
        assert!(p.pose.hide_head);
        assert_eq!(before.interpolate(p.pose, 0.1).camera, p.pose.camera);
        p.pose.feet.z = -28.7;
        for _ in 0..15 {
            p.camera(&level);
        }
        let mid = p.pose.camera.distance(p.pose.pivot());
        assert!(
            (0.85..1.10).contains(&mid) && p.pose.hide_head,
            "cycle {cycle}, middle {mid}"
        );
        p.pose.feet.z = -25.;
        let mut last = mid;
        for _ in 0..60 {
            p.camera(&level);
            let d = p.pose.camera.distance(p.pose.pivot());
            assert!(d >= last - 0.0001 && d - last < 0.10);
            last = d;
        }
        assert!(!p.pose.hide_head && (last - normal).abs() < 0.0001);
        p.pose.feet.z = -28.7;
        p.camera(&level);
        assert!(!p.pose.hide_head);
    }
    p.pose.feet.z = -29.4;
    p.camera(&level);
    assert!(p.pose.hide_head);
    p.step(
        &level,
        Command {
            reset: true,
            ..Default::default()
        },
    );
    assert!(!p.pose.hide_head);
    assert_eq!(p.pose.feet, START);
}

#[test]
fn camera_ramp_exit_and_return() {
    let l = Level::new();
    let mut p = start(&l, 10., 14.);
    p.pose.feet.y = 0.64;
    let forward = Command {
        stick: Vec2::Y,
        ..Default::default()
    };
    drive(&l, &mut p, 100, forward);
    assert!(p.pose.feet.z > 18. && p.pose.feet.y == 0.);
    assert!(p.pose.camera.distance(p.pose.pivot()) > 3.1 && !p.pose.hide_head);
    drive(
        &l,
        &mut p,
        100,
        Command {
            stick: -Vec2::Y,
            ..Default::default()
        },
    );
    assert!(p.pose.feet.z < 18. && p.pose.feet.y > 0.);
}

#[test]
fn cold_start_uses_accepted_profile() {
    let level = Level::new();
    let mut p = Player::new(&level, 20. / 9.);
    assert_eq!(p.profile, Profile::B);
    assert_eq!(Profile::default(), Profile::B);
    let mut c = Command {
        stick: Vec2::Y,
        ..Default::default()
    };
    drive(&level, &mut p, 60, c);
    c.stick = Vec2::ZERO;
    c.released = true;
    p.step(&level, c);
    drive(&level, &mut p, 13, Command::default());
    assert_eq!(p.last_stop.unwrap().ticks, 14);
    assert!((p.last_stop.unwrap().distance - 0.4478).abs() < 0.0001);
}

#[cfg(test)]
pub(crate) mod scenarios {
    use crate::{
        level::Level,
        sim::{Command, Player},
    };
    use glam::{Vec2, vec2, vec3};
    pub const NAMES: [&str; 6] = ["floor", "ramp", "steps", "edge", "wall", "jump"];

    pub fn spawn(level: &Level, case: usize) -> Player {
        let mut p = Player::new(level, 20. / 9.);
        p.pose.feet = match case {
            0 | 5 => vec3(-5., 0., -23.),
            1 => vec3(10., 0., 18.4),
            2 => vec3(10., 0., 9.9),
            3 => vec3(11.16, 0.64, 13.6),
            _ => vec3(-5., 0., 28.9),
        };
        if case == 1 {
            p.pose.yaw = std::f32::consts::PI;
        }
        p.camera(level);
        p
    }

    pub fn command(case: usize, t: u64) -> Command {
        let stick = match (case, t) {
            (0, 0..=69) => vec2(0., 0.54),
            (0, 100..=139) => vec2(-0.75, 0.),
            (0, 165..=209) => vec2(0., -0.8),
            (0, 230..=259) => vec2(0., 1.),
            (1, 0..=158) => vec2(0., 0.58),
            (2, 0..=182) => vec2(0., 0.53),
            (3, 0..=50) => vec2(0.52, 0.),
            (4, 0..=179) => Vec2::Y,
            (5, 6..=136) => vec2(0., 0.55),
            _ => Vec2::ZERO,
        };
        Command {
            stick,
            jump: case == 5 && t == 183,
            sprint: case == 0 && (230..=259).contains(&t),
            released: matches!((case, t), (0, 70 | 140 | 210 | 260) | (5, 137)),
            look: vec2(
                if case == 0 && (270..=299).contains(&t) {
                    0.032
                } else {
                    0.
                },
                0.,
            ),
            ..Default::default()
        }
    }

    // Сумма битов всей физической траектории, а не только конечной точки.
    pub fn trace(hash: u64, p: &Player) -> u64 {
        p.pose
            .feet
            .to_array()
            .into_iter()
            .chain(p.velocity.to_array())
            .chain([p.pose.yaw, p.pose.height, p.grounded as u8 as f32])
            .chain(p.pose.camera.to_array())
            .fold(hash, |h, v| h.rotate_left(7) ^ u64::from(v.to_bits()))
    }

    #[test]
    fn movement_baseline_trace() {
        let level = Level::with_workshop();
        for profile in [crate::sim::Profile::A, crate::sim::Profile::B] {
            for (case, name) in NAMES.into_iter().enumerate() {
                let mut p = spawn(&level, case);
                p.profile = profile;
                let mut hash = 0;
                let mut climb = 0.0_f32;
                for t in 0..420 {
                    p.step(&level, command(case, t));
                    hash = trace(hash, &p);
                    climb = climb.max(p.pose.feet.y);
                }
                println!(
                    "{profile:?} {name} {hash:016x} end {:?} max_y {climb:.3}",
                    p.pose.feet
                );
            }
        }
    }
}
