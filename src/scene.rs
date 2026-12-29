use crate::{
    input::{Action, BUTTONS, Input, Layout},
    level::{Level, Solid, TRACK},
    sim::{FOV, NEAR, Pose},
};
use glam::{Mat4, Quat, Vec2, Vec3, vec2, vec3};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 3],
}

impl Pose {
    pub fn projection(self, aspect: f32) -> Mat4 {
        let q = Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(-self.pitch);
        let view = Mat4::look_to_lh(self.camera, q * Vec3::Z, Vec3::Y);
        let mut projection = Mat4::perspective_lh(FOV, aspect, NEAR, 100.);
        projection.y_axis.y *= -1.;
        projection * view
    }
}

pub struct Scene {
    vertices: Vec<Vertex>,
    static_count: usize,
}

const STRIPE: Vec3 = vec3(1., 0.79, 0.15);
const PALE: Vec3 = vec3(0.94, 0.97, 1.);
const DARK: Vec3 = vec3(0.08, 0.14, 0.19);

impl Scene {
    pub fn new(level: &Level) -> Self {
        let mut scene = Self {
            vertices: Vec::new(),
            static_count: 0,
        };
        scene.block(level.floor);
        for b in &level.pads {
            scene.block(*b);
        }
        for b in &level.solids {
            scene.block(*b);
        }
        for pair in TRACK.windows(2) {
            let a = pair[0].min(pair[1]) - Vec2::splat(0.14);
            let b = pair[0].max(pair[1]) + Vec2::splat(0.14);
            scene.patch(a, b, 0.012, STRIPE);
        }
        for (z, number) in [(-20., 5), (-15., 10), (-5., 20)] {
            scene.patch(vec2(-2.2, z - 0.06), vec2(2.2, z + 0.06), 0.018, PALE);
            let digits = if number == 5 {
                vec![5]
            } else {
                vec![number / 10, 0]
            };
            for (i, d) in digits.into_iter().enumerate() {
                let x = 0.42 + i as f32 * 0.58;
                let origin = vec2(x, z - 1.25);
                let bars = [
                    (0., 1., 0.46, 0.09),
                    (0.46, 0.5, 0.09, 0.5),
                    (0.46, 0., 0.09, 0.5),
                    (0., 0., 0.46, 0.09),
                    (0., 0., 0.09, 0.5),
                    (0., 0.5, 0.09, 0.5),
                    (0., 0.5, 0.46, 0.09),
                ];
                let mask = [0x3f, 0x06, 0x5b, 0, 0, 0x6d][d];
                for (j, (x, y, w, h)) in bars.into_iter().enumerate() {
                    if mask & (1 << j) != 0 {
                        let a = origin + vec2(x, y);
                        scene.patch(a, a + vec2(w, h), 0.02, PALE);
                    }
                }
            }
        }
        // Поперечные метки старта и направления на поворотах.
        for i in 0..6 {
            let x = -1.5 + i as f32 * 0.5;
            scene.patch(
                vec2(x, -25.5),
                vec2(x + 0.5, -25.1),
                0.02,
                if i % 2 == 0 { PALE } else { DARK },
            );
        }
        for pair in TRACK.windows(2) {
            let dir = (pair[1] - pair[0]).normalize();
            let side = vec2(-dir.y, dir.x);
            let mark = pair[1] - dir * 1.1;
            for k in [-1., 1.] {
                let a = mark + side * k * 0.55;
                let b = mark + dir * 0.6;
                let edge = side * 0.12;
                scene.quad(
                    [a - edge, a + edge, b + edge, b - edge].map(|p| vec3(p.x, 0.025, p.y)),
                    Vec3::Y,
                    STRIPE,
                );
            }
        }
        scene.static_count = scene.vertices.len();
        scene
    }

    fn quad(&mut self, p: [Vec3; 4], n: Vec3, c: Vec3) {
        for i in [0, 1, 2, 0, 2, 3] {
            self.vertices.push(Vertex {
                position: p[i].to_array(),
                normal: n.to_array(),
                color: c.to_array(),
            });
        }
    }

    fn patch(&mut self, a: Vec2, b: Vec2, y: f32, c: Vec3) {
        self.quad(
            [
                vec3(a.x, y, a.y),
                vec3(b.x, y, a.y),
                vec3(b.x, y, b.y),
                vec3(a.x, y, b.y),
            ],
            Vec3::Y,
            c,
        );
    }

    fn block(&mut self, b: Solid) {
        self.box_faces(b, Quat::IDENTITY, Vec3::ZERO);
    }

    fn box_faces(&mut self, b: Solid, rot: Quat, offset: Vec3) {
        let (a, t) = (b.min, b.max);
        let mut points = [
            a,
            vec3(t.x, a.y, a.z),
            vec3(t.x, a.y, t.z),
            vec3(a.x, a.y, t.z),
            vec3(a.x, t.y, a.z),
            vec3(t.x, t.y, a.z),
            vec3(t.x, t.y + b.rise, t.z),
            vec3(a.x, t.y + b.rise, t.z),
        ];
        for p in &mut points {
            *p = rot * *p + offset;
        }
        let top = vec3(0., 1., -b.rise / (t.z - a.z)).normalize();
        for (face, n) in [
            ([0, 1, 2, 3], -Vec3::Y),
            ([4, 5, 6, 7], top),
            ([0, 1, 5, 4], -Vec3::Z),
            ([2, 3, 7, 6], Vec3::Z),
            ([0, 3, 7, 4], -Vec3::X),
            ([1, 2, 6, 5], Vec3::X),
        ] {
            self.quad(face.map(|i| points[i]), rot * n, b.color);
        }
    }

    fn mannequin(&mut self, pose: Pose) {
        let rot = Quat::from_rotation_y(pose.yaw);
        let scale = vec3(1., pose.height / 1.78, 1.);
        let jacket = vec3(0.13, 0.76, 0.70);
        let mut part = |center: Vec3, size: Vec3, color: Vec3| {
            let min = (center - size * 0.5) * scale;
            let max = (center + size * 0.5) * scale;
            self.box_faces(
                Solid {
                    min,
                    max,
                    rise: 0.,
                    color,
                },
                rot,
                pose.feet,
            );
        };
        for s in [-1., 1.] {
            part(vec3(s * 0.115, 0.43, 0.), vec3(0.18, 0.86, 0.21), DARK);
            part(
                vec3(s * 0.115, 0.09, 0.07),
                vec3(0.19, 0.18, 0.36),
                vec3(0.12, 0.15, 0.17),
            );
            part(vec3(s * 0.32, 1.10, 0.), vec3(0.15, 0.62, 0.21), jacket);
        }
        part(vec3(0., 1.15, 0.), vec3(0.48, 0.64, 0.29), jacket);
        if !pose.hide_head {
            part(
                vec3(0., 1.62, 0.),
                vec3(0.29, 0.32, 0.30),
                vec3(0.82, 0.69, 0.53),
            );
            part(vec3(0., 1.66, 0.16), vec3(0.30, 0.10, 0.06), DARK);
        }
        part(vec3(0., 1.15, -0.16), vec3(0.29, 0.30, 0.07), STRIPE);
    }

    fn hud_point(layout: Layout, p: Vec2) -> Vec3 {
        (p / layout.screen * 2. - Vec2::ONE).extend(0.)
    }

    fn disc(&mut self, layout: Layout, center: Vec2, radius: f32, c: Vec3) {
        let origin = Self::hud_point(layout, center);
        let point = |i| {
            Self::hud_point(
                layout,
                center + Vec2::from_angle(i as f32 * std::f32::consts::TAU / 32.) * radius,
            )
        };
        for i in 0..32 {
            for p in [origin, point(i), point(i + 1)] {
                self.vertices.push(Vertex {
                    position: p.to_array(),
                    normal: [0.; 3],
                    color: c.to_array(),
                });
            }
        }
    }

    fn icon(&mut self, layout: Layout, center: Vec2, r: f32, a: Vec2, b: Vec2) {
        let n = (b - a).normalize().perp() * 0.063;
        let points = [a + n, a - n, b - n, b + n].map(|p| Self::hud_point(layout, center + p * r));
        self.quad(points, Vec3::ZERO, PALE);
    }

    pub fn update(&mut self, pose: Pose, input: &Input, layout: Layout) -> &[Vertex] {
        self.vertices.truncate(self.static_count);
        self.mannequin(pose);
        let (anchor, pos) = input.stick.map(|(_, a, p)| (a, p)).unwrap_or_else(|| {
            let p = vec2(layout.safe_min.x, layout.safe_max.y) + vec2(0.19, -0.19) * layout.unit;
            (p, p)
        });
        self.disc(layout, anchor, layout.stick_radius(), DARK);
        self.disc(
            layout,
            pos,
            layout.stick_radius() * 0.44,
            vec3(0.34, 0.73, 0.85),
        );
        for action in BUTTONS {
            let center = layout.center(action);
            let r = layout.radius(action);
            self.disc(
                layout,
                center,
                r,
                if input.held(action) {
                    vec3(0.1, 0.65, 0.56)
                } else {
                    DARK
                },
            );
            let mut line = |x, y, u, v| self.icon(layout, center, r, vec2(x, y), vec2(u, v));
            match action {
                Action::Jump => {
                    line(0., 0.47, 0., -0.46);
                    line(-0.38, -0.06, 0., -0.46);
                    line(0.38, -0.06, 0., -0.46);
                }
                Action::Sprint => {
                    for x in [-0.38, 0.] {
                        line(x, -0.4, x + 0.4, 0.);
                        line(x + 0.4, 0., x, 0.4);
                    }
                }
                Action::Crouch => {
                    line(-0.44, -0.33, 0., 0.1);
                    line(0., 0.1, 0.44, -0.33);
                    line(-0.48, 0.45, 0.48, 0.45);
                }
                Action::Info => {
                    line(0., -0.12, 0., 0.47);
                    line(0., -0.5, 0., -0.38);
                }
                Action::Reset => {
                    line(-0.5, -0.12, 0., -0.5);
                    line(-0.5, -0.12, -0.04, 0.15);
                    line(-0.5, -0.12, 0.32, -0.12);
                    line(0.32, -0.12, 0.44, 0.16);
                    line(0.44, 0.16, 0.21, 0.43);
                    line(0.21, 0.43, -0.24, 0.43);
                }
            }
        }
        &self.vertices
    }
}

#[test]
fn projection_and_geometry() {
    use crate::sim::Player;
    let level = Level::new();
    let mut scene = Scene::new(&level);
    let p = Player::new(&level, 20. / 9.);
    let layout = Layout::new(vec2(2400., 1080.), Vec2::ZERO, vec2(2400., 1080.));
    let vertices = scene.update(p.pose, &Input::default(), layout);
    assert!(vertices.len() < 8192 && vertices.len() % 3 == 0);
    assert!(vertices.iter().all(|v| Vec3::from(v.position).is_finite()));
    let projection = p.pose.projection(p.aspect);
    let near = projection
        .project_point3(p.pose.camera + (Quat::from_rotation_x(-p.pose.pitch) * Vec3::Z) * NEAR);
    assert!(near.z.abs() < 0.0001);
    let body = projection.project_point3(p.pose.feet + Vec3::Y);
    assert!(body.x < 0. && body.x > -1. && body.y.abs() < 1. && (0.0..1.0).contains(&body.z));
    println!("vertices={} body={body:?}", vertices.len());
}

#[test]
fn head_geometry_only_removed_on_close_camera() {
    use crate::sim::{Player, STAND};
    let level = Level::new();
    let mut scene = Scene::new(&level);
    let mut p = Player::new(&level, 20. / 9.);
    let layout = Layout::new(vec2(2400., 1080.), Vec2::ZERO, vec2(2400., 1080.));
    let input = Input::default();
    let initial = scene.update(p.pose, &input, layout).len();
    p.pose.feet = vec3(0., 0., -29.4);
    p.camera(&level);
    assert!(p.pose.hide_head);
    let pivot = p.pose.pivot();
    let direction = Quat::from_rotation_x(-p.pose.pitch) * Vec3::Z;
    let front = p.pose.camera + direction * (p.pose.camera.distance(pivot) / direction.z);
    assert!((front.x - pivot.x).abs() < 0.145 && (front.y - pivot.y).abs() < 0.16);
    let count = scene.update(p.pose, &input, layout).len();
    assert_eq!(initial - count, 72);
    assert_eq!(p.pose.height, STAND);
    p.pose.feet.z = -25.;
    for _ in 0..60 {
        p.camera(&level);
    }
    assert!(!p.pose.hide_head);
    assert_eq!(scene.update(p.pose, &input, layout).len(), initial);
}
