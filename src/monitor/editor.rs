use super::font::{BG, Font, INK, PANEL};
use crate::input::{Action, BUTTONS, HudPreset, Layout, Touch};
use glam::{Vec2, vec2, vec3};

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Smaller,
    Larger,
    Clearer,
    Darker,
    Reset,
    Save,
    Cancel,
}

#[derive(Clone, Copy)]
enum Press {
    Control(Tool),
    Moving(Action, Vec2),
}

pub enum Result {
    Pending,
    Saved(HudPreset),
    Cancelled,
}

pub struct Editor {
    preset: HudPreset,
    selected: Action,
    press: Option<(i32, Press)>,
    blocked: bool,
}

impl Editor {
    pub fn new(preset: HudPreset) -> Self {
        Self {
            preset,
            selected: Action::Info,
            press: None,
            blocked: false,
        }
    }

    pub fn cancel_touch(&mut self) {
        self.press = None;
    }

    fn bar(&self, layout: Layout) -> (Vec2, Vec2, usize) {
        let l = layout.with_hud(self.preset);
        let dp = l.dp;
        let width = l.safe_max.x - l.safe_min.x;
        let columns = if width >= 374. * dp { 7 } else { 4 };
        let w = (width * 0.72)
            .max((columns as f32 * 52. + 10.) * dp)
            .min(width);
        let height = (28. + 48. * 7usize.div_ceil(columns) as f32) * dp;
        let x = (l.safe_min.x + l.safe_max.x - w) * 0.5;
        let top = vec2(x, l.safe_min.y);
        let bottom = vec2(x, l.safe_max.y - height);
        let overlap = |a: Vec2| {
            let b = a + vec2(w, height);
            BUTTONS
                .iter()
                .filter(|&&key| {
                    let center = l.center(key);
                    let nearest = center.max(a).min(b);
                    center.distance(nearest) < l.radius(key) + 2. * dp
                })
                .count()
        };
        let origin = if overlap(top) <= overlap(bottom) {
            top
        } else {
            bottom
        };
        (origin, origin + vec2(w, height), columns)
    }

    fn tools(&self, layout: Layout) -> [(Tool, Vec2, Vec2); 7] {
        let (bar, end, columns) = self.bar(layout);
        let dp = layout.dp;
        let h = 48. * dp;
        let width = (end.x - bar.x) / columns as f32;
        [
            Tool::Cancel,
            Tool::Smaller,
            Tool::Larger,
            Tool::Clearer,
            Tool::Darker,
            Tool::Reset,
            Tool::Save,
        ]
        .map(|tool| {
            let index = tool.column();
            let a = bar
                + vec2(
                    (index % columns) as f32 * width,
                    28. * dp + (index / columns) as f32 * h,
                );
            (tool, a, a + vec2(width, h))
        })
    }

    fn edit(&mut self, layout: Layout, next: HudPreset, selected: Action) {
        let l = layout.with_hud(next);
        let point = l.center(selected);
        self.blocked = BUTTONS.into_iter().any(|other| {
            other != selected
                && l.center(other).distance(point)
                    < l.radius(other) + l.radius(selected) + 2. * l.dp
        });
        if !self.blocked {
            self.preset = next;
        }
    }

    pub fn touch(&mut self, layout: Layout, event: Touch, id: i32, pos: Vec2) -> Result {
        let hit = self
            .tools(layout)
            .into_iter()
            .find(|&(_, a, b)| pos.cmpge(a).all() && pos.cmple(b).all());
        match event {
            Touch::Cancel => self.cancel_touch(),
            Touch::Down if self.press.is_none() => {
                if let Some((tool, _, _)) = hit {
                    self.press = Some((id, Press::Control(tool)));
                } else {
                    let l = layout.with_hud(self.preset);
                    if let Some(action) = BUTTONS
                        .into_iter()
                        .find(|&action| l.center(action).distance(pos) <= l.radius(action))
                    {
                        self.selected = action;
                        self.press = Some((id, Press::Moving(action, l.center(action) - pos)));
                    }
                }
            }
            Touch::Move | Touch::Up if self.press.is_some_and(|(owner, _)| owner == id) => {
                let (_, active) = self.press.unwrap();
                if matches!(event, Touch::Up) {
                    self.press = None;
                }
                let index = self.selected as usize;
                match active {
                    Press::Moving(action, offset) => {
                        let mut next = self.preset;
                        let normalized = ((pos + offset - layout.safe_min)
                            / (layout.safe_max - layout.safe_min))
                            .clamp(Vec2::ZERO, Vec2::ONE);
                        next.buttons[index].origin = [
                            (normalized.x * 1000.).round() as u16,
                            (normalized.y * 1000.).round() as u16,
                        ];
                        self.edit(layout, next, action);
                    }
                    Press::Control(tool)
                        if matches!(event, Touch::Up)
                            && hit.is_some_and(|(hit, _, _)| hit == tool) =>
                    {
                        let mut next = self.preset;
                        let b = &mut next.buttons[index];
                        match tool {
                            Tool::Reset => {
                                self.preset = HudPreset::default();
                                self.blocked = false;
                            }
                            Tool::Save => return Result::Saved(self.preset),
                            Tool::Cancel => return Result::Cancelled,
                            Tool::Smaller => {
                                b.size = b.size.saturating_sub(1);
                                self.edit(layout, next, self.selected);
                            }
                            Tool::Larger => {
                                b.size = (b.size + 1).min(4);
                                self.edit(layout, next, self.selected);
                            }
                            Tool::Clearer => {
                                self.preset.buttons[index].opacity = b.opacity.saturating_sub(1)
                            }
                            Tool::Darker => {
                                self.preset.buttons[index].opacity = (b.opacity + 1).min(4)
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Result::Pending
    }

    pub fn draw(&self, font: &mut Font, layout: Layout) {
        let l = layout.with_hud(self.preset);
        font.vertices.clear();
        let dp = l.dp;
        let accent = vec3(1., 0.70, 0.24);
        for action in BUTTONS {
            let at = l.center(action);
            let r = l.radius(action);
            let selected = action == self.selected;
            font.rect(
                l,
                at - Vec2::splat(r + dp),
                at + Vec2::splat(r + dp),
                if selected { accent } else { PANEL },
                r + dp,
                if selected { 0.9 } else { 0.50 },
            );
            font.rect(
                l,
                at - Vec2::splat(r),
                at + Vec2::splat(r),
                BG,
                r,
                l.opacity(action),
            );
            let label = match action {
                Action::Sprint => "Спринт",
                Action::Jump => "Прыжок",
                Action::Crouch => "Присесть",
                Action::Reset => "Сброс",
                Action::Info => "Меню",
                Action::Camera => "Камера",
            };
            let sp = (16. * dp).min(3. * r / label.chars().count() as f32);
            font.text(
                l,
                at - vec2(sp * label.chars().count() as f32 * 0.30, 0.),
                sp,
                label,
                INK,
                selected,
                1.,
            );
        }
        let (a, b, _) = self.bar(l);
        font.rect(l, a, b, BG, 6. * dp, 0.94);
        let label = if self.blocked {
            "Кнопкам нужно больше места"
        } else {
            "Перетащите или настройте кнопку"
        };
        let sp = (14. * dp).min((b.x - a.x - 12. * dp) / (0.6 * label.chars().count() as f32));
        font.text(
            l,
            a + vec2(8., 14.) * dp,
            sp,
            label,
            if self.blocked { accent } else { INK },
            true,
            1.,
        );
        for (tool, a, b) in self.tools(l) {
            let label = match tool {
                Tool::Cancel => "Назад",
                Tool::Smaller => "Размер −",
                Tool::Larger => "Размер +",
                Tool::Clearer => "Альфа −",
                Tool::Darker => "Альфа +",
                Tool::Reset => "Сброс",
                Tool::Save => "Сохранить",
            };
            font.rect(
                l,
                a + vec2(3., 6.) * dp,
                b - vec2(3., 6.) * dp,
                if tool == Tool::Save { accent } else { PANEL },
                6. * dp,
                0.95,
            );
            let sp = (13. * dp).min((b.x - a.x - 8. * dp) / (0.6 * label.chars().count() as f32));
            font.text(
                l,
                vec2(a.x + 4. * dp, (a.y + b.y) * 0.5),
                sp,
                label,
                if tool == Tool::Save { BG } else { INK },
                true,
                1.,
            );
        }
    }
}

impl Tool {
    fn column(self) -> usize {
        match self {
            Self::Cancel => 0,
            Self::Smaller => 1,
            Self::Larger => 2,
            Self::Clearer => 3,
            Self::Darker => 4,
            Self::Reset => 5,
            Self::Save => 6,
        }
    }
}

#[test]
fn editor_keeps_menu_access_and_returns_only_committed_layout() {
    let l = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO).density(2.75);
    let mut editor = Editor::new(HudPreset::default());
    let (a, b, _) = editor.bar(l);
    for button in BUTTONS {
        let point = l.center(button);
        assert!(point.distance(point.max(a).min(b)) >= l.radius(button));
    }
    let original = l.center(Action::Info);
    let target = l.safe_min + (l.safe_max - l.safe_min) * vec2(0.65, 0.65);
    editor.touch(l, Touch::Down, 1, original);
    editor.touch(l, Touch::Move, 1, target);
    editor.touch(l, Touch::Up, 1, target);
    let selected = l.with_hud(editor.preset).center(Action::Info);
    assert!(selected.distance(target) < 3.);
    let jump = l.center(Action::Jump);
    editor.touch(l, Touch::Down, 1, selected);
    editor.touch(l, Touch::Up, 1, jump);
    assert!(editor.blocked);
    assert_eq!(l.with_hud(editor.preset).center(Action::Info), selected);
    let mut input = crate::input::Input::default();
    input.touch(l.with_hud(editor.preset), Touch::Down, 1, selected);
    assert!(input.info);
    assert_eq!(
        HudPreset::parse(&editor.preset.encode()),
        Some(editor.preset)
    );
    let (_, a, b) = editor.tools(l)[6];
    let save = (a + b) * 0.5;
    editor.touch(l, Touch::Down, 4, save);
    assert!(matches!(
        editor.touch(l, Touch::Up, 4, save),
        Result::Saved(_)
    ));
}
