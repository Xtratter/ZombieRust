use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Atmosphere {
    pub enabled: bool,
    pub coverage: u8,
    pub haze: u8,
    pub ambient: u8,
    pub moving: bool,
}

impl Default for Atmosphere {
    fn default() -> Self {
        Self {
            enabled: true,
            coverage: 2,
            haze: 2,
            ambient: 2,
            moving: true,
        }
    }
}

impl Atmosphere {
    pub fn control(self, phase: f32) -> Option<f32> {
        // camera.w свободна в основном проходе после вычисления теней.
        // Угол камеры лежит в [-π/2,π/2]. Код от 2 оставляет исходный путь RC4.
        self.enabled.then(|| {
            2. + f32::from(self.coverage + 5 * self.haze + 25 * self.ambient)
                + phase.rem_euclid(1.).min(0.99999)
        })
    }
}

#[derive(Default)]
pub struct Wind {
    elapsed: Duration,
    previous: Option<Instant>,
}

impl Wind {
    pub fn phase(&mut self, now: Instant, enabled: bool) -> f32 {
        if let Some(last) = self.previous.replace(now) {
            if enabled {
                self.elapsed += now.saturating_duration_since(last);
            }
        }
        (self.elapsed.as_secs_f64().rem_euclid(600.) / 600.) as f32
    }
    pub fn pause(&mut self) {
        self.previous = None;
    }
}

#[test]
fn animation_preserves_frozen_phase_and_resumes() {
    let mut wind = Wind::default();
    let start = Instant::now();
    assert_eq!(wind.phase(start, true), 0.);
    let p = wind.phase(start + Duration::from_secs(6), true);
    assert_eq!(wind.phase(start + Duration::from_secs(10), false), p);
    wind.pause();
    assert_eq!(wind.phase(start + Duration::from_secs(90), true), p);
    assert!(wind.phase(start + Duration::from_secs(91), true) > p);
    assert!(
        Atmosphere {
            enabled: false,
            ..Default::default()
        }
        .control(p)
        .is_none()
    );
}

#[test]
fn all_control_values_round_trip() {
    for coverage in 0..5 {
        for haze in 0..5 {
            for ambient in 0..5 {
                let profile = Atmosphere {
                    coverage,
                    haze,
                    ambient,
                    ..Default::default()
                };
                let value = profile.control(0.375).unwrap() - 2.;
                let packed = value.floor() as u8;
                assert_eq!(
                    (packed % 5, packed / 5 % 5, packed / 25),
                    (coverage, haze, ambient)
                );
                assert_eq!(value.fract(), 0.375);
            }
        }
    }
}
