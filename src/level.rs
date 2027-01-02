use glam::{Vec2, Vec3, vec2, vec3};

pub(crate) const WORKSHOP_SAMPLE_Z: f32 = -28.698;

pub const START: Vec3 = vec3(0., 0., -25.);
pub const TRACK: [Vec2; 7] = [
    vec2(0., -25.),
    vec2(0., 9.),
    vec2(10., 9.),
    vec2(10., 25.),
    vec2(-10., 25.),
    vec2(-10., -25.),
    vec2(0., -25.),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Solid {
    pub min: Vec3,
    pub max: Vec3,
    // Верхняя грань от max.y на min.z до max.y + rise на max.z.
    pub rise: f32,
    pub color: Vec3,
}

impl Solid {
    pub fn top(self, z: f32) -> f32 {
        self.max.y + self.rise * ((z - self.min.z) / (self.max.z - self.min.z)).clamp(0., 1.)
    }

    pub fn slope(self) -> f32 {
        self.rise.abs() / (self.max.z - self.min.z)
    }

    pub fn overlaps(self, p: Vec2, r: f32) -> bool {
        let near = p.clamp(self.min.xz(), self.max.xz());
        p.distance_squared(near) < r * r
    }
}

use glam::Vec3Swizzles;

fn block(x: f32, z: f32, width: f32, length: f32, bottom: f32, top: f32, color: Vec3) -> Solid {
    let half = vec3(width * 0.5, 0., length * 0.5);
    Solid {
        min: vec3(x, bottom, z) - half,
        max: vec3(x, top, z) + half,
        rise: 0.,
        color,
    }
}

const WALL: Vec3 = vec3(0.38, 0.46, 0.53);
const ORANGE: Vec3 = vec3(1., 0.46, 0.10);
const BLUE: Vec3 = vec3(0.21, 0.57, 0.76);

pub struct Level {
    pub solids: Vec<Solid>,
    pub workshop: usize,
    pub floor: Solid,
    pub pads: [Solid; 2],
}

impl Level {
    pub fn new() -> Self {
        let mut solids = vec![
            block(0., -30., 40., 0.4, 0., 2.8, WALL),
            block(0., 30., 40., 0.4, 0., 2.8, WALL),
            block(-20., 0., 0.4, 60., 0., 2.8, WALL),
            block(20., 0., 0.4, 60., 0., 2.8, WALL),
            block(-1.6, -2., 1.2, 1.2, 0., 3.2, ORANGE),
            block(1.6, 3., 1.2, 1.2, 0., 3.2, BLUE),
            block(5., 7.5, 8., 0.3, 0., 2.6, WALL),
            block(5., 10.5, 8., 0.3, 0., 2.6, WALL),
            block(11.5, 12., 0.3, 9.3, 0., 2.6, WALL),
            block(9., 7.5, 5., 0.3, 0., 2.6, WALL),
            block(-10., 8., 4.5, 0.16, 0., 0.52, ORANGE),
            block(-10., 1., 4.5, 0.62, 1.22, 1.66, BLUE),
            block(-12.2, 1., 0.22, 0.62, 0., 1.66, WALL),
            block(-7.8, 1., 0.22, 0.62, 0., 1.66, WALL),
        ];
        for i in 0..4 {
            let k = i as f32;
            solids.push(block(10., 10.5 + k, 2.6, 1., 0., (k + 1.) * 0.16, BLUE));
        }
        solids.push(Solid {
            rise: -0.64,
            ..block(10., 16., 2.6, 4., 0., 0.64, BLUE)
        });
        solids.push(Solid {
            rise: 2.,
            ..block(14., 20., 3., 2., 0., 0., ORANGE)
        });
        solids.push(block(14., 22., 3., 2., 0., 2., WALL));
        Self {
            floor: block(0., 0., 40., 60., -0.2, 0., vec3(0.25, 0.31, 0.36)),
            workshop: solids.len(),
            solids,
            pads: [
                block(-10., -8., 5., 6., 0., 0.004, vec3(0.20, 0.55, 0.42)),
                block(-10., -17., 5., 6., 0., 0.004, vec3(0.16, 0.41, 0.75)),
            ],
        }
    }

    // К3. В К2 и на архивном стенде используются только исходные объекты.
    pub fn with_workshop() -> Self {
        let mut level = Self::new();
        let objects = &mut level.solids;
        objects.extend([
            block(6.5, -29.15, 5.6, 0.95, 0., 1.92, WALL),
            block(6.5, -27.55, 5.7, 4.25, 2.55, 2.7, BLUE),
            block(3.75, -25.58, 0.13, 0.13, 0., 2.55, WALL),
            block(9.25, -25.58, 0.13, 0.13, 0., 2.55, WALL),
            block(10.2, -28.95, 1.42, 1.12, 0., 1.42, ORANGE),
            block(11.9, -28.95, 1.4, 1.12, 0., 1.42, WALL),
            block(13.45, -28.82, 1.1, 1.25, 0., 0.28, vec3(0.61, 0.41, 0.22)),
            block(14.55, -28.95, 0.82, 1.12, 0., 1.6, vec3(0.61, 0.28, 0.16)),
            block(10.1, -27.1, 2.7, 2.4, 0., 0.025, vec3(0.54, 0.53, 0.50)),
            block(12.8, -27.1, 2.7, 2.4, 0., 0.025, vec3(0.34, 0.36, 0.37)),
            block(15.6, -27.1, 2.9, 2.4, 0., 0.025, vec3(0.26, 0.27, 0.28)),
            block(6.5, -28.86, 5.4, 0.28, 0.56, 1.33, WALL),
        ]);
        level
    }

    pub fn camera_solids(&self) -> impl Iterator<Item = Solid> + '_ {
        // Образцы выступают перед коллайдером стенда только на уровне корпуса.
        let samples = (self.solids.len() > self.workshop).then_some(Solid {
            min: vec3(4.15, 0.58, WORKSHOP_SAMPLE_Z - 0.02),
            max: vec3(8.86, 1.30, WORKSHOP_SAMPLE_Z + 0.15),
            color: Vec3::ZERO,
            rise: 0.,
        });
        self.solids.iter().copied().chain(samples)
    }

    pub fn traction(&self, p: Vec2) -> f32 {
        if self.pads[1].overlaps(p, 0.001) {
            0.32
        } else {
            1.
        }
    }

    pub fn ground(&self, p: Vec2, radius: f32, limit: f32, slope: f32) -> f32 {
        let mut ground: f32 = 0.;
        for b in &self.solids {
            if b.slope() <= slope && b.overlaps(p, radius) && b.top(p.y) <= limit + 0.0001 {
                ground = ground.max(b.top(p.y));
            }
        }
        ground
    }

    pub fn clear(&self, p: Vec2, feet: f32, height: f32, r: f32) -> bool {
        self.solids.iter().all(|b| {
            if !b.overlaps(p, r) || feet + height <= b.min.y {
                return true;
            }
            let top = if b.slope() > MAX_SLOPE {
                b.max.y + b.rise.max(0.)
            } else {
                b.top(p.y)
            };
            feet + 0.0001 >= top
        })
    }
}

pub const MAX_SLOPE: f32 = 0.65;
