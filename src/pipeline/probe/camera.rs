use super::*;
use crate::{
    camera::{Mode as ViewMode, tests::Frame},
    monitor::hardware::{cpu_clock, cpu_share, rss},
    scene::FirstBody,
};
use std::{io::Write, path::PathBuf, time::Instant};

fn setup(width: u32, height: u32) -> Probe {
    let mut gpu = Probe::with_size(width, height);
    gpu.with_workshop();
    gpu.graphics.pbr = true;
    gpu.graphics.effects = 15;
    gpu.graphics.normals = true;
    gpu.graphics.atmosphere = crate::atmosphere::Atmosphere::default().control(0.125);
    gpu.graphics.contact = 3;
    gpu.graphics.bounce = 3;
    gpu.use_pose_pitch = true;
    gpu
}

fn show(gpu: &mut Probe, frame: Frame, flags: [bool; 2], shadow: Shadows, read: bool) -> Vec<u8> {
    let aspect = gpu.extent.width as f32 / gpu.extent.height as f32;
    gpu.movement = frame.rig;
    gpu.first_body = frame.first.then_some(FirstBody {
        eye: frame.view.eye,
        near: frame.view.clearance(aspect),
        body: flags[0],
        hands: flags[1],
    });
    gpu.submit(
        Pose {
            pitch: frame.view.pitch,
            ..frame.pose
        },
        frame.view.eye,
        frame.view.projection(aspect),
        Sun::default(),
        shadow,
        read,
    )
}

fn changed(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(a, b)| {
            a.iter()
                .zip(*b)
                .take(3)
                .map(|(x, y)| usize::from(x.abs_diff(*y)))
                .sum::<usize>()
                > 24
        })
        .count()
}

fn directory() -> Option<PathBuf> {
    std::env::var_os("ZR_CAPTURE_DIR").map(PathBuf::from)
}

#[test]
#[ignore = "Сценарий камеры Vulkan и исходные кадры для приёмки"]
fn gpu_camera_review() {
    let mut gpu = setup(640, 288);
    let level = Level::with_workshop();
    gpu.ui_mode = Some(Mode::K3);
    let mut monitor = crate::monitor::Monitor::new(None);
    let layout = Layout::new(vec2(640., 288.), Vec2::ZERO, Vec2::ZERO);
    let dir = directory();
    let mut video = dir
        .as_ref()
        .map(|d| std::io::BufWriter::new(std::fs::File::create(d.join("route.raw")).unwrap()));
    let mut previous = None;
    for (case, n) in [(0, 360), (3, 150), (1, 295)] {
        let mode = |tick| {
            if case == 0 && (100..190).contains(&tick) {
                ViewMode::Third
            } else {
                ViewMode::First
            }
        };
        crate::camera::tests::take(&level, case, mode, n, |tick, f, _, _, _| {
            if tick % 5 == 0 {
                if previous != Some(f.first) {
                    gpu.graphics.reset_view_history();
                    println!("ROUTE case={case} tick={tick} first={}", f.first);
                    previous = Some(f.first);
                }
                monitor.aim_view(&gpu.scene, f.view, true);
                gpu.overlay.clear();
                gpu.overlay.extend_from_slice(monitor.vertices(
                    layout,
                    Mode::K3,
                    crate::sim::Profile::B,
                    false,
                ));
                let image = show(&mut gpu, f, [true; 2], Shadows::Quality, true);
                if let Some(video) = &mut video {
                    video.write_all(&image).unwrap();
                }
                if case == 0 && tick == 45 {
                    let hidden = show(&mut gpu, f, [false; 2], Shadows::Quality, true);
                    let d = changed(&image, &hidden);
                    println!("BODY primary pixels different={d}");
                    assert!(d > 1800);
                    if let Some(dir) = &dir {
                        std::fs::write(dir.join("body.raw"), image).unwrap();
                    }
                }
            }
        });
    }
}

#[test]
#[ignore = "Камера Vulkan: Raster, Hybrid, PT, тени и вторичное дерево"]
fn gpu_camera_renderers() {
    let mut gpu = setup(640, 288);
    let level = Level::with_workshop();
    let mut frame = None;
    let mut third = None;
    crate::camera::tests::take(
        &level,
        0,
        |_| ViewMode::First,
        46,
        |_, f, _, _, _| frame = Some(f),
    );
    crate::camera::tests::take(
        &level,
        0,
        |_| ViewMode::Third,
        46,
        |_, f, _, _, _| third = Some(f),
    );
    let frame = frame.unwrap();
    let third = third.unwrap();
    let dir = directory();
    let save = |name: &str, data: &[u8]| {
        if let Some(d) = &dir {
            std::fs::write(d.join(format!("{name}.raw")), data).unwrap();
        }
    };
    let floor = show(&mut gpu, frame, [true; 2], Shadows::Quality, true);
    gpu.graphics.bounce = 0;
    gpu.graphics.contact = 0;
    let shadow_actor = show(&mut gpu, frame, [false; 2], Shadows::Quality, true);
    let no_actor = {
        gpu.inspect = true;
        let result = show(&mut gpu, frame, [true; 2], Shadows::Quality, true);
        gpu.inspect = false;
        result
    };
    let shadow_pixels = changed(&shadow_actor, &no_actor);
    println!("RASTER shadow with hidden actor/control pixels {shadow_pixels}");
    assert!(shadow_pixels > 120);
    save("shadow-casters", &shadow_actor);
    save("shadow-empty", &no_actor);
    assert!(changed(&floor, &no_actor) > 1800);
    save("raster-first", &floor);
    save(
        "raster-third",
        &show(&mut gpu, third, [true; 2], Shadows::Quality, true),
    );

    gpu.graphics.rays = crate::pipeline::rt::Options {
        power: [4, 4, 4],
        quality: 1,
    };
    let mut reflected = frame;
    let eye = vec3(10.98, 1.64, -26.92);
    let target = vec3(10.80, 0.69, -28.35);
    let aim = (target - eye).normalize();
    reflected.view.eye = eye;
    reflected.view.yaw = aim.x.atan2(aim.z);
    reflected.view.pitch = aim.y.asin();
    reflected.pose.feet = eye.with_y(0.) - Vec3::Z * 0.17;
    reflected.pose.yaw = reflected.view.yaw;
    reflected.rig = None;
    let hybrid = show(&mut gpu, reflected, [false; 2], Shadows::Adaptive, true);
    let shadow_with = gpu.scene.data().1.to_vec();
    let exact_with = gpu.scene.ray_geometry().0.to_vec();
    let mut deferred = reflected;
    deferred.first = false;
    show(&mut gpu, deferred, [true; 2], Shadows::Adaptive, false);
    assert_eq!(shadow_with, gpu.scene.data().1);
    let exact_all = gpu.scene.ray_geometry().0;
    assert_eq!(exact_with.len(), exact_all.len());
    let mut hidden = 0;
    for (a, b) in exact_with.iter().zip(exact_all) {
        if a != b {
            assert!(a.same_secondary_face(b));
            hidden += 1;
        }
    }
    assert!(hidden >= 24);
    gpu.inspect = true;
    let removed = show(&mut gpu, reflected, [false; 2], Shadows::Adaptive, true);
    gpu.inspect = false;
    let count = changed(&hybrid, &removed);
    println!("SECONDARY hidden faces {hidden}; hybrid actor/control different pixels {count}");
    assert!(count > 5);
    save("hybrid-casters", &hybrid);
    save("hybrid-empty", &removed);

    gpu.graphics.rays = crate::pipeline::rt::Options {
        power: [0, 4, 0],
        quality: 1,
    };
    gpu.graphics.freeze_ray_seed = true;
    let mut mirror = reflected;
    mirror.view.eye = vec3(6.91, 1.53, -27.37);
    let toward = (vec3(6.75, 0.74, -28.69) - mirror.view.eye).normalize();
    mirror.view.yaw = toward.x.atan2(toward.z);
    mirror.view.pitch = toward.y.asin();
    mirror.pose.feet = mirror.view.eye.with_y(0.) + Vec3::Z * 0.17;
    mirror.pose.yaw = mirror.view.yaw;
    let mirror_actor = show(&mut gpu, mirror, [false; 2], Shadows::Off, true);
    gpu.inspect = true;
    let mirror_empty = show(&mut gpu, mirror, [false; 2], Shadows::Off, true);
    gpu.inspect = false;
    let reflection_pixels = changed(&mirror_actor, &mirror_empty);
    println!("RT reflection with hidden actor/control pixels {reflection_pixels}");
    assert!(reflection_pixels > 10);
    save("reflection-casters", &mirror_actor);
    save("reflection-empty", &mirror_empty);

    let independent = crate::pipeline::pt::Preview {
        resolution: 0,
        settle: 2,
        ..Default::default()
    };
    gpu.graphics.path = crate::pipeline::pt::Options {
        enabled: true,
        resolution: 2,
        preview: independent,
        accumulate: true,
        ..Default::default()
    };
    let main = gpu.graphics.path.extent(gpu.extent);
    let low = crate::pipeline::pt::Options {
        resolution: 0,
        ..Default::default()
    }
    .extent(gpu.extent);
    show(&mut gpu, frame, [true; 2], Shadows::Off, false);
    for _ in 0..45 {
        show(&mut gpu, reflected, [true; 2], Shadows::Off, false);
        if gpu
            .graphics
            .path_state()
            .is_some_and(|s| s.displayed_preview)
        {
            break;
        }
    }
    let status = gpu.graphics.path_state().unwrap();
    assert!(status.displayed_preview && status.displayed.is_some_and(|(extent, _)| extent == low));
    // Раскачивание ниже порога RC3 и независимо меняющаяся геометрия.
    let now = Instant::now();
    for i in 0..100 {
        let mut f = reflected;
        f.view.eye.x += (i as f32).sin() * 0.001;
        f.pose.feet.x += (i % 5) as f32 * 0.012;
        show(&mut gpu, f, [true; 2], Shadows::Off, false);
        if gpu.graphics.path_state().is_some_and(|s| {
            s.displayed.is_some_and(|(extent, _)| extent == main) && !s.displayed_preview
        }) {
            break;
        }
        if now.elapsed().as_millis() < 260 {
            std::thread::sleep(std::time::Duration::from_millis(6));
        }
    }
    let status = gpu.graphics.path_state().unwrap();
    assert!(
        !status.displayed_preview && status.displayed.is_some_and(|(extent, _)| extent == main)
    );
    println!(
        "PT preview {}x{} then main {}x{}",
        low.width, low.height, main.width, main.height
    );
    gpu.graphics.path.frozen = true;
    for _ in 0..50 {
        show(&mut gpu, reflected, [true; 2], Shadows::Off, false);
        if gpu.graphics.path_published() == Some((main, 8)) {
            break;
        }
    }
    assert!(gpu.graphics.path_published() == Some((main, 8)));
    save(
        "pt-first",
        &show(&mut gpu, reflected, [true; 2], Shadows::Off, true),
    );
    gpu.graphics.reset_view_history();
    assert!(gpu.graphics.path_published().is_none());
    for _ in 0..50 {
        show(&mut gpu, third, [true; 2], Shadows::Off, false);
        if gpu.graphics.path_published() == Some((main, 8)) {
            break;
        }
    }
    assert!(gpu.graphics.path_published() == Some((main, 8)));
    save(
        "pt-third",
        &show(&mut gpu, third, [true; 2], Shadows::Off, true),
    );
}

#[test]
#[ignore = "POCO F3: CPU, Vulkan GPU и RSS на одинаковом маршруте"]
fn gpu_camera_cost() {
    let mut gpu = setup(2400, 1080);
    gpu.setup_profile();
    let level = Level::with_workshop();
    // Чередование сокращает влияние прогрева и порядка прогона.
    for (mode, shadows) in [Shadows::Quality, Shadows::Eco]
        .into_iter()
        .flat_map(|shadows| {
            [
                ViewMode::First,
                ViewMode::Third,
                ViewMode::Third,
                ViewMode::First,
            ]
            .map(move |mode| (mode, shadows))
        })
    {
        let mut frames = Vec::with_capacity(120);
        let simulation_start = cpu_clock().unwrap();
        crate::camera::tests::take(&level, 1, |_| mode, 120, |_, f, _, _, _| frames.push(f));
        let sim = (cpu_clock().unwrap().1 - simulation_start.1).as_secs_f64() * 1000. / 120.;
        for f in &frames[..10] {
            show(&mut gpu, *f, [true; 2], shadows, false);
        }
        let before = cpu_clock().unwrap();
        let mut times = Vec::new();
        let mut cpu_prepare = 0.;
        let mut fence = 0.;
        for f in frames {
            let frame_start = Instant::now();
            show(&mut gpu, f, [true; 2], shadows, false);
            fence += frame_start.elapsed().as_secs_f64() * 1000.;
            cpu_prepare += gpu.prepare_movement.as_secs_f64() * 1000.;
            times.push(gpu.elapsed_gpu().unwrap().iter().sum::<f64>());
        }
        let after = cpu_clock().unwrap();
        let mb = rss(&std::fs::read_to_string("/proc/self/status").unwrap());
        times.sort_by(f64::total_cmp);
        let len = times.len() as f64;
        let mean = times.iter().sum::<f64>() / len;
        println!(
            "CAMERA_COST {shadows:?} {mode:?} GPU={mean:.3} GPU_p95={:.3} CPU_PREP={:.3} SIM={sim:.3} CPU_MS={:.3} CPU_APP={:.2} FENCE={:.3} RSS={mb:?}",
            times[113],
            cpu_prepare / len,
            (after.1 - before.1).as_secs_f64() * 1000. / len,
            cpu_share(before, after).unwrap(),
            fence / len
        );
    }
}
