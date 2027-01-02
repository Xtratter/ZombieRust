use crate::{
    input::{Action, BUTTONS, Input, Layout},
    level::{Level, Solid, TRACK},
    sim::Pose,
};
#[cfg(test)]
use glam::Mat4;
use glam::{Quat, Vec2, Vec3, vec2, vec3};

pub(crate) const PRIMARY_HIDDEN: u32 = 1 << 31;

#[derive(Clone, Copy)]
pub struct FirstBody {
    pub eye: Vec3,
    pub near: f32,
    pub body: bool,
    pub hands: bool,
}

#[derive(Clone, Copy)]
enum Part {
    Body,
    Arm,
    Head,
}
#[cfg(test)]
use crate::sim::NEAR;
pub mod workshop;
mod yard;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    K2,
    K3,
}

#[derive(Clone, Copy, PartialEq)]
#[repr(u32)]
enum Material {
    Classic,
    Steel,
    Concrete,
    Paint,
    Dry,
    Wet,
    Sky,
    Trim,
    Hero = 9,
    Glyph,
    Panel,
    Asphalt,
    Ribbed,
    Brushed,
    Rubber,
    Wood,
    Brick,
    Damp,
    Polish,
    Satin,
    Matte,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Vertex {
    pub(crate) position: [f32; 3],
    pub(crate) normal: [f32; 3],
    pub(crate) color: [f32; 3],
    pub(crate) material: u32,
}

impl Vertex {
    pub fn glyph(p: Vec2, uv: Vec2, color: Vec3, opacity: f32) -> Self {
        Self {
            position: p.extend(0.).to_array(),
            normal: uv.extend(opacity).to_array(),
            color: color.to_array(),
            material: Material::Glyph as u32,
        }
    }

    pub fn panel(p: Vec2, color: Vec3, coord: Vec3, alpha: f32) -> Self {
        Self {
            position: p.extend(alpha).to_array(),
            normal: coord.to_array(),
            color: color.to_array(),
            material: Material::Panel as u32,
        }
    }
}

impl Pose {
    #[cfg(test)]
    pub fn projection(self, aspect: f32) -> Mat4 {
        crate::camera::View::from_pose(self).projection(aspect)
    }
}

pub struct Scene {
    vertices: Vec<Vertex>,
    static_count: usize,
    tree: crate::trace::Tree,
    surface_tree: crate::trace::Tree,
    samples: [std::ops::Range<usize>; 12],
    world_count: usize,
    pub mode: Mode,
    material: Material,
    detail: u32,
}

const STRIPE: Vec3 = vec3(1., 0.79, 0.15);
const PALE: Vec3 = vec3(0.94, 0.97, 1.);
const DARK: Vec3 = vec3(0.08, 0.14, 0.19);

impl Scene {
    pub fn new(level: &Level) -> Self {
        Self::build(level, Mode::K2)
    }

    pub fn yard(level: &Level) -> Self {
        Self::build(level, Mode::K3)
    }

    fn build(level: &Level, mode: Mode) -> Self {
        let mut scene = Self {
            vertices: Vec::new(),
            static_count: 0,
            tree: crate::trace::Tree::default(),
            surface_tree: Default::default(),
            samples: std::array::from_fn(|_| 0..0),
            world_count: 0,
            mode,
            material: Material::Classic,
            detail: 0,
        };
        if mode == Mode::K3 {
            scene.environment(level);
            scene.material = Material::Paint;
        } else {
            scene.block(level.floor);
            for b in &level.pads {
                scene.block(*b);
            }
            for b in &level.solids[..level.workshop] {
                scene.block(*b);
            }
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
        scene.tree.seal();
        scene.static_count = scene.vertices.len();
        scene.world_count = scene.static_count;
        if mode == Mode::K3 {
            scene.surface_tree = crate::trace::Tree::surfaces(&scene.vertices);
        }
        scene
    }

    fn quad(&mut self, p: [Vec3; 4], n: Vec3, c: Vec3) {
        const INDICES: [usize; 6] = [0, 1, 2, 0, 2, 3];
        for triangle in INDICES.chunks_exact(3) {
            let [a, b, d] = [p[triangle[0]], p[triangle[1]], p[triangle[2]]];
            // На нулевой кромке рампы две точки совпадают.
            if self.mode == Mode::K3 && (b - a).cross(d - a).length_squared() == 0. {
                continue;
            }
            for position in [a, b, d] {
                self.vertices.push(Vertex {
                    position: position.to_array(),
                    normal: n.to_array(),
                    color: c.to_array(),
                    material: self.material as u32 | self.detail << 8,
                });
            }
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
        self.box_faces_except(b, rot, offset, None);
    }

    fn box_faces_except(&mut self, b: Solid, rot: Quat, offset: Vec3, omit: Option<Vec3>) {
        let (a, t) = (b.min, b.max);
        let cast = self.mode == Mode::K3
            && matches!(self.material, Material::Steel | Material::Hero)
            || self.material as u32 >= 12;
        if cast && b.rise == 0. {
            let node = if rot.x == 0. && rot.z == 0. {
                crate::trace::Node::cuboid(b, rot, offset)
            } else {
                crate::trace::Node::oriented_cuboid(b, rot, offset)
            };
            self.tree.leaves.push(node);
        }
        let first = self.vertices.len();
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
            if omit != Some(n) {
                self.quad(face.map(|i| points[i]), rot * n, b.color);
            }
        }
        if cast && b.rise != 0. {
            self.trace_triangles(first);
        }
    }

    fn trace_triangles(&mut self, first: usize) {
        for tri in self.vertices[first..].chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(tri[i].position));
            self.tree.leaves.push(crate::trace::Node::triangle(a, b, c));
        }
    }

    pub fn data(&self) -> (&[Vertex], &[crate::trace::Node]) {
        (&self.vertices, &self.tree.nodes)
    }

    fn mannequin(
        &mut self,
        pose: Pose,
        rig: Option<crate::movement::Rig>,
        first: Option<FirstBody>,
    ) {
        if let Some(rig) = rig {
            self.animated_mannequin(pose, rig, first);
            return;
        }
        let rot = Quat::from_rotation_y(pose.yaw);
        let scale = vec3(1., pose.height / 1.78, 1.);
        let jacket = vec3(0.13, 0.76, 0.70);
        let hidden = first.is_none() && pose.hide_head && self.mode == Mode::K3;
        let mut part = |center: Vec3, size: Vec3, color: Vec3, kind| {
            let min = (center - size * 0.5) * scale;
            let max = (center + size * 0.5) * scale;
            self.actor_part(
                Solid {
                    min,
                    max,
                    rise: 0.,
                    color,
                },
                rot,
                pose.feet,
                first,
                kind,
            );
        };
        for s in [-1., 1.] {
            part(
                vec3(s * 0.115, 0.43, 0.),
                vec3(0.18, 0.86, 0.21),
                DARK,
                Part::Body,
            );
            part(
                vec3(s * 0.115, 0.09, 0.07),
                vec3(0.19, 0.18, 0.36),
                vec3(0.12, 0.15, 0.17),
                Part::Body,
            );
            part(
                vec3(s * 0.32, 1.10, 0.),
                vec3(0.15, 0.62, 0.21),
                jacket,
                Part::Arm,
            );
        }
        part(
            vec3(0., 1.15, 0.),
            vec3(0.48, 0.64, 0.29),
            jacket,
            Part::Body,
        );
        part(
            vec3(0., 1.15, -0.16),
            vec3(0.29, 0.30, 0.07),
            STRIPE,
            Part::Body,
        );
        if !pose.hide_head || hidden || first.is_some() {
            part(
                vec3(0., 1.62, 0.),
                vec3(0.29, 0.32, 0.30),
                vec3(0.82, 0.69, 0.53),
                Part::Head,
            );
            part(
                vec3(0., 1.66, 0.16),
                vec3(0.30, 0.10, 0.06),
                DARK,
                Part::Head,
            );
        }
        if hidden {
            for v in self.vertices.iter_mut().rev().take(72) {
                v.material |= PRIMARY_HIDDEN;
            }
        }
    }

    fn animated_mannequin(
        &mut self,
        pose: Pose,
        rig: crate::movement::Rig,
        first: Option<FirstBody>,
    ) {
        let heading = Quat::from_rotation_y(pose.yaw);
        let torso = rig.upper.rotation(heading, rig.twist);
        let h = rig.height / crate::sim::STAND;
        let scale = vec3(1., h, 1.);
        let pelvis = rig.pelvis(pose);
        let pivot = Vec3::Y * (0.88 * h);
        let body_at = |origin: Vec3| pelvis + pivot + torso * (origin * scale - pivot);
        let neck = vec3(0., 1.62, 0.);
        let head_shift = (body_at(neck) - (pelvis + heading * (neck * scale))) * rig.upper.weight;
        let jacket = vec3(0.13, 0.76, 0.70);
        let mut part = |origin: Vec3, rotation: Quat, size: Vec3, color: Vec3, kind| {
            let half = size * 0.5;
            self.actor_part(
                Solid {
                    min: -half,
                    max: half,
                    rise: 0.,
                    color,
                },
                rotation,
                origin,
                first,
                kind,
            );
        };
        for i in 0..2 {
            for (j, limb) in rig.leg_parts(pose, pelvis, i).into_iter().enumerate() {
                let color = if j == 2 { vec3(0.12, 0.15, 0.17) } else { DARK };
                part(
                    limb.center,
                    limb.rotation,
                    limb.half * 2.,
                    color,
                    Part::Body,
                );
            }
            let sign = i as f32 * 2. - 1.;
            let shoulder = body_at(vec3(sign * 0.32, 1.39, 0.));
            for limb in rig.arm_parts(torso, shoulder, i).into_iter().flatten() {
                part(
                    limb.center,
                    limb.rotation,
                    limb.half * 2.,
                    jacket,
                    Part::Arm,
                );
            }
        }
        for (origin, size, color) in [
            (vec3(0., 1.15, 0.), vec3(0.48, 0.64, 0.29), jacket),
            (vec3(0., 1.15, -0.16), vec3(0.29, 0.30, 0.07), STRIPE),
            (
                vec3(0., 1.62, 0.),
                vec3(0.29, 0.32, 0.30),
                vec3(0.82, 0.69, 0.53),
            ),
            (vec3(0., 1.66, 0.16), vec3(0.30, 0.10, 0.06), DARK),
        ] {
            let (at, rotation) = if origin.y > 1.5 {
                (pelvis + heading * (origin * scale) + head_shift, heading)
            } else {
                (body_at(origin), torso)
            };
            let kind = if origin.y > 1.5 {
                Part::Head
            } else {
                Part::Body
            };
            part(at, rotation, size * scale, color, kind);
        }
        if first.is_none() && pose.hide_head {
            for v in self.vertices.iter_mut().rev().take(72) {
                v.material |= PRIMARY_HIDDEN;
            }
        }
    }

    fn actor_part(
        &mut self,
        solid: Solid,
        rotation: Quat,
        center: Vec3,
        first: Option<FirstBody>,
        part: Part,
    ) {
        let start = self.vertices.len();
        self.box_faces(solid, rotation, center);
        if first.is_some_and(|first| {
            let from_eye = rotation.conjugate() * (first.eye - center);
            let touching = from_eye.distance_squared(from_eye.clamp(solid.min, solid.max))
                < first.near * first.near;
            touching
                || match part {
                    Part::Head => true,
                    Part::Arm => !first.hands,
                    Part::Body => !first.body,
                }
        }) {
            for vertex in &mut self.vertices[start..] {
                vertex.material |= PRIMARY_HIDDEN;
            }
        }
    }

    fn hud_point(layout: Layout, p: Vec2) -> Vec3 {
        (p / layout.screen * 2. - Vec2::ONE).extend(0.)
    }

    fn disc(&mut self, layout: Layout, center: Vec2, radius: f32, c: Vec3, opacity: f32) {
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
                    position: [p.x, p.y, opacity],
                    normal: [0.; 3],
                    color: c.to_array(),
                    material: 12,
                });
            }
        }
    }

    fn icon(&mut self, layout: Layout, center: Vec2, r: f32, a: Vec2, b: Vec2) {
        let n = (b - a).normalize().perp() * 0.063;
        let points = [a + n, a - n, b - n, b + n].map(|p| Self::hud_point(layout, center + p * r));
        self.quad(points, Vec3::ZERO, vec3(0.949, 0.965, 0.98));
    }

    #[cfg(test)]
    pub fn update(
        &mut self,
        _level: &Level,
        pose: Pose,
        input: &Input,
        layout: Layout,
    ) -> &[Vertex] {
        self.update_view(pose, input, layout, false)
    }
    #[cfg(test)]
    pub fn update_view(
        &mut self,
        pose: Pose,
        input: &Input,
        layout: Layout,
        inspect: bool,
    ) -> &[Vertex] {
        self.update_visual(pose, input, layout, inspect, None)
    }

    #[cfg(test)]
    pub fn update_visual(
        &mut self,
        pose: Pose,
        input: &Input,
        layout: Layout,
        inspect: bool,
        rig: Option<crate::movement::Rig>,
    ) -> &[Vertex] {
        self.update_camera(pose, input, layout, inspect, rig, None)
    }

    pub fn update_camera(
        &mut self,
        pose: Pose,
        input: &Input,
        layout: Layout,
        inspect: bool,
        rig: Option<crate::movement::Rig>,
        first: Option<FirstBody>,
    ) -> &[Vertex] {
        self.vertices.truncate(self.static_count);
        if self.mode == Mode::K3 {
            self.material = Material::Hero;
        }
        if !inspect {
            self.mannequin(
                pose,
                rig.filter(|_| self.mode == Mode::K3 || first.is_some()),
                first,
            );
        }
        self.tree.update(pose.feet);
        self.world_count = self.vertices.len();
        self.material = Material::Classic;
        let (anchor, pos) = input.stick.map(|(_, a, p)| (a, p)).unwrap_or_else(|| {
            let p = vec2(layout.safe_min.x, layout.safe_max.y) + vec2(0.19, -0.19) * layout.unit;
            (p, p)
        });
        let base = vec3(0.106, 0.161, 0.208);
        let accent = vec3(0.333, 0.831, 0.902);
        self.disc(layout, anchor, layout.stick_radius(), base, 0.52);
        self.disc(layout, pos, layout.stick_radius() * 0.44, accent, 0.80);
        for action in BUTTONS {
            let center = layout.center(action);
            let r = layout.radius(action);
            self.disc(
                layout,
                center,
                r,
                if input.held(action) { accent } else { base },
                layout.opacity(action),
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
                Action::Camera => {
                    line(-0.49, -0.30, 0.22, -0.30);
                    line(-0.49, 0.30, 0.22, 0.30);
                    line(-0.49, -0.30, -0.49, 0.30);
                    line(0.22, -0.30, 0.22, 0.30);
                    line(0.22, -0.14, 0.49, -0.27);
                    line(0.22, 0.14, 0.49, 0.27);
                    line(0.49, -0.27, 0.49, 0.27);
                }
                Action::Info => {
                    for y in [-0.35, 0., 0.35] {
                        line(-0.49, y, 0.49, y);
                    }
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

    #[cfg(test)]
    pub(crate) fn wall_sample_visible(&self, eye: Vec3, target: Vec3) -> bool {
        let ray = (target - eye).normalize();
        self.surface_tree
            .pick(
                eye,
                ray,
                NEAR,
                &self.vertices[self.static_count..self.world_count],
                self.static_count,
            )
            .and_then(|i| self.vertices.get(i..i + 3))
            .is_some_and(|face| {
                let normal = Vec3::from_array(face[0].normal);
                let plane = Vec3::from_array(face[0].position);
                normal.dot(target - plane).abs() < 0.0015 && normal.dot(ray).abs() > 0.1
            })
    }

    #[cfg(test)]
    pub fn pick_surface(&self, pose: Pose, projection: Mat4, every: bool) -> Option<&'static str> {
        if self.mode != Mode::K3 {
            return None;
        }
        let direction = (projection.inverse().project_point3(Vec3::Z) - pose.camera).normalize();
        self.pick_ray(pose.camera, direction, crate::sim::NEAR, every)
    }

    pub fn pick_ray(
        &self,
        eye: Vec3,
        direction: Vec3,
        near: f32,
        every: bool,
    ) -> Option<&'static str> {
        if self.mode != Mode::K3 || !direction.is_finite() {
            return None;
        }
        let index = self
            .surface_tree
            .pick(eye, direction, near, &[], self.static_count)?;
        let id = self.vertices[index].material & 255;
        if id == Material::Hero as u32 {
            return None;
        }
        if let Some(sample) = self.samples.iter().position(|r| r.contains(&index)) {
            return Some(workshop::sample_name(sample));
        }
        if !every {
            return None;
        }
        Some(match id {
            1 | 7 => "Окрашенная сталь",
            2 => "Бетон",
            3 => "Разметка",
            4 => "Сухое покрытие",
            5 => "Скользкое покрытие",
            12 => "Асфальт",
            13 => "Рифлёный металл",
            14 => "Сталь · шлифованная",
            15 => "Резина",
            16 => "Дерево",
            17 => "Кирпич",
            18 => "Влажный бетон",
            19 => "Сталь · полированная",
            20 => "Сталь · сатинированная",
            21 => "Сталь · матовая",
            _ => return None,
        })
    }

    pub fn prepare_ray_geometry(&mut self, feet: Vec3) {
        self.surface_tree.add_surfaces(
            &self.vertices[self.static_count..self.world_count],
            self.static_count,
        );
        self.surface_tree.update(feet);
    }

    pub fn ray_geometry(&self) -> (&[crate::trace::Node], usize) {
        (&self.surface_tree.nodes, self.surface_tree.fixed())
    }

    pub fn static_count(&self) -> usize {
        self.static_count
    }

    pub fn add_particles(&mut self, vertices: &[Vertex], overlay_count: usize) {
        if !vertices.is_empty()
            && self.vertices.len() + vertices.len() + overlay_count <= crate::pipeline::CAPACITY
        {
            self.vertices.extend_from_slice(vertices);
            self.vertices[self.world_count..].rotate_right(vertices.len());
        }
    }

    pub fn add_overlay(&mut self, vertices: &[Vertex]) -> &[Vertex] {
        self.vertices.extend_from_slice(vertices);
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
    let vertices = scene.update(&level, p.pose, &Input::default(), layout);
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
    let initial = scene.update(&level, p.pose, &input, layout).len();
    p.pose.feet = vec3(0., 0., -29.4);
    p.camera(&level);
    assert!(p.pose.hide_head);
    let pivot = p.pose.pivot();
    let direction = Quat::from_rotation_x(-p.pose.pitch) * Vec3::Z;
    let front = p.pose.camera + direction * (p.pose.camera.distance(pivot) / direction.z);
    assert!((front.x - pivot.x).abs() < 0.145 && (front.y - pivot.y).abs() < 0.16);
    let count = scene.update(&level, p.pose, &input, layout).len();
    assert_eq!(initial - count, 72);
    assert_eq!(p.pose.height, STAND);
    p.pose.feet.z = -25.;
    for _ in 0..60 {
        p.camera(&level);
    }
    assert!(!p.pose.hide_head);
    assert_eq!(scene.update(&level, p.pose, &input, layout).len(), initial);
}

#[test]
fn yard_mesh_is_deterministic_and_fits_shared_buffer() {
    use crate::{pipeline::CAPACITY, sim::Player};
    let level = Level::new();
    let mut scene = Scene::yard(&level);
    let same = Scene::yard(&level);
    assert!(scene.vertices == same.vertices);
    let input = Input::default();
    let layout = Layout::new(vec2(2400., 1080.), Vec2::ZERO, vec2(2400., 1080.));
    let pose = Player::new(&level, 20. / 9.).pose;
    for mesh in [&mut Scene::new(&level), &mut scene] {
        let mode = mesh.mode;
        let fixed = mesh.static_count();
        let data = mesh.update(&level, pose, &input, layout);
        assert!(data.len() < CAPACITY && data.len() % 3 == 0);
        let mut degenerate = 0;
        for (index, triangle) in data.chunks_exact(3).enumerate() {
            assert!(triangle.iter().all(|v| {
                v.position
                    .iter()
                    .chain(&v.normal)
                    .chain(&v.color)
                    .all(|s| s.is_finite())
            }));
            assert!(triangle.iter().all(|v| v.material == triangle[0].material
                && (v.material & 255) <= Material::Matte as u32));
            let p = Vec3::from(triangle[0].position);
            let u = Vec3::from(triangle[1].position) - p;
            let v = Vec3::from(triangle[2].position) - p;
            if u.cross(v).length_squared() < 1e-14 {
                degenerate += 1;
                println!("degenerate {mode:?} #{index} p={p:?} u={u:?} v={v:?}");
            }
        }
        let hud = data.iter().filter(|v| v.normal == [0.; 3]).count();
        assert_eq!(hud, 924);
        println!(
            "mesh {mode:?} static={fixed} vertices={} triangles={} bytes={} dynamic={} HUD={hud} degenerate={degenerate}",
            data.len(),
            data.len() / 3,
            std::mem::size_of_val(data),
            data.len() - fixed
        );
        if mode == Mode::K2 {
            let world = data.len() - hud;
            assert!(data[..world].iter().all(|v| v.material == 0));
            assert!(data[world..].iter().all(|v| matches!(v.material, 0 | 12)));
        }
        if mode == Mode::K3 {
            assert_eq!(degenerate, 0);
        }
    }
}

#[test]
fn visual_modes_preserve_colliders_and_route_markers() {
    let level = Level::new();
    let classic = Scene::new(&level);
    let yard = Scene::yard(&level);
    let markers = |scene: &Scene| {
        scene
            .vertices
            .iter()
            .filter(|v| v.material == Material::Paint as u32)
            .map(|v| v.position)
            .collect::<Vec<_>>()
    };
    let paint = markers(&yard);
    assert!(!paint.is_empty());
    assert_eq!(
        paint,
        classic.vertices[classic.static_count - paint.len()..]
            .iter()
            .map(|v| v.position)
            .collect::<Vec<_>>()
    );
    assert!(
        paint
            .iter()
            .any(|v| v[0] == -2.2 && (v[2] + 15.).abs() < 0.061)
    );
    for (i, b) in level.solids.iter().enumerate() {
        let mut mesh = Scene::new(&level);
        mesh.mode = Mode::K3;
        mesh.vertices.clear();
        mesh.block(*b);
        let inward = [Vec3::Z, -Vec3::Z, Vec3::X, -Vec3::X].get(i).copied();
        for vertex in mesh.vertices {
            let present = yard
                .vertices
                .iter()
                .any(|v| v.position == vertex.position && v.normal == vertex.normal);
            assert_eq!(present, inward != Some(Vec3::from_array(vertex.normal)));
        }
        if let Some(inward) = inward {
            let plane = (b.min + b.max) * 0.5 + inward * 0.203;
            assert!(yard.vertices.iter().any(|v| {
                Vec3::from_array(v.normal) == inward
                    && (Vec3::from_array(v.position) - plane).dot(inward).abs() < 0.00001
            }));
        }
    }
    let fresh = Level::new();
    assert_eq!(level.solids, fresh.solids);
    assert_eq!(level.pads, fresh.pads);
    assert_eq!(level.floor, fresh.floor);
}

#[test]
fn k3_hidden_head_still_casts_without_a_second_pose() {
    let level = Level::new();
    let mut scene = Scene::yard(&level);
    let mut pose = crate::sim::Player::new(&level, 20. / 9.).pose;
    let layout = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
    let input = Input::default();
    let full = scene.update(&level, pose, &input, layout).to_vec();
    pose.hide_head = true;
    let hidden = scene.update(&level, pose, &input, layout);
    assert_eq!(full.len(), hidden.len());
    assert_eq!(
        hidden
            .iter()
            .filter(|v| v.material & PRIMARY_HIDDEN != 0)
            .count(),
        72
    );
    assert!(
        full.iter()
            .zip(hidden)
            .all(|(a, b)| a.position == b.position && a.normal == b.normal)
    );
}
