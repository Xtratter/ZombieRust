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
    let level = Level::new();
    let mut base = None;
    for hz in [30, 60, 90, 120] {
        let mut p = Player::new(&level, 20. / 9.);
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
            "hz={hz} ticks={} feet={:?} difference={distance}m",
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
    let l = Level::new();
    let mut player = Player::new(&l, 20. / 9.);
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
            "lap={lap} checkpoints={} ticks={tick} end={:?}",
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
