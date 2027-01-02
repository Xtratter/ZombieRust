use super::{
    font::{Font, INK, MUTED},
    settings::{RenderMethod, Settings},
};
use crate::{
    input::{Layout, Touch},
    scene::Mode,
    sim::Profile,
    sun::Sun,
};
use glam::{Vec2, vec2};
use std::time::{Duration, Instant};

mod help;
mod variant;

const TEAL: glam::Vec3 = glam::vec3(1., 0.70, 0.24);
const BG: glam::Vec3 = glam::vec3(0.055, 0.064, 0.076);
const PANEL: glam::Vec3 = glam::vec3(0.118, 0.145, 0.171);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Setting(usize),
    View,
    Camera(crate::camera::Item),
    Brake,
    Shadows,
    Azimuth,
    Elevation,
    Radius,
    Benchmark,
    Diagnostics,
    Close,
    #[cfg(test)]
    Options,
    #[cfg(test)]
    Back,
    Target,
    RenderChoice,
    QualityPreset,
    Compare,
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
    GiReplay,
    WallReplay,
    GaitReplay,
    Workshop,
    Cursor,
    CursorSize,
    CursorLabels,
    Inertia,
    Smoke,
    Dust,
    SmokePower,
    DustPower,
    ParticleQuality,
    Poco,
    Effect(u8),
    Atmosphere,
    Clouds,
    Wind,
    Haze,
    Ambient,
    ResetSky,
    Local,
    Intensity,
    ResetLocal,
    Bounce,
    Gait,
    FootPlacement,
    BodyMotion,
    BodyPower,
    BouncePower,
    Contact,
    ContactPower,
    ResetLight,
    RayEnable,
    RasterShadowSwitch,
    RayShadow,
    RayAo,
    RayReflection,
    RayGi,
    RayQuality,
    RayPreview,
    PtOn,
    PtExit,
    PtDenoise,
    PtAccumulate,
    PtFreeze,
    PtPaused,
    PtStats,
    PtPreviewOn,
    PtPreviewResolution,
    PtPreviewSamples,
    PtPreviewAuto,
    PtPreviewDelay,
    PtReset,
    PtPixels,
    PtResolution,
    PtSamples,
    PtBounces,
    PtLimit,
    Scale,
    RowSize,
    Blur,
    Grain,
    Animations,
    EditHud,
    MaterialPrevious,
    MaterialNext,
    MaterialReturn,
    Last,
    Short,
    Long,
    Journal,
    CopyReport,
    ResetUi,
    TestReport(&'static str),
}
use Choice::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Sections,
    Game,
    Graphics,
    Interface,
    Tools,
    Appearance,
    HudEditor,
    Tests,
    Diagnostics,
    Quality,
    Advanced,
    Ray,
    RayShadows,
    RayReflections,
    RayContact,
    RayLight,
    RayAdvanced,
    RenderMethod,
    PtAdvanced,
    PtPreview,
    LightingAdvanced,
    Particles,
    Hud,
    TestGroup(bool),
    Shadows,
    Materials,
    Sky,
    Lighting,
    Movement,
    Camera,
    Aim,
    Metrics,
    Pick(Choice),
    Confirm(Choice),
    Test(Choice),
    Report,
    Log,
}
use Page::{
    Aim, Confirm, Game, Graphics, Interface, Lighting, Log, Metrics, Movement, Pick, Quality,
    Report, Sections, Sky, Test, Tests,
};
const LEGACY_ROOTS: [Page; 6] = [
    Game,
    Graphics,
    Page::Ray,
    Interface,
    Tests,
    Page::Diagnostics,
];
pub(crate) const TESTS: [Choice; 10] = [
    Benchmark,
    MaterialTest,
    Verify,
    Quick,
    Sequence,
    Endurance,
    Long60,
    GiReplay,
    WallReplay,
    GaitReplay,
];

impl Page {
    fn title(self) -> &'static str {
        match self {
            Sections => "Меню",
            Game => "Игра",
            Graphics => "Графика",
            Interface => "Интерфейс",
            Page::Tools => "Инструменты",
            Page::Appearance => "Оформление",
            Page::HudEditor => "Редактор HUD",
            Tests => "Тесты",
            Page::Diagnostics => "Диагностика",
            Quality => "Качество и FPS",
            Page::Advanced => "Дополнительно",
            Page::Ray => "Ray Tracing",
            Page::RayShadows => "Тени",
            Page::RayReflections => "Отражения",
            Page::RayContact => "Контактное затенение",
            Page::RayLight => "Непрямой свет",
            Page::RayAdvanced => "Дополнительно",
            Page::RenderMethod => "Path Tracing",
            Page::PtPreview => "Предпросмотр PT",
            Page::PtAdvanced | Page::LightingAdvanced => "Дополнительно",
            Page::Hud => "Монитор",
            Page::Particles => "Дым и пыль",
            Page::TestGroup(false) => "Короткие проверки",
            Page::TestGroup(true) => "Длительные прогоны",
            Page::Shadows => "Тени",
            Page::Materials => "Материалы и отражения",
            Sky => "Атмосфера",
            Lighting => "Освещение",
            Movement => "Движение",
            Page::Camera => "Камера",
            Aim => "Указатель",
            Metrics => "Показатели",
            Pick(c) | Confirm(c) | Test(c) => c.name(),
            Report => "Отчёт",
            Log => "Подробный лог",
        }
    }
}

impl Choice {
    pub fn stable_id(self) -> Option<&'static str> {
        help::id(self)
    }

    fn name(self) -> &'static str {
        match self {
            Setting(n) => [
                "Монитор",
                "Версия",
                "FPS",
                "Время кадра",
                "CPU APP",
                "Температура CPU",
                "GPU",
                "Температура GPU",
                "Память",
                "Ограничение",
                "Шрифт монитора",
                "Непрозрачность",
                "Положение",
                "Обновление",
            ][n],
            View => "Полигон",
            Camera(item) => item.help().1,
            Brake => "Торможение",
            Workshop => "Мастерская",
            Inspect => "Осмотр стенда",
            Steel => "Три вида стали",
            Cursor => "Точка в центре",
            CursorSize => "Диаметр точки",
            CursorLabels => "Подписи",
            Inertia => "Инерция прокрутки",
            Smoke => "Источник дыма",
            Dust => "Пыль от шагов",
            SmokePower => "Сила источника дыма",
            DustPower => "Сила источника пыли",
            ParticleQuality => "Качество частиц",
            Compare => "Сравнить",
            RenderChoice => "Метод рендера",
            RasterShadowSwitch => "Shadows",
            QualityPreset => "Качество",
            Target => "Цель",
            Priority => "Приоритет",
            Load => "Адаптация по кадру",
            Thermal => "Нагрев",
            Sensitivity => "Чувствительность",
            Min => "Минимум RT",
            Max => "Максимум RT",
            Pcss => "Переход PCSS",
            Temporal => "История",
            Shadows => "Режим",
            Azimuth => "Азимут",
            Elevation => "Высота",
            Radius => "Радиус солнца",
            Materials => "Модель",
            Normals => "Нормали",
            Effect(1) => "Износ",
            Effect(2) => "Шероховатость",
            Effect(4) => "Затенение AO",
            Effect(_) => "Отражения IBL",
            Atmosphere => "Освещение",
            Clouds => "Облака",
            Wind => "Движение облаков",
            Haze => "Дымка",
            Ambient => "Рассеянный свет",
            ResetSky => "Сброс атмосферы",
            Local => "Локальные отражения",
            Intensity => "Интенсивность",
            ResetLocal => "Сброс отражений",
            Bounce => "Отражённый свет",
            Gait => "Походка",
            FootPlacement => "Подстройка стоп",
            BodyMotion => "Корпус и руки",
            BodyPower => "Амплитуда корпуса и рук",
            BouncePower => "Сила света",
            Contact => "Контактное затенение",
            ContactPower => "Сила контакта",
            ResetLight => "Сброс освещения",
            RayEnable => "Лучевые эффекты",
            RayShadow => "Режим лучевых теней",
            RayAo => "Лучевой контакт",
            RayGi => "Лучевая подсветка",
            RayReflection => "Лучевые отражения",
            RayQuality => "Качество RT",
            RayPreview => "Предпросмотр RT",
            PtOn => "Path Tracing · экспериментальный",
            PtExit => "Гибридный RT",
            PtDenoise => "Шумоподавление (Denoise)",
            PtAccumulate => "Накопление выборок",
            PtFreeze => "Заморозить симуляцию",
            PtPaused => "Приостановить расчёт",
            PtStats => "Телеметрия PT",
            PtPreviewOn => "Предпросмотр при движении",
            PtPreviewResolution => "Сетка предпросмотра",
            PtPreviewSamples => "Выборки предпросмотра",
            PtPreviewAuto => "Возврат к основной сетке",
            PtPreviewDelay => "Задержка после остановки",
            PtReset => "Сбросить выборки",
            PtPixels => "Пиксель в пиксель (1:1)",
            PtResolution => "Основная сетка PT",
            PtSamples => "Выборки за кадр",
            PtBounces => "Отражения пути",
            PtLimit => "Лимит накопления",
            RowSize => "Высота строк",
            Blur => "Blur",
            Grain => "Зерно",
            Animations => "Анимации",
            EditHud => "Редактировать",
            MaterialPrevious => "Предыдущий образец",
            MaterialNext => "Следующий образец",
            MaterialReturn => "Вернуться",
            Scale => "Масштаб текста",
            Reset => "Сброс настроек",
            ResetUi => "Сброс интерфейса",
            Poco => "POCO F3 60",
            Benchmark => "Тени",
            MaterialTest => "Материалы",
            Verify => "Проверка 60 FPS",
            Quick => "Быстрый тест",
            Sequence => "60 FPS и 10 мин",
            Endurance => "Адаптация",
            Long60 => "POCO F3 60 · 10 мин",
            GiReplay => "GI у кубов",
            WallReplay => "Стены со старта",
            GaitReplay => "Походка",
            Last => "Последний тест",
            Short => "Отчёт 60 FPS",
            Long => "Длительный отчёт",
            TestReport(_) => "Последний результат",
            Journal => "Журнал",
            Diagnostics => "Vulkan",
            CopyReport => "Копировать полностью",
            #[cfg(test)]
            Options => "Качество и FPS",
            #[cfg(test)]
            Back => "Назад",
            Close => "Продолжить",
        }
    }
    pub fn result_file(self) -> &'static str {
        match self {
            Benchmark => "test-shadows.txt",
            MaterialTest => "test-materials.txt",
            Verify => "test-60.txt",
            Quick => "test-quick.txt",
            Sequence => "test-sequence.txt",
            Endurance => "test-adaptive.txt",
            Long60 => "test-long.txt",
            GiReplay => "test-gi-cubes.txt",
            WallReplay => "test-walls-start.txt",
            GaitReplay => "test-gait.txt",
            _ => unreachable!(),
        }
    }
    fn duration(self) -> &'static str {
        match self {
            Benchmark => "3 мин 30 с",
            MaterialTest => "2 мин 20 с",
            Verify => "2 мин 12 с",
            Quick => "32 с",
            Sequence => "12 мин 13 с",
            Endurance | Long60 => "10 мин",
            WallReplay | GaitReplay | GiReplay => "8 с",
            _ => "",
        }
    }
    fn k3(self) -> bool {
        matches!(
            self,
            Workshop
                | Inspect
                | Steel
                | Cursor
                | CursorSize
                | CursorLabels
                | Smoke
                | Dust
                | SmokePower
                | DustPower
                | ParticleQuality
                | RayEnable
                | RayShadow
                | RayAo
                | RayGi
                | RayReflection
                | RayPreview
                | PtOn
                | PtExit
                | PtDenoise
                | PtAccumulate
                | PtFreeze
                | PtReset
                | PtPixels
                | PtResolution
                | PtSamples
                | PtBounces
                | PtLimit
                | RayQuality
                | Materials
                | Normals
                | Effect(_)
                | Atmosphere
                | Clouds
                | Wind
                | Haze
                | Ambient
                | ResetSky
                | Local
                | Intensity
                | ResetLocal
                | Bounce
                | Gait
                | FootPlacement
                | BodyMotion
                | BodyPower
                | BouncePower
                | Contact
                | ContactPower
                | ResetLight
        ) || TESTS.contains(&self)
    }
}

#[derive(Clone, Copy)]
pub(super) struct State {
    pub settings: Settings,
    pub sun: Sun,
    pub mode: Mode,
    pub profile: Profile,
    pub resting: bool,
    pub error: bool,
    pub pt_surface: Option<[u32; 2]>,
}
impl State {
    pub(super) fn options(self, c: Choice) -> Vec<String> {
        if let Camera(item) = c {
            return item.options().iter().map(|&name| name.into()).collect();
        }
        if c == RenderChoice {
            return RenderMethod::ALL
                .map(|method| method.label().into())
                .to_vec();
        }
        if c == QualityPreset {
            return ["Низкое", "Среднее", "Высокое"].map(String::from).to_vec();
        }
        let options = self.settings.options;
        if c == PtPreviewDelay {
            return crate::pipeline::pt::SETTLE_MS
                .iter()
                .map(|ms| format!("{ms} мс"))
                .collect();
        }
        if matches!(c, PtResolution | PtPreviewResolution) {
            use crate::pipeline::pt::{Options, SCALES};
            return SCALES
                .iter()
                .enumerate()
                .map(|(i, (label, _, _))| {
                    self.pt_surface.map_or_else(
                        || label.to_string(),
                        |[width, height]| {
                            let resolution = (Options {
                                resolution: i as u8,
                                ..Default::default()
                            })
                            .extent(ash::vk::Extent2D { width, height });
                            format!("{label} · {}×{}", resolution.width, resolution.height)
                        },
                    )
                })
                .collect();
        }
        if c == Priority || c == Sensitivity {
            let labels = if c == Priority {
                crate::adaptive::PRIORITIES
            } else {
                crate::adaptive::SENSITIVITY
            };
            return labels.iter().map(|v| v.to_lowercase()).collect();
        }
        let names: &[&str] = match c {
            Shadows => &["Выкл.", "PCSS", "Карта 007"],
            RayShadow => &["Обычные тени", "RT 008", "RT 009 · авто"],

            Target => &["Без лимита", "30 FPS", "60 FPS", "90 FPS", "120 FPS"],
            Scale => &["100%", "115%", "130%"],
            ParticleQuality => &["Экономия", "Баланс", "Детали"],
            CursorSize => &["3 dp", "4 dp", "6 dp"],
            RayQuality => &["Экономичный 1/5", "Баланс 1/4", "Детальный 1/3"],
            CursorLabels => &["Выкл.", "Только образцы", "Все поверхности"],
            PtSamples => &["1 spp", "2 spp"],
            PtPreviewSamples => &["1 spp", "2 spp", "4 spp"],
            BodyPower => &["25%", "50%", "75%", "100%"],
            PtBounces => &["1", "2", "3"],
            PtLimit => &["8 spp", "32 spp", "64 spp"],
            Setting(10) => &["12 sp", "13 sp", "14 sp"],
            Setting(11) => &["55%", "78%", "100%"],
            Setting(12) => &["Вверху", "Центр", "Внизу"],
            Setting(13) => &["250 мс", "500 мс", "1000 мс"],
            Azimuth => {
                return (0..4)
                    .map(|quarter| {
                        format!(
                            "{}°",
                            Sun {
                                quarter,
                                ..self.sun
                            }
                            .azimuth()
                        )
                    })
                    .collect();
            }
            Radius => {
                return (0..3)
                    .map(|radius| format!("{:.2}°", Sun { radius, ..self.sun }.angle()))
                    .collect();
            }
            Min => return (1..=options.max + 1).map(|v| v.to_string()).collect(),
            Max => return (options.min + 1..=4).map(|v| v.to_string()).collect(),
            _ => &[],
        };
        names.iter().map(|s| s.to_string()).collect()
    }
    pub(super) fn selected(self, c: Choice) -> usize {
        let s = self.settings;
        match c {
            Camera(item) => item.value(s.camera),
            RenderChoice => self.settings.method() as usize,
            QualityPreset => {
                if self.settings.method() == RenderMethod::Hybrid {
                    usize::from(self.settings.ray_quality as u8)
                } else {
                    match self.settings.raster_shadows {
                        crate::sun::Shadows::Off | crate::sun::Shadows::Eco => 0,
                        _ => 1 + usize::from(self.settings.normals),
                    }
                }
            }
            Target => s.options.target,
            Priority => s.options.priority,
            Sensitivity => s.options.sensitivity,
            Shadows => s.raster_shadows as usize,
            RayShadow => match s.shadows {
                crate::sun::Shadows::Ray => 1,
                crate::sun::Shadows::Adaptive => 2,
                _ => 0,
            },
            Azimuth => self.sun.quarter as usize,
            Radius => self.sun.radius as usize,
            Min => s.options.min as usize,
            Max => (s.options.max - s.options.min) as usize,
            Setting(10) => s.size,
            Setting(11) => s.opacity,
            Setting(12) => s.position,
            Setting(13) => s.rate,
            Scale => s.scale,
            CursorSize => s.cursor_size,
            ParticleQuality => s.particles.quality,
            RayQuality => s.ray_quality,
            PtPreviewResolution => usize::from(s.pt.preview.resolution),
            PtPreviewSamples => usize::from(s.pt.preview.samples),
            PtPreviewDelay => usize::from(s.pt.preview.settle),
            PtResolution => s.pt.resolution.into(),
            PtSamples => s.pt.samples.into(),
            BodyPower => usize::from(s.movement.body_power.saturating_sub(1)),
            PtBounces => s.pt.bounces.into(),
            PtLimit => s.pt.limit.into(),
            CursorLabels => s.cursor_labels,
            _ => 0,
        }
    }
    fn ray_unavailable(self, c: Choice) -> Option<&'static str> {
        let s = self.settings;
        match c {
            RayReflection if !s.pbr || s.effects & 8 == 0 => Some("Нужны PBR и IBL"),
            RayAo | RayGi | RayPreview if !s.pbr => Some("Нужен PBR"),
            RayGi if !s.atmosphere.enabled => Some("Нужна атмосфера"),
            PtOn if !s.ray_enabled => Some("Включите RT"),
            PtFreeze | PtReset if !s.pt.enabled => Some("Нужен Path Tracing"),
            _ => None,
        }
    }
    fn value(self, c: Choice) -> String {
        let s = self.settings;
        let flag = |v: bool| if v { "Вкл." } else { "Выкл." };
        match c {
            Setting(0) => flag(s.enabled).into(),
            Setting(n @ 1..=9) => flag(s.mask & (1 << (n - 1)) != 0).into(),
            Camera(item) => item
                .options()
                .get(item.value(s.camera))
                .copied()
                .unwrap_or("")
                .into(),
            View => format!("{:?}", self.mode),
            RowSize => format!("{}%", 100 + 15 * s.ui.rows),
            Blur => format!("{}%", 25 * s.ui.blur),
            Grain => format!("{}%", 25 * s.ui.grain),
            Animations => flag(s.ui.animations).into(),
            Brake => if self.profile == Profile::A {
                "А"
            } else {
                "Б"
            }
            .into(),
            Cursor => flag(s.cursor).into(),
            Inertia => flag(s.inertia).into(),
            Smoke => flag(s.particles.smoke).into(),
            Dust => flag(s.particles.dust).into(),
            SmokePower => format!("{}%", s.particles.smoke_power * 25),
            DustPower => format!("{}%", s.particles.dust_power * 25),
            RayEnable => flag(s.ray_enabled).into(),
            RasterShadowSwitch => flag(s.raster_shadows != crate::sun::Shadows::Off).into(),
            PtOn => flag(s.pt.enabled).into(),
            PtExit => flag(!s.pt.enabled).into(),
            PtDenoise => flag(s.pt.denoise).into(),
            PtAccumulate => flag(s.pt.accumulate).into(),
            PtFreeze => flag(s.pt.frozen).into(),
            PtPaused => flag(s.pt.paused).into(),
            PtStats => flag(s.pt_stats).into(),
            PtPreviewOn => flag(s.pt.preview.enabled).into(),
            PtPreviewAuto => flag(s.pt.preview.auto).into(),
            PtPixels => flag(s.pt.pixels).into(),
            RayAo | RayReflection | RayGi => {
                let i = match c {
                    RayAo => 0,
                    RayReflection => 1,
                    _ => 2,
                };
                if s.ray_methods[i] && [s.contact.enabled, s.local, s.bounce.enabled][i] {
                    if s.ray_enabled {
                        "RT"
                    } else {
                        "RT сохранён"
                    }
                } else if c == RayReflection {
                    "К3.012"
                } else {
                    "К3.013"
                }
                .into()
            }
            Load => flag(s.options.load).into(),
            Thermal => flag(s.options.thermal).into(),
            Temporal => flag(s.options.temporal).into(),
            Pcss => flag(s.options.allow_pcss).into(),
            Elevation => format!("{}°", self.sun.elevation()),
            Materials => if s.pbr { "PBR" } else { "Классика 009" }.into(),
            Normals => flag(s.normals).into(),
            Effect(bit) => flag(s.effects & bit != 0).into(),
            Local => flag(s.local).into(),
            Bounce => flag(s.bounce.enabled).into(),
            Gait => flag(s.movement.gait).into(),
            FootPlacement => flag(s.movement.feet).into(),
            BodyMotion => flag(s.movement.body).into(),
            Contact => flag(s.contact.enabled).into(),
            BouncePower => format!("{}%", s.bounce.power * 25),
            ContactPower => format!("{}%", s.contact.power * 25),
            Intensity => format!("{}%", s.intensity * 25),
            Atmosphere => if s.atmosphere.enabled {
                "Атмосфера"
            } else {
                "RC4"
            }
            .into(),
            Wind => flag(s.atmosphere.moving).into(),
            Clouds => format!("{}%", s.atmosphere.coverage * 25),
            Haze => format!("{}%", s.atmosphere.haze * 25),
            Ambient => format!("{}%", 50 + s.atmosphere.ambient * 25),
            _ => self
                .options(c)
                .get(self.selected(c))
                .cloned()
                .unwrap_or_default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Open(Page),
    Apply(Choice),
    Select(Choice, usize),
    Step(Choice, i8),
    Back,
    Close,
    Copy,
    Dismiss,
    Ignore,
    Slide(Choice, usize),
}
use Action::{Apply, Ignore, Open, Select, Step};
#[derive(Clone, Copy, Debug)]
struct Hit {
    a: Vec2,
    b: Vec2,
    action: Action,
}
struct Row {
    name: String,
    value: String,
    action: Action,
    enabled: bool,
    selected: bool,
    wide: bool,
}
impl Row {
    fn new(name: &str, value: String, action: Action) -> Self {
        Self {
            name: name.into(),
            value,
            action,
            enabled: true,
            selected: false,
            wide: false,
        }
    }
}
#[derive(Clone, Copy)]
struct Press {
    id: i32,
    start: Vec2,
    last: Vec2,
    started: Instant,
    moved: Instant,
    action: Action,
    help: Option<HelpTarget>,
    drag: bool,
    blocked: bool,
    stop_only: bool,
    velocity: f32,
}

#[derive(Clone, Copy)]
struct HelpTarget {
    action: Action,
    enabled: bool,
}

const HOLD: Duration = Duration::from_millis(450);
const FLING_STALE: Duration = Duration::from_millis(75);
const FRICTION: f32 = 8.;

struct Switch {
    action: Action,
    value: bool,
    position: f32,
    start: Instant,
}

#[derive(Default)]
pub(super) struct Navigation {
    pub ray_preview: bool,
    pub warning: Option<Choice>,
    pub shadow_warning: Option<crate::sun::Shadows>,
    pub raster_restore: Option<crate::sun::Shadows>,
    pub pt_warning: Option<u8>,
    pub render_notice: String,
    pub path_details: String,
    pub thermal_status: Option<&'static str>,
    pub active_method: Option<RenderMethod>,
    stack: Vec<Page>,
    offsets: Vec<(Page, f32)>,
    help_hits: Vec<(Hit, bool)>,
    hits: Vec<Hit>,
    press: Option<Press>,
    help: Option<HelpTarget>,
    help_offset: f32,
    hint: bool,
    help_seen: bool,
    max: f32,
    momentum: Option<(Instant, f32)>,
    region: (Vec2, Vec2),
    dialog: (Vec2, Vec2),
    row: f32,
    small: bool,
    tile_columns: usize,
    pub(super) material_wall: bool,
    transition: Option<Instant>,
    animation: f32,
    animate_switches: bool,
    switches: Vec<Switch>,
    #[cfg(test)]
    legacy: bool,
    pub report: String,
    summaries: [String; TESTS.len()],
    pub copied: bool,
    pub device: String,
}
impl Navigation {
    pub fn in_graphics(&self) -> bool {
        self.stack.contains(&Graphics)
    }

    pub fn page(&self) -> Page {
        self.stack.last().copied().unwrap_or(Game)
    }
    pub fn open(&mut self, l: Layout) {
        self.stack.clear();
        self.hits.clear();
        self.cancel();
        self.help = None;
        self.warning = None;
        self.shadow_warning = None;
        self.pt_warning = None;
        self.hint = !self.help_seen;
        self.small = self.compact(l);
        self.stack.push(if self.small { Sections } else { Game });
        self.transition = Some(Instant::now());
    }
    fn is_small(l: Layout) -> bool {
        let safe = (l.safe_max - l.safe_min) / l.dp;
        safe.y < 400. || safe.x < 575.
    }
    fn compact(&self, l: Layout) -> bool {
        if self.legacy() {
            return Self::is_small(l);
        }
        let safe = (l.safe_max - l.safe_min) / l.dp;
        safe.x < 465. || safe.y < 292.
    }

    fn sync_layout(&mut self, l: Layout) {
        let small = self.compact(l);
        if small == self.small {
            return;
        }
        self.small = small;
        self.cancel();
        if small {
            self.stack.insert(0, Sections);
        } else if self.stack.first() == Some(&Sections) {
            self.stack.remove(0);
            if self.stack.is_empty() {
                self.stack.push(Game);
            }
        }
    }
    pub fn go(&mut self, page: Page) {
        if self.roots().contains(&page) && !self.small {
            self.stack.clear();
        }
        if !matches!(page, Confirm(_)) {
            self.warning = None;
            self.shadow_warning = None;
            self.pt_warning = None;
        }
        if self.stack.is_empty() || self.page() != page {
            self.stack.push(page);
            self.transition = Some(Instant::now());
        }
        self.cancel();
    }
    pub fn cancel(&mut self) {
        self.press = None;
        self.momentum = None;
    }
    pub fn back(&mut self) -> bool {
        self.cancel();
        if self.help.take().is_some() {
            return true;
        }
        if self.stack.len() > 1 {
            self.warning = None;
            self.shadow_warning = None;
            self.pt_warning = None;
            self.stack.pop();
            self.transition = Some(Instant::now());
            true
        } else {
            false
        }
    }
    fn offset(&self) -> f32 {
        if self.help.is_some() {
            return self.help_offset;
        }
        self.offsets
            .iter()
            .find(|(p, _)| *p == self.page())
            .map_or(0., |(_, n)| *n)
    }
    fn scroll(&mut self, n: f32) {
        let n = n.clamp(0., self.max);
        if self.help.is_some() {
            self.help_offset = n;
            return;
        }
        let page = self.page();
        if let Some((_, old)) = self.offsets.iter_mut().find(|(p, _)| *p == page) {
            *old = n;
        } else {
            self.offsets.push((page, n));
        }
    }
    fn contains(a: Vec2, b: Vec2, p: Vec2) -> bool {
        p.cmpge(a).all() && p.cmplt(b).all()
    }
    fn hit(&self, p: Vec2) -> Action {
        self.hits
            .iter()
            .find(|h| Self::contains(h.a, h.b, p))
            .map_or(Ignore, |h| h.action)
    }
    fn help_at(&self, p: Vec2) -> Option<HelpTarget> {
        self.help_hits.iter().rev().find_map(|(h, enabled)| {
            Self::contains(h.a, h.b, p).then_some(HelpTarget {
                action: h.action,
                enabled: *enabled,
            })
        })
    }
    pub fn advance(&mut self, now: Instant) -> bool {
        let moving = self
            .transition
            .filter(|_| !self.legacy())
            .map(|t| (now.saturating_duration_since(t).as_secs_f32() / 0.18).min(1.));
        if let Some(alpha) = moving {
            self.animation = 1. - (1. - alpha).powi(3);
            if alpha == 1. {
                self.transition = None;
            }
        }
        let scrolling = self.advance_gestures(now);
        let toggling = self.animate_switches
            && self.switches.iter().any(|switch| {
                now.saturating_duration_since(switch.start) < Duration::from_millis(140)
            });
        scrolling || moving.is_some() || toggling
    }

    fn advance_gestures(&mut self, now: Instant) -> bool {
        if let Some(press) = self.press
            && !press.blocked
            && !press.drag
            && now.saturating_duration_since(press.started) >= HOLD
            && let Some(target) = press.help
        {
            self.help = Some(target);
            self.help_offset = 0.;
            self.press = None;
            self.momentum = None;
            self.hint = false;
            self.help_seen = true;
            return true;
        }
        let Some((last, velocity)) = self.momentum else {
            return false;
        };
        let elapsed = now.saturating_duration_since(last).as_secs_f32();
        let stop = ((velocity.abs() * self.row / 8.).ln() / FRICTION).max(0.);
        let decay = (-FRICTION * elapsed.min(stop)).exp();
        let old = self.offset();
        self.scroll(old + velocity * (1. - decay) / FRICTION);
        let offset = self.offset();
        self.momentum =
            (offset > 0. && offset < self.max && elapsed < stop).then_some((now, velocity * decay));
        offset != old
    }
    #[cfg(test)]
    pub fn touch(&mut self, layout: Layout, touch: Touch, id: i32, p: Vec2) -> Option<Action> {
        let now = Instant::now();
        self.advance(now);
        self.touch_at(layout, touch, id, p, now, true)
    }
    pub fn touch_at(
        &mut self,
        layout: Layout,
        touch: Touch,
        id: i32,
        p: Vec2,
        now: Instant,
        inertia: bool,
    ) -> Option<Action> {
        match touch {
            Touch::Cancel => self.cancel(),
            Touch::Down if self.press.is_none() => {
                let stopped = self.momentum.take().is_some();
                let action = self.hit(p);
                self.press = Some(Press {
                    id,
                    start: p,
                    last: p,
                    started: now,
                    moved: now,
                    action,
                    help: (!stopped && self.help.is_none())
                        .then(|| self.help_at(p))
                        .flatten(),
                    drag: false,
                    blocked: stopped,
                    stop_only: stopped,
                    velocity: 0.,
                });
            }
            Touch::Down => {
                if let Some(press) = &mut self.press {
                    press.blocked = true;
                    press.help = None;
                }
            }
            Touch::Move | Touch::Up if self.press.is_some_and(|press| press.id == id) => {
                let mut press = self.press.take()?;
                if press.stop_only {
                    if matches!(touch, Touch::Move) {
                        self.press = Some(press);
                    }
                    return None;
                }
                let shift = p - press.start;
                let horizontal_slider = matches!(press.action, Action::Slide(_, _))
                    && !press.drag
                    && shift.x.abs() > shift.y.abs()
                    && shift.y.abs() < 12. * layout.dp;
                if !horizontal_slider && (press.drag || shift.length() > 8. * layout.dp) {
                    press.drag = true;
                    if Self::contains(self.region.0, self.region.1, press.start) {
                        let shift = (press.last.y - p.y) / self.row.max(1.);
                        self.scroll(self.offset() + shift);
                        let dt = now.saturating_duration_since(press.moved).as_secs_f32();
                        if shift != 0. && dt > 0. {
                            let blend = if press.velocity == 0. {
                                1.
                            } else {
                                1. - (-20. * dt).exp()
                            };
                            press.velocity +=
                                blend * ((shift / dt).clamp(-35., 35.) - press.velocity);
                            press.moved = now;
                        }
                    }
                    press.last = p;
                }
                if matches!(touch, Touch::Move) {
                    self.press = Some(press);
                } else if press.drag {
                    if inertia
                        && !press.blocked
                        && press.velocity.abs() > 0.5
                        && now.saturating_duration_since(press.moved) <= FLING_STALE
                    {
                        self.momentum = Some((now, press.velocity));
                    }
                } else if !press.blocked
                    && (self.hit(p) == press.action
                        || matches!((self.hit(p), press.action), (Action::Slide(a,_), Action::Slide(b,_)) if a == b))
                {
                    if press.action == Action::Dismiss || (self.help.is_some() && self.outside(p)) {
                        self.help = None;
                        self.momentum = None;
                    } else if press.action != Ignore {
                        return Some(self.hit(p));
                    }
                }
            }
            _ => {}
        }
        None
    }
    fn outside(&self, p: Vec2) -> bool {
        !Self::contains(self.dialog.0, self.dialog.1, p)
    }
    pub fn remember(&mut self, key: Choice, text: &str) {
        if let Some(i) = TESTS.iter().position(|&x| x == key) {
            self.summaries[i] = if text.contains("Incomplete") {
                "Прерван"
            } else if text.contains("Complete") {
                "Завершён"
            } else {
                "Есть отчёт"
            }
            .into();
        }
    }
    pub fn show(&mut self, text: String) {
        self.report = text;
        self.copied = false;
        self.go(Report);
        self.offsets.retain(|(p, _)| !matches!(p, Report | Log));
    }
    pub(super) fn long_test(c: Choice) -> bool {
        matches!(c, Sequence | Endurance | Long60)
    }
    fn camera_rows(state: State) -> Vec<Row> {
        use crate::camera::Item::*;
        let first = state.settings.camera.mode == crate::camera::Mode::First;
        let mut rows = Vec::new();
        for item in [
            View,
            Fov,
            Sensitivity,
            InvertX,
            InvertY,
            Body,
            Hands,
            Bob,
            Vertical,
            Horizontal,
            Roll,
            SprintFov,
            Landing,
            Stairs,
            Crouch,
            Comfort,
            Shoulder,
            Reset,
        ] {
            if (first && item == Shoulder) || (!first && matches!(item, Body | Hands)) {
                continue;
            }
            let key = Choice::Camera(item);
            let action = match item {
                Reset => Open(Confirm(key)),
                InvertX | InvertY | Body | Hands | Comfort => Apply(key),
                _ => Open(Pick(key)),
            };
            let mut row = Row::new(key.name(), state.value(key), action);
            row.wide = true;
            rows.push(row);
        }
        rows
    }

    fn rows(&self, state: State, columns: usize) -> Vec<Row> {
        if !self.legacy()
            && let Some(rows) = self.variant_rows(state)
        {
            return rows;
        }
        let mut rows = Vec::new();
        let keys: &[Choice] = match self.page() {
            Game => &[View, Brake, Workshop, Inspect, Steel],
            Aim => &[Cursor, CursorSize, CursorLabels],
            Quality => &[Target, Priority, Poco],
            Page::Advanced => &[Load, Thermal, Sensitivity],
            Page::Shadows => &[Shadows, Azimuth, Elevation, Radius],
            Page::RayShadows => &[RayShadow],
            Page::RayReflections => &[RayReflection],
            Page::RayContact => &[RayAo],
            Page::RayLight => &[RayGi],
            Page::RayAdvanced => &[Min, Max, Pcss, Temporal, RayPreview],
            Page::RenderMethod => &[
                PtExit,
                PtOn,
                PtResolution,
                PtSamples,
                PtBounces,
                PtDenoise,
                PtAccumulate,
                PtLimit,
                PtFreeze,
                PtReset,
                PtPixels,
            ],
            Page::Particles => &[Smoke, Dust, ParticleQuality, SmokePower, DustPower],
            Page::Materials => &[
                Materials,
                Normals,
                Effect(1),
                Effect(2),
                Effect(4),
                Effect(8),
                Local,
                Intensity,
                ResetLocal,
            ],
            Sky => &[Atmosphere, Clouds, Wind, Haze, Ambient, ResetSky],
            Lighting => &[Bounce, BouncePower, Contact, ContactPower, ResetLight],
            Movement => &[Gait, FootPlacement, BodyMotion, BodyPower],
            Interface => &[Scale, Inertia, ResetUi, Reset],
            Page::Hud => &[
                Setting(0),
                Setting(10),
                Setting(11),
                Setting(12),
                Setting(13),
            ],
            Metrics => &[
                Setting(1),
                Setting(2),
                Setting(3),
                Setting(4),
                Setting(5),
                Setting(6),
                Setting(7),
                Setting(8),
                Setting(9),
            ],
            Page::Diagnostics => &[Diagnostics, Journal, Last, Short, Long],
            _ => &[],
        };
        match self.page() {
            Interface => {
                let mut row = Row::new(Aim.title(), state.value(Cursor), Open(Aim));
                row.enabled = state.mode == Mode::K3;
                rows.push(row);
                rows.push(Row::new(
                    Page::Hud.title(),
                    state.value(Setting(0)),
                    Open(Page::Hud),
                ));
            }
            Page::Camera => return Self::camera_rows(state),
            Game => {
                rows.push(Row::new(
                    "Камера",
                    state.value(Camera(crate::camera::Item::View)),
                    Open(Page::Camera),
                ));
                if state.settings.pt.enabled && state.mode == Mode::K3 {
                    rows.push(Row::new("Гибридный RT", String::new(), Apply(PtExit)));
                }
                let mut row = Row::new("Движение", String::new(), Open(Movement));
                row.enabled = state.mode == Mode::K3;
                rows.push(row);
            }
            Sections => {
                if state.settings.pt.enabled && state.mode == Mode::K3 {
                    rows.push(Row::new("Гибридный RT", String::new(), Apply(PtExit)));
                }
                for &root in self.roots() {
                    rows.push(Row::new(root.title(), String::new(), Open(root)))
                }
            }
            Graphics => {
                for (page, c) in [
                    (Quality, Target),
                    (Page::Shadows, Shadows),
                    (Page::Materials, Materials),
                    (Sky, Atmosphere),
                    (Lighting, Bounce),
                    (Page::Particles, Smoke),
                    (Page::Ray, RayEnable),
                ] {
                    let mut row = Row::new(page.title(), state.value(c), Open(page));
                    if page == Lighting {
                        row.value = match (
                            state.settings.bounce.enabled,
                            state.settings.contact.enabled,
                        ) {
                            (true, true) => "Оба эффекта",
                            (true, false) => "Свет",
                            (false, true) => "Контакт",
                            (false, false) => "Выкл.",
                        }
                        .into();
                    }
                    if page == Page::Particles {
                        row.value = match (
                            state.settings.particles.smoke,
                            state.settings.particles.dust,
                        ) {
                            (true, true) => "Оба эффекта",
                            (true, false) => "Дым",
                            (false, true) => "Пыль",
                            (false, false) => "Выкл.",
                        }
                        .into();
                    }
                    row.enabled = state.mode == Mode::K3 || !c.k3();
                    rows.push(row);
                }
            }
            Page::Ray => {
                for c in [RayEnable, RayQuality] {
                    let action = if c == RayEnable {
                        Apply(c)
                    } else {
                        Open(Pick(c))
                    };
                    let mut row = Row::new(c.name(), state.value(c), action);
                    row.enabled = state.mode == Mode::K3;
                    rows.push(row);
                }
                let s = state.settings;
                let mut method = Row::new(
                    Page::RenderMethod.title(),
                    if s.pt.enabled {
                        "Path Tracing"
                    } else {
                        "Гибридный RT"
                    }
                    .into(),
                    Open(Page::RenderMethod),
                );
                method.enabled = state.mode == Mode::K3;
                rows.push(method);
                let active =
                    |selected: bool, available: bool| match (selected, available, s.ray_enabled) {
                        (_, false, _) => "Недоступно",
                        (true, _, true) => "RT",
                        (true, _, false) => "Сохранён",
                        _ => "Выкл.",
                    };
                for (page, value) in [
                    (
                        Page::RayShadows,
                        if !s.ray_enabled && s.shadows.ray() {
                            "Профиль сохранён".into()
                        } else {
                            state.value(RayShadow)
                        },
                    ),
                    (
                        Page::RayReflections,
                        active(
                            (s.ray_methods[1] && s.local) || self.ray_preview,
                            s.pbr && s.effects & 8 != 0,
                        )
                        .into(),
                    ),
                    (
                        Page::RayContact,
                        active(
                            (s.ray_methods[0] && s.contact.enabled) || self.ray_preview,
                            s.pbr,
                        )
                        .into(),
                    ),
                    (
                        Page::RayLight,
                        active(
                            (s.ray_methods[2] && s.bounce.enabled) || self.ray_preview,
                            s.pbr && s.atmosphere.enabled,
                        )
                        .into(),
                    ),
                    (Page::RayAdvanced, String::new()),
                ] {
                    let mut row = Row::new(page.title(), value, Open(page));
                    row.enabled = state.mode == Mode::K3;
                    rows.push(row);
                }
            }
            Tests => {
                for c in [WallReplay, GaitReplay, GiReplay] {
                    let mut row = Row::new(c.name(), c.duration().into(), Apply(c));
                    row.enabled = state.mode == Mode::K3;
                    rows.push(row);
                }
                for long in [false, true] {
                    let page = Page::TestGroup(long);
                    rows.push(Row::new(page.title(), String::new(), Open(page)));
                }
            }
            Page::TestGroup(long) => {
                for (i, &c) in TESTS.iter().enumerate() {
                    if matches!(c, WallReplay | GaitReplay | GiReplay) || long != Self::long_test(c)
                    {
                        continue;
                    }
                    let status = if self.summaries[i].is_empty() {
                        "Нет данных"
                    } else {
                        &self.summaries[i]
                    };
                    let mut row = Row::new(
                        c.name(),
                        format!("{} · {status}", c.duration()),
                        Open(Test(c)),
                    );
                    row.enabled = state.mode == Mode::K3;
                    rows.push(row);
                }
            }
            Test(c) => {
                rows.push(Row::new("Запустить", c.duration().into(), Apply(c)));
                let status = &self.summaries[TESTS.iter().position(|x| *x == c).unwrap()];
                if !status.is_empty() {
                    rows.push(Row::new(
                        "Последний результат",
                        status.clone(),
                        Apply(Choice::TestReport(c.result_file())),
                    ));
                }
                rows.push(Row::new("Отмена", String::new(), Action::Back));
            }
            Confirm(c) => {
                if self.warning == Some(c) {
                    let message = if c == PtResolution {
                        "Высокая нагрузка на GPU и память. Полный кадр собирается по участкам. Для детального кадра заморозьте симуляцию."
                    } else if c == PtOn {
                        "Высокая нагрузка на GPU. Для начала используйте 1/16 и 1 spp. Системная кнопка Назад возвращает гибридный RT."
                    } else {
                        "Высокая нагрузка на GPU. Возможны рывки и нагрев даже на профиле «Баланс». Замеры К3.015 доступны по удержанию."
                    };
                    if let Some(scale) = self.pt_warning.filter(|_| c == PtResolution) {
                        let label = state.options(c);
                        let memory =
                            state
                                .pt_surface
                                .map_or_else(String::new, |[width, height]| {
                                    let options = crate::pipeline::pt::Options {
                                        resolution: scale,
                                        ..Default::default()
                                    };
                                    let e = options.extent(ash::vk::Extent2D { width, height });
                                    let mib =
                                        f64::from(e.width) * f64::from(e.height) * 40. / 1048576.;
                                    format!("Буферы сетки ≈{mib:.0} МиБ")
                                });
                        rows.push(Row::new(&label[usize::from(scale)], memory, Ignore));
                    }
                    for line in wrap(message, columns) {
                        rows.push(Row::new(&line, String::new(), Ignore));
                    }
                }
                rows.push(Row::new(
                    if c == PtResolution {
                        "Применить разрешение"
                    } else if self.warning == Some(c) {
                        "Включить RT"
                    } else {
                        "Подтвердить"
                    },
                    String::new(),
                    Apply(c),
                ));
                rows.push(Row::new("Отмена", String::new(), Action::Back));
            }
            Pick(c) => {
                for (i, name) in state.options(c).iter().enumerate() {
                    let mut row = Row::new(name, String::new(), Select(c, i));
                    row.selected = i == state.selected(c);
                    rows.push(row);
                }
            }
            Report => {
                rows.push(Row::new("Подробный лог", String::new(), Open(Log)));
                let status = if self.report.contains("Incomplete") {
                    "Прерван"
                } else if self.report.contains("Complete") {
                    "Завершён"
                } else {
                    "Сводка"
                };
                let verdict = if self.report.contains("FAIL") {
                    "Порог превышен"
                } else if self.report.contains("PASS") {
                    "Пройден"
                } else {
                    "Нет оценки"
                };
                let elapsed = self
                    .report
                    .lines()
                    .find(|line| line.contains("Complete ") || line.contains("Incomplete "))
                    .and_then(|line| {
                        line.split_whitespace().find(|token| {
                            token.ends_with('s') && token[..token.len() - 1].parse::<f32>().is_ok()
                        })
                    })
                    .unwrap_or_default();
                let summary = if elapsed.is_empty() {
                    status.into()
                } else {
                    format!("{status} · {elapsed}")
                };
                rows.push(Row::new("Прогон", summary, Ignore));
                rows.push(Row::new("Критерии", verdict.into(), Ignore));
                if let Some(line) = self
                    .report
                    .lines()
                    .find(|v| v.contains("p95") && v.contains("ms"))
                {
                    let sample = line.split_whitespace().collect::<Vec<_>>();
                    if let Some(i) = sample.iter().position(|v| *v == "p95")
                        && let Some(n) = sample.get(i + 1)
                    {
                        rows.push(Row::new("Время кадра p95", format!("{n} мс"), Ignore));
                    }
                }
                for line in self
                    .report
                    .lines()
                    .filter(|v| {
                        v.contains("Complete")
                            || v.contains("p95")
                            || v.contains("DISPLAY")
                            || v.contains("GPU")
                            || v.contains("сек")
                            || v.contains("s /")
                    })
                    .take(6)
                {
                    for chunk in wrap(line, columns) {
                        rows.push(Row::new(&chunk, String::new(), Ignore));
                    }
                }
            }
            Log => {
                for line in self.report.lines() {
                    for chunk in wrap(line, columns) {
                        rows.push(Row::new(&chunk, String::new(), Ignore));
                    }
                }
            }
            _ => {}
        }
        for &c in keys {
            let action = match c {
                Reset | ResetSky | ResetUi | ResetLocal | ResetLight | Poco => Open(Confirm(c)),
                Target | Priority | Sensitivity | Shadows | Azimuth | Radius | Setting(10..=13)
                | Scale | CursorSize | CursorLabels | RayQuality | RayShadow | ParticleQuality
                | PtResolution | PtSamples | PtBounces | PtLimit | BodyPower => Open(Pick(c)),
                _ => Apply(c),
            };
            let mut row = Row::new(c.name(), state.value(c), action);
            row.enabled = (state.mode == Mode::K3 || !c.k3()) && (c != Brake || state.resting);
            if let Some(reason) = state.ray_unavailable(c) {
                row.enabled = false;
                row.value = reason.into();
            }
            if c == RayPreview && row.enabled {
                row.value = if self.ray_preview {
                    "Вкл."
                } else {
                    "Выкл."
                }
                .into();
            }
            if c == Local && (!state.settings.pbr || state.settings.effects & 8 == 0) {
                row.value = "Нужны PBR и IBL".into();
            }
            if matches!(c, Bounce | Contact) && !state.settings.pbr {
                row.value = "Нужен PBR".into();
            } else if c == Bounce && !state.settings.atmosphere.enabled {
                row.value = "Нужна атмосфера".into();
            }
            if c == Brake && !state.resting {
                row.value = "В покое".into();
            }
            if c == Workshop {
                row.value = "Перейти / назад".into();
            }
            rows.push(row);
            if c == Setting(0) {
                rows.push(Row::new("Показатели", String::new(), Open(Metrics)));
            }
        }
        if let Some(page) = match self.page() {
            Quality => Some(Page::Advanced),
            _ => None,
        } {
            rows.push(Row::new(page.title(), String::new(), Open(page)));
        }
        if self.page() == Page::Diagnostics {
            for line in self.device.lines() {
                for chunk in wrap(line, columns) {
                    rows.push(Row::new(&chunk, String::new(), Ignore));
                }
            }
        }
        rows
    }
    fn button(
        &mut self,
        f: &mut Font,
        l: Layout,
        a: Vec2,
        b: Vec2,
        title: &str,
        action: Action,
        active: bool,
        sp: f32,
    ) {
        let color = if active
            || self
                .press
                .is_some_and(|p| p.action == action && !p.drag && !p.blocked)
        {
            TEAL
        } else {
            PANEL
        };
        f.rect(l, a, b, color, 10. * l.dp, 1.);
        let w = title.chars().count() as f32 * sp * 0.6;
        f.text(
            l,
            vec2((a.x + b.x - w) * 0.5, (a.y + b.y) * 0.5),
            sp,
            title,
            if color == TEAL { BG } else { INK },
            true,
            1.,
        );
        self.add_hit(f, Hit { a, b, action }, true);
    }
    fn add_hit(&mut self, font: &Font, mut hit: Hit, enabled: bool) {
        let complete = font
            .clip_y
            .is_none_or(|(lo, hi)| hit.a.y >= lo - 0.01 && hit.b.y <= hi + 0.01);
        if let Some((lo, hi)) = font.clip_y {
            hit.a.y = hit.a.y.max(lo);
            hit.b.y = hit.b.y.min(hi);
        }
        if hit.b.y > hit.a.y {
            self.help_hits.push((hit, enabled));
            if enabled && complete {
                self.hits.push(hit);
            }
        }
    }
    pub fn render(&mut self, font: &mut Font, l: Layout, state: State) {
        self.sync_layout(l);
        self.hits.clear();
        self.help_hits.clear();
        font.vertices.clear();
        font.clip_y = None;
        if self.help.is_some() {
            self.render_help(font, l, state);
            return;
        }
        let dp = l.dp;
        let scale = [1., 1.15, 1.30][state.settings.scale];
        self.animate_switches = !self.legacy() && state.settings.ui.animations;
        self.animation = if self.animate_switches {
            self.animation
        } else {
            1.
        };
        let normal = 16. * dp * scale;
        let small = 14. * dp * scale;
        let title = 20. * dp * scale;
        let gap = 8. * dp;
        let padding = 16. * dp;
        let page = self.page();
        let report = matches!(page, Report | Log);
        let variant = !self.legacy() && !report;
        let (a, mut b) = if variant {
            self.variant_shell(font, l, state, normal)
        } else {
            font.rect(l, Vec2::ZERO, l.screen, BG, 0., 0.88);
            if self.legacy() {
                font.rect(l, l.safe_min, l.safe_max, BG, 12. * dp, 0.98);
            }
            (
                l.safe_min + vec2(padding, gap),
                l.safe_max - vec2(padding, gap),
            )
        };
        let compact_panel = variant && matches!(page, Lighting | Page::RenderMethod);
        let width = b.x - a.x;
        let header = 48. * dp;
        let h =
            (56. + if self.legacy() {
                8. * (state.settings.scale == 2) as u8 as f32
            } else {
                8. * f32::from(state.settings.ui.rows)
            }) * dp;
        let h = if compact_panel {
            (48. + 5. * f32::from(state.settings.ui.rows)) * dp
        } else {
            h
        };
        let row_gap = if compact_panel { 5. * dp } else { gap };
        self.row = h + row_gap;
        let mut x = a.x;
        let back = self.stack.len() > 1 && !compact_panel;
        if back {
            let end = a + vec2(56. * dp, header);
            if variant {
                self.slim_button(font, l, a, end, "‹", Action::Back, false, title);
            } else {
                self.button(font, l, a, end, "←", Action::Back, false, title);
            }
            x = end.x + gap;
        }
        let close = if report {
            "Закрыть"
        } else {
            "Продолжить"
        };
        let close_sp = if variant { small.min(15. * dp) } else { normal };
        let w = close_sp * 0.6 * close.chars().count() as f32
            + if variant { 18. * dp } else { padding * 2. };
        let end = vec2(b.x, a.y + header);
        let start = vec2(b.x - w, a.y);
        if variant {
            self.slim_button(
                font,
                l,
                start,
                end,
                close,
                Action::Close,
                !self.in_graphics(),
                close_sp,
            );
        } else {
            self.button(font, l, start, end, close, Action::Close, true, normal);
        }
        let mut right = start.x - gap;
        if variant && self.in_graphics() && state.mode == Mode::K3 {
            let text = "Сравнить ›";
            let sp = small.min(15. * dp);
            let w = sp * 0.6 * text.chars().count() as f32 + 22. * dp;
            self.slim_button(
                font,
                l,
                vec2(right - w, a.y),
                vec2(right, end.y),
                text,
                Apply(Compare),
                true,
                sp,
            );
            right -= w + gap;
        }
        if report {
            let copy = if self.copied {
                "Скопировано"
            } else {
                "Копировать полностью"
            };
            let w = small * 0.6 * copy.chars().count() as f32 + padding;
            self.button(
                font,
                l,
                vec2(right - w, a.y),
                vec2(right, end.y),
                copy,
                Action::Copy,
                false,
                small,
            );
            right -= w + gap;
        }
        if variant {
            self.breadcrumb(
                font,
                l,
                vec2(x, a.y + header * 0.5),
                right,
                title,
                state.error,
            );
        } else {
            let breadcrumb =
                self.stack.iter().rev().nth(1).map(|parent| {
                    format!("{} → {}", self.tab_label(*parent), self.tab_label(page))
                });
            let heading = if state.error {
                "Ошибка записи"
            } else {
                self.tab_label(page)
            };
            let max_chars = ((right - x) / (title * 0.6)).floor() as usize;
            let heading = if heading.chars().count() > max_chars && report {
                "Отчёт"
            } else {
                heading
            };
            let heading = breadcrumb
                .as_deref()
                .filter(|text| !state.error && text.chars().count() <= max_chars)
                .unwrap_or(heading);
            if max_chars >= heading.chars().count() {
                font.text(
                    l,
                    vec2(x, a.y + header * 0.5),
                    title,
                    heading,
                    if state.error { TEAL } else { INK },
                    true,
                    1.,
                );
            }
        }
        let mut top = a.y + header + gap;
        let mut left = a.x;
        let tabs = self.legacy() && !self.small && !report;
        if tabs {
            let tab_width = (normal * 0.6 * 15. + padding).max(width * 0.22);
            let tab_h = ((b.y - top + gap) / self.roots().len() as f32 - gap).clamp(48. * dp, h);
            font.rect(
                l,
                vec2(left, top - gap * 0.5),
                vec2(left + tab_width, b.y),
                BG,
                8. * dp,
                0.90,
            );
            for (i, &p) in self.roots().iter().enumerate() {
                let pos = vec2(left, top + i as f32 * (tab_h + gap));
                self.button(
                    font,
                    l,
                    pos,
                    pos + vec2(tab_width, tab_h),
                    self.tab_label(p),
                    Open(p),
                    self.stack.first() == Some(&p),
                    normal,
                );
            }
            left += tab_width + padding;
        }
        if variant {
            top = self.variant_header(font, l, state, left, b.x, top, normal);
        }
        let hint = if self.hint && !variant {
            small * 1.4
        } else {
            0.
        };
        if hint > 0. {
            let label = "Удерживайте пункт, чтобы узнать подробности";
            let sp = small.min((b.x - left) / (label.chars().count() as f32 * 0.6));
            font.text(l, vec2(left, top + hint * 0.5), sp, label, MUTED, false, 1.);
        }
        let top = top + hint;
        if compact_panel {
            b.y = self.category_footer(font, l, vec2(left, top), b, page, small);
        }
        let area = vec2(b.x - left, b.y - top);
        self.region = (vec2(left, top), b);
        let tiles = !self.legacy() && self.roots().contains(&page);
        self.tile_columns = if tiles && area.x / dp >= 440. { 2 } else { 1 };
        let tile_columns = self.tile_columns;
        let h = if tiles { h.max(58. * dp) } else { h };
        let step = if page == Log {
            small * 1.35
        } else {
            h + row_gap
        };
        self.row = step;
        let columns = ((area.x - 2. * padding - gap) / (small * 0.6))
            .floor()
            .max(1.) as usize;
        let rows = self.rows(state, columns);
        let slots = Self::tile_slots(&rows, tile_columns);
        let grid_rows = slots.last().map_or(0, |&(line, _, _)| line + 1);
        let content = (grid_rows as f32 * step - if page == Log { 0. } else { row_gap }).max(0.);
        self.max = ((content - area.y) / step).max(0.);
        self.scroll(self.offset());
        let offset = self.offset();
        let right = b.x - if self.max > 0. { gap * 1.5 } else { 0. };
        if self.max > 0. {
            let bar = area.y * (area.y / content);
            let y = top + (area.y - bar) * offset / self.max;
            font.rect(l, vec2(b.x - 4. * dp, top), b, PANEL, 2. * dp, 1.);
            font.rect(
                l,
                vec2(b.x - 4. * dp, y),
                vec2(b.x, y + bar),
                TEAL,
                2. * dp,
                1.,
            );
        }
        font.clip_y = Some((top, b.y));
        let first = offset.floor() as usize;
        let shown = (area.y / step).ceil() as usize + 1;
        let tile_width = (right - left + gap) / tile_columns as f32;
        for (r, (line, col, span)) in rows
            .iter()
            .zip(slots)
            .filter(|(_, (line, _, _))| *line >= first && *line < first + shown)
        {
            let y = top + (line as f32 - offset) * step;
            let a = vec2(left + col as f32 * tile_width, y);
            let b = vec2(
                a.x + span as f32 * tile_width - gap,
                y + if page == Log { step } else { h },
            );
            let center = (a.y + b.y) * 0.5;
            if page == Log {
                font.text(
                    l,
                    vec2(left + gap, center),
                    small,
                    &r.name,
                    MUTED,
                    false,
                    1.,
                );
                continue;
            }
            let pressed = self
                .press
                .is_some_and(|p| p.action == r.action && !p.drag && !p.blocked);
            let active = r.selected || pressed;
            let color = if active {
                if tiles { variant::SELECTED } else { TEAL }
            } else {
                PANEL
            };
            font.rect(
                l,
                a,
                b,
                color,
                7. * dp,
                self.animation * 0.15 + if r.enabled { 0.80 } else { 0.40 },
            );
            if tiles {
                self.draw_tile(font, l, a, b, r, normal, small, active);
                continue;
            }
            let fg = if active {
                BG
            } else if r.enabled {
                INK
            } else {
                MUTED
            };
            let mut end = b.x - padding;
            if variant
                && matches!(r.action, Open(_))
                && !matches!(r.action, Open(Pick(c)) if (2..=3).contains(&state.options(c).len()) && (b.x - a.x) / dp >= 485.)
            {
                font.text(
                    l,
                    vec2(end - 7. * dp, center),
                    small,
                    "›",
                    if r.enabled { TEAL } else { MUTED },
                    true,
                    1.,
                );
                end -= 16. * dp;
            }
            let mut value = r.value.as_str();
            if !self.legacy()
                && r.enabled
                && let Open(Pick(c)) = r.action
            {
                let picks = state.options(c);
                if (2..=3).contains(&picks.len()) && (b.x - a.x) / dp >= 485. {
                    self.draw_segments(font, l, a, b, &r, c, &picks, state.selected(c), small);
                    continue;
                }
            }
            let slider = if self.legacy() {
                None
            } else {
                self.slider(r.action, state)
            };
            if let Some((c, current, max)) = slider {
                let lo = b.x - (b.x - a.x).min(230. * dp) * 0.55 - gap;
                self.draw_slider(font, l, r, a, b, c, current, max, lo, small);
                continue;
            }
            if !self.legacy()
                && let Some(flag) = self.toggle(r, state)
            {
                self.draw_toggle(font, l, r, a, b, flag, normal);
                continue;
            }
            let numeric = matches!(
                r.action,
                Apply(
                    Clouds
                        | Haze
                        | Ambient
                        | Min
                        | Max
                        | Intensity
                        | BouncePower
                        | ContactPower
                        | SmokePower
                        | DustPower
                )
            );
            if numeric && r.enabled {
                self.help_hits.push((
                    Hit {
                        a,
                        b,
                        action: r.action,
                    },
                    true,
                ));
                let Apply(c) = r.action else { unreachable!() };
                let size = 48. * dp;
                let top = center - size * 0.5;
                for (symbol, delta) in [("+", 1), ("−", -1)] {
                    let a = vec2(end - size, top);
                    self.button(
                        font,
                        l,
                        a,
                        a + Vec2::splat(size),
                        symbol,
                        Step(c, delta),
                        false,
                        title,
                    );
                    end -= size + gap;
                    if delta > 0 {
                        end -= small * 0.6 * 4. + gap;
                    }
                }
            } else if r.action != Ignore {
                self.add_hit(
                    font,
                    Hit {
                        a,
                        b,
                        action: r.action,
                    },
                    r.enabled,
                );
            }
            if r.selected {
                value = "Выбрано";
            }
            let name_sp = if r.action == Ignore { small } else { normal };
            let name_w = r.name.chars().count() as f32 * name_sp * 0.6;
            let value_w = value.chars().count() as f32 * small * 0.6;
            let text_x = a.x + padding;
            let x = if numeric {
                b.x - padding - 48. * dp - gap - value_w
            } else {
                end - value_w
            };
            let separate = !numeric && !value.is_empty() && text_x + name_w + gap > x;
            let y = if separate {
                center - small * 0.65
            } else {
                center
            };
            let available = if separate || value.is_empty() {
                end - text_x
            } else if numeric {
                end - text_x
            } else {
                x - text_x - gap
            };
            let count = (available / (name_sp * 0.6)).floor().max(1.) as usize;
            let lines = wrap(&r.name, count);
            let detail = (!self.legacy() && r.enabled && !separate && lines.len() == 1)
                .then(|| help::brief_cost(r.action))
                .flatten();
            let y = if let Some(detail) = detail {
                let sp = small * 0.88;
                let count = ((b.x - text_x - padding) / (sp * 0.6)).floor().max(1.) as usize;
                font.text(
                    l,
                    vec2(text_x, center + small * 0.65),
                    sp,
                    &wrap(detail, count)[0],
                    MUTED,
                    false,
                    1.,
                );
                center - small * 0.65
            } else {
                y
            };
            for (j, line) in lines.iter().take(2).enumerate() {
                let base = if lines.len() > 1 {
                    center + (j as f32 - 0.5) * name_sp * 1.17
                } else {
                    y
                };
                font.text(l, vec2(text_x, base), name_sp, line, fg, r.selected, 1.);
            }
            if !value.is_empty() {
                let pos = vec2(
                    x,
                    if separate {
                        center + small * 0.65
                    } else {
                        center
                    },
                );
                font.text(
                    l,
                    pos,
                    small,
                    value,
                    if active {
                        BG
                    } else if r.enabled {
                        TEAL
                    } else {
                        MUTED
                    },
                    false,
                    1.,
                );
            }
        }
        font.clip_y = None;
    }
}

fn wrap(text: &str, columns: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = text;
    while rest.chars().count() > columns {
        let n = rest.char_indices().nth(columns).unwrap().0;
        let end = rest[..n].rfind(' ').filter(|&i| i > 0).unwrap_or(n);
        lines.push(rest[..end].to_owned());
        rest = rest[end..].trim_start();
    }
    lines.push(rest.to_owned());
    lines
}

#[cfg(test)]
impl Navigation {
    pub fn enable_runner(&mut self) {
        self.legacy = true;
    }

    pub fn test_root_prefix(&self) -> Vec<Action> {
        if self.small {
            vec![Action::Back; self.stack.len().saturating_sub(1)]
        } else {
            Vec::new()
        }
    }
    pub fn center(&mut self, action: Action) -> Option<Vec2> {
        self.hits
            .iter()
            .find(|h| h.action == action)
            .map(|h| (h.a + h.b) * 0.5)
    }
    pub fn reveal(&mut self, action: Action, state: State) -> bool {
        let rows = self.rows(state, 70);
        if let Some(i) = rows.iter().position(|v| {
            (v.action == action || matches!((v.action,action),(Apply(c),Step(d,_)) if c==d))
                && v.enabled
        }) {
            self.scroll(Self::tile_slots(&rows, self.tile_columns.max(1))[i].0 as f32);
            true
        } else {
            false
        }
    }
}

#[test]
fn menu_buttons_are_separate_and_reachable() {
    let mut font = Font::default();
    for (screen, dp) in [
        (vec2(2400., 1080.), 2.75),
        (vec2(1920., 1080.), 2.5),
        (vec2(640., 320.), 1.),
    ] {
        let l = Layout::new(screen, vec2(125., 40.), screen - vec2(115., 42.)).density(dp);
        let l = if dp == 1. {
            Layout::new(screen, Vec2::ZERO, screen).density(dp)
        } else {
            l
        };
        for scale in [0, 2] {
            for mode in [Mode::K2, Mode::K3] {
                let state = State {
                    settings: Settings {
                        scale,
                        ..Default::default()
                    },
                    mode,
                    sun: Sun::default(),
                    profile: Profile::B,
                    resting: true,
                    error: false,
                    pt_surface: None,
                };
                let mut nav = Navigation::default();
                nav.enable_runner();
                nav.open(l);
                assert_eq!(nav.page() == Sections, Navigation::is_small(l));
                for page in [
                    Sections,
                    Game,
                    Graphics,
                    Interface,
                    Tests,
                    Page::Diagnostics,
                    Quality,
                    Page::Shadows,
                    Page::Materials,
                    Sky,
                    Lighting,
                    Movement,
                    Aim,
                    Metrics,
                    Pick(Scale),
                    Confirm(Reset),
                    Test(Quick),
                    Report,
                    Log,
                ] {
                    if page == Sections && !nav.small {
                        continue;
                    }
                    nav.go(page);
                    nav.render(&mut font, l, state);
                    let rows = nav.rows(state, 80);
                    let mut found = Vec::new();
                    for offset in 0..=nav.max.ceil() as usize {
                        nav.scroll(offset as f32);
                        nav.render(&mut font, l, state);
                        assert!(font.vertices.len() < crate::pipeline::CAPACITY - 8000);
                        for (i, h) in nav.hits.iter().enumerate() {
                            assert!(
                                (h.b - h.a).min_element() >= 48. * dp - 0.01,
                                "{page:?} {h:?}"
                            );
                            assert!(h.a.cmpge(l.safe_min).all() && h.b.cmple(l.safe_max).all());
                            assert_eq!(nav.hit(h.a), h.action);
                            assert_ne!(nav.hit(h.b), h.action);
                            assert_eq!(nav.hit((h.a + h.b) * 0.5), h.action);
                            for prev in &nav.hits[..i] {
                                let gap = (h.a - prev.b).max(prev.a - h.b);
                                assert!(
                                    gap.max_element() >= 8. * dp - 0.1,
                                    "{page:?} {h:?} {prev:?}"
                                );
                            }
                            found.push(h.action);
                        }
                    }
                    for row in rows {
                        if row.action == Ignore {
                            continue;
                        }
                        let key = if let Apply(
                            c @ (Haze | Clouds | Ambient | Min | Max | Intensity | BouncePower
                            | ContactPower | SmokePower | DustPower),
                        ) = row.action
                        {
                            Step(c, 1)
                        } else {
                            row.action
                        };
                        assert_eq!(found.contains(&key), row.enabled, "{page:?} {key:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn scroll_cancel_and_back_preserve_selection() {
    let mut nav = Navigation::default();
    nav.enable_runner();
    let l = Layout::new(vec2(640., 320.), Vec2::ZERO, Vec2::ZERO).density(1.);
    let state = State {
        settings: Settings::default(),
        mode: Mode::K3,
        sun: Sun::default(),
        profile: Profile::B,
        resting: true,
        error: false,
        pt_surface: None,
    };
    let mut font = Font::default();
    nav.open(l);
    nav.go(Tests);
    nav.go(Page::TestGroup(false));
    nav.render(&mut font, l, state);
    let p = nav.center(Open(Test(Verify))).unwrap();
    nav.touch(l, Touch::Down, 1, p);
    nav.touch(l, Touch::Down, 2, p);
    assert_eq!(nav.touch(l, Touch::Up, 2, p), None);
    nav.touch(l, Touch::Move, 1, p - Vec2::Y * 240.);
    assert_eq!(nav.touch(l, Touch::Up, 1, p - Vec2::Y * 240.), None);
    let offset = nav.offset();
    assert!(offset > 0.);
    nav.render(&mut font, l, state);
    let p = nav.center(Open(Test(Quick))).unwrap();
    nav.touch(l, Touch::Down, 1, p);
    nav.touch(l, Touch::Cancel, 1, p);
    assert_eq!(nav.touch(l, Touch::Up, 1, p), None);
    nav.go(Test(Quick));
    assert!(nav.back());
    assert_eq!(nav.offset(), offset);
    assert!(nav.back());
    assert_eq!(nav.page(), Tests);
    assert!(nav.back());
    assert_eq!(nav.page(), Sections);
    assert!(!nav.back());
}

#[cfg(test)]
fn test_state() -> State {
    State {
        settings: Settings::default(),
        mode: Mode::K3,
        sun: Sun::default(),
        profile: Profile::B,
        resting: true,
        error: false,
        pt_surface: None,
    }
}

#[test]
fn help_covers_settings_variants_commands_and_unavailable_rows() {
    let mut nav = Navigation::default();
    nav.enable_runner();
    let mut actions = Vec::new();
    let ordinary = [
        Sections,
        Game,
        Graphics,
        Interface,
        Tests,
        Page::Diagnostics,
        Quality,
        Page::Advanced,
        Page::Shadows,
        Page::Ray,
        Page::RayShadows,
        Page::RayReflections,
        Page::RayContact,
        Page::RayLight,
        Page::RayAdvanced,
        Page::Particles,
        Page::Materials,
        Sky,
        Lighting,
        Movement,
        Aim,
        Page::Hud,
        Metrics,
        Page::TestGroup(false),
        Page::TestGroup(true),
        Report,
        Log,
    ];
    let mut pages = ordinary.to_vec();
    pages.extend(TESTS.map(Test));
    nav.summaries.fill("Завершён".into());
    let state = test_state();
    for page in ordinary {
        nav.go(page);
        for row in nav.rows(state, 80) {
            if let Open(page @ (Pick(_) | Confirm(_))) = row.action {
                pages.push(page);
            }
        }
    }
    for mode in [Mode::K2, Mode::K3] {
        let state = State {
            mode,
            resting: mode == Mode::K3,
            ..state
        };
        for page in pages.iter().copied() {
            nav.go(page);
            for row in nav.rows(state, 80) {
                if row.action != Ignore {
                    actions.push((row.action, row.enabled));
                }
            }
        }
    }
    actions.extend([Action::Close, Action::Copy, Action::Back].map(|a| (a, true)));
    let mut ids = std::collections::BTreeMap::new();
    for (action, enabled) in actions {
        let (title, desc, _, cost) = nav.help_info(HelpTarget { action, enabled }, state);
        assert!(
            !title.is_empty() && !desc.is_empty() && !cost.is_empty(),
            "{action:?}"
        );
        if let Apply(c) | Open(Pick(c) | Confirm(c) | Test(c)) | Select(c, _) = action {
            let id = c.stable_id().unwrap();
            if let Some(old) = ids.insert(id, c) {
                assert!(old == c || matches!((old, c), (TestReport(_), TestReport(_))));
            }
        }
    }
    assert!(ids.len() > 70, "{}", ids.len());
}

#[test]
fn holding_a_test_or_unavailable_setting_cannot_execute_it() {
    let layout = Layout::new(vec2(640., 320.), Vec2::ZERO, Vec2::ZERO).density(1.);
    let mut nav = Navigation::default();
    nav.enable_runner();
    let mut font = Font::default();
    let t = Instant::now();
    for (page, action, enabled) in [
        (Test(Quick), Apply(Quick), true),
        (Game, Apply(Brake), false),
        (Interface, Open(Confirm(Reset)), true),
    ] {
        nav.open(layout);
        nav.go(page);
        let state = State {
            resting: false,
            ..test_state()
        };
        nav.render(&mut font, layout, state);
        let index = nav
            .rows(state, 80)
            .iter()
            .position(|row| row.action == action)
            .unwrap();
        nav.scroll(index as f32);
        nav.render(&mut font, layout, state);
        let hit = nav
            .help_hits
            .iter()
            .find(|(hit, _)| hit.action == action)
            .unwrap()
            .0;
        let p = (hit.a + hit.b) * 0.5;
        let evt = |nav: &mut Navigation, touch, id, pos, ms| {
            nav.touch_at(layout, touch, id, pos, t + Duration::from_millis(ms), true)
        };
        evt(&mut nav, Touch::Down, 1, p, 0);
        assert_eq!(
            evt(&mut nav, Touch::Up, 1, p, 90),
            enabled.then_some(action)
        );
        evt(&mut nav, Touch::Down, 1, p, 0);
        assert!(!nav.advance(t + Duration::from_millis(449)));
        assert!(nav.advance(t + HOLD));
        assert_eq!(nav.help.unwrap().action, action);
        assert_eq!(evt(&mut nav, Touch::Up, 1, p, 460), None);
        // Модальное окно потребляет события. Нажатие снаружи только закрывает карточку.
        nav.render(&mut font, layout, state);
        evt(&mut nav, Touch::Down, 1, Vec2::ZERO, 550);
        assert_eq!(evt(&mut nav, Touch::Up, 1, Vec2::ZERO, 610), None);
        assert!(nav.help.is_none());
        nav.render(&mut font, layout, state);
        evt(&mut nav, Touch::Down, 1, p, 0);
        evt(&mut nav, Touch::Down, 2, p, 80);
        assert!(!nav.advance(t + HOLD));
        assert_eq!(evt(&mut nav, Touch::Up, 1, p, 490), None);
        evt(&mut nav, Touch::Down, 1, p, 0);
        evt(&mut nav, Touch::Cancel, 1, p, 50);
        assert!(!nav.advance(t + HOLD));
    }
}

#[test]
fn visual_scroll_and_fling_use_ui_time_and_consume_first_tap() {
    let layout = Layout::new(vec2(640., 300.), Vec2::ZERO, Vec2::ZERO).density(1.);
    let t = Instant::now();
    let mut endpoints = Vec::new();
    for scale in [0, 2] {
        for hz in [30, 60, 120] {
            let state = State {
                settings: Settings {
                    scale,
                    ..Default::default()
                },
                ..test_state()
            };
            let mut font = Font::default();
            let mut nav = Navigation::default();
            nav.enable_runner();
            nav.open(layout);
            nav.go(Page::Diagnostics);
            nav.device = "Строка.\n".repeat(80);
            nav.render(&mut font, layout, state);
            let start = nav.region.0 + vec2(20., 120.);
            let end = start - Vec2::Y * 55.;
            nav.touch_at(layout, Touch::Down, 1, start, t, true);
            nav.touch_at(
                layout,
                Touch::Move,
                1,
                end,
                t + Duration::from_millis(100),
                true,
            );
            let drag = nav.offset();
            assert!((drag * nav.row - 55.).abs() < 0.001);
            nav.touch_at(
                layout,
                Touch::Up,
                1,
                end,
                t + Duration::from_millis(110),
                true,
            );
            let base = t + Duration::from_millis(110);
            for frame in 1..=hz / 2 {
                nav.advance(base + Duration::from_secs_f64(frame as f64 / hz as f64));
            }
            endpoints.push(nav.offset() * nav.row);
            assert!(nav.offset() > drag);
            nav.momentum = Some((base, 5.));
            nav.go(Interface);
            nav.render(&mut font, layout, state);
            nav.scroll(nav.max);
            nav.render(&mut font, layout, state);
            let reset = Open(Confirm(Reset));
            let p = nav.center(reset).unwrap();
            nav.momentum = Some((base, 5.));
            nav.touch_at(layout, Touch::Down, 4, p, base, true);
            assert!(nav.momentum.is_none());
            assert_eq!(nav.touch_at(layout, Touch::Up, 4, p, base, true), None);
            nav.touch_at(layout, Touch::Down, 4, p, base, false);
            nav.touch_at(
                layout,
                Touch::Move,
                4,
                p + Vec2::Y * 90.,
                base + Duration::from_millis(80),
                false,
            );
            nav.touch_at(
                layout,
                Touch::Up,
                4,
                p + Vec2::Y * 90.,
                base + Duration::from_millis(90),
                false,
            );
            assert!(nav.momentum.is_none());
        }
    }
    assert!(
        endpoints.iter().all(|v| (v - endpoints[0]).abs() < 0.02),
        "{endpoints:?}"
    );
}
