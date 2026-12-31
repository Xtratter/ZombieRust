use super::{DARK, Level, Material, PALE, STRIPE, Scene, Solid, Vec2, Vec3, vec2, vec3};

const STEEL: Vec3 = vec3(0.32, 0.40, 0.46);
const RUST: Vec3 = vec3(0.72, 0.33, 0.15);
const SEED: u32 = 0x0052_0a11;

fn inward(wall: usize) -> Vec3 {
    let n = if wall < 2 { Vec3::Z } else { Vec3::X };
    if wall % 2 == 0 { n } else { -n }
}

fn box_at(center: Vec3, size: Vec3, color: Vec3) -> Solid {
    Solid {
        min: center - size * 0.5,
        max: center + size * 0.5,
        color,
        rise: 0.,
    }
}

impl Scene {
    pub(super) fn environment(&mut self, level: &Level) {
        self.material = Material::Sky;
        self.quad(
            [
                vec3(-1., -1., 1.),
                vec3(1., -1., 1.),
                vec3(1., 1., 1.),
                vec3(-1., 1., 1.),
            ],
            Vec3::Y,
            PALE,
        );
        self.material = Material::Concrete;
        let mut seed = SEED;
        for x in -5..5 {
            for z in -7..8 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                self.detail = 2 + (seed >> 10 & 127);
                let tint = 0.96 + (seed >> 24) as f32 * (0.08 / 255.);
                let min = vec2(x as f32 * 4., z as f32 * 4. - 2.);
                self.patch(
                    min,
                    min + Vec2::splat(4.),
                    0.,
                    vec3(0.53, 0.54, 0.52) * tint,
                );
            }
        }
        self.detail = 0;
        for (index, b) in level.pads.iter().enumerate() {
            self.material = if index == 0 {
                Material::Dry
            } else {
                Material::Wet
            };
            self.block(*b);
        }
        self.material = Material::Steel;
        for (i, b) in level.solids[..level.workshop].iter().enumerate() {
            if i < 4 {
                self.box_faces_except(*b, glam::Quat::IDENTITY, Vec3::ZERO, Some(inward(i)));
            } else {
                self.block(*b);
                self.material = Material::Trim;
                self.trim(*b);
                self.material = Material::Steel;
            }
        }
        self.perimeter(level);
        if level.solids.len() > level.workshop {
            self.workshop(level);
        }
    }

    fn trim(&mut self, b: Solid) {
        let lo = b.min;
        let hi = b.max;
        let w = hi.x - lo.x;
        let d = hi.z - lo.z;
        let top = vec3(0., 1., -b.rise / d).normalize();
        if b.rise != 0. || (hi.y < 0.7 && w < 3.) {
            for sign in [0., 1.] {
                let edge = lo.x + sign * (w - 0.11);
                let strip = |x, z| vec3(x, b.top(z) + 0.006, z);
                self.quad(
                    [
                        strip(edge, lo.z),
                        strip(edge + 0.11, lo.z),
                        strip(edge + 0.11, hi.z),
                        strip(edge, hi.z),
                    ],
                    top,
                    STRIPE,
                );
            }
            if b.rise != 0. {
                for i in 0..4 {
                    let z = lo.z + (i as f32 + 0.25) * d / 4.;
                    let strip = |x, z| vec3(x, b.top(z) + 0.005, z);
                    self.detail = 1;
                    self.quad(
                        [
                            strip(lo.x + 0.13, z),
                            strip(hi.x - 0.13, z),
                            strip(hi.x - 0.13, z + 0.055),
                            strip(lo.x + 0.13, z + 0.055),
                        ],
                        top,
                        STEEL,
                    );
                    self.detail = 0;
                    for x in [lo.x + 0.20, hi.x - 0.25] {
                        let bolt = |x, z| vec3(x, b.top(z) + 0.009, z);
                        self.quad(
                            [
                                bolt(x, z),
                                bolt(x + 0.05, z),
                                bolt(x + 0.05, z + 0.05),
                                bolt(x, z + 0.05),
                            ],
                            top,
                            PALE,
                        );
                    }
                }
            }
            return;
        }
        if w > 4. && lo.y > 1. {
            // Отражающий кант на нижней плоскости балки.
            self.quad(
                [
                    vec3(lo.x, lo.y - 0.003, lo.z),
                    vec3(hi.x, lo.y - 0.003, lo.z),
                    vec3(hi.x, lo.y - 0.003, hi.z),
                    vec3(lo.x, lo.y - 0.003, hi.z),
                ],
                -Vec3::Y,
                PALE,
            );
        }
        if w > 4. && hi.y < 2. {
            for i in 0..9 {
                let x = lo.x + i as f32 * w / 9.;
                for side in [-1., 1.] {
                    let z = (lo.z + hi.z) * 0.5 + side * (d * 0.5 + 0.004);
                    self.quad(
                        [
                            vec3(x, hi.y - 0.14, z),
                            vec3(x + w / 9., hi.y - 0.14, z),
                            vec3(x + w / 9., hi.y - 0.04, z),
                            vec3(x, hi.y - 0.04, z),
                        ],
                        Vec3::Z * side,
                        if i % 2 == 0 { STRIPE } else { DARK },
                    );
                }
            }
        }
        if w > 1.3 || d > 1.3 || hi.y < 2. {
            return;
        }
        for y in [0.12, 1.05, 2.77] {
            self.detail = u32::from(y != 1.05);
            self.block(box_at(
                vec3((lo.x + hi.x) * 0.5, y, (lo.z + hi.z) * 0.5),
                vec3(w + 0.008, 0.12, d + 0.008),
                if y == 1.05 { STRIPE } else { STEEL },
            ));
        }
        self.detail = 0;
        for side in [-1., 1.] {
            let z = (lo.z + hi.z) * 0.5 + side * (d * 0.5 + 0.012);
            for x in [lo.x + 0.09, hi.x - 0.09] {
                for y in [0.12, 2.77] {
                    let center = vec3(x, y, z);
                    let a = vec3(0.035, 0., 0.);
                    let b = vec3(0., 0.035, 0.);
                    self.quad(
                        [
                            center - a - b,
                            center + a - b,
                            center + a + b,
                            center - a + b,
                        ],
                        Vec3::Z * side,
                        PALE,
                    );
                }
            }
        }
    }

    fn perimeter(&mut self, level: &Level) {
        // Лучевой обход уже содержит четыре замкнутых коллайдера стен.
        // Видимая облицовка и сопряжения остаются в растровой карте теней.
        for (i, b) in level.solids[..4].iter().enumerate() {
            let along = if i < 2 { Vec3::X } else { Vec3::Z };
            let inward = inward(i);
            let center = (b.min + b.max) * 0.5 + inward * 0.203;
            let length = if i < 2 { 40. } else { 60. };
            let panels = length as usize / 4;
            for k in 0..panels {
                let start = center + along * (k as f32 * 4. - length * 0.5);
                let paint = if i == 0 {
                    vec3(0.46, 0.52, 0.57)
                } else {
                    vec3(0.61, 0.64, 0.64)
                };
                let patch = |scene: &mut Self, x0, x1, y0, y1, depth, color, detail| {
                    let p = |x, y| start + along * x + Vec3::Y * y + inward * depth;
                    scene.detail = detail;
                    scene.quad([p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)], inward, color);
                };
                let point = |x, y, depth| start + along * x + Vec3::Y * y + inward * depth;
                let side = |scene: &mut Self, x, y0, y1, depth0, depth1| {
                    scene.detail = 1;
                    scene.quad(
                        [
                            point(x, y0, depth0),
                            point(x, y1, depth0),
                            point(x, y1, depth1),
                            point(x, y0, depth1),
                        ],
                        inward,
                        STEEL,
                    );
                };
                let base = |scene: &mut Self, y0, y1| {
                    if y1 > y0 {
                        patch(scene, 0.16, 4., y0, y1, 0., paint, 0);
                        patch(scene, 0., 0.16, y0, y1, 0.004, STEEL, 1);
                        side(scene, 0.16, y0, y1, 0., 0.004);
                        side(scene, 0., y0, y1, 0., 0.004);
                    }
                };
                let rim = |scene: &mut Self, y, paint| {
                    scene.detail = 0;
                    for (x0, x1, d) in [(0., 0.16, 0.004), (0.16, 4., 0.)] {
                        scene.quad(
                            [
                                point(x0, y, d),
                                point(x1, y, d),
                                point(x1, y, 0.007),
                                point(x0, y, 0.007),
                            ],
                            inward,
                            paint,
                        );
                    }
                };
                let patterned = (i == 1 && k == 6) || (i == 0 && k == 2);
                if patterned {
                    let mut y0 = -1.4;
                    for row in 0..7 {
                        let y = row as f32 * 0.38 - 1.36;
                        base(self, y0, y);
                        patch(
                            self,
                            0.,
                            4.,
                            y,
                            y + 0.35,
                            0.007,
                            if i == 1 { RUST } else { STEEL },
                            u32::from(i == 0),
                        );
                        let shade = if i == 1 { RUST } else { STEEL };
                        rim(self, y, shade);
                        rim(self, y + 0.35, shade);
                        side(self, 0., y, y + 0.35, 0., 0.007);
                        side(self, 4., y, y + 0.35, 0.004, 0.007);
                        y0 = y + 0.35;
                    }
                    base(self, y0, 1.4);
                } else {
                    base(self, -1.4, 1.4);
                }
                self.detail = 0;
            }
        }
        // За пределами стен остаются только силуэты. Внутренние панели
        // и крепёж — накладки на уже существующие препятствия.
        for x in [-12., 0., 12.] {
            self.block(box_at(
                vec3(x, 3.8, 39.),
                vec3(11.9, 7.6, 10.),
                vec3(0.40, 0.47, 0.49),
            ));
            self.block(box_at(vec3(x, 7.8, 39.), vec3(12., 0.4, 10.3), RUST));
            for y in [4.1, 6.1] {
                self.block(box_at(vec3(x, y, 33.94), vec3(10., 1.1, 0.08), DARK));
            }
        }
        self.detail = 1;
        for x in [-9., -6.] {
            for z in [36., 39.] {
                self.block(box_at(vec3(x, 6., z), vec3(0.3, 12., 0.3), STEEL));
            }
        }
        for y in [4., 8., 11.] {
            self.block(box_at(vec3(-7.5, y, 37.5), vec3(3.2, 0.2, 3.2), STEEL));
        }
        let tank = self.vertices.len();
        for i in 0..16 {
            let ring = |k: i32, y: f32, r: f32| {
                let v = Vec2::from_angle(k as f32 * std::f32::consts::TAU / 16.) * r;
                vec3(-7.5 + v.x, y, 37.5 + v.y)
            };
            let n = Vec2::from_angle((i as f32 + 0.5) * std::f32::consts::TAU / 16.);
            for (bottom, top, r0, r1, color) in [
                (11., 12., 0.5, 2.6, STEEL),
                (12., 15., 2.6, 2.6, RUST),
                (15., 15.8, 2.6, 0.05, STEEL),
            ] {
                self.detail = u32::from(bottom != 12.);
                self.quad(
                    [
                        ring(i, bottom, r0),
                        ring(i + 1, bottom, r0),
                        ring(i + 1, top, r1),
                        ring(i, top, r1),
                    ],
                    vec3(n.x, (r0 - r1) / (top - bottom), n.y).normalize(),
                    color,
                );
            }
        }
        self.trace_triangles(tank);
        for x in [-14., -10., -6.] {
            self.detail = 0;
            self.block(box_at(
                vec3(x, 5., -36.),
                vec3(3., 10., 5.),
                vec3(0.55, 0.51, 0.43),
            ));
            self.detail = 1;
            self.block(box_at(vec3(x, 10.2, -36.), vec3(3.3, 0.4, 5.2), STEEL));
        }
        self.detail = 0;
    }
}
#[test]
fn cast_shadow_direction_and_contact_surface() {
    use crate::sun::{Sun, project};
    let level = Level::new();
    let sun = Sun::default();
    let dir = sun.direction();
    for b in &level.solids {
        let p = vec3(b.min.x, b.top(b.min.z), b.min.z);
        let q = p - dir * (p.y / dir.y);
        assert!(p.y == 0. || (q.x < p.x && q.z > p.z));
        assert!((project(p, sun) - project(q, sun)).truncate().length() < 0.000001);
    }
    let ramp = level.solids.iter().find(|b| b.rise < 0.).unwrap();
    let p = vec3(10., ramp.top(16.), 16.);
    let top = p + dir * 0.63;
    assert!((project(top, sun) - project(p, sun)).truncate().length() < 0.000001);
    assert!(project(top, sun).z < project(p, sun).z);
}

#[test]
fn contact_shadow_clips_platform_and_walls() {
    use crate::sun::{Sun, project};
    let level = Level::new();
    let scene = Scene::yard(&level);
    for b in &level.solids {
        for p in [
            b.min,
            vec3(b.max.x, b.top(b.min.z), b.min.z),
            vec3(b.min.x, b.top(b.max.z), b.max.z),
        ] {
            assert!(
                scene
                    .vertices
                    .iter()
                    .any(|v| v.position == p.to_array()
                        && v.material & 255 == Material::Steel as u32)
            );
            assert!(project(p, Sun::default()).cmpge(Vec3::ZERO).all());
        }
    }
    let ramp = level.solids.iter().find(|b| b.rise < 0.).unwrap();
    let p = vec3(10., ramp.top(16.), 16.);
    let normal = vec3(0., 1., -ramp.slope() * ramp.rise.signum()).normalize();
    assert!(
        scene
            .vertices
            .iter()
            .any(|v| v.normal == normal.to_array() && v.material & 255 == Material::Steel as u32)
    );
    assert!(p.y > 0.);
}

#[test]
fn shadow_projection_precision_at_rest() {
    use crate::sun::{Sun, WIDTH, project};
    let scene = Scene::yard(&Level::new());
    let mut margin = 1.;
    for quarter in 0..4 {
        for low in [false, true] {
            let sun = Sun {
                quarter,
                low,
                ..Default::default()
            };
            for v in &scene.vertices {
                if v.material & 255 != Material::Steel as u32 {
                    continue;
                }
                let p = Vec3::from(v.position);
                let a = project(p, sun);
                assert_eq!(a, project(p, sun));
                margin = f32::min(margin, a.min_element().min((Vec3::ONE - a).min_element()));
                let next = project(p + sun.direction() * 0.1, sun);
                assert!(next.z < a.z);
                assert!((a - next).truncate().length() * WIDTH < 0.00002);
            }
        }
    }
    println!("minimum light volume margin {margin:.6}");
    assert!(margin > 2. / 1024.);
}

#[test]
fn contact_shadow_tracks_interpolated_pose_at_four_rates() {
    use crate::{
        sim::{Clock, Command, Player},
        sun::{Sun, project},
    };
    use std::time::Duration;
    let level = Level::new();
    let mut scene = Scene::yard(&level);
    let mut end = None;
    for hz in [30u64, 60, 90, 120] {
        let mut player = Player::new(&level, 20. / 9.);
        let mut previous = player.pose;
        let mut clock = Clock::default();
        let mut old = 0;
        for i in 1..=hz * 2 {
            let time = i * 1_000_000_000 / hz;
            for _ in 0..clock.advance(Duration::from_nanos(time - old)) {
                previous = player.pose;
                player.step(
                    &level,
                    Command {
                        stick: Vec2::Y,
                        ..Default::default()
                    },
                );
            }
            old = time;
            let pose = previous.interpolate(player.pose, clock.alpha());
            let count = scene.static_count();
            let vertices = scene.update(
                &level,
                pose,
                &crate::input::Input::default(),
                crate::input::Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO),
            );
            let foot = Vec3::from(vertices[count].position);
            assert!((foot - pose.feet - vec3(-0.205, 0., -0.105)).length() < 0.00001);
            let dir = Sun::default().direction();
            let shadow = foot - dir * (foot.y / dir.y);
            assert!(
                (project(foot, Sun::default()) - project(shadow, Sun::default()))
                    .truncate()
                    .length()
                    < 0.00001
            );
        }
        assert_eq!(clock.tick, 120);
        if let Some(last) = end {
            assert_eq!(last, player.pose.feet);
        }
        end = Some(player.pose.feet);
    }
}

#[test]
fn contact_shadow_at_step_and_ramp_transitions() {
    use crate::sim::{Command, Player};
    let level = Level::new();
    let mut player = Player::new(&level, 20. / 9.);
    player.pose.feet = vec3(10., 0., 9.);
    player.camera(&level);
    let mut highest = 0f32;
    let mut contact = 0;
    let ramp = level.solids.iter().find(|b| b.rise < 0.).unwrap();
    for _ in 0..160 {
        player.step(
            &level,
            Command {
                stick: Vec2::Y,
                ..Default::default()
            },
        );
        let p = player.pose.feet;
        highest = highest.max(p.y);
        if p.z > 14.4 && p.z < 18. && player.grounded {
            contact += 1;
            assert!((p.y - ramp.top(p.z)).abs() < 0.06);
        }
    }
    assert!(player.pose.feet.z > 18. && highest >= 0.64 && contact > 0);
}

#[test]
fn shadow_displacement_during_frame_delays() {
    use crate::{
        sim::{Clock, Command, Player},
        sun::{Sun, project},
    };
    use std::time::Duration;
    let level = Level::new();
    let mut player = Player::new(&level, 20. / 9.);
    let command = Command {
        stick: Vec2::Y,
        ..Default::default()
    };
    for _ in 0..60 {
        player.step(&level, command);
    }
    let mut clock = Clock::default();
    let mut previous = player.pose;
    let mut last = player.pose.feet;
    for millis in [16, 33, 50, 100, 160, 16] {
        let steps = clock.advance(Duration::from_millis(millis));
        for _ in 0..steps {
            previous = player.pose;
            player.step(&level, command);
        }
        let p = previous.interpolate(player.pose, clock.alpha()).feet;
        assert!(steps <= 6 && p.distance(last) <= 0.441);
        let a = project(p, Sun::default());
        let b = project(last, Sun::default());
        assert!((a - b).length() < 0.005);
        last = p;
    }
}
