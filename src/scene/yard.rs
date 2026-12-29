use super::{DARK, Level, Material, PALE, Pose, STRIPE, Scene, Solid, Vec2, Vec3, vec2, vec3};
use glam::Vec3Swizzles;

// Направление к солнцу. Для проекций в метрах Y равен единице.
const SUN: Vec3 = vec3(0.65, 1., -0.43);
const STEEL: Vec3 = vec3(0.32, 0.40, 0.46);
const RUST: Vec3 = vec3(0.72, 0.33, 0.15);
const SEED: u32 = 0x0052_0a11;

fn box_at(center: Vec3, size: Vec3, color: Vec3) -> Solid {
    Solid {
        min: center - size * 0.5,
        max: center + size * 0.5,
        color,
        rise: 0.,
    }
}

fn shade_outline(b: Solid) -> Vec<Vec2> {
    let a = b.min.xz();
    let t = b.max.xz();
    let mut points = Vec::with_capacity(8);
    for p in [a, vec2(a.x, t.y), t, vec2(t.x, a.y)] {
        for h in [b.min.y, b.top(p.y)] {
            points.push(p - SUN.xz() * h);
        }
    }
    // Выпуклая оболочка проекции восьми углов, включая наклонные грани.
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let mut outline = Vec::with_capacity(8);
    for reverse in [false, true] {
        let start = outline.len();
        for i in 0..points.len() {
            let p = points[if reverse { points.len() - 1 - i } else { i }];
            while outline.len() >= start + 2 {
                let n = outline.len();
                let a: Vec2 = outline[n - 1] - outline[n - 2];
                if a.perp_dot(p - outline[n - 1]) > 0.00001 {
                    break;
                }
                outline.pop();
            }
            outline.push(p);
        }
        outline.pop();
    }
    outline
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
        self.material = Material::Shade;
        for b in &level.solids {
            let points = shade_outline(*b);
            for i in 1..points.len() - 1 {
                for p in [points[0], points[i], points[i + 1]] {
                    self.vertices.push(super::Vertex {
                        position: [p.x, 0.002, p.y],
                        normal: Vec3::Y.to_array(),
                        color: [0.53, 0.54, 0.52],
                        material: Material::Shade as u32,
                    });
                }
            }
        }
        for (index, b) in level.pads.iter().enumerate() {
            self.material = if index == 0 {
                Material::Dry
            } else {
                Material::Wet
            };
            self.block(*b);
        }
        self.material = Material::Steel;
        for (i, b) in level.solids.iter().enumerate() {
            self.block(*b);
            if i >= 4 {
                self.trim(*b);
            }
        }
        self.perimeter(level);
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
            self.block(box_at(
                vec3((lo.x + hi.x) * 0.5, y, (lo.z + hi.z) * 0.5),
                vec3(w + 0.008, 0.12, d + 0.008),
                if y == 1.05 { STRIPE } else { STEEL },
            ));
        }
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
        for (i, b) in level.solids[..4].iter().enumerate() {
            let along = if i < 2 { Vec3::X } else { Vec3::Z };
            let inward = if i < 2 { Vec3::Z } else { Vec3::X } * if i % 2 == 0 { 1. } else { -1. };
            let center = (b.min + b.max) * 0.5 + inward * 0.203;
            let length = if i < 2 { 40. } else { 60. };
            let panels = length as usize / 4;
            for k in 0..panels {
                let start = center + along * (k as f32 * 4. - length * 0.5);
                let end = start + along * 4.;
                let up = Vec3::Y * 1.4;
                let paint = if i == 0 {
                    vec3(0.46, 0.52, 0.57)
                } else {
                    vec3(0.61, 0.64, 0.64)
                };
                self.quad([start - up, end - up, end + up, start + up], inward, paint);
                let post = start + inward * 0.004;
                self.quad(
                    [
                        post - up,
                        post + along * 0.16 - up,
                        post + along * 0.16 + up,
                        post + up,
                    ],
                    inward,
                    STEEL,
                );
                if (i == 1 && k == 6) || (i == 0 && k == 2) {
                    for j in 0..7 {
                        let p = start + inward * 0.007 + Vec3::Y * (j as f32 * 0.38 - 1.36);
                        self.quad(
                            [
                                p,
                                p + along * 4.,
                                p + along * 4. + Vec3::Y * 0.35,
                                p + Vec3::Y * 0.35,
                            ],
                            inward,
                            if i == 1 { RUST } else { STEEL },
                        );
                    }
                }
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
        for x in [-9., -6.] {
            for z in [36., 39.] {
                self.block(box_at(vec3(x, 6., z), vec3(0.3, 12., 0.3), STEEL));
            }
        }
        for y in [4., 8., 11.] {
            self.block(box_at(vec3(-7.5, y, 37.5), vec3(3.2, 0.2, 3.2), STEEL));
        }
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
        for x in [-14., -10., -6.] {
            self.block(box_at(
                vec3(x, 5., -36.),
                vec3(3., 10., 5.),
                vec3(0.55, 0.51, 0.43),
            ));
            self.block(box_at(vec3(x, 10.2, -36.), vec3(3.3, 0.4, 5.2), STEEL));
        }
    }
}

// Единственный получатель тени: самая высокая поверхность под центром героя.
// Боковые ограничения обрезают проекцию по краю и перед стенами.
fn contact_patch(level: &Level, pose: Pose) -> Option<([Vec3; 4], Vec2, Vec2, f32, Vec3)> {
    let point = pose.feet.xz();
    let mut surface = level.floor;
    for b in level.pads.iter().chain(&level.solids) {
        if point.cmpge(b.min.xz()).all()
            && point.cmple(b.max.xz()).all()
            && b.top(point.y) <= pose.feet.y + 0.035
            && b.top(point.y) > surface.top(point.y)
        {
            surface = *b;
        }
    }
    let h = (pose.feet.y - surface.top(point.y)).max(0.);
    let origin = point - SUN.xz() * h.min(0.9);
    let extent = vec2(0.50, 0.42) + Vec2::splat(h * 0.24);
    let mut lo = (origin - extent).max(surface.min.xz());
    let mut hi = (origin + extent).min(surface.max.xz());
    for b in &level.solids {
        if b.min.y > pose.feet.y + 0.1 || b.max.y + b.rise.max(0.) <= surface.top(point.y) + 0.01 {
            continue;
        }
        let a = b.min.xz();
        let t = b.max.xz();
        if hi.cmple(a).any() || lo.cmpge(t).any() {
            continue;
        }
        for axis in 0..2 {
            if point[axis] <= a[axis] {
                hi[axis] = hi[axis].min(a[axis]);
            }
            if point[axis] >= t[axis] {
                lo[axis] = lo[axis].max(t[axis]);
            }
        }
    }
    if lo.cmpge(hi).any() {
        return None;
    }
    let concrete = surface == level.floor;
    let offset = if concrete || level.pads.contains(&surface) {
        0.029
    } else {
        0.009
    };
    let vertex = |x, z| vec3(x, surface.top(z) + offset, z);
    Some((
        [
            vertex(lo.x, lo.y),
            vertex(hi.x, lo.y),
            vertex(hi.x, hi.y),
            vertex(lo.x, hi.y),
        ],
        origin,
        extent,
        h,
        if concrete {
            vec3(0.53, 0.54, 0.52)
        } else {
            surface.color
        },
    ))
}

impl Scene {
    pub(super) fn contact(&mut self, level: &Level, pose: Pose) {
        let Some((quad, origin, extent, h, color)) = contact_patch(level, pose) else {
            return;
        };
        self.material = Material::Contact;
        let intensity = (1. - h * 0.68).clamp(0.1, 1.);
        for i in [0, 1, 2, 0, 2, 3] {
            let p = quad[i];
            let uv = (p.xz() - origin) / extent;
            self.vertices.push(super::Vertex {
                position: p.to_array(),
                normal: [uv.x, uv.y, intensity],
                color: color.to_array(),
                material: Material::Contact as u32,
            });
        }
    }
}

#[test]
fn cast_shadow_direction_and_contact_surface() {
    let l = Level::new();
    let column = l.solids[4];
    let shadow = shade_outline(column);
    let end = vec2(column.min.x, column.max.z) - SUN.xz() * column.max.y;
    assert!(shadow.contains(&end));
    assert!(end.x < column.min.x && end.y > column.max.z);
    let mut pose = crate::sim::Player::new(&l, 20. / 9.).pose;
    let ramp = l.solids.iter().find(|b| b.rise < 0.).unwrap();
    pose.feet = vec3(10., ramp.top(16.), 16.);
    let (verts, _, _, h, _) = contact_patch(&l, pose).unwrap();
    assert_eq!(h, 0.);
    assert!(
        verts
            .iter()
            .all(|v| (v.y - ramp.top(v.z) - 0.009).abs() < 0.00001)
    );
    assert!(verts[0].y > verts[2].y);
    pose.feet.y += 0.63;
    let (air, center, extent, h, _) = contact_patch(&l, pose).unwrap();
    assert!((h - 0.63).abs() < 0.0001 && center.x < pose.feet.x && center.y > pose.feet.z);
    assert!(
        extent.x > 0.5
            && air
                .iter()
                .all(|v| (v.y - ramp.top(v.z) - 0.009).abs() < 0.00001)
    );
}

#[test]
fn contact_shadow_clips_platform_and_walls() {
    let l = Level::new();
    let mut pose = crate::sim::Player::new(&l, 20. / 9.).pose;
    pose.feet = vec3(8.8, 0.32, 16.);
    let (verts, _, _, _, _) = contact_patch(&l, pose).unwrap();
    assert!(verts.iter().all(|p| p.x >= 8.7 && p.x <= 11.3));
    pose.feet = vec3(0., 0., 29.4);
    let (verts, _, _, _, _) = contact_patch(&l, pose).unwrap();
    assert!(verts.iter().all(|p| p.z <= 29.8));
    pose.feet = vec3(-10., 0., 1.);
    let (verts, _, _, _, _) = contact_patch(&l, pose).unwrap();
    assert!(verts.iter().all(|p| p.y < 0.04));
}
