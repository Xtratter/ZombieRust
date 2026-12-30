// Процедурная карта двора. Все частоты целочисленные, поэтому соседние
// экземпляры совмещаются по краям. RGB — наклон X/Y и шероховатость,
// A — следы износа и локальное затемнение впадин.
const EDGE: usize = 256;

fn grid(x: usize, y: usize, n: usize) -> f32 {
    let mut bits = ((x % n) as u32).wrapping_mul(0x9e37_79b9)
        ^ ((y % n) as u32).wrapping_mul(0x85eb_ca6b)
        ^ n as u32;
    bits ^= bits >> 16;
    bits = bits.wrapping_mul(0x7feb_352d);
    bits ^= bits >> 15;
    bits = bits.wrapping_mul(0x846c_a68b);
    (bits >> 24) as f32 / 127.5 - 1.
}

fn noise(x: usize, y: usize, n: usize) -> f32 {
    let cell = EDGE / n;
    let (a, b) = (x / cell, y / cell);
    let ease = |p: usize| {
        let t = (p % cell) as f32 / cell as f32;
        t * t * (3. - 2. * t)
    };
    let (u, v) = (ease(x), ease(y));
    let row = |j| grid(a, j, n) * (1. - u) + grid(a + 1, j, n) * u;
    row(b) * (1. - v) + row(b + 1) * v
}

pub fn map() -> Vec<u8> {
    let mut surface = Vec::with_capacity(EDGE * EDGE);
    for y in 0..EDGE {
        for x in 0..EDGE {
            let broad = noise(x, y, 4);
            let mottling = noise(x, y, 16);
            let fine = noise(x, y, 64);
            let grain = grid(x, y, EDGE);
            let pore = ((-grain - 0.88) * 8.).clamp(0., 1.);
            let crack = (1. - (noise(x, y, 8) + 0.13 * mottling).abs() * 23.).max(0.)
                * (broad + 0.4).clamp(0., 1.);
            let scratch =
                (1. - (noise(x, y, 32) - 0.35).abs() * 10.).max(0.) * (mottling - 0.2).max(0.);
            let damage = (0.25 * broad + 0.3 * mottling + 0.2 * fine + 0.12 * grain
                - 0.75 * pore
                - 0.9 * crack
                + 0.55 * scratch)
                .clamp(-1., 1.);
            let height = 0.55 * fine + 0.28 * grain + 0.26 * mottling - 0.85 * pore - crack;
            let roughness =
                (0.48 * broad + 0.42 * mottling + 0.22 * grain - 0.4 * scratch).clamp(-1., 1.);
            surface.push([height, roughness, damage]);
        }
    }
    let at = |x: usize, y: usize| surface[(y % EDGE) * EDGE + x % EDGE][0];
    let byte = |v: f32| ((v.clamp(-1., 1.) * 0.5 + 0.5) * 255.).round() as u8;
    let mut pixels = Vec::with_capacity(EDGE * EDGE * 6);
    for y in 0..EDGE {
        for x in 0..EDGE {
            let [_, rough, damage] = surface[y * EDGE + x];
            let dx = at(x + EDGE - 1, y) - at(x + 1, y);
            let dy = at(x, y + EDGE - 1) - at(x, y + 1);
            pixels.extend_from_slice(&[byte(dx), byte(dy), byte(rough), byte(damage)]);
        }
    }
    super::material::mips(&mut pixels, EDGE);
    pixels
}

#[test]
fn repeatable_channels_and_mips() {
    let data = map();
    assert_eq!(data, map());
    assert_eq!(data.len(), 349524);
    assert_eq!(noise(3, 255, 16), noise(259, 511, 16));
    assert!(data[..EDGE * EDGE * 4].chunks_exact(4).any(|p| p[3] < 24));
    assert!(data[..EDGE * EDGE * 4].chunks_exact(4).any(|p| p[3] > 205));
    assert!(data[data.len() - 4..][0].abs_diff(128) < 6);
}

// Каждая поверхность имеет собственный рельеф. Периодические производные
// и усреднение на mip-уровнях сглаживают переходы у дальних плит.
pub const LAYERS: u32 = 10;
pub fn surfaces() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(349524 * LAYERS as usize);
    let mut surface = Vec::with_capacity(EDGE * EDGE);
    for layer in 0..LAYERS - 1 {
        surface.clear();
        for y in 0..EDGE {
            for x in 0..EDGE {
                let broad = noise(x, y, 4);
                let tone = noise(x, y, 16);
                let grain = grid(x, y, EDGE);
                let pore = ((-grain - 0.88) * 8.).clamp(0., 1.);
                let strand = grid(0, y, EDGE);
                let (height, rough, damage) = match layer {
                    0 | 8 => {
                        let fissure = if layer == 8 {
                            let line = (noise(x, y, 8) + tone * 0.13).abs();
                            (1. - line * 35.).max(0.) * (broad + 0.25).clamp(0., 1.)
                        } else {
                            0.
                        };
                        (
                            0.32 * grain + 0.26 * tone - 0.9 * pore - fissure,
                            0.32 * grain + 0.45 * tone,
                            0.22 * grain + 0.24 * tone + 0.35 * broad - 0.7 * pore - fissure,
                        )
                    }
                    1 => {
                        let scuff = (strand - 0.65).max(0.) * (tone + 0.25).max(0.);
                        let chip = (noise(x, y, 64) + grain * 0.12 - 0.65).max(0.);
                        (
                            0.11 * grain - 0.8 * scuff - chip,
                            0.3 * broad - scuff,
                            0.22 * tone + 0.13 * grain - 1.6 * scuff - 2. * chip,
                        )
                    }
                    2 => (
                        strand * 0.45 + grain * 0.09,
                        strand * 0.42,
                        strand * 0.28 + tone * 0.08,
                    ),
                    3 => {
                        let stone = noise(x, y, 64) + 0.5 * grain;
                        let grit = if stone > 0.34 { 0.7 } else { -0.3 };
                        (grit + grain * 0.23, grain * 0.24, grit * 0.6 + tone * 0.34)
                    }
                    4 => {
                        let rib = ((y % 32) as f32 - 16.).abs();
                        let edge = (1. - rib / 5.).max(0.);
                        (
                            edge * 2. + grain * 0.05,
                            0.1 * grain - 0.3 * edge,
                            0.7 * edge - 0.16,
                        )
                    }
                    5 => {
                        let cut = ((x + (y % 64).abs_diff(32)) % 48 < 6 || y % 64 < 5) as u8 as f32;
                        (-cut + 0.08 * grain, 0.1 * tone, -cut + tone * 0.14)
                    }
                    6 => {
                        let fiber =
                            (y as f32 * std::f32::consts::TAU / 16. + 2.2 * broad + tone).sin();
                        (
                            fiber * 0.52 + grain * 0.16,
                            0.23 * tone,
                            0.52 * fiber + 0.25 * strand,
                        )
                    }
                    _ => {
                        let joint = (y % 32 < 4 || (x + (y / 32 % 2) * 48) % 96 < 4) as u8 as f32;
                        (-joint + 0.34 * grain, 0.22 * tone, 0.24 * tone - joint)
                    }
                };
                surface.push([height, rough, damage]);
            }
        }
        let at = |x: usize, y: usize| surface[(y % EDGE) * EDGE + x % EDGE][0];
        let byte = |v: f32| ((v.clamp(-1., 1.) * 0.5 + 0.5) * 255.).round() as u8;
        for y in 0..EDGE {
            for x in 0..EDGE {
                let [_, rough, damage] = surface[y * EDGE + x];
                let dx = at(x + EDGE - 1, y) - at(x + 1, y);
                let dy = at(x, y + EDGE - 1) - at(x, y + 1);
                bytes.extend_from_slice(&[byte(dx), byte(dy), byte(rough), byte(damage)]);
            }
        }
        super::material::mips(&mut bytes, EDGE);
    }
    // Слой 9. Две независимые шкалы облаков, подготовленные один раз.
    for y in 0..EDGE {
        for x in 0..EDGE {
            let field = |x: usize, y: usize| {
                let v = 0.46 * noise(x, y, 4)
                    + 0.29 * noise(x, y, 8)
                    + 0.15 * noise(x, y, 16)
                    + 0.07 * noise(x, y, 32)
                    + 0.03 * noise(x, y, 64);
                (127.5 + v * 161.).clamp(0., 255.) as u8
            };
            bytes.extend_from_slice(&[field(x, y), field(y + 31, x + 107), 0, 255]);
        }
    }
    super::material::mips(&mut bytes, EDGE);
    bytes
}

#[test]
fn different_materials_and_cracks() {
    let bytes = surfaces();
    let layers: Vec<_> = bytes.chunks_exact(349524).collect();
    assert_eq!(layers.len(), LAYERS as usize);
    for (i, layer) in layers.iter().enumerate() {
        assert!(layers[..i].iter().all(|other| other != layer));
        if i < 9 {
            assert!(layer[layer.len() - 4].abs_diff(128) < 6);
        }
    }
    let deep = |layer: &[u8]| layer.chunks_exact(4).filter(|p| p[3] < 12).count();
    assert!(deep(layers[8]) > deep(layers[0]));
    assert_eq!(bytes, surfaces());
}
