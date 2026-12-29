use std::{fs, io, path::Path};

pub const ROWS: usize = 14;
pub const SIZES: [f32; 3] = [0.021, 0.026, 0.031];
pub const OPACITIES: [f32; 3] = [0.55, 0.78, 1.];
pub const RATES: [u64; 3] = [250, 500, 1000];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub enabled: bool,
    pub mask: u16,
    pub size: usize,
    pub opacity: usize,
    pub position: usize,
    pub rate: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            mask: 0x1ff,
            size: 1,
            opacity: 2,
            position: 0,
            rate: 0,
        }
    }
}

impl Settings {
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

    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| Self::parse(&s))
            .unwrap_or_default()
    }

    fn parse(raw: &str) -> Option<Self> {
        let mut fields = raw.split_whitespace();
        if fields.next()? != "v1" {
            return None;
        }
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
        if mask > 0x1ff
            || [size, opacity, position, rate].iter().any(|&v| v > 2)
            || fields.next().is_some()
        {
            return None;
        }
        Some(Self {
            enabled,
            mask,
            size,
            opacity,
            position,
            rate,
        })
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let temp = path.with_extension("tmp");
        fs::write(
            &temp,
            format!(
                "v1 {} {} {} {} {} {}\n",
                self.enabled as u8, self.mask, self.size, self.opacity, self.position, self.rate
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
        let mut s = Settings::default();
        s.change(row);
        assert_eq!(s.mask, 511 ^ (1 << (row - 1)));
        s.change(row);
        assert_eq!(s, Settings::default());
    }
}
