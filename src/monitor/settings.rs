use crate::adaptive::Options;
use crate::sun::Shadows;
use std::{fs, io, path::Path};

pub const SIZES: [f32; 3] = [12., 13., 14.];
pub const OPACITIES: [f32; 3] = [0.55, 0.78, 1.];
pub const RATES: [u64; 3] = [250, 500, 1000];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Light {
    pub enabled: bool,
    pub power: u8,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            enabled: false,
            power: 4,
        }
    }
}

impl Light {
    pub fn strength(self) -> u8 {
        if self.enabled { self.power } else { 0 }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RenderMethod {
    #[default]
    Rasterization,
    Hybrid,
    Path,
}

impl RenderMethod {
    pub const ALL: [Self; 3] = [Self::Rasterization, Self::Hybrid, Self::Path];
    pub fn label(self) -> &'static str {
        ["Rasterization", "Hybrid RT", "Path Tracing"][self as usize]
    }
}

#[cfg(test)]
const FIELDS_AFTER_V18: usize = 9;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Appearance {
    pub rows: u8,
    pub blur: u8,
    pub grain: u8,
    pub animations: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            rows: 0,
            blur: 2,
            grain: 1,
            animations: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub camera: crate::camera::Settings,
    pub pt_stats: bool,
    pub hud_layout: crate::input::HudPreset,
    pub path_return_hybrid: bool,
    pub ui: Appearance,
    pub scale: usize,
    pub inertia: bool,
    pub particles: crate::particles::Options,
    pub local: bool,
    pub bounce: Light,
    pub contact: Light,
    pub movement: crate::movement::Options,
    pub cursor: bool,
    pub cursor_size: usize,
    pub cursor_labels: usize,
    pub ray_enabled: bool,
    pub raster_shadows: Shadows,
    pub ray_methods: [bool; 3],
    pub ray_quality: usize,
    pub pt: crate::pipeline::pt::Options,
    pub intensity: u8,
    pub enabled: bool,
    pub mask: u16,
    pub size: usize,
    pub opacity: usize,
    pub position: usize,
    pub rate: usize,
    pub shadows: Shadows,
    pub options: Options,
    pub pbr: bool,
    pub normals: bool,
    pub effects: u8,
    pub labels: bool,
    pub atmosphere: crate::atmosphere::Atmosphere,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            camera: Default::default(),
            pt_stats: true,
            hud_layout: Default::default(),
            path_return_hybrid: false,
            ui: Appearance::default(),
            scale: 0,
            inertia: true,
            particles: Default::default(),
            local: false,
            bounce: Light::default(),
            contact: Light::default(),
            movement: crate::movement::Options::default(),
            cursor: true,
            cursor_size: 1,
            cursor_labels: 1,
            ray_enabled: false,
            raster_shadows: Shadows::Quality,
            ray_methods: [false; 3],
            ray_quality: 1,
            pt: Default::default(),
            intensity: 4,
            enabled: true,
            mask: 2,
            size: 1,
            opacity: 2,
            position: 0,
            rate: 0,
            shadows: Shadows::default(),
            options: Options::default(),
            pbr: true,
            normals: true,
            effects: 15,
            labels: false,
            atmosphere: Default::default(),
        }
    }
}

impl Settings {
    pub fn method(self) -> RenderMethod {
        match (self.ray_enabled, self.pt.enabled) {
            (false, _) => RenderMethod::Rasterization,
            (true, false) => RenderMethod::Hybrid,
            (true, true) => RenderMethod::Path,
        }
    }

    pub fn use_method(&mut self, method: RenderMethod) {
        let was = self.method();
        if was == method {
            return;
        }
        if method == RenderMethod::Path {
            self.path_return_hybrid = was == RenderMethod::Hybrid;
            self.pt.reset = self.pt.reset.wrapping_add(1);
        }
        self.ray_enabled = method != RenderMethod::Rasterization;
        self.pt.enabled = method == RenderMethod::Path;
    }

    pub fn change(&mut self, row: usize) {
        match row {
            0 => self.enabled = !self.enabled,
            1..=9 => self.mask ^= 1 << (row - 1),
            10 => self.size = (self.size + 1) % 3,
            11 => self.opacity = (self.opacity + 1) % 3,
            12 => self.position = (self.position + 1) % 3,
            13 => self.rate = (self.rate + 1) % 3,
            _ => {}
        }
    }

    pub fn active(&self, bit: u16) -> bool {
        self.enabled && self.mask & bit != 0
    }

    pub fn poco() -> Self {
        let mut settings = Self::default();
        settings.shadows = Shadows::Adaptive;
        settings.options = Options::poco();
        settings
    }

    #[cfg(test)]
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| Self::parse(&s))
            .unwrap_or_default()
    }

    pub(super) fn parse(raw: &str) -> Option<Self> {
        let mut fields = raw.split_whitespace();
        let version = fields.next()?;
        let with_camera = version == "v21";
        let with_preview = with_camera || version == "v20";
        let with_ui = with_preview || version == "v19";
        let version = if with_ui { "v18" } else { version };
        let with_body = version == "v18";
        let with_pt = matches!(version, "v17" | "v18");
        let with_gate = matches!(version, "v16" | "v17" | "v18");
        let with_inertia = matches!(version, "v14" | "v15" | "v16" | "v17" | "v18");
        let with_particles = matches!(version, "v15" | "v16" | "v17" | "v18");
        let version = if with_inertia { "v13" } else { version };
        let enabled = match fields.next()? {
            "1" => true,
            "0" => false,
            _ => return None,
        };
        let mask = fields.next()?.parse().ok()?;
        let size = fields.next()?.parse().ok()?;
        let opacity = fields.next()?.parse().ok()?;
        let position = fields.next()?.parse().ok()?;
        let rate = fields.next()?.parse().ok()?;
        let shadows = match version {
            "v1" => Shadows::default(),
            "v2" | "v3" | "v4" | "v5" | "v6" | "v7" | "v8" | "v9" | "v10" | "v11" | "v12"
            | "v13" => match fields.next()? {
                "0" => Shadows::Off,
                "1" => Shadows::Eco,
                "2" => Shadows::Quality,
                "3" => Shadows::Ray,
                "4" if version != "v2" => Shadows::Adaptive,
                _ => return None,
            },
            _ => return None,
        };
        let mut options = Options::default();
        let boolean = |v: &str| match v {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        };
        if matches!(
            version,
            "v3" | "v4" | "v5" | "v6" | "v7" | "v8" | "v9" | "v10" | "v11" | "v12" | "v13"
        ) {
            options = Options {
                target: fields.next()?.parse().ok()?,
                priority: fields.next()?.parse().ok()?,
                load: boolean(fields.next()?)?,
                thermal: boolean(fields.next()?)?,
                sensitivity: fields.next()?.parse().ok()?,
                min: fields.next()?.parse().ok()?,
                max: fields.next()?.parse().ok()?,
                allow_pcss: boolean(fields.next()?)?,
                temporal: boolean(fields.next()?)?,
            };
            if options.target > 4
                || options.priority > 2
                || options.sensitivity > 2
                || options.min > options.max
                || options.max > 3
            {
                return None;
            }
        }
        let (pbr, normals) = if matches!(
            version,
            "v4" | "v5" | "v6" | "v7" | "v8" | "v9" | "v10" | "v11" | "v12" | "v13"
        ) {
            (boolean(fields.next()?)?, boolean(fields.next()?)?)
        } else {
            (true, true)
        };
        let effects = if matches!(
            version,
            "v5" | "v6" | "v7" | "v8" | "v9" | "v10" | "v11" | "v12" | "v13"
        ) {
            fields.next()?.parse().ok()?
        } else {
            15
        };
        let labels = if matches!(
            version,
            "v6" | "v7" | "v8" | "v9" | "v10" | "v11" | "v12" | "v13"
        ) {
            boolean(fields.next()?)?
        } else {
            false
        };
        let atmosphere = if matches!(version, "v7" | "v8" | "v9" | "v10" | "v11" | "v12" | "v13") {
            let item = crate::atmosphere::Atmosphere {
                enabled: boolean(fields.next()?)?,
                coverage: fields.next()?.parse().ok()?,
                haze: fields.next()?.parse().ok()?,
                ambient: fields.next()?.parse().ok()?,
                moving: boolean(fields.next()?)?,
            };
            if [item.coverage, item.haze, item.ambient]
                .into_iter()
                .any(|v| v > 4)
            {
                return None;
            }
            item
        } else {
            Default::default()
        };
        let scale = if matches!(version, "v8" | "v9" | "v10" | "v11" | "v12" | "v13") {
            fields.next()?.parse().ok()?
        } else {
            0
        };
        let (local, intensity) = if matches!(version, "v9" | "v10" | "v11" | "v12" | "v13") {
            (boolean(fields.next()?)?, fields.next()?.parse().ok()?)
        } else {
            (false, 4)
        };
        let mut light = || {
            if !matches!(version, "v10" | "v11" | "v12" | "v13") {
                return Some(Light::default());
            }
            let enabled = boolean(fields.next()?)?;
            let power = fields.next()?.parse().ok()?;
            (1..=4).contains(&power).then_some(Light { enabled, power })
        };
        let bounce = light()?;
        let contact = light()?;
        let mut movement = if matches!(version, "v11" | "v12" | "v13") {
            crate::movement::Options {
                gait: boolean(fields.next()?)?,
                feet: boolean(fields.next()?)?,
                ..Default::default()
            }
        } else {
            Self::default().movement
        };
        let (cursor, cursor_size, cursor_labels) = if matches!(version, "v12" | "v13") {
            (
                boolean(fields.next()?)?,
                fields.next()?.parse().ok()?,
                fields.next()?.parse().ok()?,
            )
        } else {
            (true, 1, usize::from(labels))
        };
        let (ray_methods, ray_quality) = if version == "v13" {
            (
                [
                    boolean(fields.next()?)?,
                    boolean(fields.next()?)?,
                    boolean(fields.next()?)?,
                ],
                fields.next()?.parse().ok()?,
            )
        } else {
            ([false; 3], 1)
        };
        let inertia = if with_inertia {
            boolean(fields.next()?)?
        } else {
            true
        };
        let particles = if with_particles {
            let item = crate::particles::Options {
                smoke: boolean(fields.next()?)?,
                dust: boolean(fields.next()?)?,
                smoke_power: fields.next()?.parse().ok()?,
                dust_power: fields.next()?.parse().ok()?,
                quality: fields.next()?.parse().ok()?,
            };
            if !(1..=4).contains(&item.smoke_power)
                || !(1..=4).contains(&item.dust_power)
                || item.quality > 2
            {
                return None;
            }
            item
        } else {
            Default::default()
        };
        let (ray_enabled, raster_shadows) = if with_gate {
            let enabled = boolean(fields.next()?)?;
            let raster = match fields.next()? {
                "0" => Shadows::Off,
                "1" => Shadows::Eco,
                "2" => Shadows::Quality,
                _ => return None,
            };
            (enabled, raster)
        } else {
            // Старый выбор RT сохраняется, но запуск после миграции требует явного согласия.
            (
                false,
                if shadows.ray() {
                    Shadows::Quality
                } else {
                    shadows
                },
            )
        };
        let mut pt = crate::pipeline::pt::Options::default();
        if with_pt {
            let flags: u8 = fields.next()?.parse().ok()?;
            pt.denoise = flags & 1 != 0;
            pt.accumulate = flags & 2 != 0;
            pt.pixels = flags & 4 != 0;
            pt.resolution = fields.next()?.parse().ok()?;
            pt.samples = fields.next()?.parse().ok()?;
            pt.bounces = fields.next()?.parse().ok()?;
            pt.limit = fields.next()?.parse().ok()?;
            if flags > 7
                || usize::from(pt.resolution) >= crate::pipeline::pt::SCALES.len()
                || pt.samples > 1
                || pt.bounces > 2
                || pt.limit > 2
            {
                return None;
            }
        }
        if with_body {
            movement.body = boolean(fields.next()?)?;
            movement.body_power = fields.next()?.parse().ok()?;
            if !(1..=4).contains(&movement.body_power) {
                return None;
            }
        }
        let ui = if with_ui {
            let ui = Appearance {
                rows: fields.next()?.parse().ok()?,
                blur: fields.next()?.parse().ok()?,
                grain: fields.next()?.parse().ok()?,
                animations: boolean(fields.next()?)?,
            };
            if ui.rows > 2 || ui.blur > 4 || ui.grain > 4 {
                return None;
            }
            ui
        } else {
            Appearance::default()
        };
        let path_return_hybrid = if with_ui {
            let mode = fields.next()?.parse::<usize>().ok()?;
            if (mode != 0) != ray_enabled {
                return None;
            }
            pt.enabled = *RenderMethod::ALL.get(mode)? == RenderMethod::Path;
            let flags = fields.next()?.parse::<u8>().ok()?;
            if flags > 3 {
                return None;
            }
            pt.frozen = flags & 2 != 0;
            flags & 1 != 0
        } else {
            false
        };
        let hud_layout = if with_ui {
            fields
                .next()
                .map_or_else(|| Some(Default::default()), crate::input::HudPreset::parse)?
        } else {
            Default::default()
        };
        let pt_stats = if with_preview {
            let mut fields = fields.next()?.split(',');
            let flags = fields.next()?.parse::<u8>().ok()?;
            pt.preview.enabled = flags & 1 != 0;
            pt.preview.auto = flags & 2 != 0;
            pt.paused = flags & 4 != 0;
            pt.preview.resolution = fields.next()?.parse().ok()?;
            pt.preview.samples = fields.next()?.parse().ok()?;
            pt.preview.settle = fields.next()?.parse().ok()?;
            if flags > 15
                || pt.preview.resolution >= crate::pipeline::pt::SCALES.len() as u8
                || pt.preview.samples > 2
                || pt.preview.settle >= crate::pipeline::pt::SETTLE_MS.len() as u8
                || fields.next().is_some()
            {
                return None;
            }
            flags & 8 != 0
        } else {
            true
        };
        let camera = if with_camera {
            crate::camera::Settings::parse(fields.next()?)?
        } else {
            Default::default()
        };
        if ray_quality > 2
            || cursor_size > 2
            || cursor_labels > 2
            || !(1..=4).contains(&intensity)
            || scale > 2
            || effects > 15
            || mask > 0x1ff
            || [size, opacity, position, rate].iter().any(|&v| v > 2)
            || fields.next().is_some()
        {
            return None;
        }
        Some(Self {
            camera,
            pt_stats,
            hud_layout,
            path_return_hybrid,
            ui,
            scale,
            inertia,
            particles,
            local,
            bounce,
            contact,
            movement,
            cursor,
            cursor_size,
            cursor_labels,
            ray_enabled,
            raster_shadows,
            ray_methods,
            ray_quality,
            pt,
            intensity,
            enabled,
            mask,
            size,
            opacity,
            position,
            rate,
            shadows,
            options,
            pbr,
            normals,
            effects,
            labels,
            atmosphere,
        })
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let temp = path.with_extension("tmp");
        fs::write(
            &temp,
            format!(
                "v21 {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {},{},{},{} {}\n",
                self.enabled as u8,
                self.mask,
                self.size,
                self.opacity,
                self.position,
                self.rate,
                self.shadows as u32,
                self.options.target,
                self.options.priority,
                self.options.load as u8,
                self.options.thermal as u8,
                self.options.sensitivity,
                self.options.min,
                self.options.max,
                self.options.allow_pcss as u8,
                self.options.temporal as u8,
                self.pbr as u8,
                self.normals as u8,
                self.effects,
                self.labels as u8,
                self.atmosphere.enabled as u8,
                self.atmosphere.coverage,
                self.atmosphere.haze,
                self.atmosphere.ambient,
                self.atmosphere.moving as u8,
                self.scale,
                self.local as u8,
                self.intensity,
                self.bounce.enabled as u8,
                self.bounce.power,
                self.contact.enabled as u8,
                self.contact.power,
                self.movement.gait as u8,
                self.movement.feet as u8,
                self.cursor as u8,
                self.cursor_size,
                self.cursor_labels,
                self.ray_methods[0] as u8,
                self.ray_methods[1] as u8,
                self.ray_methods[2] as u8,
                self.ray_quality,
                self.inertia as u8,
                self.particles.smoke as u8,
                self.particles.dust as u8,
                self.particles.smoke_power,
                self.particles.dust_power,
                self.particles.quality,
                self.ray_enabled as u8,
                self.raster_shadows as u32,
                u8::from(self.pt.denoise)
                    | (u8::from(self.pt.accumulate) << 1)
                    | (u8::from(self.pt.pixels) << 2),
                self.pt.resolution,
                self.pt.samples,
                self.pt.bounces,
                self.pt.limit,
                u8::from(self.movement.body),
                self.movement.body_power,
                self.ui.rows,
                self.ui.blur,
                self.ui.grain,
                u8::from(self.ui.animations),
                self.method() as u8,
                u8::from(self.path_return_hybrid)
                    | (u8::from(self.ray_enabled && self.pt.frozen) << 1),
                self.hud_layout.encode(),
                u8::from(self.pt.preview.enabled)
                    | (u8::from(self.pt.preview.auto) << 1)
                    | (u8::from(self.pt.paused) << 2)
                    | (u8::from(self.pt_stats) << 3),
                self.pt.preview.resolution,
                self.pt.preview.samples,
                self.pt.preview.settle,
                self.camera.encode(),
            ),
        )?;
        fs::rename(temp, path)
    }
}

#[test]
fn persisted_settings_and_corrupt_file() {
    let path = std::env::temp_dir().join(format!("zr-monitor-{}.test", std::process::id()));
    let mut settings = Settings::default();
    assert!(settings.enabled);
    for row in [0, 2, 4, 7, 10, 11, 12, 13] {
        settings.change(row);
    }
    settings.save(&path).unwrap();
    assert_eq!(Settings::load(&path), settings);
    fs::remove_file(path).unwrap();
    for invalid in [
        "",
        "v2 1 1 1 1 1 1",
        "v1 1 512 1 1 1 1",
        "v1 0 0 3 2 2 2",
        "v1 2 0 0 0 0 0",
        "v1 1 511 0 0 0 0 0",
    ] {
        assert!(Settings::parse(invalid).is_none());
    }
}

#[test]
fn every_metric_switch_is_independent() {
    for row in 1..=9 {
        let mut s = Settings {
            mask: 0x1ff,
            ..Default::default()
        };
        let saved = s;
        s.change(row);
        assert_eq!(s.mask, 511 ^ (1 << (row - 1)));
        s.change(row);
        assert_eq!(s, saved);
    }
}

#[test]
fn shadow_settings_upgrade_and_round_trip() {
    let path = std::env::temp_dir().join(format!("zr-shadow-{}.test", std::process::id()));
    let mut previous = Settings::parse("v1 0 123 0 1 2 0").unwrap();
    assert_eq!(previous.shadows, Shadows::Quality);
    for mode in [Shadows::Off, Shadows::Eco, Shadows::Quality, Shadows::Ray] {
        previous.shadows = mode;
        previous.save(&path).unwrap();
        assert_eq!(Settings::load(&path), previous);
    }
    fs::remove_file(path).unwrap();
    assert!(Settings::parse("v2 1 511 0 0 0 0 4").is_none());
}

#[test]
fn v5_material_switches() {
    let old = Settings::parse("v4 1 511 1 2 0 0 4 3 2 1 1 2 1 3 1 0 0 1").unwrap();
    assert_eq!(old.effects, 15);
    let new = Settings::parse("v5 1 511 1 2 0 0 4 3 2 1 1 2 1 3 1 0 0 1 6").unwrap();
    assert_eq!(new.effects, 6);
    assert_eq!(old.options, new.options);
    assert!(Settings::parse("v5 1 511 1 2 0 0 4 3 2 1 1 2 1 3 1 0 0 1 16").is_none());
}

#[test]
fn v4_preserves_user_selection_and_migrates_v3() {
    let mut settings = Settings::parse("v3 1 511 1 2 0 0 4 3 2 1 1 2 1 3 1 0").unwrap();
    assert!(settings.pbr && settings.normals);
    settings.pbr = false;
    settings.normals = false;
    let path = std::env::temp_dir().join(format!("zr-pbr-{}.test", std::process::id()));
    settings.save(&path).unwrap();
    assert_eq!(Settings::load(&path), settings);
    fs::remove_file(path).unwrap();
    assert!(Settings::parse("v4 1 511 1 2 0 0 4 3 2 1 1 2 1 3 1 0 2 0").is_none());
}

#[test]
fn v3_migration_and_limits() {
    let old = Settings::parse("v2 1 511 1 2 0 0 3").unwrap();
    assert_eq!(old.shadows, Shadows::Ray);
    assert_eq!(old.options, Options::default());
    let saved = Settings::parse("v3 1 511 1 2 0 0 4 3 2 1 1 2 1 3 1 0").unwrap();
    assert_eq!(saved.options.hz(), 90);
    assert!(saved.options.thermal && saved.options.load && saved.options.allow_pcss);
    assert!(Settings::parse("v3 1 511 1 2 0 0 4 3 2 1 1 2 3 1 1 0").is_none());
    assert!(Settings::parse("v3 1 511 1 2 0 0 4 8 2 1 1 2 1 3 1 0").is_none());
}

#[test]
fn profile_defaults_and_legacy_choice() {
    let a = Settings::poco();
    assert_eq!(a.options.hz(), 60);
    assert_eq!(a.shadows, Shadows::Adaptive);
    let b = Settings::parse("v5 1 511 1 2 0 0 3 0 1 0 0 1 0 3 0 0 0 1 7").unwrap();
    assert_eq!(b.options.hz(), 0);
    assert_eq!(b.shadows, Shadows::Ray);
    assert!(!b.pbr);
}

#[test]
fn lighting_upgrade_and_round_trip() {
    let mut saved = Settings::parse("v6 1 511 1 2 0 0 4 2 1 1 1 1 1 2 0 0 1 1 15 1").unwrap();
    assert_eq!(saved.atmosphere, Default::default());
    saved.atmosphere = crate::atmosphere::Atmosphere {
        enabled: false,
        coverage: 0,
        haze: 4,
        ambient: 3,
        moving: false,
    };
    let path = std::env::temp_dir().join(format!("zr-sky-{}.test", std::process::id()));
    saved.save(&path).unwrap();
    assert_eq!(Settings::load(&path), saved);
    fs::remove_file(path).unwrap();
    assert!(Settings::parse("v7 1 511 1 2 0 0 4 2 1 1 1 1 1 2 0 0 1 1 15 1 1 5 1 1 1").is_none());
}

#[test]
fn ui_scale_round_trip() {
    let mut s = Settings::parse("v7 1 511 1 2 0 0 4 2 1 1 1 1 1 2 0 0 1 1 15 1 1 3 2 1 1").unwrap();
    assert_eq!(s.scale, 0);
    s.scale = 2;
    let path = std::env::temp_dir().join(format!("zr-scale-{}.test", std::process::id()));
    s.save(&path).unwrap();
    assert_eq!(Settings::load(&path), s);
    fs::remove_file(path).unwrap();
}

#[test]
fn reflection_settings_migrate() {
    let old = "v7 1 511 1 2 0 0 4 2 1 1 1 1 1 2 0 0 1 1 15 1 1 3 2 1 1";
    let mut s = Settings::parse(old).unwrap();
    assert!(!s.local && s.intensity == 4);
    s.local = true;
    s.intensity = 2;
    s.scale = 2;
    let path = std::env::temp_dir().join(format!("zr-local-{}.test", std::process::id()));
    s.save(&path).unwrap();
    assert_eq!(Settings::load(&path), s);
    fs::remove_file(path).unwrap();
    assert!(
        Settings::parse("v9 1 511 1 2 0 0 4 2 1 1 1 1 1 2 0 0 1 1 15 1 1 3 2 1 1 2 1 5").is_none()
    );
}

#[test]
fn lighting_migration_preserves_local_and_strengths() {
    let v9 = "v9 1 511 1 2 0 0 4 2 1 1 1 1 1 2 0 0 1 1 15 1 1 3 2 1 1 2 1 3";
    let mut s = Settings::parse(v9).unwrap();
    assert!(s.local && s.intensity == 3 && s.scale == 2);
    assert_eq!([s.bounce.strength(), s.contact.strength()], [0, 0]);
    s.bounce = Light {
        enabled: true,
        power: 3,
    };
    s.contact = Light {
        enabled: false,
        power: 2,
    };
    let path = std::env::temp_dir().join(format!("zr-light-{}.test", std::process::id()));
    s.save(&path).unwrap();
    assert_eq!(Settings::load(&path), s);
    fs::remove_file(path).unwrap();
    let prefix = v9.replacen("v9", "v10", 1);
    for invalid in [" 1 0 0 4", " 1 5 1 1", " 2 1 0 2", " 1 1 1", " 0 4 1 4 1"] {
        assert!(Settings::parse(&(prefix.clone() + invalid)).is_none());
    }
}

#[test]
fn movement_settings_keep_v10_light_and_profile() {
    let v10 = "v10 1 511 1 2 0 0 4 2 1 1 1 1 1 2 0 0 1 1 15 1 1 3 2 1 1 2 1 3 1 2 0 3";
    let mut m = Settings::parse(v10).unwrap();
    assert!(m.local && m.bounce.enabled && !m.contact.enabled);
    assert_eq!(
        (m.intensity, m.bounce.power, m.contact.power, m.scale),
        (3, 2, 3, 2)
    );
    assert_eq!(m.movement, Settings::default().movement);
    m.movement.gait = !m.movement.gait;
    let path = std::env::temp_dir().join(format!("zr-movement-{}.test", std::process::id()));
    m.save(&path).unwrap();
    assert_eq!(Settings::load(&path), m);
    fs::remove_file(path).unwrap();
    let prefix = v10.replacen("v10", "v11", 1);
    assert!(Settings::parse(&(prefix.clone() + " 0 2")).is_none());
    assert!(Settings::parse(&(prefix + " 0 1")).is_some());
}

#[test]
fn cursor_and_ray_preferences_preserve_v11() {
    let v11 = "v11 1 511 1 2 0 0 4 2 1 1 1 1 1 2 0 0 1 1 15 1 1 3 2 1 1 2 1 3 1 2 0 3 1 0";
    let mut s = Settings::parse(v11).unwrap();
    assert!(
        s.cursor
            && s.cursor_labels == 1
            && s.ray_methods == [false; 3]
            && s.movement.gait
            && !s.movement.feet
    );
    assert!(s.local && s.bounce.enabled && s.intensity == 3);
    s.ray_methods = [true, false, true];
    s.ray_quality = 2;
    s.cursor = false;
    s.cursor_labels = 2;
    s.cursor_size = 0;
    let path = std::env::temp_dir().join(format!("zr-ray-{}.test", std::process::id()));
    s.save(&path).unwrap();
    assert_eq!(Settings::load(&path), s);
    fs::remove_file(path).unwrap();
}

#[test]
fn particle_controls_and_v14_settings_round_trip() {
    let output = std::env::temp_dir().join(format!("zr-particles-{}.prefs", std::process::id()));
    let settings = Settings {
        inertia: false,
        particles: crate::particles::Options {
            smoke: true,
            dust: false,
            smoke_power: 4,
            dust_power: 1,
            quality: 2,
        },
        ..Settings::default()
    };
    settings.save(&output).unwrap();
    let raw = fs::read_to_string(&output).unwrap();
    assert_eq!(Settings::load(&output), settings);
    let mut previous = raw.split_whitespace().collect::<Vec<_>>();
    previous.truncate(previous.len() - 14 - FIELDS_AFTER_V18);
    previous[0] = "v14";
    let migrated = Settings::parse(&previous.join(" ")).unwrap();
    assert!(!migrated.inertia);
    assert_eq!(migrated.particles, crate::particles::Options::default());
    let mut invalid = raw.split_whitespace().collect::<Vec<_>>();
    let quality = invalid.len() - 10 - FIELDS_AFTER_V18;
    invalid[quality] = "9";
    assert!(Settings::parse(&invalid.join(" ")).is_none());
    fs::remove_file(output).unwrap();
}

#[test]
fn old_rt_profile_migrates_without_activating_rays() {
    let path = std::env::temp_dir().join(format!("zr-rt-gate-{}.prefs", std::process::id()));
    let settings = Settings {
        shadows: Shadows::Adaptive,
        ray_enabled: true,
        ray_methods: [true, false, true],
        ..Default::default()
    };
    settings.save(&path).unwrap();
    let raw = fs::read_to_string(&path).unwrap();
    assert_eq!(Settings::load(&path), settings);
    let mut old = raw.split_whitespace().collect::<Vec<_>>();
    old.truncate(old.len() - 7 - FIELDS_AFTER_V18);
    old[0] = "v16";
    assert_eq!(Settings::parse(&old.join(" ")).unwrap(), settings);
    old.truncate(old.len() - 2);
    old[0] = "v15";
    let migrated = Settings::parse(&old.join(" ")).unwrap();
    assert!(!migrated.ray_enabled);
    assert_eq!(migrated.shadows, settings.shadows);
    assert_eq!(migrated.ray_methods, settings.ray_methods);
    assert_eq!(migrated.raster_shadows, Shadows::Quality);
    fs::remove_file(path).unwrap();
}

#[test]
fn path_controls_persist_and_experimental_mode_requires_explicit_selection() {
    let path = std::env::temp_dir().join(format!("zr-path-settings-{}.test", std::process::id()));
    let mut s = Settings::default();
    s.pt = crate::pipeline::pt::Options {
        enabled: true,
        frozen: true,
        denoise: true,
        accumulate: true,
        pixels: true,
        resolution: 9,
        samples: 1,
        bounces: 1,
        limit: 2,
        reset: 9,
        ..Default::default()
    };
    s.save(&path).unwrap();
    let saved = Settings::load(&path);
    let mut expected = s.pt;
    expected.enabled = false;
    expected.frozen = false;
    expected.reset = 0;
    assert_eq!(saved.pt, expected);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn body_preferences_round_trip_and_keep_v17_migration() {
    let path = std::env::temp_dir().join(format!("zr-body-{}.prefs", std::process::id()));
    let mut s = Settings::default();
    s.movement.body = true;
    s.movement.body_power = 4;
    s.movement.gait = true;
    s.save(&path).unwrap();
    assert_eq!(Settings::load(&path), s);
    let raw = fs::read_to_string(&path).unwrap();
    let mut old: Vec<_> = raw.split_whitespace().collect();
    old.truncate(old.len() - 2 - FIELDS_AFTER_V18);
    old[0] = "v17";
    let r = Settings::parse(&old.join(" ")).unwrap();
    assert!(r.movement.gait && !r.movement.feet && !r.movement.body && r.movement.body_power == 2);
    fs::remove_file(path).unwrap();
}

#[test]
fn v18_preserves_movement_and_never_activates_saved_pt() {
    let path = std::env::temp_dir().join(format!("zr-v18-{}.prefs", std::process::id()));
    let mut settings = Settings::default();
    settings.movement = crate::movement::Options {
        gait: true,
        feet: true,
        body: true,
        body_power: 4,
    };
    settings.use_method(RenderMethod::Hybrid);
    settings.pt.resolution = 9;
    settings.use_method(RenderMethod::Path);
    settings.save(&path).unwrap();
    let raw = fs::read_to_string(&path).unwrap();
    let mut fields = raw.split_whitespace().collect::<Vec<_>>();
    fields.truncate(fields.len() - FIELDS_AFTER_V18);
    fields[0] = "v18";
    let old = Settings::parse(&fields.join(" ")).unwrap();
    assert_eq!(old.movement, settings.movement);
    assert_eq!(old.pt.resolution, 9);
    assert_eq!(old.method(), RenderMethod::Hybrid);
    assert_eq!(Settings::load(&path).method(), RenderMethod::Path);
    fs::remove_file(path).unwrap();
}

#[test]
fn path_preview_v20_round_trip_and_v19_keeps_main_grid() {
    use crate::pipeline::pt::Preview;
    let path = std::env::temp_dir().join(format!("zr-preview-{}.prefs", std::process::id()));
    let mut settings = Settings::default();
    settings.use_method(RenderMethod::Path);
    settings.pt.resolution = 9;
    settings.pt.preview = Preview {
        enabled: false,
        resolution: 4,
        samples: 2,
        auto: false,
        settle: 4,
    };
    settings.pt.accumulate = true;
    settings.pt.denoise = true;
    settings.pt.limit = 2;
    settings.pt.paused = true;
    settings.pt.frozen = true;
    settings.pt_stats = false;
    settings.save(&path).unwrap();
    let prefs = fs::read_to_string(&path).unwrap();
    let mut expected = settings;
    expected.pt.reset = 0;
    assert_eq!(Settings::load(&path), expected);
    let mut fields = prefs.split_whitespace().collect::<Vec<_>>();
    fields.pop();
    fields[0] = "v20";
    let hud = fields.len() - 2;
    fields[hud] = fields[hud].rsplit_once(';').unwrap().0;
    assert_eq!(Settings::parse(&fields.join(" ")), Some(expected));
    fields.pop();
    fields[0] = "v19";
    let old = Settings::parse(&fields.join(" ")).unwrap();
    assert_eq!(old.pt.resolution, 9);
    assert_eq!(old.pt.preview, Preview::default());
    assert_eq!(old.method(), RenderMethod::Path);
    assert!(old.pt.frozen && old.pt.accumulate && old.pt.denoise);
    assert!(!old.pt.paused && old.pt_stats);
    fs::remove_file(path).unwrap();
}

#[test]
fn camera_v21_keeps_manual_choice_and_both_presets_on_restart() {
    use crate::camera::{Item, Mode};
    let path = std::env::temp_dir().join(format!("zr-camera-{}.prefs", std::process::id()));
    let mut settings = Settings::default();
    Item::Fov.set(&mut settings.camera, 5);
    Item::Comfort.set(&mut settings.camera, 1);
    Item::View.set(&mut settings.camera, 1);
    Item::Fov.set(&mut settings.camera, 1);
    Item::InvertX.set(&mut settings.camera, 1);
    settings.save(&path).unwrap();
    let mut restart = Settings::load(&path);
    assert_eq!(restart, settings);
    assert_eq!(restart.camera.mode, Mode::Third);
    Item::View.set(&mut restart.camera, 0);
    assert_eq!(Item::Fov.value(restart.camera), 5);
    assert_eq!(Item::Comfort.value(restart.camera), 1);
    assert_eq!(Item::InvertX.value(restart.camera), 0);
    fs::remove_file(path).unwrap();
}
