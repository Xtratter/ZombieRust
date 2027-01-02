use super::settings::{OPACITIES, SIZES, Settings};
use crate::{
    input::{Action, Layout},
    scene::Vertex,
};
use glam::{Vec2, Vec3, vec2, vec3};
pub const INK: Vec3 = vec3(0.949, 0.965, 0.98);
pub const MUTED: Vec3 = vec3(0.718, 0.78, 0.835);
pub const BG: Vec3 = vec3(0.063, 0.094, 0.125);
pub const PANEL: Vec3 = vec3(0.106, 0.161, 0.208);
const QUAD: [Vec2; 6] = [
    Vec2::ZERO,
    Vec2::X,
    Vec2::ONE,
    Vec2::ZERO,
    Vec2::ONE,
    Vec2::Y,
];

fn index(ch: char) -> usize {
    match ch {
        ' '..='~' => ch as usize - 32,
        'А'..='я' => 95 + ch as usize - 'А' as usize,
        _ => "Ёё°−…→←×·«»‹›"
            .chars()
            .position(|v| v == ch)
            .map_or(31, |i| 159 + i),
    }
}

pub struct Font {
    glyphs: [Vec2; 256],
    pub clip_y: Option<(f32, f32)>,
    pub vertices: Vec<Vertex>,
}
impl Default for Font {
    fn default() -> Self {
        Self {
            glyphs: std::array::from_fn(|i| vec2((i % 32) as f32 / 32., (i / 32) as f32 / 16.)),
            clip_y: None,
            vertices: Vec::with_capacity(4800),
        }
    }
}
impl Font {
    pub fn rect(&mut self, l: Layout, mut a: Vec2, mut b: Vec2, color: Vec3, r: f32, alpha: f32) {
        if let Some((top, bottom)) = self.clip_y {
            a.y = a.y.max(top);
            b.y = b.y.min(bottom);
        }
        if b.y <= a.y || b.x <= a.x {
            return;
        }
        let size = b - a;
        let r = r.min(size.min_element() * 0.5);
        for uv in QUAD {
            let p = (a + size * uv) / l.screen * 2. - Vec2::ONE;
            let d = size * 0.5;
            self.vertices
                .push(Vertex::panel(p, color, d.extend(r), alpha));
        }
    }
    pub fn text(
        &mut self,
        l: Layout,
        mut p: Vec2,
        sp: f32,
        text: &str,
        color: Vec3,
        bold: bool,
        alpha: f32,
    ) {
        let step = sp * 0.60;
        let size = vec2(sp * 2. / 3., sp * 4. / 3.);
        let y = p.y - size.y * 0.5;
        let (top, bottom) = self.clip_y.map_or((0., 1.), |(top, bottom)| {
            (
                ((top - y) / size.y).max(0.),
                ((bottom - y) / size.y).min(1.),
            )
        });
        if bottom <= top {
            return;
        }
        for ch in text.chars() {
            if ch != ' ' {
                let origin = self.glyphs[index(ch)] + vec2(0., if bold { 0.5 } else { 0. });
                let pos = vec2(p.x - sp / 30., y);
                for uv in QUAD {
                    let uv = vec2(uv.x, top + (bottom - top) * uv.y);
                    let v = (pos + size * uv) / l.screen * 2. - Vec2::ONE;
                    self.vertices.push(Vertex::glyph(
                        v,
                        origin + uv * vec2(1. / 32., 1. / 16.),
                        color,
                        alpha,
                    ));
                }
            }
            p.x += step;
        }
    }
    pub fn cursor(&mut self, l: Layout, diameter: f32, label: Option<&str>, scale: usize) {
        let center = l.screen * 0.5;
        let radius = diameter * l.dp * 0.5;
        self.rect(
            l,
            center - Vec2::splat(radius + l.dp),
            center + Vec2::splat(radius + l.dp),
            BG,
            radius + l.dp,
            0.96,
        );
        self.rect(
            l,
            center - Vec2::splat(radius),
            center + Vec2::splat(radius),
            INK,
            radius,
            1.,
        );
        if let Some(label) = label {
            let sp = 12. * l.dp * [1., 1.15, 1.30][scale];
            let line = vec2(center.x, center.y + radius + sp * 1.35);
            let half = vec2(
                label.chars().count() as f32 * sp * 0.30 + 6. * l.dp,
                sp * 0.76,
            );
            self.rect(l, line - half, line + half, BG, 5. * l.dp, 0.85);
            self.text(
                l,
                line - Vec2::X * (half.x - 6. * l.dp),
                sp,
                label,
                INK,
                false,
                1.,
            );
        }
    }

    pub fn render(&mut self, l: Layout, s: Settings, text: &str) {
        self.vertices.clear();
        if text.is_empty() {
            return;
        }
        let top = l.center(Action::Reset).y + l.radius(Action::Reset) + 8. * l.dp;
        let bottom = l.safe_max.y - l.unit * 0.19 - l.stick_radius() - 8. * l.dp;
        let lines = text.lines().count().max(1) as f32;
        let cols = text
            .lines()
            .map(|line| line.chars().count())
            .max()
            .unwrap_or(1) as f32;
        let sp = (SIZES[s.size] * l.dp).min((bottom - top) / (1.31 * lines + 0.6));
        if sp <= 0. {
            return;
        }
        let h = sp * 1.31;
        let size = vec2(cols * sp * 0.60 + sp, lines * h + 0.6 * sp);
        let start = vec2(
            l.safe_min.x,
            top + (bottom - top - size.y) * s.position as f32 * 0.5,
        );
        let alpha = OPACITIES[s.opacity];
        self.rect(l, start, start + size, BG, 10. * l.dp, alpha * 0.86);
        for (i, line) in text.lines().enumerate() {
            self.text(
                l,
                start + vec2(sp * 0.5, 0.3 * sp + h * (i as f32 + 0.5)),
                sp,
                line,
                INK,
                i == 0,
                alpha,
            );
        }
    }
    pub fn button(&mut self, l: Layout, a: Vec2, b: Vec2, text: &str, color: Vec3) {
        self.rect(l, a, b, color, 10. * l.dp, 0.96);
        let sp = (16. * l.dp).min((b.x - a.x - 12. * l.dp) / (text.chars().count() as f32 * 0.6));
        self.text(
            l,
            vec2(a.x + 6. * l.dp, (a.y + b.y) * 0.5),
            sp,
            text,
            INK,
            true,
            1.,
        );
    }
}
#[test]
fn glyphs_are_cached_and_fit_between_controls() {
    let l = Layout::new(vec2(2400., 1080.), vec2(180., 40.), vec2(2230., 1000.));
    let mut font = Font::default();
    let mut s = Settings::default();
    for size in 0..3 {
        for pos in 0..3 {
            s.size = size;
            s.position = pos;
            font.render(l, s, "FPS SUBMIT    60.0\nCPU APP       3.1%");
            assert!(font.vertices.iter().all(|v| {
                let p =
                    (Vec2::from_array([v.position[0], v.position[1]]) + Vec2::ONE) * l.screen * 0.5;
                p.x >= l.safe_min.x - 0.01
                    && p.y > l.center(Action::Reset).y + l.radius(Action::Reset)
                    && p.y < l.safe_max.y - l.unit * 0.19 - l.stick_radius()
            }));
        }
    }
    assert!(font.vertices.len() < font.vertices.capacity());
}
#[test]
fn atlas_both_weights() {
    let pixels = include_bytes!(concat!(env!("OUT_DIR"), "/atlas.r8"));
    for ch in "ЁёАя°%−.«»0123456789".chars() {
        for weight in [0, 8] {
            let i = index(ch);
            let start = (i / 32 + weight) * 64 * 1024 + i % 32 * 32;
            assert!((0..64).any(|y| {
                pixels[start + y * 1024..start + y * 1024 + 32]
                    .iter()
                    .any(|&v| v > 150)
            }));
        }
    }
}
