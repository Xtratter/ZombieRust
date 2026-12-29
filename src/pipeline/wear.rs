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
