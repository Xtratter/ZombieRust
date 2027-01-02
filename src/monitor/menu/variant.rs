use super::*;

const TABS: [(Page, &str); 4] = [
    (Game, "01 Игра"),
    (Graphics, "02 Графика"),
    (Interface, "03 Интерфейс"),
    (Page::Tools, "04 Инструменты"),
];
const ROOTS: [Page; 4] = [Game, Graphics, Interface, Page::Tools];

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
        if self.stack.iter().all(|p| *p != Graphics) {
            return top;
        }
        let h = 48. * l.dp;
        let gap = 6. * l.dp;
        let width = (right - left - 2. * gap) / 3.;
        let selected = self
            .active_method
            .unwrap_or_else(|| state.settings.method());
        if state.mode == Mode::K3 {
            for method in RenderMethod::ALL {
                let i = method as usize;
                let x = left + i as f32 * (width + gap);
                let label = method.label();
                let text = sp.min((width - gap) / (label.len() as f32 * 0.6));
                self.button(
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
                let mut rows = vec![
                    tile(Quality, state.value(Target)),
                    tile(Lighting, format!("Shadows · {}", state.value(Shadows))),
                    tile(Page::Materials, state.value(Materials)),
                    tile(
                        Page::Particles,
                        match (s.particles.smoke, s.particles.dust) {
                            (true, true) => "Дым и пыль",
                            (true, false) => "Дым",
                            (false, true) => "Пыль",
                            (false, false) => "Выкл.",
                        }
                        .into(),
                    ),
                ];
                if state.mode == Mode::K3 {
                    match self.active_method.unwrap_or_else(|| s.method()) {
                        RenderMethod::Rasterization => {}
                        RenderMethod::Hybrid => {
                            rows.push(tile(Page::Ray, "Shadows, Reflections, AO, GI".into()))
                        }
                        RenderMethod::Path => {
                            rows.push(tile(Page::RenderMethod, state.value(PtResolution)))
                        }
                    }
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
            Page::RenderMethod => {
                let mut rows = [PtResolution, PtSamples, PtBounces, PtLimit]
                    .into_iter()
                    .map(|c| Row::new(c.name(), state.value(c), Open(Pick(c))))
                    .collect::<Vec<_>>();
                rows.extend([PtDenoise, PtAccumulate, PtPixels, PtFreeze, PtReset].map(item));
                rows
            }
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
                Row::new("Shadows", state.value(Shadows), Open(Pick(Shadows))),
                item(Atmosphere),
                Row::new("Положение солнца", String::new(), Open(Page::Shadows)),
                tile(Sky, "Дополнительные параметры неба".into()),
            ],
            Page::Shadows => vec![
                Row::new(Azimuth.name(), state.value(Azimuth), Open(Pick(Azimuth))),
                Row::new(Radius.name(), state.value(Radius), Open(Pick(Radius))),
                item(Elevation),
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
            BG
        } else if row.enabled {
            INK
        } else {
            MUTED
        };
        let x = a.x + 12. * l.dp;
        let center = (a.y + b.y) * 0.5;
        let columns = ((b.x - x - 8. * l.dp) / (sp * 0.6)).floor().max(1.) as usize;
        let title = wrap(&row.name, columns);
        f.text(l, vec2(x, center - 10. * l.dp), sp, &title[0], fg, true, 1.);
        if !row.value.is_empty() {
            let columns = ((b.x - x - 8. * l.dp) / (small * 0.6)).floor().max(1.) as usize;
            let subtitle = wrap(&row.value, columns);
            f.text(
                l,
                vec2(x, center + 11. * l.dp),
                small,
                &subtitle[0],
                if active { BG } else { MUTED },
                false,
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
        let w = 44. * l.dp;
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
            if on { TEAL } else { MUTED },
            radius,
            0.78,
        );
        let state = self.switch_position(row.action, on);
        let x = x - (w - radius) + state * (w - 2. * radius);
        let knob = radius * 0.74;
        f.rect(
            l,
            vec2(x - knob, y - knob),
            vec2(x + knob, y + knob),
            BG,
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
