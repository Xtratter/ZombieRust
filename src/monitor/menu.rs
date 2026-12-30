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
    Options,
    Back,
    Target,
    Priority,
    Load,
    Thermal,
    Sensitivity,
    Min,
    Max,
    Pcss,
    Temporal,
    Reset,
    Endurance,
    Materials,
    Normals,
    MaterialTest,
    Verify,
    Quick,
    Sequence,
    Inspect,
    Steel,
    Long60,
    Copy60,
    Workshop,
    Labels,
    Poco,
    Effect(u8),
    Atmosphere,
    Clouds,
    Wind,
    Haze,
    Ambient,
    ResetSky,
}

const KEYS: [Choice; 36] = [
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
    Choice::Workshop,
    Choice::Labels,
    Choice::Inspect,
    Choice::Steel,
    Choice::View,
    Choice::Brake,
    Choice::Shadows,
    Choice::Azimuth,
    Choice::Elevation,
    Choice::Radius,
    Choice::Materials,
    Choice::Normals,
    Choice::MaterialTest,
    Choice::Verify,
    Choice::Quick,
    Choice::Sequence,
    Choice::Poco,
    Choice::Options,
    Choice::Benchmark,
    Choice::Copy,
    Choice::Diagnostics,
    Choice::Close,
];

const TUNING: [Choice; 26] = [
    Choice::Target,
    Choice::Priority,
    Choice::Load,
    Choice::Thermal,
    Choice::Sensitivity,
    Choice::Min,
    Choice::Max,
    Choice::Pcss,
    Choice::Temporal,
    Choice::Atmosphere,
    Choice::Clouds,
    Choice::Wind,
    Choice::Haze,
    Choice::Ambient,
    Choice::ResetSky,
    Choice::Effect(1),
    Choice::Effect(2),
    Choice::Effect(4),
    Choice::Effect(8),
    Choice::Reset,
    Choice::Endurance,
    Choice::Long60,
    Choice::Copy60,
    Choice::Benchmark,
    Choice::Copy,
    Choice::Back,
];

fn bounds(layout: Layout, index: usize, tuning: bool) -> (Vec2, Vec2) {
    let area = layout.safe_max - layout.safe_min;
    let width = (area.x * 0.42).min(layout.unit * 0.76);
    let rows = if tuning {
        TUNING.len() / 2
    } else {
        KEYS.len() / 2
    };
    let gap = 0.92 / rows as f32;
    let height = area.y * gap * 0.92;
    let left = layout.safe_min.x + area.x * 0.5 - width - layout.unit * 0.01;
    let min = vec2(
        left + (index / rows) as f32 * (width + layout.unit * 0.02),
        layout.safe_min.y + area.y * 0.04 + (index % rows) as f32 * area.y * gap,
    );
    (min, min + vec2(width, height))
}

pub fn hit(layout: Layout, p: Vec2, tuning: bool) -> Option<Choice> {
    let keys = if tuning { &TUNING[..] } else { &KEYS[..] };
    keys.iter().copied().enumerate().find_map(|(i, key)| {
        let (min, max) = bounds(layout, i, tuning);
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
    tuning: bool,
) {
    let options = s.options;
    let state = |enabled| if enabled { "ВКЛ" } else { "ВЫКЛ" };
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
    let keys = if tuning { &TUNING[..] } else { &KEYS[..] };
    for (i, key) in keys.iter().copied().enumerate() {
        let (min, max) = bounds(layout, i, tuning);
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
                    Shadows::Ray => "RT 008",
                    _ => "RT 009",
                }
            ),
            Choice::Azimuth => format!("АЗИМУТ  {}°", sun.azimuth()),
            Choice::Elevation => format!("ВЫСОТА  {}°", sun.elevation()),
            Choice::Radius => format!("СОЛНЦЕ  {:.2}°", sun.angle()),
            Choice::Benchmark => "ТЕСТ ТЕНЕЙ".to_owned(),
            Choice::Materials => {
                format!("МАТЕРИАЛЫ  {}", if s.pbr { "PBR" } else { "КЛАССИКА 009" })
            }
            Choice::Normals => format!("НОРМАЛИ  {}", state(s.normals)),
            Choice::Long60 => "POCO F3 60 / 10 МИН".to_owned(),
            Choice::Copy60 => "КОПИРОВАТЬ 60 FPS".to_owned(),
            Choice::Quick => "БЫСТРЫЙ ТЕСТ 32 С".to_owned(),
            Choice::Sequence => "60 FPS И 10 МИН".to_owned(),
            Choice::Inspect => "ОСМОТР СТЕНДА".to_owned(),
            Choice::Steel => "ТРИ ОБРАЗЦА СТАЛИ".to_owned(),
            Choice::Verify => "ПРОВЕРКА 60 FPS".to_owned(),
            Choice::Poco => "POCO F3 60".to_owned(),
            Choice::Workshop => "К МАТЕРИАЛАМ / НАЗАД".to_owned(),
            Choice::Labels => format!("ОБРАЗЦЫ  {}", state(s.labels)),
            Choice::MaterialTest => "ТЕСТ МАТЕРИАЛОВ".to_owned(),
            Choice::Copy => "КОПИРОВАТЬ ТЕСТ".to_owned(),
            Choice::Options => "КАЧЕСТВО И FPS".to_owned(),
            Choice::Back => "НАЗАД".to_owned(),
            Choice::Target => {
                if options.hz() == 0 {
                    "ЦЕЛЬ  БЕЗ ЛИМИТА".to_owned()
                } else {
                    format!("ЦЕЛЬ  {} FPS", options.hz())
                }
            }
            Choice::Priority => format!(
                "ПРИОРИТЕТ  {}",
                crate::adaptive::PRIORITIES[options.priority]
            ),
            Choice::Load => format!("ВРЕМЯ КАДРА  {}", state(options.load)),
            Choice::Thermal => format!("НАГРЕВ  {}", state(options.thermal)),
            Choice::Sensitivity => format!(
                "ЧУВСТВ.  {}",
                crate::adaptive::SENSITIVITY[options.sensitivity]
            ),
            Choice::Min => format!("МИНИМУМ RT  {}", options.min + 1),
            Choice::Max => format!("МАКСИМУМ RT  {}", options.max + 1),
            Choice::Pcss => format!("ПЕРЕХОД PCSS  {}", state(options.allow_pcss)),
            Choice::Temporal => format!("ИСТОРИЯ  {}", state(options.temporal)),
            Choice::Effect(bit) => {
                let name = match bit {
                    1 => "ИЗНОС",
                    2 => "ШЕРОХОВАТОСТЬ",
                    4 => "ЗАТЕНЕНИЕ AO",
                    _ => "ОТРАЖЕНИЯ IBL",
                };
                format!("{name}  {}", state(s.effects & bit != 0))
            }
            Choice::Atmosphere => if s.atmosphere.enabled {
                "АТМОСФЕРА"
            } else {
                "ОСВЕЩЕНИЕ RC4"
            }
            .to_owned(),
            Choice::Clouds => format!("ОБЛАКА  {}%", s.atmosphere.coverage * 25),
            Choice::Wind => format!("ДВИЖЕНИЕ ОБЛАКОВ  {}", state(s.atmosphere.moving)),
            Choice::Haze => format!("ДЫМКА  {}%", s.atmosphere.haze * 25),
            Choice::Ambient => format!("РАССЕЯННЫЙ СВЕТ  {}%", 50 + s.atmosphere.ambient * 25),
            Choice::ResetSky => "СБРОС АТМОСФЕРЫ".to_owned(),
            Choice::Reset => "СБРОС НАСТРОЕК".to_owned(),
            Choice::Endurance => "ТЕСТ 10 МИН".to_owned(),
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
        let label = if !tuning && i < ROWS {
            format!("{}  {}", labels[i], value)
        } else {
            value
        };
        let color = match key {
            Choice::Close | Choice::Back | Choice::Options => vec3(0.12, 0.43, 0.40),
            Choice::Diagnostics => vec3(0.16, 0.35, 0.55),
            Choice::Benchmark
            | Choice::MaterialTest
            | Choice::Materials
            | Choice::Normals
            | Choice::Workshop
            | Choice::Verify
            | Choice::Long60
            | Choice::Quick
            | Choice::Sequence
            | Choice::Inspect
            | Choice::Steel
                if mode == Mode::K2 =>
            {
                vec3(0.18, 0.20, 0.22)
            }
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
        false,
    );
    for (i, key) in KEYS.into_iter().enumerate() {
        let (a, b) = bounds(layout, i, false);
        assert!(a.cmpge(layout.safe_min).all() && b.cmple(layout.safe_max).all());
        assert_eq!(hit(layout, (a + b) * 0.5, false), Some(key));
    }
    assert!(font.vertices.len() < 3500);
}

#[cfg(test)]
pub fn center(layout: Layout, key: Choice) -> Vec2 {
    let tuning = !KEYS.contains(&key);
    let keys = if tuning { &TUNING[..] } else { &KEYS[..] };
    let i = keys.iter().position(|v| *v == key).unwrap();
    let (a, b) = bounds(layout, i, tuning);
    (a + b) * 0.5
}
