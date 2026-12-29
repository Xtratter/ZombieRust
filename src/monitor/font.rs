// Матрицы 5 × 7. Один прямоугольник на символ, без текстур и внешних шрифтов.
use super::settings::{OPACITIES, SIZES, Settings};
use crate::{input::Layout, scene::Vertex};
use glam::{Vec2, vec2};

fn rows(ch: u8) -> [u8; 7] {
    match ch {
        b'A' => [14, 17, 17, 31, 17, 17, 17],
        b'B' => [30, 17, 17, 30, 17, 17, 30],
        b'C' => [14, 17, 16, 16, 16, 17, 14],
        b'D' => [30, 17, 17, 17, 17, 17, 30],
        b'E' => [31, 16, 16, 30, 16, 16, 31],
        b'F' => [31, 16, 16, 30, 16, 16, 16],
        b'G' => [14, 17, 16, 23, 17, 17, 15],
        b'H' => [17, 17, 17, 31, 17, 17, 17],
        b'I' => [14, 4, 4, 4, 4, 4, 14],
        b'J' => [7, 2, 2, 2, 2, 18, 12],
        b'K' => [17, 18, 20, 24, 20, 18, 17],
        b'L' => [16, 16, 16, 16, 16, 16, 31],
        b'M' => [17, 27, 21, 21, 17, 17, 17],
        b'N' => [17, 25, 21, 19, 17, 17, 17],
        b'O' => [14, 17, 17, 17, 17, 17, 14],
        b'P' => [30, 17, 17, 30, 16, 16, 16],
        b'Q' => [14, 17, 17, 17, 21, 18, 13],
        b'R' => [30, 17, 17, 30, 20, 18, 17],
        b'S' => [15, 16, 16, 14, 1, 1, 30],
        b'T' => [31, 4, 4, 4, 4, 4, 4],
        b'U' => [17, 17, 17, 17, 17, 17, 14],
        b'V' => [17, 17, 17, 17, 17, 10, 4],
        b'W' => [17, 17, 17, 21, 21, 21, 10],
        b'X' => [17, 17, 10, 4, 10, 17, 17],
        b'Y' => [17, 17, 10, 4, 4, 4, 4],
        b'Z' => [31, 1, 2, 4, 8, 16, 31],
        b'0' => [14, 17, 19, 21, 25, 17, 14],
        b'1' => [4, 12, 4, 4, 4, 4, 14],
        b'2' => [14, 17, 1, 2, 4, 8, 31],
        b'3' => [30, 1, 1, 14, 1, 1, 30],
        b'4' => [2, 6, 10, 18, 31, 2, 2],
        b'5' => [31, 16, 16, 30, 1, 1, 30],
        b'6' => [14, 16, 16, 30, 17, 17, 14],
        b'7' => [31, 1, 2, 4, 8, 8, 8],
        b'8' => [14, 17, 17, 14, 17, 17, 14],
        b'9' => [14, 17, 17, 15, 1, 1, 14],
        b'.' => [0, 0, 0, 0, 0, 6, 6],
        b'/' => [1, 2, 2, 4, 8, 8, 16],
        b'%' => [17, 2, 4, 8, 16, 0, 17],
        b'-' => [0, 0, 0, 31, 0, 0, 0],
        b'>' => [16, 8, 4, 2, 4, 8, 16],
        b'#' => [10, 10, 31, 10, 31, 10, 10],
        b':' => [0, 6, 6, 0, 6, 6, 0],
        b' ' => [0; 7],
        127 => [6, 9, 6, 0, 0, 0, 0],
        _ => [14, 17, 1, 2, 4, 0, 4],
    }
}

fn bits(ch: u8) -> [f32; 2] {
    let mut packed = 0u64;
    for (i, row) in rows(ch).into_iter().enumerate() {
        packed |= (row as u64) << (5 * i);
    }
    [(packed & 0x7fff) as f32, (packed >> 15) as f32]
}

pub struct Font {
    glyphs: [[f32; 2]; 128],
    pub vertices: Vec<Vertex>,
}

impl Default for Font {
    fn default() -> Self {
        Self {
            glyphs: std::array::from_fn(|i| bits(i as u8)),
            vertices: Vec::with_capacity(2400),
        }
    }
}

impl Font {
    pub fn render(&mut self, layout: Layout, settings: Settings, text: &str) {
        self.vertices.clear();
        let top = layout.center(crate::input::Action::Reset).y
            + layout.radius(crate::input::Action::Reset)
            + layout.unit * 0.025;
        let bottom =
            layout.safe_max.y - layout.unit * 0.19 - layout.stick_radius() - layout.unit * 0.025;
        let lines = text.lines().count().max(1);
        let width = text
            .lines()
            .map(|line| line.chars().count())
            .max()
            .unwrap_or(1);
        let height = layout.unit * SIZES[settings.size];
        let height = height
            .min((bottom - top) / lines as f32)
            .min(layout.screen.x * 0.42 * 9. / (width as f32 * 6.));
        if height <= 0. {
            return;
        }
        let size = vec2(height * 6. / 9., height);
        let start = vec2(
            layout.safe_min.x,
            top + (bottom - top - lines as f32 * height) * settings.position as f32 * 0.5,
        );
        let opacity = OPACITIES[settings.opacity];
        for (row, line) in text.lines().enumerate() {
            for (col, ch) in line.chars().enumerate() {
                if ch == ' ' {
                    continue;
                }
                let pos = start + vec2(col as f32, row as f32) * size;
                let glyph = self.glyphs[if ch == '°' { 127 } else { ch as usize }];
                for uv in [
                    Vec2::ZERO,
                    Vec2::X,
                    Vec2::ONE,
                    Vec2::ZERO,
                    Vec2::ONE,
                    Vec2::Y,
                ] {
                    let p = (pos + uv * size) / layout.screen * 2. - Vec2::ONE;
                    self.vertices.push(Vertex::glyph(p, uv, glyph, opacity));
                }
            }
        }
    }
}

#[test]
fn glyphs_are_cached_and_fit_between_controls() {
    let layout = Layout::new(vec2(2400., 1080.), vec2(180., 40.), vec2(2230., 1000.));
    let mut font = Font::default();
    let mut settings = Settings::default();
    for size in 0..3 {
        settings.size = size;
        for pos in 0..3 {
            settings.position = pos;
            font.render(layout, settings, "FPS SUBMIT    60.0\nCPU APP       3.1%");
            assert!(font.vertices.iter().all(|v| {
                let p = (Vec2::from_array([v.position[0], v.position[1]]) + Vec2::ONE)
                    * layout.screen
                    * 0.5;
                p.x >= layout.safe_min.x - 0.01
                    && p.y
                        > layout.center(crate::input::Action::Reset).y
                            + layout.radius(crate::input::Action::Reset)
                    && p.y < layout.safe_max.y - layout.unit * 0.19 - layout.stick_radius()
            }));
        }
    }
    assert_eq!(bits(b'8')[0] as u32 & 31, 14);
    assert_eq!(bits(b'8')[1] as u32 >> 15, 14);
    assert!(font.vertices.len() < font.vertices.capacity());
}

fn char_bits(ch: char) -> [f32; 2] {
    if ch.is_ascii() {
        return bits(ch as u8);
    }
    let shape = match ch {
        '°' => rows(127),
        'А' => rows(b'A'),
        'В' => rows(b'B'),
        'Е' => rows(b'E'),
        'К' => rows(b'K'),
        'М' => rows(b'M'),
        'Н' => rows(b'H'),
        'О' => rows(b'O'),
        'Р' => rows(b'P'),
        'С' => rows(b'C'),
        'Т' => rows(b'T'),
        'Х' => rows(b'X'),
        'Б' => [31, 16, 16, 30, 17, 17, 30],
        'Г' => [31, 16, 16, 16, 16, 16, 16],
        'Д' => [6, 10, 10, 10, 10, 31, 17],
        'Ж' => [21, 21, 14, 4, 14, 21, 21],
        'З' => rows(b'3'),
        'И' => [17, 17, 19, 21, 25, 17, 17],
        'Й' => [10, 4, 17, 19, 21, 25, 17],
        'Л' => [7, 9, 9, 9, 9, 9, 17],
        'П' => [31, 17, 17, 17, 17, 17, 17],
        'У' => [17, 17, 10, 4, 4, 8, 16],
        'Ф' => [4, 14, 21, 21, 14, 4, 4],
        'Ц' => [17, 17, 17, 17, 17, 31, 1],
        'Ч' => [17, 17, 17, 15, 1, 1, 1],
        'Ш' => [21, 21, 21, 21, 21, 21, 31],
        'Щ' => [21, 21, 21, 21, 21, 31, 1],
        'Ы' => [17, 17, 17, 29, 19, 19, 29],
        'Ь' => [16, 16, 16, 30, 17, 17, 30],
        'Э' => [14, 17, 1, 7, 1, 17, 14],
        'Ю' => [18, 21, 21, 29, 21, 21, 18],
        'Я' => [15, 17, 17, 15, 5, 9, 17],
        _ => rows(b'?'),
    };
    let packed = shape
        .into_iter()
        .enumerate()
        .fold(0u64, |sum, (i, n)| sum | ((n as u64) << (5 * i)));
    [(packed & 0x7fff) as f32, (packed >> 15) as f32]
}

impl Font {
    pub fn button(&mut self, layout: Layout, min: Vec2, max: Vec2, text: &str, color: glam::Vec3) {
        let map = |p: Vec2| p / layout.screen * 2. - Vec2::ONE;
        let size = max - min;
        let count = text.chars().count() as f32;
        let height = (size.y * 0.52).min(size.x * 1.35 / count);
        let cell = vec2(height * 6. / 9., height);
        let start = min + vec2(size.x * 0.05, (size.y - height) * 0.5);
        let quad = [
            Vec2::ZERO,
            Vec2::X,
            Vec2::ONE,
            Vec2::ZERO,
            Vec2::ONE,
            Vec2::Y,
        ];
        for uv in quad {
            self.vertices
                .push(Vertex::panel(map(min + size * uv), color));
        }
        for (i, ch) in text.chars().enumerate() {
            if ch == ' ' {
                continue;
            }
            let bits = char_bits(ch);
            for uv in quad {
                self.vertices.push(Vertex::glyph(
                    map(start + cell * (vec2(i as f32, 0.) + uv)),
                    uv,
                    bits,
                    1.,
                ));
            }
        }
    }
}
