use super::{Mode, Player, Pose, Probe, Shadows, Sun, Vec2, Vec3, vec2, vec3};
use crate::{atmosphere::Atmosphere, scene::workshop};

const ASPECT: f32 = 20. / 9.;

fn setup() -> Probe {
    let mut gpu = Probe::with_size(2400, 1080);
    gpu.with_workshop();
    gpu.graphics.pbr = true;
    gpu.graphics.normals = true;
    gpu.use_pose_pitch = true;
    gpu.graphics.atmosphere = Atmosphere::default().control(0.125);
    gpu.inspect = true;
    gpu
}

fn view(gpu: &Probe, eye: Vec3, target: Vec3) -> Pose {
    let mut pose = Player::new(&gpu.level, ASPECT).pose;
    let direction = (target - eye).normalize();
    pose.camera = eye;
    pose.yaw = direction.x.atan2(direction.z);
    pose.pitch = direction.y.asin();
    pose
}

fn photo(gpu: &mut Probe, pose: Pose, sun: Sun, bounce: u8) -> Vec<u8> {
    gpu.graphics.bounce = bounce;
    let data = gpu.render(
        pose,
        pose.camera,
        pose.projection(ASPECT),
        sun,
        Shadows::Adaptive,
    );
    assert!(gpu.graphics.pbr_active());
    data
}

fn export(name: &str, data: &[u8]) {
    if let Some(output) = std::env::var_os("ZR_CAPTURE_DIR") {
        std::fs::write(
            std::path::Path::new(&output).join(format!("{name}.raw")),
            data,
        )
        .unwrap();
    }
}

fn difference(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(p, q)| p != q)
        .count()
}

#[test]
#[ignore = "Диффузный свет при разных положениях солнца и локальном отражении"]
fn gpu_bounce() {
    let mut gpu = setup();
    let rack = workshop::inspect(&gpu.level, ASPECT, false);
    let angle = view(&gpu, vec3(8.82, 1.06, -27.65), vec3(6.6, 0.93, -28.69));
    let yard = view(&gpu, vec3(-10., 1.5, -12.), vec3(-9., 0., -7.));
    let sun = Sun::default();
    println!("sun {} / {} phase 0.125", sun.azimuth(), sun.elevation());
    for (name, pose) in [("rack", rack), ("angle", angle), ("yard", yard)] {
        let base = photo(&mut gpu, pose, sun, 0);
        let half = photo(&mut gpu, pose, sun, 2);
        let full = photo(&mut gpu, pose, sun, 4);
        assert!(base == photo(&mut gpu, pose, sun, 0));
        let changed = difference(&base, &full);
        println!("{name} camera {:?} / changed {changed}", pose.camera);
        if name == "yard" {
            assert!(base == full, "Освещение вне мастерской изменилось");
        } else {
            assert!(base != half);
            assert!(half != full);
            export(&format!("{name}-bounce"), &full);
        }
        export(&format!("{name}-base"), &base);
    }
    for quarter in [0, 1, 2] {
        let sun = Sun {
            quarter,
            ..Sun::default()
        };
        for reflection in [0, 4] {
            gpu.graphics.reflection = reflection;
            let base = photo(&mut gpu, rack, sun, 0);
            let full = photo(&mut gpu, rack, sun, 4);
            assert!(base != full);
            assert!(base == photo(&mut gpu, rack, sun, 0));
            println!(
                "azimuth {} local {reflection} changed {}",
                sun.azimuth(),
                difference(&base, &full)
            );
        }
    }
    gpu.graphics.reflection = 0;
    gpu.graphics.atmosphere = None;
    assert_eq!(photo(&mut gpu, rack, sun, 0), photo(&mut gpu, rack, sun, 4));
    gpu.graphics.pbr = false;
    gpu.ui_mode = Some(Mode::K2);
    gpu.graphics.bounce = 0;
    let base = gpu.render(
        rack,
        rack.camera,
        rack.projection(ASPECT),
        sun,
        Shadows::Adaptive,
    );
    gpu.graphics.bounce = 4;
    assert!(
        base == gpu.render(
            rack,
            rack.camera,
            rack.projection(ASPECT),
            sun,
            Shadows::Adaptive
        )
    );
}

fn lighting(gpu: &mut Probe, pose: Pose, mode: u8) -> Vec<u8> {
    gpu.graphics.contact = (mode >> 1) * 4;
    photo(gpu, pose, Sun::default(), (mode & 1) * 4)
}

fn compare(gpu: &mut Probe, name: &str, pose: Pose) {
    let base = lighting(gpu, pose, 0);
    let bounce = lighting(gpu, pose, 1);
    let contact = lighting(gpu, pose, 2);
    let both = lighting(gpu, pose, 3);
    let changed = difference(&base, &contact);
    let lighter = base
        .chunks_exact(4)
        .zip(contact.chunks_exact(4))
        .filter(|(a, b)| b[..3].iter().zip(a.iter()).any(|(x, y)| x > y))
        .count();
    println!(
        "{name} camera {:?} feet {:?} bounce {} contact {changed} both {} lighter {lighter}",
        pose.camera,
        pose.feet,
        difference(&base, &bounce),
        difference(&base, &both)
    );
    assert!(changed > 0 && lighter == 0);
    assert!(base == lighting(gpu, pose, 0));
    for (suffix, pixels) in [
        ("base", base),
        ("bounce", bounce),
        ("contact", contact),
        ("both", both),
    ] {
        export(&format!("{name}-{suffix}"), &pixels);
    }
}

#[test]
#[ignore = "Сопоставление четырёх вариантов освещения и опор на Vulkan"]
fn gpu_lighting() {
    let mut gpu = setup();
    let post = view(&gpu, vec3(8.7, 1.15, -23.8), vec3(9.25, 0., -25.58));
    let crates = view(&gpu, vec3(11.9, 1.25, -26.3), vec3(11.3, 0., -28.35));
    compare(&mut gpu, "post", post);
    compare(&mut gpu, "crates", crates);
    let rack = workshop::inspect(&gpu.level, ASPECT, false);
    compare(&mut gpu, "shelf", rack);
    gpu.inspect = false;
    let mut player = Player::new(&gpu.level, ASPECT);
    player.pose.feet = vec3(-9., 0., -14.);
    player.pose.yaw = 0.3;
    let eye = vec3(-8.1, 1.48, -15.6);
    let anchor = view(&gpu, eye, player.pose.feet + Vec3::Y * 0.35);
    let fixed = |p: Pose| Pose {
        camera: eye,
        pitch: anchor.pitch,
        yaw: anchor.yaw,
        ..p
    };
    // Одинаковая камера при измерении опоры, ориентация модели задаётся yaw.
    let ground = fixed(player.pose);
    compare(&mut gpu, "ground", ground);
    let before = lighting(&mut gpu, ground, 2);
    let mut peak = 0.;
    let mut air = ground;
    for i in 0..180 {
        player.step(
            &gpu.level,
            crate::sim::Command {
                jump: i == 0,
                ..Default::default()
            },
        );
        if player.pose.feet.y > peak {
            peak = player.pose.feet.y;
            air = fixed(player.pose);
        }
    }
    assert!(peak > 0.5);
    let a = lighting(&mut gpu, air, 0);
    let b = lighting(&mut gpu, air, 2);
    assert!(a == b);
    export("air-base", &a);
    export("air-contact", &b);
    let landing = fixed(player.pose);
    let landed = lighting(&mut gpu, landing, 2);
    assert!(before == landed);
    export("landed-contact", &landed);
    println!(
        "jump {peak:.3} m air {} landing {}",
        difference(&a, &b),
        difference(&before, &landed)
    );
}

#[test]
#[ignore = "Опора на краю ступени и на наклонной поверхности"]
fn gpu_supports() {
    let mut gpu = setup();
    gpu.inspect = false;
    for (name, point) in [
        ("edge", vec3(11.3, 0.64, 13.5)),
        ("ramp", vec3(10., 0.32, 16.)),
    ] {
        let mut p = view(&gpu, point + vec3(-0.9, 1.5, -1.6), point + Vec3::Y * 0.3);
        p.feet = point;
        compare(&mut gpu, name, p);
    }
}

#[test]
#[ignore = "Совместимость света с локальным отражением и классикой"]
fn gpu_lighting_switch() {
    let mut gpu = setup();
    let rack = workshop::inspect(&gpu.level, ASPECT, false);
    gpu.graphics.reflection = 4;
    let steel = workshop::inspect(&gpu.level, ASPECT, true);
    let local = lighting(&mut gpu, steel, 0);
    let combined = lighting(&mut gpu, steel, 3);
    assert!(local != combined && local == lighting(&mut gpu, steel, 0));
    gpu.graphics.reflection = 0;
    gpu.graphics.pbr = false;
    gpu.ui_mode = Some(Mode::K2);
    assert!(lighting_classic(&mut gpu, rack, 0) == lighting_classic(&mut gpu, rack, 3));
}

fn lighting_classic(gpu: &mut Probe, pose: Pose, mode: u8) -> Vec<u8> {
    gpu.graphics.contact = (mode >> 1) * 4;
    gpu.graphics.bounce = (mode & 1) * 4;
    gpu.render(
        pose,
        pose.camera,
        pose.projection(ASPECT),
        Sun::default(),
        Shadows::Off,
    )
}

#[test]
#[ignore = "Проход через край навеса с постоянным направлением камеры"]
fn gpu_canopy_edge() {
    let mut gpu = setup();
    let mut last = None;
    let mut max_step = 0.0_f64;
    let mut max_delta = 0.0_f64;
    for i in 0..=48 {
        let z = -27.2 + i as f32 * 0.08;
        let target = vec3(6.5, 0., z);
        let pose = view(&gpu, target + vec3(0., 1.1, 0.65), target);
        let a = lighting(&mut gpu, pose, 0);
        let b = lighting(&mut gpu, pose, 1);
        let mut delta = 0.;
        for y in 520..560 {
            for x in 1180..1220 {
                let idx = (y * 2400 + x) * 4;
                delta += f64::from(b[idx + 1]) - f64::from(a[idx + 1]);
            }
        }
        delta /= 1600.;
        if let Some(prev) = last {
            max_step = max_step.max((delta - prev as f64).abs());
        }
        last = Some(delta);
        max_delta = max_delta.max(delta);
        if i % 12 == 0 {
            println!("edge {z:.2} delta {delta:.3}");
        }
    }
    println!("max step {max_step:.3} max delta {max_delta:.3}");
    assert!(max_delta > 1. && max_step < 3. && last.unwrap().abs() < 0.01);
}

#[test]
#[ignore = "Сравнение GPU 2400×1080, 8 кадров прогрева и 120 измерений на режим"]
fn gpu_lighting_cost() {
    let start = std::time::Instant::now();
    let mut gpu = setup();
    println!(
        "prep total {:.3} ms / {}",
        start.elapsed().as_secs_f64() * 1000.,
        gpu.graphics.material_status()
    );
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
    let begin = std::time::Instant::now();
    route.record(begin, Default::default(), "lighting");
    for name in ["mixed", "workshop"] {
        let sequence: Vec<_> = (0..128)
            .map(|i| {
                if name == "mixed" && i % 2 == 0 {
                    route.pose(begin + std::time::Duration::from_millis(i as u64 * 113))
                } else {
                    poses[i * 899 / 127]
                }
            })
            .collect();
        for round in 0..2 {
            for mode in if round == 0 {
                [0, 1, 2, 3]
            } else {
                [3, 2, 1, 0]
            } {
                gpu.graphics.bounce = (mode & 1) * 4;
                gpu.graphics.contact = (mode >> 1) * 4;
                let mut samples = [0.0; 120];
                for (i, p) in sequence.iter().enumerate() {
                    gpu.submit(
                        *p,
                        p.camera,
                        p.projection(ASPECT),
                        Sun::default(),
                        Shadows::Adaptive,
                        false,
                    );
                    assert!(gpu.graphics.pbr_active());
                    if i >= 8 {
                        samples[i - 8] = gpu.elapsed_gpu().unwrap().iter().sum::<f64>();
                    }
                }
                samples.sort_by(f64::total_cmp);
                println!(
                    "{name} {round} {mode} GPU mean {:.3} p95 {:.3} p99 {:.3} ms",
                    samples.iter().sum::<f64>() / 120.,
                    samples[113],
                    samples[118]
                );
            }
        }
    }
}
