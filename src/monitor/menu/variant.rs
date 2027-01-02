use super::*;

const TABS: [(Page, &str); 4] = [
    (Game, "01 Игра"),
    (Graphics, "02 Графика"),
    (Interface, "03 Интерфейс"),
    (Page::Tools, "04 Инструменты"),
];
const ROOTS: [Page; 4] = [Game, Graphics, Interface, Page::Tools];

pub(super) const SELECTED: glam::Vec3 = glam::vec3(0.236, 0.187, 0.115);
const TRACK: glam::Vec3 = glam::vec3(0.043, 0.051, 0.063);
const RULE: glam::Vec3 = glam::vec3(0.276, 0.301, 0.328);

impl Navigation {
    pub(in crate::monitor) fn legacy(&self) -> bool {
        #[cfg(test)]
        return self.legacy;
        #[cfg(not(test))]
        false
    }

    pub(super) fn roots(&self) -> &'static [Page] {
        if self.legacy() { &LEGACY_ROOTS } else { &ROOTS }
    }

    pub(super) fn tab_label(&self, page: Page) -> &'static str {
        if !self.legacy()
            && let Some((_, label)) = TABS.iter().find(|(p, _)| *p == page)
        {
            label
        } else {
            page.title()
        }
    }

    pub(super) fn variant_shell(
        &mut self,
        f: &mut Font,
        l: Layout,
        state: State,
        sp: f32,
    ) -> (Vec2, Vec2) {
        let dp = l.dp;
        let outer = l.safe_min + vec2(5., 6.) * dp;
        let end = l.safe_max - vec2(5., 6.) * dp;
        let gap = 14. * dp;
        let pad = 13. * dp;
        f.rect(l, Vec2::ZERO, l.screen, BG, 0., 0.19);
        let mut x = outer.x;
        if !self.small {
            let width = ((end.x - outer.x) * 0.207).clamp(128. * dp, 205. * dp);
            let panel = vec2(outer.x + width, end.y);
            self.surface(f, l, outer, panel);
            let px = outer.x + pad;
            let separator = |f: &mut Font, y| {
                f.rect(l, vec2(px, y), vec2(panel.x - pad, y + dp), RULE, 0., 0.55)
            };
            let brand_sp = (sp * 1.16).min((width - 2. * pad) / 6.);
            f.text(
                l,
                vec2(px, outer.y + 24. * dp),
                brand_sp,
                "ZOMBIE",
                INK,
                true,
                1.,
            );
            f.text(
                l,
                vec2(px + 3.6 * brand_sp, outer.y + 24. * dp),
                brand_sp,
                "RUST",
                TEAL,
                true,
                1.,
            );
            separator(f, outer.y + 46. * dp);
            let tab_top = outer.y + 54. * dp;
            let available = (end.y - tab_top - 62. * dp) / ROOTS.len() as f32;
            let stride = available.clamp(48. * dp, 57. * dp);
            let tab_sp = sp.min((width - 32. * dp) / 8.6);
            for (i, &page) in ROOTS.iter().enumerate() {
                let top = tab_top + i as f32 * stride;
                let touch_a = vec2(outer.x + 7. * dp, top);
                let touch_b = vec2(panel.x - 7. * dp, top + 48. * dp);
                let action = Open(page);
                let active = self.stack.first() == Some(&page);
                let pressed = self
                    .press
                    .is_some_and(|p| p.action == action && !p.drag && !p.blocked);
                if active || pressed {
                    f.rect(
                        l,
                        touch_a + Vec2::Y * 4. * dp,
                        touch_b - Vec2::Y * 4. * dp,
                        SELECTED,
                        5. * dp,
                        1.,
                    );
                    if active {
                        f.rect(
                            l,
                            touch_a + vec2(1., 9.) * dp,
                            vec2(touch_a.x + 3. * dp, touch_b.y - 9. * dp),
                            TEAL,
                            dp,
                            1.,
                        );
                    }
                }
                let fg = if active { TEAL } else { INK };
                let y = top + 24. * dp;
                let number = ["01", "02", "03", "04"][i];
                f.text(
                    l,
                    vec2(px + 4. * dp, y),
                    tab_sp * 0.75,
                    number,
                    if active { TEAL } else { MUTED },
                    false,
                    1.,
                );
                f.text(
                    l,
                    vec2(px + 30. * dp, y),
                    tab_sp,
                    page.title(),
                    fg,
                    true,
                    1.,
                );
                self.add_hit(
                    f,
                    Hit {
                        a: touch_a,
                        b: touch_b,
                        action,
                    },
                    true,
                );
            }
            if end.y - tab_top >= (4. * 48. + 55.) * dp {
                separator(f, end.y - 60. * dp);
                f.text(
                    l,
                    vec2(px, end.y - 43. * dp),
                    tab_sp * 0.82,
                    "Активный режим",
                    MUTED,
                    false,
                    1.,
                );
                let mode = if state.mode == Mode::K2 {
                    RenderMethod::Rasterization
                } else {
                    self.active_method
                        .unwrap_or_else(|| state.settings.method())
                };
                let label = mode.label();
                let mode_sp = sp.min((width - 2. * pad) / (label.len() as f32 * 0.6));
                f.text(
                    l,
                    vec2(px, end.y - 22. * dp),
                    mode_sp,
                    label,
                    TEAL,
                    true,
                    1.,
                );
            }
            x = panel.x + gap;
        }
        let origin = vec2(x, outer.y);
        self.surface(f, l, origin, end);
        (origin + vec2(pad, 4. * dp), end - vec2(pad, 12. * dp))
    }

    fn surface(&self, f: &mut Font, l: Layout, a: Vec2, b: Vec2) {
        f.rect(l, a, b, RULE, 7. * l.dp, 0.58);
        f.rect(
            l,
            a + Vec2::splat(l.dp),
            b - Vec2::splat(l.dp),
            BG,
            6. * l.dp,
            0.96,
        );
    }

    pub(super) fn slim_button(
        &mut self,
        f: &mut Font,
        l: Layout,
        a: Vec2,
        b: Vec2,
        label: &str,
        action: Action,
        active: bool,
        sp: f32,
    ) {
        let pressed = self
            .press
            .is_some_and(|p| p.action == action && !p.drag && !p.blocked);
        let tint = if active {
            TEAL
        } else if pressed {
            SELECTED
        } else {
            PANEL
        };
        let inset = Vec2::Y * ((b.y - a.y - 34. * l.dp) * 0.5).max(0.);
        f.rect(l, a + inset, b - inset, tint, 5. * l.dp, 1.);
        let width = sp * 0.6 * label.chars().count() as f32;
        f.text(
            l,
            vec2((a.x + b.x - width) * 0.5, (a.y + b.y) * 0.5),
            sp,
            label,
            if active { BG } else { INK },
            true,
            1.,
        );
        self.add_hit(f, Hit { a, b, action }, true);
    }

    pub(super) fn breadcrumb(
        &self,
        f: &mut Font,
        l: Layout,
        at: Vec2,
        right: f32,
        sp: f32,
        error: bool,
    ) {
        let page = self.page();
        let root = self.stack.iter().copied().find(|p| ROOTS.contains(p));
        let current = if error {
            "Ошибка записи"
        } else if page == Graphics {
            "Категории"
        } else {
            page.title()
        };
        let prefix = root.filter(|_| !error && (page == Graphics || Some(page) != root));
        let total = current.chars().count() + prefix.map_or(0, |p| p.title().chars().count() + 5);
        let available = (right - at.x).max(1.);
        let size = sp.min(available / (0.6 * total.max(1) as f32));
        let mut x = at.x;
        if let Some(root) = prefix.filter(|_| size >= 11. * l.dp) {
            let label = root.title();
            f.text(l, at, size, label, MUTED, true, 1.);
            x += label.chars().count() as f32 * 0.6 * size + 8. * l.dp;
            f.text(
                l,
                vec2(x, at.y),
                size,
                if page == Graphics { "·" } else { "›" },
                TEAL,
                true,
                1.,
            );
            x += 16. * l.dp;
        }
        let size = sp.min((right - x).max(1.) / (0.6 * current.chars().count().max(1) as f32));
        if size >= 9. * l.dp {
            f.text(
                l,
                vec2(x, at.y),
                size,
                current,
                if error { TEAL } else { INK },
                true,
                1.,
            );
        }
    }

    pub(super) fn tile_slots(rows: &[Row], columns: usize) -> Vec<(usize, usize, usize)> {
        let (mut line, mut col) = (0, 0);
        rows.iter()
            .map(|row| {
                let span = if row.wide { columns } else { 1 };
                if col + span > columns {
                    line += 1;
                    col = 0;
                }
                let slot = (line, col, span);
                col += span;
                slot
            })
            .collect()
    }

    pub(super) fn variant_header(
        &mut self,
        font: &mut Font,
        l: Layout,
        state: State,
        left: f32,
        right: f32,
        top: f32,
        sp: f32,
    ) -> f32 {
        if self.page() != Graphics {
            return top;
        }
        let h = 48. * l.dp;
        let gap = 6. * l.dp;
        let width = (right - left - 2. * gap) / 3.;
        let selected = self
            .active_method
            .unwrap_or_else(|| state.settings.method());
        font.rect(
            l,
            vec2(left, top),
            vec2(right, top + h),
            TRACK,
            6. * l.dp,
            0.95,
        );
        if state.mode == Mode::K3 {
            for method in RenderMethod::ALL {
                let i = method as usize;
                let x = left + i as f32 * (width + gap);
                let label = method.label();
                let text = sp.min((width - gap) / (label.len() as f32 * 0.6));
                self.slim_button(
                    font,
                    l,
                    vec2(x, top),
                    vec2(x + width, top + h),
                    label,
                    Select(RenderChoice, i),
                    selected == method,
                    text,
                );
            }
        } else {
            font.text(
                l,
                vec2(left + gap, top + h * 0.5),
                sp,
                "Rasterization · К2",
                INK,
                true,
                1.,
            );
        }
        let mut y = top + h + gap;
        if !self.render_notice.is_empty() {
            let text = self.render_notice.lines().next().unwrap_or_default();
            let sp = sp.min((right - left - gap) / (text.chars().count().max(1) as f32 * 0.6));
            font.text(
                l,
                vec2(left + gap, y + 9. * l.dp),
                sp,
                text,
                TEAL,
                false,
                1.,
            );
            y += 22. * l.dp;
        }
        y
    }

    pub(super) fn category_footer(
        &mut self,
        f: &mut Font,
        l: Layout,
        top: Vec2,
        corner: Vec2,
        page: Page,
        sp: f32,
    ) -> f32 {
        let dp = l.dp;
        let width = corner.x - top.x;
        let sp = sp.min(width * 0.48 / 10.2);
        let y = corner.y - 48. * dp;
        let separator = y - 3. * dp;
        f.rect(
            l,
            vec2(top.x, separator),
            vec2(corner.x, separator + dp),
            RULE,
            0.,
            0.5,
        );
        let right = if page == Lighting {
            Page::LightingAdvanced
        } else {
            Page::PtAdvanced
        };
        let w = (sp * 12. + 12. * dp).min(width * 0.49);
        self.slim_button(
            f,
            l,
            vec2(top.x, y),
            vec2(top.x + w, corner.y),
            "‹  К категориям",
            Action::Back,
            false,
            sp,
        );
        self.slim_button(
            f,
            l,
            vec2(corner.x - w, y),
            corner,
            "+  Дополнительно",
            Open(right),
            false,
            sp,
        );
        separator - 4. * dp
    }

    pub(super) fn draw_segments(
        &mut self,
        font: &mut Font,
        l: Layout,
        a: Vec2,
        b: Vec2,
        row: &Row,
        choice: Choice,
        picks: &[String],
        active: usize,
        sp: f32,
    ) {
        let start = a.x + (b.x - a.x) * 0.38;
        let width = (b.x - start - 8. * l.dp) / picks.len() as f32;
        let count = ((start - a.x - 20. * l.dp) / (sp * 0.6)).floor().max(1.) as usize;
        let lines = wrap(&row.name, count);
        let y = (a.y + b.y) * 0.5;
        for (i, label) in lines.iter().take(2).enumerate() {
            font.text(
                l,
                vec2(
                    a.x + 12. * l.dp,
                    y + (i as f32 - 0.5 * (lines.len().min(2) - 1) as f32) * sp,
                ),
                sp,
                label,
                INK,
                false,
                1.,
            );
        }
        for (i, label) in picks.iter().enumerate() {
            let left = start + i as f32 * width;
            let sp = sp.min((width - 7. * l.dp) / (label.chars().count().max(1) as f32 * 0.6));
            self.button(
                font,
                l,
                vec2(left, y - 24. * l.dp),
                vec2(left + width - 4. * l.dp, y + 24. * l.dp),
                label,
                Select(choice, i),
                i == active,
                sp,
            );
        }
    }

    pub(super) fn variant_rows(&self, state: State) -> Option<Vec<Row>> {
        let s = state.settings;
        let tile = |page: Page, detail: String| Row::new(page.title(), detail, Open(page));
        let span = |mut row: Row| {
            row.wide = true;
            row
        };
        let item = |c: Choice| Row::new(c.name(), state.value(c), Apply(c));
        Some(match self.page() {
            Game => vec![
                tile(
                    Movement,
                    if s.movement.enabled() {
                        "Настроено"
                    } else {
                        "По умолчанию"
                    }
                    .into(),
                ),
                {
                    let mut row = Row::new("Вид", "От третьего лица".into(), Apply(View));
                    row.enabled = false;
                    row
                },
            ],
            Graphics => {
                let mode = if state.mode == Mode::K2 {
                    RenderMethod::Rasterization
                } else {
                    self.active_method.unwrap_or_else(|| s.method())
                };
                let mut materials = tile(
                    Page::Materials,
                    if mode == RenderMethod::Path {
                        "Параметры поверхностей PT".into()
                    } else {
                        format!("{} · Normal Maps · IBL", state.value(Materials))
                    },
                );
                materials.name = "Материалы".into();
                let mut rows = vec![
                    tile(
                        Quality,
                        format!("{} / {}", state.value(QualityPreset), state.value(Target)),
                    ),
                    tile(Lighting, "Shadows, Sky, Sun".into()),
                ];
                if mode == RenderMethod::Path {
                    rows.push(span(materials));
                } else {
                    rows.push(materials);
                    rows.push(tile(
                        Page::Particles,
                        match (s.particles.smoke, s.particles.dust) {
                            (true, true) => "Дым и пыль · частицы",
                            (true, false) => "Дым · частицы",
                            (false, true) => "Пыль · частицы",
                            (false, false) => "Частицы и разрешение слоя",
                        }
                        .into(),
                    ));
                }
                match mode {
                    RenderMethod::Rasterization => {}
                    RenderMethod::Hybrid => rows.push(span(tile(
                        Page::Ray,
                        "Качество RT, Shadows, Reflections, AO и GI".into(),
                    ))),
                    RenderMethod::Path => rows.push(span(tile(
                        Page::RenderMethod,
                        "Разрешение, выборки и Denoise".into(),
                    ))),
                }
                rows
            }
            Quality => {
                let mut rows = vec![
                    Row::new(
                        QualityPreset.name(),
                        state.value(QualityPreset),
                        Open(Pick(QualityPreset)),
                    ),
                    Row::new(Target.name(), state.value(Target), Open(Pick(Target))),
                ];
                if let Some(status) = self
                    .thermal_status
                    .filter(|s| !matches!(*s, "NONE" | "LIGHT"))
                {
                    rows.push(Row::new("Температурное ограничение", status.into(), Ignore));
                }
                let hybrid = s.method() == RenderMethod::Hybrid;
                for (choice, label) in [
                    (Load, "Автонастройка под цель"),
                    (Thermal, "Защита при троттлинге"),
                ] {
                    let mut row = Row::new(label, state.value(choice), Apply(choice));
                    row.enabled = hybrid;
                    if !hybrid {
                        row.value = "Для Hybrid RT".into();
                    }
                    rows.push(row);
                }
                if hybrid {
                    rows.push(tile(Page::Advanced, "Настройки адаптации RT 009".into()));
                }
                rows
            }
            Page::Ray => {
                let mut rows = vec![
                    Row::new(
                        RayQuality.name(),
                        state.value(RayQuality),
                        Open(Pick(RayQuality)),
                    ),
                    Row::new("RT Shadows", state.value(RayShadow), Open(Pick(RayShadow))),
                ];
                for c in [RayReflection, RayAo, RayGi] {
                    let mut row = item(c);
                    if let Some(reason) = state.ray_unavailable(c) {
                        row.enabled = false;
                        row.value = reason.into();
                    }
                    rows.push(row);
                }
                rows.push(tile(Page::RayAdvanced, "PCSS, пределы, история".into()));
                rows
            }
            Page::RenderMethod => vec![
                Row::new(
                    PtResolution.name(),
                    state.value(PtResolution),
                    Open(Pick(PtResolution)),
                ),
                Row::new("Denoise", state.value(PtDenoise), Apply(PtDenoise)),
                item(PtAccumulate),
                Row::new(PtLimit.name(), state.value(PtLimit), Open(Pick(PtLimit))),
            ],
            Page::PtAdvanced => {
                let mut rows = vec![
                    tile(
                        Page::PtPreview,
                        "Сетка, spp и возврат к полному качеству".into(),
                    ),
                    Row::new(
                        PtSamples.name(),
                        state.value(PtSamples),
                        Open(Pick(PtSamples)),
                    ),
                    Row::new(
                        PtBounces.name(),
                        state.value(PtBounces),
                        Open(Pick(PtBounces)),
                    ),
                    item(PtStats),
                    item(PtPixels),
                    item(PtFreeze),
                    item(PtPaused),
                    item(PtReset),
                ];
                rows.extend(
                    self.path_details
                        .lines()
                        .flat_map(|line| wrap(line, 54))
                        .map(|line| Row::new(&line, String::new(), Ignore)),
                );
                rows
            }
            Page::PtPreview => vec![
                item(PtPreviewOn),
                Row::new(
                    PtPreviewResolution.name(),
                    state.value(PtPreviewResolution),
                    Open(Pick(PtPreviewResolution)),
                ),
                Row::new(
                    PtPreviewSamples.name(),
                    state.value(PtPreviewSamples),
                    Open(Pick(PtPreviewSamples)),
                ),
                item(PtPreviewAuto),
                Row::new(
                    PtPreviewDelay.name(),
                    state.value(PtPreviewDelay),
                    Open(Pick(PtPreviewDelay)),
                ),
            ],
            Page::Particles => {
                let mut rows = [Smoke, Dust, SmokePower, DustPower]
                    .into_iter()
                    .map(item)
                    .collect::<Vec<_>>();
                rows.push(Row::new(
                    "Количество частиц",
                    state.value(ParticleQuality),
                    Open(Pick(ParticleQuality)),
                ));
                let mut resolution = Row::new("Разрешение слоя", "Разрешение сцены".into(), Ignore);
                resolution.enabled = false;
                rows.push(resolution);
                rows
            }
            Interface => vec![
                tile(Aim, state.value(Cursor)),
                tile(Page::Appearance, "Текст, фон и переходы".into()),
                tile(Page::Hud, state.value(Setting(0))),
                tile(Page::HudEditor, "Размер и положение кнопок".into()),
            ],
            Page::Tools => vec![
                tile(Tests, "Быстрая проверка и материалы".into()),
                tile(Page::Diagnostics, "Рендер и экран".into()),
            ],
            Lighting => vec![
                item(RasterShadowSwitch),
                Row::new("Sky", state.value(Atmosphere), Apply(Atmosphere)),
                Row::new("Sun", state.value(Elevation), Apply(Elevation)),
                Row::new("Sun Azimuth", state.value(Azimuth), Open(Pick(Azimuth))),
            ],
            Page::LightingAdvanced => vec![
                Row::new("Профиль Shadows", state.value(Shadows), Open(Pick(Shadows))),
                Row::new(Radius.name(), state.value(Radius), Open(Pick(Radius))),
                tile(Sky, "Облака, ветер, дымка и рассеянный свет".into()),
            ],
            Page::Appearance => {
                let mut rows = vec![Row::new(
                    Scale.name(),
                    state.value(Scale),
                    Open(Pick(Scale)),
                )];
                rows.extend([RowSize, Blur, Grain, Animations].map(item));
                rows
            }
            Page::HudEditor => vec![item(EditHud)],
            Tests => {
                let mut rows = vec![item(Quick)];
                if self.material_wall {
                    rows.extend([MaterialPrevious, MaterialNext, MaterialReturn].map(item));
                } else {
                    rows.push(Row::new(
                        "Стена материалов",
                        String::new(),
                        Apply(MaterialNext),
                    ));
                }
                for row in &mut rows {
                    row.enabled = state.mode == Mode::K3;
                }
                rows
            }
            Page::Diagnostics => {
                let mut rows = vec![item(Diagnostics)];
                rows.extend(
                    self.device
                        .lines()
                        .flat_map(|line| wrap(line, 54))
                        .map(|line| Row::new(&line, String::new(), Ignore)),
                );
                rows
            }
            _ => return None,
        })
    }

    pub(super) fn draw_tile(
        &mut self,
        f: &mut Font,
        l: Layout,
        a: Vec2,
        b: Vec2,
        row: &Row,
        sp: f32,
        small: f32,
        active: bool,
    ) {
        let fg = if active {
            TEAL
        } else if row.enabled {
            INK
        } else {
            MUTED
        };
        let x = a.x + 12. * l.dp;
        let center = (a.y + b.y) * 0.5;
        let leading = x + 5. * l.dp;
        let width = b.x - leading - if row.wide { 105. * l.dp } else { 27. * l.dp };
        let title_size = sp * 0.94;
        let columns = (width / (title_size * 0.6)).floor().max(1.) as usize;
        let title = wrap(&row.name, columns);
        f.text(
            l,
            vec2(leading, center - 10. * l.dp),
            title_size,
            &title[0],
            fg,
            true,
            1.,
        );
        if !row.value.is_empty() {
            let size = small * 0.92;
            let columns = (width / (size * 0.6)).floor().max(1.) as usize;
            let subtitle = wrap(&row.value, columns);
            f.text(
                l,
                vec2(leading, center + 10. * l.dp),
                size,
                &subtitle[0],
                MUTED,
                false,
                1.,
            );
        }
        if matches!(row.action, Open(_)) {
            let label = if row.wide && matches!(row.action, Open(Page::Ray | Page::RenderMethod)) {
                "Настроить  ›"
            } else {
                "›"
            };
            let size = small * 0.94;
            let w = size * 0.6 * label.chars().count() as f32;
            f.text(
                l,
                vec2(b.x - w - 12. * l.dp, center),
                size,
                label,
                if row.enabled { TEAL } else { MUTED },
                true,
                1.,
            );
        }
        self.add_hit(
            f,
            Hit {
                a,
                b,
                action: row.action,
            },
            row.enabled,
        );
    }

    pub(super) fn toggle(&self, row: &Row, state: State) -> Option<bool> {
        match row.action {
            Apply(Atmosphere) => Some(state.settings.atmosphere.enabled),
            Apply(_) if row.value == "Вкл." => Some(true),
            Apply(_) if row.value == "Выкл." => Some(false),
            _ => None,
        }
    }

    pub(super) fn draw_toggle(
        &mut self,
        f: &mut Font,
        l: Layout,
        row: &Row,
        a: Vec2,
        b: Vec2,
        on: bool,
        sp: f32,
    ) {
        let y = (a.y + b.y) * 0.5;
        let x = b.x - 12. * l.dp;
        let w = 43. * l.dp;
        let h = 22. * l.dp;
        let radius = h / 2.;
        let text_x = a.x + 13. * l.dp;
        let columns = ((x - w - text_x - 8. * l.dp) / (0.6 * sp)).floor().max(1.) as usize;
        let lines = wrap(&row.name, columns);
        let detail = (lines.len() == 1)
            .then(|| help::brief_cost(row.action))
            .flatten();
        let top = if detail.is_some() || lines.len() > 1 {
            y - sp * 0.55
        } else {
            y
        };
        for (i, line) in lines.iter().take(2).enumerate() {
            f.text(
                l,
                vec2(text_x, top + i as f32 * sp),
                sp,
                line,
                if row.enabled { INK } else { MUTED },
                false,
                1.,
            );
        }
        if let Some(detail) = detail {
            f.text(
                l,
                vec2(text_x, y + sp * 0.53),
                sp * 0.78,
                &wrap(detail, columns)[0],
                MUTED,
                false,
                1.,
            );
        }
        f.rect(
            l,
            vec2(x - w, y - radius),
            vec2(x, y + radius),
            if on { TEAL } else { RULE },
            radius,
            1.,
        );
        let state = self.switch_position(row.action, on);
        let x = x - (w - radius) + state * (w - 2. * radius);
        let knob = radius * 0.74;
        f.rect(
            l,
            vec2(x - knob, y - knob),
            vec2(x + knob, y + knob),
            if on { BG } else { INK },
            knob,
            1.,
        );
        self.add_hit(
            f,
            Hit {
                a,
                b,
                action: row.action,
            },
            row.enabled,
        );
    }

    fn switch_position(&mut self, action: Action, value: bool) -> f32 {
        if !self.animate_switches {
            return f32::from(u8::from(value));
        }
        let now = Instant::now();
        let position = |switch: &Switch| {
            let time = (now.saturating_duration_since(switch.start).as_secs_f32() / 0.14).min(1.);
            let eased = time * time * (3. - 2. * time);
            switch.position + (f32::from(u8::from(switch.value)) - switch.position) * eased
        };
        if let Some(switch) = self
            .switches
            .iter_mut()
            .find(|switch| switch.action == action)
        {
            if switch.value != value {
                switch.position = position(switch);
                switch.value = value;
                switch.start = now;
            }
            position(switch)
        } else {
            let position = f32::from(u8::from(value));
            self.switches.push(Switch {
                action,
                value,
                position,
                start: now - Duration::from_millis(140),
            });
            position
        }
    }

    pub(super) fn slider(&self, action: Action, state: State) -> Option<(Choice, usize, usize)> {
        let choice = match action {
            Apply(c) | Open(Pick(c)) => c,
            _ => return None,
        };
        let s = state.settings;
        Some((
            choice,
            match choice {
                RowSize => usize::from(s.ui.rows),
                Blur => usize::from(s.ui.blur),
                Grain => usize::from(s.ui.grain),
                BodyPower => usize::from(s.movement.body_power - 1),
                SmokePower => usize::from(s.particles.smoke_power - 1),
                DustPower => usize::from(s.particles.dust_power - 1),
                _ => return None,
            },
            if choice == RowSize {
                2
            } else if matches!(choice, Blur | Grain) {
                4
            } else {
                3
            },
        ))
    }

    pub(super) fn draw_slider(
        &mut self,
        f: &mut Font,
        l: Layout,
        row: &Row,
        a: Vec2,
        b: Vec2,
        choice: Choice,
        current: usize,
        max: usize,
        left: f32,
        sp: f32,
    ) {
        let dp = l.dp;
        let y = (a.y + b.y) * 0.5;
        let x = a.x + 13. * dp;
        let right = b.x - 14. * dp;
        let columns = ((left - x - 8. * dp) / (0.6 * sp)).floor().max(1.) as usize;
        let title = wrap(&row.name, columns);
        for (i, line) in title.iter().take(2).enumerate() {
            f.text(
                l,
                vec2(
                    x,
                    y + (i as f32 - 0.5 * (title.len().min(2) - 1) as f32) * sp,
                ),
                sp,
                line,
                INK,
                false,
                1.,
            );
        }
        f.text(l, vec2(left, y - 10. * dp), sp, &row.value, TEAL, false, 1.);
        let track = y + 11. * dp;
        let marker = left + (right - left) * current as f32 / max as f32;
        f.rect(
            l,
            vec2(left, track - 2. * dp),
            vec2(right, track + 2. * dp),
            MUTED,
            2. * dp,
            0.68,
        );
        f.rect(
            l,
            vec2(left, track - 2. * dp),
            vec2(marker, track + 2. * dp),
            TEAL,
            2. * dp,
            1.,
        );
        f.rect(
            l,
            vec2(marker - 4. * dp, track - 5. * dp),
            vec2(marker + 4. * dp, track + 5. * dp),
            TEAL,
            4. * dp,
            1.,
        );
        self.help_hits.push((
            Hit {
                a,
                b,
                action: Apply(choice),
            },
            row.enabled,
        ));
        let step = (right - left) / max as f32;
        for i in 0..=max {
            let center = left + i as f32 * step;
            self.add_hit(
                f,
                Hit {
                    a: vec2((center - step * 0.5).max(left - 8. * dp), a.y),
                    b: vec2((center + step * 0.5).min(right + 8. * dp), b.y),
                    action: Action::Slide(choice, i),
                },
                row.enabled,
            );
        }
    }
}

#[test]
fn variant_b_categories_and_scale() {
    let mut font = Font::default();
    for scale in [0, 2] {
        let layout = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO).density(2.75);
        let state = State {
            settings: Settings {
                scale,
                ..Default::default()
            },
            mode: Mode::K3,
            profile: Profile::B,
            resting: true,
            error: false,
            pt_surface: None,
            sun: Sun::default(),
        };
        let mut nav = Navigation::default();
        nav.open(layout);
        nav.render(&mut font, layout, state);
        assert!(
            ROOTS
                .into_iter()
                .all(|page| nav.center(Open(page)).is_some())
        );
        assert!(nav.center(Apply(Brake)).is_none());
        assert!(nav.center(Open(Movement)).is_some());
        assert_eq!(nav.tile_columns, 2);
        nav.go(Movement);
        nav.render(&mut font, layout, state);
        assert!(nav.center(Apply(BodyMotion)).is_some());
        assert!(nav.center(Action::Slide(BodyPower, 2)).is_some());
        assert_eq!(nav.tile_columns, 1);
    }
}

#[test]
fn variant_rc2_full_width_tiles_touch_and_inertia_at_two_scales() {
    let l = Layout::new(vec2(2400., 1080.), vec2(95., 40.), vec2(2270., 1040.)).density(2.75);
    let mut font = Font::default();
    for scale in [0, 2] {
        let mut settings = Settings {
            scale,
            ..Default::default()
        };
        settings.use_method(RenderMethod::Hybrid);
        let mut state = State {
            settings,
            mode: Mode::K3,
            profile: Profile::B,
            resting: true,
            error: false,
            pt_surface: Some([2400, 1080]),
            sun: Sun::default(),
        };
        let mut nav = Navigation::default();
        nav.open(l);
        nav.go(Graphics);
        nav.render(&mut font, l, state);
        let ray = nav
            .hits
            .iter()
            .find(|h| h.action == Open(Page::Ray))
            .unwrap();
        let tile = nav.hits.iter().find(|h| h.action == Open(Quality)).unwrap();
        assert!(ray.b.x - ray.a.x > 1.9 * (tile.b.x - tile.a.x));
        for h in &nav.hits {
            let size = (h.b - h.a) / l.dp;
            assert!(size.y >= 48. - 0.1, "{:?}: {size:?}", h.action);
        }
        state.settings.use_method(RenderMethod::Path);
        nav.render(&mut font, l, state);
        let path = nav
            .hits
            .iter()
            .find(|h| h.action == Open(Page::RenderMethod))
            .unwrap();
        assert!((path.b.x - path.a.x) / l.dp > 430.);
        nav.go(Page::RenderMethod);
        nav.go(Pick(PtResolution));
        nav.render(&mut font, l, state);
        assert!(nav.max > 1.);
        let from = nav.region.0 + vec2(55., 215.);
        let now = Instant::now();
        nav.touch_at(l, Touch::Down, 1, from, now, true);
        nav.touch_at(
            l,
            Touch::Move,
            1,
            from - vec2(0., 110.),
            now + Duration::from_millis(48),
            true,
        );
        nav.touch_at(
            l,
            Touch::Up,
            1,
            from - vec2(0., 170.),
            now + Duration::from_millis(68),
            true,
        );
        let offset = nav.offset();
        nav.advance(now + Duration::from_millis(120));
        assert!(nav.offset() > offset && nav.offset() <= nav.max);
        nav.cancel();
        nav.scroll(0.);
        nav.render(&mut font, l, state);
        let target = nav.center(Select(PtResolution, 0)).unwrap();
        nav.touch_at(l, Touch::Down, 3, target, now, true);
        assert!(nav.hold_on_release(l, 3, target, now + Duration::from_millis(451)));
        assert!(nav.help.is_some());
        assert_eq!(
            nav.touch_at(
                l,
                Touch::Up,
                3,
                target,
                now + Duration::from_millis(475),
                true
            ),
            None
        );
    }
}
