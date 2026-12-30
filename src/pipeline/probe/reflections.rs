use super::{Mode, Player, Pose, Probe, Shadows, Sun, Vec2, Vec3, vec2, vec3};
use crate::{atmosphere::Atmosphere, scene::workshop};
use std::io::Write;
const ASPECT: f32 = 20. / 9.;
fn setup(width: u32, height: u32) -> Probe {
    let mut gpu = Probe::with_size(width, height);
    gpu.with_workshop();
    gpu.graphics.pbr = true;
    gpu.graphics.normals = true;
    gpu.use_pose_pitch = true;
    gpu.graphics.atmosphere = Atmosphere::default().control(0.125);
    gpu.inspect = true;
    println!("{}", gpu.graphics.material_status());
    gpu
}
fn view(gpu: &Probe, eye: Vec3, target: Vec3) -> Pose {
    let mut p = Player::new(&gpu.level, ASPECT).pose;
    let d = (target - eye).normalize();
    p.camera = eye;
    p.yaw = d.x.atan2(d.z);
    p.pitch = d.y.asin();
    p
}
fn photo(gpu: &mut Probe, p: Pose, sun: Sun, power: u8) -> Vec<u8> {
    gpu.graphics.reflection = power;
    let v = gpu.render(p, p.camera, p.projection(ASPECT), sun, Shadows::Adaptive);
    assert!(gpu.graphics.pbr_active());
    v
}
fn changed(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(p, q)| p != q)
        .count()
}
#[test]
#[ignore = "Переключение локального отражения и отказ ресурса на Vulkan"]
fn gpu_local_switch() {
    let mut gpu = setup(1600, 720);
    let p = workshop::inspect(&gpu.level, ASPECT, true);
    for sun in [
        Sun::default(),
        Sun {
            quarter: 1,
            ..Default::default()
        },
        Sun {
            low: true,
            ..Default::default()
        },
    ] {
        let a = photo(&mut gpu, p, sun, 0);
        let b = photo(&mut gpu, p, sun, 4);
        let c = photo(&mut gpu, p, sun, 2);
        let d = photo(&mut gpu, p, sun, 0);
        println!(
            "azimuth {} elevation {} changed {} / half {}",
            sun.azimuth(),
            sun.elevation(),
            changed(&a, &b),
            changed(&a, &c)
        );
        assert_ne!(a, b);
        assert_ne!(b, c);
        assert_eq!(a, d);
        gpu.graphics.materials.as_mut().unwrap().local_error =
            Some(ash::vk::Result::ERROR_FORMAT_NOT_SUPPORTED);
        assert_eq!(a, photo(&mut gpu, p, sun, 4));
        assert!(
            gpu.graphics
                .material_status()
                .contains("ERROR_FORMAT_NOT_SUPPORTED")
        );
        gpu.graphics.materials.as_mut().unwrap().local_error = None;
    }
    let p = view(&gpu, vec3(11.45, 1.5, -24.85), vec3(11.45, 0.0, -27.19375));
    let a = photo(&mut gpu, p, Sun::default(), 0);
    let b = photo(&mut gpu, p, Sun::default(), 4);
    assert_ne!(a, b);
    let p = view(&gpu, vec3(-7., 1.5, -15.), vec3(-6., 0., -10.));
    assert_eq!(
        photo(&mut gpu, p, Sun::default(), 0),
        photo(&mut gpu, p, Sun::default(), 4)
    );
    gpu.graphics.effects = 7;
    let p = workshop::inspect(&gpu.level, ASPECT, true);
    assert_eq!(
        photo(&mut gpu, p, Sun::default(), 0),
        photo(&mut gpu, p, Sun::default(), 4)
    );
}
#[test]
#[ignore = "Сравнение локального куба и К3.011, проход мимо стенда"]
fn gpu_local_export() {
    let output = std::env::var_os("ZR_CAPTURE_DIR").unwrap();
    let path = std::path::Path::new(&output);
    let mut gpu = setup(2400, 1080);
    let mut sun = Sun::default();
    let frame = |name: &str, p: Pose, sun: Sun, gpu: &mut Probe| {
        let old = photo(gpu, p, sun, 0);
        let new = photo(gpu, p, sun, 4);
        let diff = changed(&old, &new);
        println!(
            "{name} changed {diff}/{} / camera {:?}",
            old.len() / 4,
            p.camera
        );
        std::fs::write(path.join(format!("{name}-off.raw")), old).unwrap();
        std::fs::write(path.join(format!("{name}-on.raw")), new).unwrap();
    };
    let rack = workshop::inspect(&gpu.level, ASPECT, false);
    let steel = workshop::inspect(&gpu.level, ASPECT, true);
    let angled = view(&gpu, vec3(8.82, 1.06, -27.65), vec3(6.6, 0.93, -28.69));
    let close = view(&gpu, vec3(7.85, 0.92, -27.9), vec3(7.75, 0.74, -28.68));
    let floor = view(&gpu, vec3(11.45, 1.5, -24.85), vec3(11.45, 0., -27.2));
    let wet_roof = view(&gpu, vec3(14.65, 1.52, -26.85), vec3(12.6, 0.025, -26.85));
    let wet_sky = view(&gpu, vec3(10.3, 1.52, -26.85), vec3(12.6, 0.025, -26.85));
    let inner = view(&gpu, vec3(6.6, 0.46, -26.7), vec3(6.5, 0.96, -28.69));
    let outer = view(&gpu, vec3(6.6, 0.46, -24.75), vec3(6.5, 0.96, -28.69));
    let roof = view(&gpu, vec3(8.15, 0.34, -27.65), vec3(7.65, 0.76, -28.68));
    let sky = view(&gpu, vec3(8.15, 0.34, -25.1), vec3(7.65, 0.76, -28.68));
    for (name, p) in [
        ("rack", rack),
        ("steel", steel),
        ("angle", angled),
        ("close", close),
        ("wet", floor),
        ("wet-roof", wet_roof),
        ("wet-sky", wet_sky),
        ("inside", inner),
        ("outside", outer),
        ("roof", roof),
        ("sky", sky),
    ] {
        frame(name, p, sun, &mut gpu);
    }
    let side = |gpu: &Probe, x: f32| view(gpu, vec3(x, 0.62, -27.30), vec3(7.5, 0.74, -28.68));
    frame("left", side(&gpu, 6.52), sun, &mut gpu);
    frame("right", side(&gpu, 8.35), sun, &mut gpu);
    let lamp = vec3(7.7, 0.74, -28.68);
    for (name, x) in [("edge-a", 7.5), ("edge-b", 8.6)] {
        let p = view(&gpu, vec3(x, 0.58, -27.45), lamp);
        frame(name, p, sun, &mut gpu);
    }
    sun.quarter = 1;
    frame("turned", steel, sun, &mut gpu);
    gpu.inspect = false;
    let yard = Player::new(&gpu.level, ASPECT).pose;
    frame("yard", yard, Sun::default(), &mut gpu);
    let overview = workshop::overview(&gpu.level, ASPECT);
    frame("overview", overview, Sun::default(), &mut gpu);
    drop(gpu);
    if std::env::var_os("ZR_CAPTURE_FRAMES").is_none() {
        return;
    }
    let mut gpu = setup(1600, 720);
    let mut file = std::fs::File::create(path.join("walk.raw")).unwrap();
    for i in 0..180 {
        let t = i as f32 / 179.;
        let x = 7.15 - 1.6 * (t * std::f32::consts::TAU).cos();
        let p = view(&gpu, vec3(x, 0.61, -27.15), vec3(7.0, 0.93, -28.68));
        file.write_all(&photo(&mut gpu, p, Sun::default(), 4))
            .unwrap();
    }
}

#[test]
#[ignore = "Два маршрута и два порядка при 2400×1080"]
fn gpu_local_cost() {
    let mut gpu = setup(2400, 1080);
    gpu.inspect = false;
    gpu.ui_mode = Some(Mode::K3);
    let mut monitor = crate::monitor::Monitor::new(None);
    monitor.set_active(true);
    let layout = crate::input::Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
    gpu.overlay = monitor
        .vertices(layout, Mode::K3, crate::sim::Profile::B, true)
        .to_vec();
    gpu.setup_profile();
    let poses = workshop::route(&gpu.level, ASPECT);
    let mut route = crate::benchmark::Benchmark::new(&gpu.level, ASPECT);
    let start = std::time::Instant::now();
    route.record(start, Default::default(), "local");
    for name in ["mixed", "workshop"] {
        for round in 0..2 {
            for power in if round == 0 { [0, 4] } else { [4, 0] } {
                gpu.graphics.reflection = power;
                let mut gpu_ms = Vec::new();
                let mut main = Vec::new();
                for i in 0..128 {
                    let p = if name == "mixed" && i % 2 == 0 {
                        route.pose(start + std::time::Duration::from_millis(i as u64 * 113))
                    } else {
                        poses[i * 899 / 127]
                    };
                    gpu.submit(
                        p,
                        p.camera,
                        p.projection(ASPECT),
                        Sun::default(),
                        Shadows::Adaptive,
                        false,
                    );
                    assert!(gpu.graphics.pbr_active());
                    if i == 0 {
                        println!(
                            "{} / {}",
                            gpu.graphics.status(),
                            gpu.graphics.material_status()
                        );
                    }
                    if i >= 8 {
                        let dt = gpu.elapsed_gpu().unwrap();
                        gpu_ms.push(dt.iter().sum::<f64>());
                        main.push(dt[2]);
                    }
                }
                for (pass, values) in [("GPU", &mut gpu_ms), ("main", &mut main)] {
                    values.sort_by(f64::total_cmp);
                    println!(
                        "{name} {round} {power} {pass} mean {:.3} p95 {:.3} p99 {:.3} max {:.3} ms",
                        values.iter().sum::<f64>() / 120.,
                        values[113],
                        values[118],
                        values[119]
                    );
                }
            }
        }
    }
}
