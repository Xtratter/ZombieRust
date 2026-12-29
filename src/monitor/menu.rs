use super::{
    font::Font,
    settings::{OPACITIES, RATES, ROWS, Settings},
};
use crate::sun::{Shadows, Sun};
use crate::{input::Layout, scene::Mode, sim::Profile};
use glam::{Vec2, vec2, vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Setting(usize),
    View,
    Brake,
    Shadows,
    Azimuth,
    Elevation,
    Radius,
    Benchmark,
    Copy,
    Diagnostics,
    Close,
}

const KEYS: [Choice; 24] = [
    Choice::Setting(0),
    Choice::Setting(1),
    Choice::Setting(2),
    Choice::Setting(3),
    Choice::Setting(4),
    Choice::Setting(5),
    Choice::Setting(6),
    Choice::Setting(7),
    Choice::Setting(8),
    Choice::Setting(9),
    Choice::Setting(10),
    Choice::Setting(11),
    Choice::Setting(12),
    Choice::Setting(13),
    Choice::View,
    Choice::Brake,
    Choice::Shadows,
    Choice::Azimuth,
    Choice::Elevation,
    Choice::Radius,
    Choice::Benchmark,
    Choice::Copy,
    Choice::Diagnostics,
    Choice::Close,
];

fn bounds(layout: Layout, index: usize) -> (Vec2, Vec2) {
    let area = layout.safe_max - layout.safe_min;
    let width = (area.x * 0.42).min(layout.unit * 0.76);
    let height = area.y * 0.071;
    let left = layout.safe_min.x + area.x * 0.5 - width - layout.unit * 0.01;
    let min = vec2(
        left + (index / 12) as f32 * (width + layout.unit * 0.02),
        layout.safe_min.y + area.y * 0.04 + (index % 12) as f32 * area.y * 0.077,
    );
    (min, min + vec2(width, height))
}

pub fn hit(layout: Layout, p: Vec2) -> Option<Choice> {
    KEYS.into_iter().enumerate().find_map(|(i, key)| {
        let (min, max) = bounds(layout, i);
        (p.cmpge(min).all() && p.cmple(max).all()).then_some(key)
    })
}

pub fn render(
    font: &mut Font,
    layout: Layout,
    s: Settings,
    mode: Mode,
    profile: Profile,
    resting: bool,
    save_error: bool,
    sun: Sun,
) {
    let labels = [
        "МОНИТОР",
        "ВЕРСИЯ",
        "FPS",
        "ВРЕМЯ КАДРА",
        "CPU APP",
        "ТЕМП CPU",
        "GPU",
        "ТЕМП GPU",
        "ПАМЯТЬ",
        "ОГРАНИЧЕНИЕ",
        "ШРИФТ",
        "НЕПРОЗРАЧНОСТЬ",
        "ПОЛОЖЕНИЕ",
        "ОБНОВЛЕНИЕ",
    ];
    font.vertices.clear();
    for (i, key) in KEYS.into_iter().enumerate() {
        let (min, max) = bounds(layout, i);
        let on = match key {
            Choice::Setting(0) => s.enabled,
            Choice::Setting(n) if n <= 9 => s.mask & (1 << (n - 1)) != 0,
            _ => true,
        };
        let value = match key {
            Choice::Setting(10) => ["МАЛЫЙ", "СРЕДНИЙ", "КРУПНЫЙ"][s.size].to_owned(),
            Choice::Setting(11) => format!("{}%", (OPACITIES[s.opacity] * 100.).round() as u32),
            Choice::Setting(12) => ["ВВЕРХУ", "ЦЕНТР", "ВНИЗУ"][s.position].to_owned(),
            Choice::Setting(13) => format!("{} МС", RATES[s.rate]),
            Choice::Setting(_) => if on { "ВКЛ" } else { "ВЫКЛ" }.to_owned(),
            Choice::View => format!("ВИД  {mode:?}"),
            Choice::Shadows => format!(
                "ТЕНИ  {}",
                match s.shadows {
                    Shadows::Off => "ВЫКЛ",
                    Shadows::Eco => "PCSS",
                    Shadows::Quality => "КАРТА 007",
                    Shadows::Ray => "RT GPU",
                }
            ),
            Choice::Azimuth => format!("АЗИМУТ  {}°", sun.azimuth()),
            Choice::Elevation => format!("ВЫСОТА  {}°", sun.elevation()),
            Choice::Radius => format!("СОЛНЦЕ  {:.2}°", sun.angle()),
            Choice::Benchmark => "ТЕСТ ТЕНЕЙ".to_owned(),
            Choice::Copy => "КОПИРОВАТЬ ТЕСТ".to_owned(),
            Choice::Brake => format!(
                "ТОРМОЖЕНИЕ  {}",
                if profile == Profile::A { "А" } else { "Б" }
            ),
            Choice::Diagnostics => "ДИАГНОСТИКА".to_owned(),
            Choice::Close => if save_error {
                "ОШИБКА ЗАПИСИ / ЗАКРЫТЬ"
            } else {
                "ЗАКРЫТЬ"
            }
            .to_owned(),
        };
        let label = if i < ROWS {
            format!("{}  {}", labels[i], value)
        } else {
            value
        };
        let color = match key {
            Choice::Close => vec3(0.12, 0.43, 0.40),
            Choice::Diagnostics => vec3(0.16, 0.35, 0.55),
            Choice::Benchmark if mode == Mode::K2 => vec3(0.18, 0.20, 0.22),
            Choice::Brake if !resting => vec3(0.18, 0.20, 0.22),
            Choice::Setting(_) if !on => vec3(0.22, 0.25, 0.29),
            _ => vec3(0.09, 0.25, 0.31),
        };
        font.button(layout, min, max, &label, color);
    }
}

#[test]
fn menu_buttons_are_separate_and_reachable() {
    let layout = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
    let mut font = Font::default();
    render(
        &mut font,
        layout,
        Settings::default(),
        Mode::K3,
        Profile::B,
        true,
        false,
        Sun::default(),
    );
    for (i, key) in KEYS.into_iter().enumerate() {
        let (a, b) = bounds(layout, i);
        assert!(a.cmpge(layout.safe_min).all() && b.cmple(layout.safe_max).all());
        assert_eq!(hit(layout, (a + b) * 0.5), Some(key));
    }
    assert!(font.vertices.len() < 2400);
}

#[cfg(test)]
pub fn center(layout: Layout, key: Choice) -> Vec2 {
    let i = KEYS.iter().position(|v| *v == key).unwrap();
    let (a, b) = bounds(layout, i);
    (a + b) * 0.5
}
