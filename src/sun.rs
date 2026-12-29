use glam::{Vec3, vec3};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shadows {
    Off,
    Eco,
    #[default]
    Quality,
    Ray,
}

impl Shadows {
    pub fn size(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Eco => 1024,
            Self::Quality | Self::Ray => 2048,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Eco,
            Self::Eco => Self::Quality,
            Self::Quality => Self::Ray,
            Self::Ray => Self::Off,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Sun {
    pub quarter: u8,
    pub low: bool,
    pub radius: u8,
    #[cfg(test)]
    pub vertical: bool,
}

impl Sun {
    pub fn direction(self) -> Vec3 {
        #[cfg(test)]
        if self.vertical {
            return Vec3::Y;
        }
        let v = vec3(0.65, if self.low { 0.6 } else { 1. }, -0.43);
        match self.quarter % 4 {
            0 => v,
            1 => vec3(v.z, v.y, -v.x),
            2 => vec3(-v.x, v.y, -v.z),
            _ => vec3(-v.z, v.y, v.x),
        }
        .normalize()
    }

    pub fn azimuth(self) -> u16 {
        let dir = self.direction();
        dir.x.atan2(dir.z).to_degrees().rem_euclid(360.).round() as u16
    }

    pub fn angle(self) -> f32 {
        [0.27, 0.55, 0.][self.radius as usize % 3]
    }

    pub fn elevation(self) -> u16 {
        self.direction().y.asin().to_degrees().round() as u16
    }
}

pub const WIDTH: f32 = 96.;
pub const DEPTH: f32 = 128.;

#[cfg(test)]
pub fn project(point: Vec3, sun: Sun) -> Vec3 {
    let dir = sun.direction();
    let x = dir.cross(Vec3::Y).normalize();
    let point = point - vec3(0., 6., 3.);
    vec3(
        point.dot(x) / WIDTH,
        point.dot(x.cross(dir)) / WIDTH,
        -point.dot(dir) / DEPTH,
    ) + Vec3::splat(0.5)
}

#[test]
fn sunlight_angle_length_and_rotation() {
    for low in [false, true] {
        let sun = Sun {
            low,
            quarter: 0,
            ..Default::default()
        };
        let next = Sun {
            low,
            quarter: 1,
            ..Default::default()
        };
        let height = 3.2;
        let endpoint = |s: Sun| {
            let dir = s.direction();
            let top = Vec3::Y * height;
            let end = top - dir * (height / dir.y);
            let length = height / dir.y.asin().tan();
            assert!((end.length() - length).abs() < 0.00001);
            assert!((project(top, s) - project(end, s)).truncate().length() < 0.000001);
            assert!(project(top, s).z < project(end, s).z);
            end
        };
        let a = endpoint(sun);
        let b = endpoint(next);
        assert!(a.dot(b).abs() < 0.00001);
        assert!(a.cross(b).y > 0.);
        println!(
            "height {height} elevation {} length {:.5} rotation 90",
            sun.elevation(),
            a.length()
        );
    }
}
