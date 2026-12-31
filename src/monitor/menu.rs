use super::{
    font::{BG, Font, INK, MUTED, PANEL, TEAL},
    settings::Settings,
};
use crate::{
    input::{Layout, Touch},
    scene::Mode,
    sim::Profile,
    sun::Sun,
};
use glam::{Vec2, vec2};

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
    Diagnostics,
    Close,
    #[cfg(test)]
    Options,
    #[cfg(test)]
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
    Workshop,
    Cursor,
    CursorSize,
    CursorLabels,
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
    BouncePower,
    Contact,
    ContactPower,
    ResetLight,
    RayAo,
    RayReflection,
    RayGi,
    RayQuality,
    RayPreview,
    Scale,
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
    Tests,
    Diagnostics,
    Quality,
    Shadows,
    Materials,
    Sky,
    Lighting,
    Movement,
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
const ROOTS: [Page; 5] = [Game, Graphics, Interface, Tests, Page::Diagnostics];
pub(crate) const TESTS: [Choice; 7] = [
    Benchmark,
    MaterialTest,
    Verify,
    Quick,
    Sequence,
    Endurance,
    Long60,
];

impl Page {
    fn title(self) -> &'static str {
        match self {
            Sections => "Меню",
            Game => "Игра",
            Graphics => "Графика",
            Interface => "Интерфейс",
            Tests => "Тесты",
            Page::Diagnostics => "Диагностика",
            Quality => "Качество и FPS",
            Page::Shadows => "Тени",
            Page::Materials => "Материалы и отражения",
            Sky => "Атмосфера",
            Lighting => "Освещение",
            Movement => "Движение",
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
        match self {
            Cursor => Some("interface.cursor.enabled"),
            CursorSize => Some("interface.cursor.size"),
            CursorLabels => Some("interface.cursor.labels"),
            Contact => Some("graphics.contact.enabled"),
            ContactPower => Some("graphics.contact.power"),
            Bounce => Some("graphics.bounce.enabled"),
            BouncePower => Some("graphics.bounce.power"),
            Local => Some("graphics.reflection.enabled"),
            Intensity => Some("graphics.reflection.power"),
            RayAo => Some("graphics.contact.method"),
            RayReflection => Some("graphics.reflection.method"),
            RayGi => Some("graphics.bounce.method"),
            RayQuality => Some("graphics.rt.quality"),
            RayPreview => Some("graphics.rt.preview"),
            _ => None,
        }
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
            View => "Вид",
            Brake => "Торможение",
            Workshop => "Мастерская",
            Inspect => "Осмотр стенда",
            Steel => "Три вида стали",
            Cursor => "Точка в центре",
            CursorSize => "Диаметр точки",
            CursorLabels => "Подписи",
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
            BouncePower => "Сила света",
            Contact => "Контактное затенение",
            ContactPower => "Сила контакта",
            ResetLight => "Сброс освещения",
            RayAo => "Метод контакта",
            RayGi => "Метод подсветки",
            RayReflection => "Метод отражений",
            RayQuality => "Качество RT",
            RayPreview => "Предпросмотр RT",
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
                | RayAo
                | RayGi
                | RayReflection
                | RayPreview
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
}
impl State {
    pub(super) fn options(self, c: Choice) -> Vec<String> {
        let options = self.settings.options;
        if c == Priority || c == Sensitivity {
            let labels = if c == Priority {
                crate::adaptive::PRIORITIES
            } else {
                crate::adaptive::SENSITIVITY
            };
            return labels.iter().map(|v| v.to_lowercase()).collect();
        }
        let names: &[&str] = match c {
            Shadows => &["Выкл.", "PCSS", "Карта 007", "RT 008", "RT 009"],

            Target => &["Без лимита", "30 FPS", "60 FPS", "90 FPS", "120 FPS"],
            Scale => &["100%", "115%", "130%"],
            CursorSize => &["3 dp", "4 dp", "6 dp"],
            RayQuality => &["Экономичный 1/5", "Баланс 1/4", "Детальный 1/3"],
            CursorLabels => &["Выкл.", "Только образцы", "Все поверхности"],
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
            Target => s.options.target,
            Priority => s.options.priority,
            Sensitivity => s.options.sensitivity,
            Shadows => s.shadows as usize,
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
            RayQuality => s.ray_quality,
            CursorLabels => s.cursor_labels,
            _ => 0,
        }
    }
    fn value(self, c: Choice) -> String {
        let s = self.settings;
        let flag = |v: bool| if v { "Вкл." } else { "Выкл." };
        match c {
            Setting(0) => flag(s.enabled).into(),
            Setting(n @ 1..=9) => flag(s.mask & (1 << (n - 1)) != 0).into(),
            View => format!("{:?}", self.mode),
            Brake => if self.profile == Profile::A {
                "А"
            } else {
                "Б"
            }
            .into(),
            Cursor => flag(s.cursor).into(),
            RayAo | RayReflection | RayGi => {
                let i = match c {
                    RayAo => 0,
                    RayReflection => 1,
                    _ => 2,
                };
                if s.ray_methods[i] {
                    "RT"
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
    Ignore,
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
}
impl Row {
    fn new(name: &str, value: String, action: Action) -> Self {
        Self {
            name: name.into(),
            value,
            action,
            enabled: true,
            selected: false,
        }
    }
}
#[derive(Default)]
pub(super) struct Navigation {
    pub ray_preview: bool,
    stack: Vec<Page>,
    offsets: Vec<(Page, usize)>,
    hits: Vec<Hit>,
    press: Option<(i32, Vec2, Action, usize, bool)>,
    visible: usize,
    max: usize,
    region: (Vec2, Vec2),
    row: f32,
    small: bool,
    pub report: String,
    summaries: [String; 7],
    pub copied: bool,
    pub device: String,
}
impl Navigation {
    pub fn page(&self) -> Page {
        self.stack.last().copied().unwrap_or(Game)
    }
    pub fn open(&mut self, l: Layout) {
        self.stack.clear();
        self.hits.clear();
        self.press = None;
        self.small = (l.safe_max.y - l.safe_min.y) / l.dp < 344.;
        self.stack.push(if self.small { Sections } else { Game });
    }
    pub fn go(&mut self, page: Page) {
        if ROOTS.contains(&page) && !self.small {
            self.stack.clear();
        }
        if self.stack.is_empty() || self.page() != page {
            self.stack.push(page);
        }
        self.press = None;
    }
    pub fn back(&mut self) -> bool {
        self.press = None;
        if self.stack.len() > 1 {
            self.stack.pop();
            true
        } else {
            false
        }
    }
    fn offset(&self) -> usize {
        self.offsets
            .iter()
            .find(|(p, _)| *p == self.page())
            .map_or(0, |(_, n)| *n)
    }
    fn scroll(&mut self, n: usize) {
        let page = self.page();
        let n = n.min(self.max);
        if let Some((_, old)) = self.offsets.iter_mut().find(|(p, _)| *p == page) {
            *old = n;
        } else {
            self.offsets.push((page, n));
        }
    }
    fn hit(&self, p: Vec2) -> Action {
        self.hits
            .iter()
            .find(|h| p.cmpge(h.a).all() && p.cmplt(h.b).all())
            .map_or(Ignore, |h| h.action)
    }
    pub fn touch(&mut self, layout: Layout, touch: Touch, id: i32, p: Vec2) -> Option<Action> {
        match touch {
            Touch::Cancel => self.press = None,
            Touch::Down if self.press.is_none() => {
                self.press = Some((id, p, self.hit(p), self.offset(), false))
            }
            Touch::Move if self.press.is_some_and(|v| v.0 == id) => {
                let (_, start, action, first, drag) = self.press.unwrap();
                if drag || p.distance(start) > 8. * layout.dp {
                    self.press = Some((id, start, action, first, true));
                    if start.cmpge(self.region.0).all() && start.cmple(self.region.1).all() {
                        let shift = ((start.y - p.y) / self.row).round() as isize;
                        self.scroll(first.saturating_add_signed(shift));
                    }
                }
            }
            Touch::Up if self.press.is_some_and(|v| v.0 == id) => {
                let (_, start, action, _, drag) = self.press.take()?;
                if !drag
                    && p.distance(start) <= 8. * layout.dp
                    && self.hit(p) == action
                    && action != Ignore
                {
                    return Some(action);
                }
            }
            _ => {}
        }
        None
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
    fn rows(&self, state: State, columns: usize) -> Vec<Row> {
        let mut rows = Vec::new();
        let keys: &[Choice] = match self.page() {
            Game => &[View, Brake, Workshop, Inspect, Steel],
            Aim => &[Cursor, CursorSize, CursorLabels],
            Quality => &[
                Target,
                Priority,
                Load,
                Thermal,
                Sensitivity,
                Min,
                Max,
                RayQuality,
                RayPreview,
                Poco,
            ],
            Page::Shadows => &[Shadows, Azimuth, Elevation, Radius, Pcss, Temporal],
            Page::Materials => &[
                Materials,
                Normals,
                Effect(1),
                Effect(2),
                Effect(4),
                Effect(8),
                Local,
                RayReflection,
                Intensity,
                ResetLocal,
            ],
            Sky => &[Atmosphere, Clouds, Wind, Haze, Ambient, ResetSky],
            Lighting => &[
                Bounce,
                RayGi,
                BouncePower,
                Contact,
                RayAo,
                ContactPower,
                ResetLight,
            ],
            Movement => &[Gait, FootPlacement],
            Interface => &[
                Scale,
                Setting(0),
                Setting(10),
                Setting(11),
                Setting(12),
                Setting(13),
                ResetUi,
                Reset,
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
            Interface if state.mode == Mode::K3 => {
                rows.push(Row::new(Aim.title(), state.value(Cursor), Open(Aim)))
            }
            Game if state.mode == Mode::K3 => {
                rows.push(Row::new("Движение", String::new(), Open(Movement)))
            }
            Sections => {
                for root in ROOTS {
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
                    row.enabled = state.mode == Mode::K3 || !c.k3();
                    rows.push(row);
                }
            }
            Tests => {
                for (i, &c) in TESTS.iter().enumerate() {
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
                rows.push(Row::new("Подтвердить", String::new(), Apply(c)));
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
                | Scale | CursorSize | CursorLabels | RayQuality => Open(Pick(c)),
                _ => Apply(c),
            };
            let mut row = Row::new(c.name(), state.value(c), action);
            row.enabled = (state.mode == Mode::K3 || !c.k3()) && (c != Brake || state.resting);
            if c == RayPreview {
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
        let color = if active || self.press.is_some_and(|p| p.2 == action && !p.4) {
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
        self.hits.push(Hit { a, b, action });
    }
    pub fn render(&mut self, font: &mut Font, l: Layout, state: State) {
        self.hits.clear();
        font.vertices.clear();
        let dp = l.dp;
        let scale = [1., 1.15, 1.30][state.settings.scale];
        let normal = 16. * dp * scale;
        let small = 14. * dp * scale;
        let title = 20. * dp * scale;
        let gap = 8. * dp;
        let padding = 16. * dp;
        let a = l.safe_min + vec2(padding, gap);
        let b = l.safe_max - vec2(padding, gap);
        let width = b.x - a.x;
        let header = 48. * dp;
        let h = if state.settings.scale == 2 {
            64. * dp
        } else {
            56. * dp
        };
        self.row = h + gap;
        font.rect(l, Vec2::ZERO, l.screen, BG, 0., 0.88);
        font.rect(l, l.safe_min, l.safe_max, BG, 12. * dp, 0.98);
        let mut x = a.x;
        let page = self.page();
        let report = matches!(page, Report | Log);
        let back = self.stack.len() > 1;
        if back {
            let end = a + vec2(56. * dp, header);
            self.button(font, l, a, end, "←", Action::Back, false, title);
            x = end.x + gap;
        }
        let close = if report {
            "Закрыть"
        } else {
            "Продолжить"
        };
        let w = normal * 0.6 * close.chars().count() as f32 + padding * 2.;
        let end = vec2(b.x, a.y + header);
        let start = vec2(b.x - w, a.y);
        self.button(
            font,
            l,
            start,
            end,
            close,
            if report { Action::Back } else { Action::Close },
            true,
            normal,
        );
        let mut right = start.x - gap;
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
        let heading = if state.error {
            "Ошибка записи"
        } else {
            page.title()
        };
        let max_chars = ((right - x) / (title * 0.6)).floor() as usize;
        let heading = if heading.chars().count() > max_chars && report {
            "Отчёт"
        } else {
            heading
        };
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
        let top = a.y + header + gap;
        let mut left = a.x;
        let tabs = !self.small && !report;
        if tabs {
            let tab_width = (normal * 0.6 * 11. + padding * 2.).max(width * 0.25);
            let tab_h = ((b.y - top + gap) / 5. - gap).min(h);
            for (i, p) in ROOTS.into_iter().enumerate() {
                let pos = vec2(left, top + i as f32 * (tab_h + gap));
                self.button(
                    font,
                    l,
                    pos,
                    pos + vec2(tab_width, tab_h),
                    p.title(),
                    Open(p),
                    self.stack.first() == Some(&p),
                    normal,
                );
            }
            left += tab_width + padding;
        }
        let area = vec2(b.x - left, b.y - top);
        self.region = (vec2(left, top), b);
        let step = if page == Log { small * 1.35 } else { self.row };
        self.row = step;
        let columns = ((area.x - 2. * padding - gap) / (small * 0.6))
            .floor()
            .max(1.) as usize;
        let rows = self.rows(state, columns);
        self.visible = if page == Log {
            (area.y / step).floor() as usize
        } else {
            ((area.y + gap) / step).floor() as usize
        }
        .max(1);
        self.max = rows.len().saturating_sub(self.visible);
        let offset = self.offset().min(self.max);
        self.scroll(offset);
        let right = b.x - if self.max > 0 { gap * 1.5 } else { 0. };
        if self.max > 0 {
            let bar = area.y * (self.visible as f32 / rows.len() as f32);
            let y = top + (area.y - bar) * offset as f32 / self.max as f32;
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
        for (i, r) in rows.iter().skip(offset).take(self.visible).enumerate() {
            let y = top + i as f32 * step;
            let a = vec2(left, y);
            let b = vec2(right, y + if page == Log { step } else { h });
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
            let pressed = self.press.is_some_and(|p| p.2 == r.action && !p.4);
            let active = r.selected || pressed;
            let color = if active { TEAL } else { PANEL };
            font.rect(l, a, b, color, 10. * dp, if r.enabled { 1. } else { 0.55 });
            let fg = if active {
                BG
            } else if r.enabled {
                INK
            } else {
                MUTED
            };
            let mut end = b.x - padding;
            let mut value = r.value.as_str();
            let numeric = matches!(
                r.action,
                Apply(Clouds | Haze | Ambient | Min | Max | Intensity | BouncePower | ContactPower)
            );
            if numeric && r.enabled {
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
            } else if r.enabled && r.action != Ignore {
                self.hits.push(Hit {
                    a,
                    b,
                    action: r.action,
                });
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
    pub fn center(&mut self, action: Action) -> Option<Vec2> {
        self.hits
            .iter()
            .find(|h| h.action == action)
            .map(|h| (h.a + h.b) * 0.5)
    }
    pub fn reveal(&mut self, action: Action, state: State) -> bool {
        if let Some(i) = self.rows(state, 70).iter().position(|v| {
            (v.action == action || matches!((v.action,action),(Apply(c),Step(d,_)) if c==d))
                && v.enabled
        }) {
            self.scroll(i);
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
                };
                let mut nav = Navigation::default();
                nav.open(l);
                assert_eq!(nav.page() == Sections, dp == 1.);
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
                    for offset in 0..=nav.max {
                        nav.scroll(offset);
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
                            | ContactPower),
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
    let l = Layout::new(vec2(640., 320.), Vec2::ZERO, Vec2::ZERO).density(1.);
    let state = State {
        settings: Settings::default(),
        mode: Mode::K3,
        sun: Sun::default(),
        profile: Profile::B,
        resting: true,
        error: false,
    };
    let mut font = Font::default();
    nav.open(l);
    nav.go(Tests);
    nav.render(&mut font, l, state);
    let p = nav.center(Open(Test(Verify))).unwrap();
    nav.touch(l, Touch::Down, 1, p);
    nav.touch(l, Touch::Down, 2, p);
    assert_eq!(nav.touch(l, Touch::Up, 2, p), None);
    nav.touch(l, Touch::Move, 1, p - Vec2::Y * 240.);
    assert_eq!(nav.touch(l, Touch::Up, 1, p), None);
    let offset = nav.offset();
    assert!(offset > 0);
    nav.render(&mut font, l, state);
    let p = nav.center(Open(Test(Long60))).unwrap();
    nav.touch(l, Touch::Down, 1, p);
    nav.touch(l, Touch::Cancel, 1, p);
    assert_eq!(nav.touch(l, Touch::Up, 1, p), None);
    nav.go(Test(Long60));
    assert!(nav.back());
    assert_eq!(nav.offset(), offset);
    assert!(nav.back());
    assert_eq!(nav.page(), Sections);
    assert!(!nav.back());
}
