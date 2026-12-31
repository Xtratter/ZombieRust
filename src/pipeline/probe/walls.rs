use super::{Probe, Shadows, Sun, Vec3, vec3};
use crate::{adaptive, wall_replay};
use glam::{Mat4, Vec2};
use std::time::{Duration, Instant};

const REGIONS: [&str; 5] = ["left", "right", "far", "seams", "inner"];
const SAMPLES: usize = 41;
const LIMIT: f32 = 0.025;

#[derive(Default)]
struct Region {
    samples: Vec<[f32; 2]>,
    expected: usize,
}

fn targets() -> Vec<(usize, Vec3)> {
    let mut out = Vec::new();
    for x in 0..18 {
        let span = x as f32;
        for y in 0..6 {
            let y = 0.25 + y as f32 * 0.38;
            let z = -13.6 + span * 2.32;
            out.push((0, vec3(-19.797, y, z)));
            out.push((1, vec3(19.797, y, z)));
            let x = -17.48 + span * 2.02;
            out.push((2, vec3(x, y, 29.797)));
        }
    }
    for i in 0..10 {
        for j in 0..6 {
            let x = -20. + i as f32 * 4. + 0.083;
            // Участок рыжих горизонтальных панелей перекрывает стойку.
            let z = if i == 6 { 29.790 } else { 29.793 };
            out.push((3, vec3(x, 0.16 + j as f32 * 0.38, z)));
        }
    }
    for i in 0..15 {
        for j in 0..7 {
            out.push((
                4,
                vec3(1.48 + i as f32 * 0.45, 0.22 + j as f32 * 0.33, 7.35),
            ));
        }
    }
    out
}

fn read_point(
    pixels: &[u8],
    matrix: Mat4,
    world: Vec3,
    width: u32,
    height: u32,
) -> Option<[f32; 2]> {
    let clip = matrix * world.extend(1.);
    if clip.w <= 0. {
        return None;
    }
    let p = (clip.truncate().truncate() / clip.w * 0.5 + Vec2::splat(0.5))
        * Vec2::new(width as f32, height as f32)
        - Vec2::splat(0.5);
    let xy = p.floor().as_uvec2();
    if p.min_element() < 0. || xy.x + 1 >= width || xy.y + 1 >= height {
        return None;
    }
    let f = p.fract();
    let mut data = [0.; 2];
    for y in 0..2 {
        for x in 0..2 {
            let offset = (((xy.y + y) * width + xy.x + x) * 4) as usize;
            let [r, g, b, a]: [u8; 4] = pixels[offset..offset + 4].try_into().unwrap();
            let weight = (1. - (x as f32 - f.x).abs()) * (1. - (y as f32 - f.y).abs()) / 255.;
            data[0] += a as f32 * weight;
            data[1] += (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) * weight;
        }
    }
    Some(data)
}

fn stand(width: u32, height: u32) -> Probe {
    let mut gpu = Probe::with_size(width, height);
    gpu.with_workshop();
    gpu.use_pose_pitch = true;
    gpu.graphics.pbr = true;
    gpu.graphics.normals = true;
    gpu.graphics.temporal = false;
    gpu.graphics.atmosphere = crate::atmosphere::Atmosphere::default().control(0.);
    gpu
}

#[test]
#[ignore = "Сопоставление одних мировых точек на стенах и раздельный замер яркости и видимости"]
fn gpu_walls_probe() {
    let cases = std::env::var("ZR_WALL_CASES").unwrap_or_else(|_| "off,map,pcss,fixed,auto".into());
    let capture = std::env::var_os("ZR_CAPTURE_DIR").map(std::path::PathBuf::from);
    let mut gpu = stand(2400, 1080);
    gpu.setup_profile();
    gpu.graphics.audit_walls = true;
    let targets = targets();
    let sun = Sun::default();
    let options = adaptive::Options::poco();
    let start = Instant::now();
    for case in cases.split(',') {
        gpu.graphics.rays = crate::pipeline::rt::Options {
            quality: 1,
            power: match case {
                "ao" => [4, 0, 0],
                "reflect" => [0, 4, 0],
                "gi" => [0, 0, 4],
                "secondary" | "frozen" => [4; 3],
                _ => [0; 3],
            },
        };
        gpu.graphics.freeze_ray_seed = case == "frozen";
        gpu.graphics.temporal = case == "history";
        let requested = match case {
            "off" => Shadows::Off,
            "map" => Shadows::Quality,
            "pcss" => Shadows::Eco,
            _ => Shadows::Adaptive,
        };
        let mut controller = adaptive::Adaptive::default();
        controller.reset(options);
        let mut previous = vec![None::<[f32; 2]>; targets.len()];
        let mut regions: [Region; 5] = std::array::from_fn(|_| Region::default());
        let mut max = [0.; 2];
        let mut detected = Vec::new();
        let mut stable = [0f32; 2];
        let mut used = Vec::new();
        for index in 0..SAMPLES {
            let tick = wall_replay::TICKS as f32 * index as f32 / (SAMPLES - 1) as f32;
            let pose = wall_replay::pose(&gpu.level, 20. / 9., tick);
            let mode = if case == "auto" {
                controller.mode(options, requested)
            } else {
                requested
            };
            if !used.contains(&mode.short()) {
                used.push(mode.short());
            }
            let matrix = pose.projection(20. / 9.);
            let rgba = gpu.render(pose, pose.camera, matrix, sun, mode);
            if case == "auto"
                && let Some(times) = gpu.elapsed_gpu()
            {
                let elapsed = Duration::from_secs_f32(tick / 60.);
                controller.record(
                    start + elapsed,
                    Duration::from_secs_f64(times.iter().sum::<f64>() / 1000.),
                    options,
                    Some(120),
                    None,
                );
            }
            if index == 0
                && let Some(dir) = &capture
                && case == "fixed"
            {
                std::fs::write(dir.join("start.raw"), &rgba).unwrap();
            }
            let mut max_frame = [0f32; 2];
            for (i, &(region, world)) in targets.iter().enumerate() {
                let current = read_point(&rgba, matrix, world, 2400, 1080)
                    .filter(|_| gpu.scene.wall_sample_visible(pose.camera, world));
                if index > 0 {
                    regions[region].expected += 1;
                }
                if let (Some(a), Some(b)) = (previous[i], current) {
                    let delta = [(a[0] - b[0]).abs(), (a[1] - b[1]).abs()];
                    regions[region].samples.push(delta);
                    for i in 0..2 {
                        max_frame[i] = max_frame[i].max(delta[i]);
                        if index < 5 {
                            stable[i] = stable[i].max(delta[i]);
                        }
                    }
                }
                previous[i] = current;
            }
            if max_frame[0] > max[0] || max_frame[1] > max[1] {
                for i in 0..2 {
                    max[i] = max[i].max(max_frame[i]);
                }
                detected.push((index, max_frame));
            }
            // Одна и та же отметка времени для компоновки до/после.
            if index == 17
                && let Some(dir) = &capture
                && case == "fixed"
            {
                std::fs::write(dir.join("turn.raw"), &rgba).unwrap();
            }
        }
        for (group, region) in REGIONS.into_iter().zip(regions) {
            assert!(
                region.samples.len() > 50,
                "{case} {group}: {}",
                region.samples.len()
            );
            let mut channels = [Vec::new(), Vec::new()];
            for sample in &region.samples {
                for i in 0..2 {
                    channels[i].push(sample[i]);
                }
            }
            print!(
                "WALL {case} {group} n={} coverage={:.1}",
                region.samples.len(),
                region.samples.len() as f32 * 100. / region.expected as f32
            );
            for (i, values) in channels.iter_mut().enumerate() {
                values.sort_unstable_by(f32::total_cmp);
                let name = ["vis", "luma"][i];
                let p95 = values[(values.len() * 95).div_ceil(100) - 1];
                let unstable = values.iter().filter(|v| **v > LIMIT).count() as f32 * 100.
                    / values.len() as f32;
                print!(
                    " {name}={p95:.5}/{:.5}/{unstable:.2}",
                    values.last().unwrap()
                );
            }
            println!();
        }
        println!("MODE {case} {used:?} stationary={stable:?} peaks={detected:?}");
    }
}

#[test]
#[ignore = "Раздельная стоимость RT и CPU в одинаковых профилях, Adreno 650"]
fn gpu_walls_rt_cost() {
    let name = std::env::var("ZR_RT_SCENE").unwrap();
    let capture = std::env::var_os("ZR_CAPTURE_DIR").map(std::path::PathBuf::from);
    let mut gpu = stand(2400, 1080);
    gpu.setup_profile();
    let route = match name.as_str() {
        "start" => (0..=wall_replay::TICKS)
            .map(|i| wall_replay::pose(&gpu.level, 20. / 9., i as f32))
            .collect(),
        "route" => crate::benchmark::route(&gpu.level, 20. / 9.),
        "workshop" => crate::scene::workshop::route(&gpu.level, 20. / 9.),
        _ => panic!("ZR_RT_SCENE"),
    };
    let modes = [[0, 0, 0], [4, 0, 0], [0, 4, 0], [0, 0, 4], [4, 4, 4]];
    let shade = Shadows::tier(0);
    let stats = |name, samples: &mut [f64; 40]| {
        samples.sort_unstable_by(f64::total_cmp);
        let mean = samples.iter().sum::<f64>() / samples.len() as f64;
        print!(" {name}={mean:.3}/{:.3}", samples[37]);
    };
    let primary_only = std::env::var_os("ZR_RT_PRIMARY").is_some();
    let modes = if primary_only { &modes[..1] } else { &modes };
    for (mode, &power) in modes.iter().enumerate() {
        gpu.graphics.rays = crate::pipeline::rt::Options { power, quality: 1 };
        let mut gpu_ms = [0.; 40];
        let mut cpu_ms = [0.; 40];
        let mut rt_ms = [0.; 40];
        let mut mask_ms = [0.; 40];
        for i in 0..44 {
            let pose = route[(i.min(39) * (route.len() - 1)) / 39];
            let matrix = pose.projection(20. / 9.);
            gpu.submit(pose, pose.camera, matrix, Sun::default(), shade, false);
            if i >= 4 {
                let passes = gpu.elapsed_gpu().unwrap();
                gpu_ms[i - 4] = passes.iter().sum::<f64>();
                mask_ms[i - 4] = passes[1];
                cpu_ms[i - 4] = gpu.prepare_movement.as_secs_f64() * 1000.;
                rt_ms[i - 4] = gpu.elapsed_rt().unwrap();
            }
        }
        print!("COST {name} {mode}");
        stats("gpu", &mut gpu_ms);
        stats("rt", &mut rt_ms);
        stats("mask", &mut mask_ms);
        stats("cpu", &mut cpu_ms);
        println!();
        if mode == 4
            && let Some(dir) = &capture
        {
            let pose = route[route.len() / 4];
            let data = gpu.render(
                pose,
                pose.camera,
                pose.projection(20. / 9.),
                Sun::default(),
                shade,
            );
            std::fs::write(dir.join(format!("{name}.raw")), data).unwrap();
        }
    }
}
