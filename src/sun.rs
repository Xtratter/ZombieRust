use glam::{Vec3, vec3};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shadows {
    Off,
    Eco,
    #[default]
    Quality,
    Ray,
    Adaptive,
    Detail,
    Low,
    Fast,
    #[cfg(test)]
    Four,
    #[cfg(test)]
    Two,
}

impl Shadows {
    pub fn tier(level: u8) -> Self {
        [Self::Fast, Self::Low, Self::Adaptive, Self::Detail][level.min(3) as usize]
    }
    pub fn tier_index(self) -> u8 {
        match self {
            Self::Fast => 0,
            Self::Low => 1,
            Self::Adaptive => 2,
            #[cfg(test)]
            Self::Four => 4,
            #[cfg(test)]
            Self::Two => 5,
            _ => 3,
        }
    }
    pub fn adaptive(self) -> bool {
        !matches!(self, Self::Off | Self::Eco | Self::Quality | Self::Ray)
    }
    pub fn short(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Eco => "PCSS",
            Self::Quality => "007",
            Self::Ray => "008",
            Self::Adaptive => "009",
            Self::Detail => "RT8",
            Self::Low => "RT4",
            Self::Fast => "RT2",
            #[cfg(test)]
            Self::Four => "4X3",
            #[cfg(test)]
            Self::Two => "2X5",
        }
    }
    pub fn parameters(self) -> (u32, u32, f32) {
        match self {
            Self::Detail | Self::Ray => (8, 3, 3.5),
            Self::Adaptive => (4, 4, 3.5),
            Self::Low => (4, 5, 3.5),
            Self::Fast => (2, 5, 2.5),
            #[cfg(test)]
            Self::Four => (4, 3, 3.5),
            #[cfg(test)]
            Self::Two => (2, 5, 3.5),
            _ => (0, 1, 0.),
        }
    }
    pub fn size(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Eco => 1024,
            _ => 2048,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Eco,
            Self::Eco => Self::Quality,
            Self::Quality => Self::Ray,
            Self::Ray => Self::Adaptive,
            _ => Self::Off,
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
