use super::{Mat4, Probe, Shadows, Sun, Vec3};
use crate::{gi_replay, pipeline::rt::Options};
use std::path::Path;

const WIDTH: usize = 2400;
const HEIGHT: usize = 1080;
const W: usize = 384;
const H: usize = 216;
const ASPECT: f32 = 20. / 9.;

fn setup(width: usize, height: usize) -> Probe {
    let mut gpu = Probe::with_size(width as u32, height as u32);
    gpu.with_workshop();
    gpu.inspect = true;
    gpu.graphics.pbr = true;
    gpu.graphics.normals = true;
    gpu.graphics.atmosphere = crate::atmosphere::Atmosphere::default().control(0.125);
    gpu.use_pose_pitch = true;
    gpu
}

fn center(pixels: &[u8]) -> Vec<u8> {
    let left = (WIDTH - W) / 2;
    (0..H)
        .flat_map(|y| {
            let start = ((y + (HEIGHT - H) / 2) * WIDTH + left) * 4;
            pixels[start..start + W * 4].iter().copied()
        })
        .collect()
}

fn write(dir: Option<&Path>, tag: &str, data: &[u8]) {
    if let Some(dir) = dir {
        std::fs::write(dir.join(format!("{tag}.raw")), data).unwrap();
    }
}

fn diff(a: &[u8], b: &[u8]) -> f64 {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .map(|(p, q)| (0..3).map(|i| p[i].abs_diff(q[i]) as f64).sum::<f64>() / 3.)
        .sum::<f64>()
        / (W * H) as f64
}

#[test]
#[ignore = "Внеоконный аудит GI на Adreno 650 и нативный фрагмент"]
fn gpu_gi_cubes() {
    let capture = std::env::var_os("ZR_CAPTURE_DIR");
    let dir = capture.as_deref().map(Path::new);
    let mut gpu = setup(WIDTH, HEIGHT);
    let sun = Sun::default();
    for tick in [72, 116, 212, 214, 320, 371] {
        let p = gi_replay::pose(&gpu.level, ASPECT, tick as f32);
        let mut frames = Vec::new();
        for (name, power, quality, diagnostic) in [
            ("base", [0; 3], 1, 0),
            ("gi", [0, 0, 4], 1, 0),
            ("ao", [4, 0, 0], 1, 0),
            ("both", [4, 0, 4], 1, 0),
            ("full", [4; 3], 1, 0),
            ("high", [0, 0, 4], 2, 0),
            ("raw", [0, 0, 4], 1, 1),
            ("weights", [0, 0, 4], 1, 2),
            ("filter", [0, 0, 4], 1, 3),
            ("fixed-seed", [0, 0, 4], 1, 0),
        ] {
            gpu.graphics.audit_gi = diagnostic;
            gpu.graphics.gi_probe_samples = u32::from(diagnostic == 2);
            gpu.graphics.freeze_ray_seed = name == "fixed-seed";
            gpu.graphics.rays = Options { power, quality };
            let data =
                center(&gpu.render(p, p.camera, p.projection(ASPECT), sun, Shadows::Adaptive));
            write(dir, &format!("{tick}-{name}"), &data);
            frames.push(data);
        }
        let mut native = setup(W, H);
        native.graphics.gi_probe_samples = 32;
        native.graphics.rays = Options {
            power: [0, 0, 4],
            quality: 3,
        };
        let crop = Mat4::from_scale(Vec3::new(
            WIDTH as f32 / W as f32,
            HEIGHT as f32 / H as f32,
            1.,
        ));
        let reference = native.render(
            p,
            p.camera,
            crop * p.projection(ASPECT),
            sun,
            Shadows::Adaptive,
        );
        write(dir, &format!("{tick}-reference"), &reference);
        let n = frames[7].chunks_exact(4).filter(|p| p[2] == 255).count();
        let hits = frames[7].chunks_exact(4).filter(|p| p[1] > 0).count();
        println!(
            "GI {tick} base/gi={:.4} ao={:.4} both={:.4} full={:.4} filter/ref={:.4} high/ref={:.4} fixed/ref={:.4} weight0={n} first-hit={hits}",
            diff(&frames[0], &frames[1]),
            diff(&frames[0], &frames[2]),
            diff(&frames[0], &frames[3]),
            diff(&frames[0], &frames[4]),
            diff(&frames[1], &reference),
            diff(&frames[5], &reference),
            diff(&frames[9], &reference)
        );
        assert!(reference.chunks_exact(4).any(|p| p[0] != 0));
    }
}

fn luma(p: &[u8]) -> f64 {
    0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2])
}

fn contact_plane(base: &[u8], ao: &[u8]) -> (f64, f64) {
    let val = |i: usize| luma(&base[i * 4..]) - luma(&ao[i * 4..]);
    let mut group = [(0., 0_u32); 2];
    // Фронт светлого куба. Полоса y=18..58 выше стыка с полом.
    for y in 18..58 {
        for x in 16..W - 16 {
            let i = y * W + x;
            for (j, boundary) in [(i + 1, (x + 1) % 4 == 0), (i + W, (y + 1) % 4 == 0)] {
                if (luma(&base[i * 4..]) - luma(&base[j * 4..])).abs() > 2. {
                    continue;
                }
                let data = &mut group[usize::from(boundary)];
                data.0 += (val(i) - val(j)).abs();
                data.1 += 1;
            }
        }
    }
    (
        group[0].0 / f64::from(group[0].1),
        group[1].0 / f64::from(group[1].1),
    )
}

#[test]
#[ignore = "Сравнение контактного прохода до и после на одном кадре и в движении"]
fn gpu_gi_contact() {
    let capture = std::env::var_os("ZR_CAPTURE_DIR");
    let dir = capture.as_deref().map(Path::new);
    let mut gpu = setup(WIDTH, HEIGHT);
    let sun = Sun::default();
    let p = gi_replay::pose(&gpu.level, ASPECT, 212.);
    let crop = Mat4::from_scale(Vec3::new(
        WIDTH as f32 / W as f32,
        HEIGHT as f32 / H as f32,
        1.,
    ));
    let mut native = setup(W, H);
    native.graphics.gi_probe_samples = 32;
    native.graphics.rays = Options {
        power: [4, 0, 0],
        quality: 3,
    };
    let reference = native.render(
        p,
        p.camera,
        crop * p.projection(ASPECT),
        sun,
        Shadows::Adaptive,
    );
    write(dir, "contact-reference", &reference);

    let render = |gpu: &mut Probe, t, legacy, power, quality, fixed| {
        gpu.graphics.gi_probe_legacy = legacy;
        gpu.graphics.freeze_ray_seed = fixed;
        gpu.graphics.rays = Options { power, quality };
        let p = gi_replay::pose(&gpu.level, ASPECT, t);
        center(&gpu.render(p, p.camera, p.projection(ASPECT), sun, Shadows::Adaptive))
    };
    let base = render(&mut gpu, 212., false, [0; 3], 1, false);
    let before = render(&mut gpu, 212., true, [4, 0, 0], 1, false);
    let after = render(&mut gpu, 212., false, [4, 0, 0], 1, false);
    let hi = render(&mut gpu, 212., true, [4, 0, 0], 2, false);
    let fixed = render(&mut gpu, 212., true, [4, 0, 0], 1, true);
    let (a, b) = contact_plane(&base, &before);
    let (c, d) = contact_plane(&base, &after);
    println!(
        "CONTACT seam before {:.3}/{:.3} after {:.3}/{:.3}; MAE before {:.3} high {:.3} fixed {:.3} after {:.3}; contrast {:.3}",
        a,
        b,
        c,
        d,
        diff(&before, &reference),
        diff(&hi, &reference),
        diff(&fixed, &reference),
        diff(&after, &reference),
        diff(&after, &base)
    );
    assert!(c + d < a + b, "дискретность AO в плоскости");
    assert!(diff(&after, &base) > 0.3, "контактное затенение");
    for (name, data) in [
        ("before", before),
        ("after", after),
        ("high", hi),
        ("fixed", fixed),
    ] {
        write(dir, &format!("contact-{name}"), &data);
    }

    // Сравниваем вклад AO в одних мировых точках при движении камеры.
    let inverse = p.projection(ASPECT).inverse();
    let points: Vec<_> = (0..240)
        .map(|i| {
            let x = (WIDTH - W) / 2 + 48 + (i % 20) * 15;
            let y = (HEIGHT - H) / 2 + 18 + (i / 20) * 3;
            let clip = glam::vec4(
                2. * x as f32 / WIDTH as f32 - 1.,
                2. * y as f32 / HEIGHT as f32 - 1.,
                1.,
                1.,
            );
            let at = inverse * clip;
            let v = at.truncate() - p.camera * at.w;
            p.camera + v * ((-28.39 - p.camera.z) / v.z)
        })
        .collect();
    let views = [204., 208., 211.];
    for legacy in [true, false] {
        let mut values = Vec::new();
        for tick in views {
            let p = gi_replay::pose(&gpu.level, ASPECT, tick);
            gpu.graphics.gi_probe_legacy = legacy;
            gpu.graphics.rays = Options {
                power: [0; 3],
                quality: 1,
            };
            let base = gpu.render(p, p.camera, p.projection(ASPECT), sun, Shadows::Adaptive);
            gpu.graphics.rays = Options {
                power: [4, 0, 0],
                quality: 1,
            };
            let contact = gpu.render(p, p.camera, p.projection(ASPECT), sun, Shadows::Adaptive);
            values.push(
                points
                    .iter()
                    .map(|point| {
                        let v = p.projection(ASPECT) * point.extend(1.);
                        let x = ((v.x / v.w * 0.5 + 0.5) * WIDTH as f32) as isize;
                        let y = ((v.y / v.w * 0.5 + 0.5) * HEIGHT as f32) as isize;
                        if x < 0 || y < 0 || x >= WIDTH as isize || y >= HEIGHT as isize {
                            return None;
                        }
                        let i = (y as usize * WIDTH + x as usize) * 4;
                        Some(luma(&base[i..]) - luma(&contact[i..]))
                    })
                    .collect::<Vec<_>>(),
            );
        }
        let mut count = 0;
        let mut error = 0.;
        for pair in values.windows(2) {
            for (&a, &b) in pair[0].iter().zip(&pair[1]) {
                if let (Some(a), Some(b)) = (a, b) {
                    count += 1;
                    error += (a - b).abs();
                }
            }
        }
        assert!(count > 150, "общая видимая плоскость при движении");
        println!(
            "CONTACT motion legacy={legacy} pairs={count} mean={:.4}",
            error / f64::from(count.max(1))
        );
    }
}

#[test]
#[ignore = "p95 Vulkan на одинаковом маршруте у кубов"]
fn gpu_gi_cost() {
    let mut gpu = setup(WIDTH, HEIGHT);
    gpu.setup_profile();
    for (name, legacy, power) in [
        ("base", true, [0; 3]),
        ("old", true, [4, 0, 4]),
        ("new", false, [4, 0, 4]),
        ("gi", false, [0, 0, 4]),
        ("base-hot", false, [0; 3]),
    ] {
        gpu.graphics.gi_probe_legacy = legacy;
        gpu.graphics.rays = Options { power, quality: 1 };
        let mut cost = [[0.; 32]; 2];
        for i in 0..40 {
            let p = gi_replay::pose(&gpu.level, ASPECT, (i % 8 * 30 + 126) as f32);
            gpu.submit(
                p,
                p.camera,
                p.projection(ASPECT),
                Sun::default(),
                Shadows::Adaptive,
                false,
            );
            if i >= 8 {
                cost[0][i - 8] = gpu.elapsed_gpu().unwrap().iter().sum::<f64>();
                cost[1][i - 8] = gpu.prepare_movement.as_secs_f64() * 1000.;
            }
        }
        for data in &mut cost {
            data.sort_by(f64::total_cmp);
        }
        println!(
            "GI_COST {name} GPU_p95={:.3} CPU_p95={:.3} {}",
            cost[0][30],
            cost[1][30],
            gpu.graphics.rt_status()
        );
    }
}
