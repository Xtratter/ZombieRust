use super::*;
use crate::{
    movement::Animator,
    sim::{Clock, Command},
};
use std::time::Duration;

#[derive(Clone, Copy)]
pub struct Frame {
    pub pose: Pose,
    pub view: View,
    pub rig: Option<crate::movement::Rig>,
    pub first: bool,
}

pub const ASPECT: f32 = 20. / 9.;

pub fn take(
    level: &Level,
    case: usize,
    mode: impl Fn(u32) -> Mode,
    ticks: u32,
    mut frame: impl FnMut(u32, Frame, &Player, &Controller, Settings),
) {
    let (feet, yaw) = [
        (vec3(-4., 0., -19.), 0.),
        (vec3(10., 0., 8.55), 0.),
        (vec3(-10., 0., -1.), 0.),
        (vec3(-18.9, 0., -28.65), -2.35),
    ][case];
    let mut player = Player::new(level, ASPECT);
    player.pose.feet = feet;
    player.pose.yaw = yaw;
    player.camera(level);
    let mut control = Controller::default();
    let mut anim = Animator::default();
    let mut last_mode = mode(0);
    for tick in 0..ticks {
        let this_mode = mode(tick);
        if last_mode != this_mode {
            last_mode = this_mode;
            control = Controller::default();
        }
        let settings = Settings {
            mode: this_mode,
            ..Default::default()
        };
        let before = player.pose;
        let speed = player.velocity;
        let ground = player.grounded;
        let cmd = command(case, tick);
        player.step_with_camera(level, cmd, this_mode);
        let movement = crate::movement::Options::default().for_camera(this_mode);
        anim.step(level, before, speed.y, &player, movement, false);
        control.tick(before, speed, ground, &player, settings, cmd.sprint);
        let pose = player.pose;
        let view = control.sample(level, &player, pose, Vec2::ZERO, 1., settings);
        frame(
            tick,
            Frame {
                pose,
                view,
                rig: if movement.enabled() {
                    anim.sample(level, pose, 1.)
                } else {
                    None
                },
                first: this_mode == Mode::First,
            },
            &player,
            &control,
            settings,
        );
    }
}

fn command(case: usize, tick: u32) -> Command {
    let mut cmd = Command::default();
    match case {
        0 => {
            cmd.stick = match tick {
                0..=45 => vec2(0., 0.45),
                46..=95 => vec2(0., 1.),
                96..=146 => vec2(0.55, 0.65),
                171..=220 => vec2(-0.55, 0.),
                221..=265 => vec2(0., -0.65),
                266..=335 => vec2(0., 0.45),
                _ => Vec2::ZERO,
            };
            cmd.sprint = (46..96).contains(&tick);
            cmd.released = tick == 147;
            cmd.jump = tick == 273;
            cmd.crouch = (310..=335).contains(&tick);
            cmd.look.y = match tick {
                0..=17 => -0.07,
                73..=95 => 0.063,
                264..=280 => -0.062,
                336..=375 => 0.085,
                _ => 0.,
            };
        }
        1 => cmd.stick = vec2(0., if tick < 235 { 0.59 } else { -0.59 }),
        2 => {
            cmd.stick = vec2(0., 0.48);
            cmd.crouch = (33..105).contains(&tick);
        }
        3 => {
            cmd.stick = vec2(0., 0.95);
            cmd.look.x = if (65..105).contains(&tick) {
                -0.017
            } else {
                0.
            };
            cmd.look.y = if (108..140).contains(&tick) {
                -0.075
            } else {
                0.
            };
        }
        _ => unreachable!(),
    }
    cmd
}

#[test]
fn camera_route_collisions_and_physics() {
    let level = Level::with_workshop();
    for (case, n) in [376, 415, 150, 150].into_iter().enumerate() {
        let mut baseline = Vec::new();
        take(
            &level,
            case,
            |_| Mode::Third,
            n,
            |_, _, player, _, _| {
                baseline.push((
                    player.pose.feet,
                    player.velocity,
                    player.grounded,
                    player.crouched,
                ));
            },
        );
        take(
            &level,
            case,
            |_| Mode::First,
            n,
            |tick, f, player, _, _| {
                let r = f.view.clearance(player.aspect);
                for solid in std::iter::once(&level.floor).chain(&level.solids) {
                    let p = f.view.eye;
                    let horizontal = vec3(
                        p.x.clamp(solid.min.x, solid.max.x),
                        p.y,
                        p.z.clamp(solid.min.z, solid.max.z),
                    );
                    assert!(
                        p.distance_squared(horizontal) >= (r - 0.0003).powi(2)
                            || p.y - r >= solid.top(horizontal.z) - 0.0003
                            || p.y + r <= solid.min.y + 0.0003,
                        "маршрут {case} шаг {tick} глаз {p:?} грань {solid:?}",
                    );
                }
                assert_eq!(
                    baseline[tick as usize],
                    (
                        player.pose.feet,
                        player.velocity,
                        player.grounded,
                        player.crouched
                    )
                );
            },
        );
        if case == 0 {
            assert!(baseline.iter().any(|entry| !entry.2));
            assert!(baseline.iter().any(|entry| entry.3));
        }
        if case == 1 {
            assert!(baseline.iter().any(|entry| entry.0.y > 0.6));
            assert!(baseline.last().unwrap().0.y < 0.2);
        }
        if case == 2 {
            assert!(baseline.iter().any(|entry| entry.0.z > 0.8 && entry.3));
        }
    }
}

#[test]
fn camera_frame_rates_and_vertical_aim() {
    let level = Level::new();
    for hz in [30u64, 60, 90, 120] {
        let mut clock = Clock::default();
        let mut player = Player::new(&level, ASPECT);
        let mut control = Controller::default();
        let settings = Settings::default();
        let mut tick = 0;
        let mut last = 0;
        for i in 1..=4 * hz {
            let ns = i * 1_000_000_000 / hz;
            for _ in 0..clock.advance(Duration::from_nanos(ns - last)) {
                let before = player.pose;
                let speed = player.velocity;
                let ground = player.grounded;
                let cmd = command(0, tick);
                player.step_with_camera(&level, cmd, Mode::First);
                control.tick(before, speed, ground, &player, settings, cmd.sprint);
                tick += 1;
            }
            last = ns;
            let v = control.sample(
                &level,
                &player,
                player.pose,
                Vec2::ZERO,
                clock.alpha(),
                settings,
            );
            let inverse = v.projection(ASPECT).inverse();
            let projected_direction = (inverse.project_point3(Vec3::Z) - v.eye).normalize();
            assert!(projected_direction.dot(v.direction()) > 0.99999);
        }
        assert_eq!(tick, 240);
        let v = control.sample(&level, &player, player.pose, Vec2::ZERO, 1., settings);
        let mut reference = Vec3::ZERO;
        take(
            &level,
            0,
            |_| Mode::First,
            240,
            |tick, f, _, _, _| {
                // Маршрут take имеет другую мировую точку старта.
                if tick == 239 {
                    reference = f.view.eye - f.pose.feet;
                }
            },
        );
        assert!((v.eye - player.pose.feet).abs_diff_eq(reference, 0.0001));
    }
    let pl = Player::new(&level, ASPECT);
    let ctl = Controller::default();
    for sign in [-1., 1.] {
        let v = ctl.sample(
            &level,
            &pl,
            pl.pose,
            vec2(0., 20. * sign),
            1.,
            Default::default(),
        );
        assert!(v.direction().y * sign > 0.999);
        assert!(v.projection(ASPECT).is_finite());
    }
}

#[test]
fn camera_profiles_and_comfort_are_independent() {
    let level = Level::new();
    let mut settings = Settings::default();
    Item::Fov.set(&mut settings, 6);
    Item::InvertY.set(&mut settings, 1);
    Item::Comfort.set(&mut settings, 1);
    Item::View.set(&mut settings, 1);
    Item::Fov.set(&mut settings, 1);
    Item::Shoulder.set(&mut settings, 1);
    assert_eq!(Settings::parse(&settings.encode()), Some(settings));
    Item::View.set(&mut settings, 0);
    assert_eq!(Item::Fov.value(settings), 6);
    assert_eq!(settings.preset().look(Vec2::ONE).y, -1.);
    take(
        &level,
        0,
        |_| Mode::First,
        141,
        |_, f, player, control, _| {
            let c = control.sample(&level, player, f.pose, Vec2::ZERO, 1., settings);
            assert_eq!(c.fov, 100_f32.to_radians());
            assert_eq!(c.roll, 0.);
            assert!(c.direction().abs_diff_eq(f.view.direction(), 0.00002));
        },
    );
    Item::Reset.set(&mut settings, 0);
    assert_eq!(settings, Settings::default());
}

#[test]
fn camera_sweep_matches_moving_solid_and_sloped_top() {
    let mut level = Level::new();
    let mut obstacle = level.solids[0];
    obstacle.min = vec3(-0.12, 0.14, 0.10);
    obstacle.max = vec3(0.12, 1.20, 0.15);
    level.solids.push(obstacle);
    let start = vec3(0., 0.5, 0.);
    let goal = vec3(0., 0.5, 0.3);
    assert!(clip(&level, start, goal, 0.04).z < 0.06);
    level.solids.last_mut().unwrap().min.x = 2.;
    level.solids.last_mut().unwrap().max.x = 3.;
    assert_eq!(clip(&level, start, goal, 0.04), goal);
    let level = Level::new();
    assert_eq!(
        clip(&level, vec3(10., 1.1, 17.9), vec3(10., 0.4, 17.9), 0.04).y,
        0.4
    );
}
