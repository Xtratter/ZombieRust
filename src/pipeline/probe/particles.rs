use super::{Mode, Player, Pose, Probe, Shadows, Sun, vec2, vec3};
use crate::{
    input::{Layout, Touch},
    monitor::{Action, Choice, Monitor, Page},
    particles::{Contact, Options, SOURCE, System},
    scene::Vertex,
    sim::{Command, Profile},
};
use glam::{Vec2, Vec3};
use std::io::Write;
use std::time::{Duration, Instant};

fn scene(width: u32, height: u32) -> (Probe, Pose) {
    let mut gpu = Probe::with_size(width, height);
    gpu.with_workshop();
    gpu.graphics.pbr = true;
    gpu.graphics.normals = true;
    gpu.graphics.atmosphere = crate::atmosphere::Atmosphere::default().control(0.125);
    gpu.use_pose_pitch = true;
    let mut pose = Player::new(&gpu.level, 20. / 9.).pose;
    pose.camera = vec3(7.5, 1.65, -23.8);
    pose.feet = vec3(8.95, 0., -25.82);
    let direction = (vec3(7.5, 0.6, -27.15) - pose.camera).normalize();
    pose.yaw = direction.x.atan2(direction.z);
    pose.pitch = direction.y.asin();
    (gpu, pose)
}

fn scripted(pose: Pose, tick: usize) -> Contact {
    let cycle = tick % 36;
    let phase = (tick as f32 * 0.047).sin();
    let mut pose = pose;
    pose.feet = vec3(7.42 + phase, 0., -25.84);
    Contact {
        before: Pose {
            feet: pose.feet - vec3(0.07, 0., 0.),
            ..pose
        },
        pose,
        grounded: cycle < 30,
        was_grounded: cycle != 0 && cycle <= 30,
        fall_speed: -4.5,
        rig: None,
    }
}

fn one(gpu: &mut Probe, pose: Pose, read: bool) -> Vec<u8> {
    gpu.submit(
        pose,
        pose.camera,
        pose.projection(20. / 9.),
        Sun::default(),
        Shadows::Adaptive,
        read,
    )
}

#[test]
#[ignore = "Прогон A/B на Adreno, ZR_PARTICLES=0..3, отдельно по процессам"]
fn gpu_particle_cost() {
    let (mut gpu, pose) = scene(2400, 1080);
    gpu.setup_profile();
    let mode: u8 = std::env::var("ZR_PARTICLES").unwrap().parse().unwrap();
    let tier = std::env::var("ZR_PARTICLE_TIER")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2);
    let shadows = Shadows::tier(tier);
    let options = Options {
        smoke: mode & 1 != 0,
        dust: mode & 2 != 0,
        ..Default::default()
    };
    let mut fx = System::default();
    let mut gpu_ms = [0.; 120];
    let mut cpu_ms = [0.; 120];
    let mut max_triangles = 0;
    for tick in 0..180 {
        let start = Instant::now();
        fx.tick(
            &gpu.level,
            scripted(pose, tick),
            Sun::default(),
            0.5,
            options,
        );
        gpu.particle_vertices.clear();
        gpu.particle_vertices
            .extend_from_slice(fx.build(pose, options));
        let fx_cpu = start.elapsed();
        gpu.submit(
            pose,
            pose.camera,
            pose.projection(20. / 9.),
            Sun::default(),
            shadows,
            false,
        );
        if tick >= 60 {
            gpu_ms[tick - 60] = gpu.elapsed_gpu().unwrap().iter().sum::<f64>();
            cpu_ms[tick - 60] = (fx_cpu + gpu.prepare_movement).as_secs_f64() * 1000.;
            max_triangles = max_triangles.max(gpu.particle_vertices.len() / 3);
        }
    }
    assert!(gpu.graphics.pbr_active());
    assert_eq!(gpu.graphics.particle_pipeline.is_some(), mode != 0);
    for (name, data) in [("GPU", &mut gpu_ms), ("CPU", &mut cpu_ms)] {
        data.sort_unstable_by(f64::total_cmp);
        let mean = data.iter().sum::<f64>() / data.len() as f64;
        println!(
            "{name} mode {mode} mean {mean:.3} p95 {:.3} p99 {:.3}",
            data[113], data[118]
        );
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let peak = status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .unwrap_or("VmHWM: N/A");
    println!("MEM mode {mode} {peak} triangles {max_triangles}");
}

#[test]
#[ignore = "Проверка перекрытия пыли и дыма твёрдой геометрией на Vulkan"]
fn gpu_particle_depth() {
    let (mut gpu, pose) = scene(720, 324);
    let baseline = one(&mut gpu, pose, true);
    let quad = |z| {
        let p = vec3(SOURCE.x, 0.8, z);
        let verts = [
            vec2(-1., -1.),
            vec2(1., -1.),
            vec2(1., 1.),
            vec2(-1., -1.),
            vec2(1., 1.),
            vec2(-1., 1.),
        ];
        verts.map(|uv| Vertex {
            position: (p + (Vec3::X * uv.x + Vec3::Y * uv.y) * 0.28).to_array(),
            normal: uv.extend(0.8).to_array(),
            color: [0.85, 0.68, 0.5],
            material: crate::particles::MATERIAL,
        })
    };
    gpu.particle_vertices = quad(-26.4).to_vec();
    let visible = one(&mut gpu, pose, true);
    assert_ne!(baseline, visible);
    gpu.particle_vertices = quad(-31.8).to_vec();
    let hidden = one(&mut gpu, pose, true);
    assert_eq!(
        baseline, hidden,
        "частицы за стеной не проходят проверку глубины"
    );
}

#[test]
#[ignore = "Кадр карточки и видеозапись реальных кадров Vulkan"]
fn gpu_particle_showcase() {
    let dir = std::path::PathBuf::from(std::env::var_os("ZR_CAPTURE_DIR").unwrap());
    let (mut gpu, pose) = scene(720, 324);
    gpu.ui_mode = Some(Mode::K3);
    let mut monitor = Monitor::new(None);
    let layout = Layout::new(vec2(720., 324.), Vec2::ZERO, vec2(720., 324.)).density(1.15);
    monitor.vertices(layout, Mode::K3, Profile::B, true);
    monitor.open();
    let now = Instant::now();
    let touch = |m: &mut Monitor, kind, point, ms| {
        m.touch_at(layout, kind, 1, point, now + Duration::from_millis(ms))
    };
    let tap = |m: &mut Monitor, action, ms| {
        let p = m.center(layout, action);
        touch(m, Touch::Down, p, ms);
        touch(m, Touch::Up, p, ms + 40);
    };
    tap(&mut monitor, Action::Open(Page::Graphics), 0);
    tap(&mut monitor, Action::Open(Page::Lighting), 70);
    let p = monitor.center(layout, Action::Apply(Choice::RayAo));
    touch(&mut monitor, Touch::Down, p, 130);
    touch(&mut monitor, Touch::Up, p, 581);
    assert!(monitor.back()); // Закрытие карточки через Back восстанавливает страницу.
    touch(&mut monitor, Touch::Down, p, 610);
    touch(&mut monitor, Touch::Up, p, 1061);
    gpu.overlay = monitor
        .vertices(layout, Mode::K3, Profile::B, true)
        .to_vec();
    std::fs::write(dir.join("help.rgba"), one(&mut gpu, pose, true)).unwrap();

    let mut encode = std::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
            "720x324",
            "-framerate",
            "24",
            "-i",
            "-",
            "-an",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-preset",
            "veryfast",
            "-crf",
            "25",
            "-movflags",
            "+faststart",
        ])
        .arg(dir.join("showcase.mp4"))
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stream = encode.stdin.take().unwrap();
    for _ in 0..20 {
        stream.write_all(&one(&mut gpu, pose, true)).unwrap();
    }
    assert!(monitor.back());
    assert!(monitor.back());
    assert!(monitor.back());
    tap(&mut monitor, Action::Open(Page::Diagnostics), 1150);
    monitor.summary("POCO F3 / Adreno 650 / Vulkan\n".repeat(16));
    let start = vec2(455., 278.);
    touch(&mut monitor, Touch::Down, start, 1250);
    for i in 0..8 {
        touch(
            &mut monitor,
            Touch::Move,
            start - Vec2::Y * (i as f32 * 13.),
            1250 + i * 18,
        );
        gpu.overlay = monitor
            .vertices(layout, Mode::K3, Profile::B, true)
            .to_vec();
        stream.write_all(&one(&mut gpu, pose, true)).unwrap();
    }
    let end = start - Vec2::Y * 91.;
    touch(&mut monitor, Touch::Up, end, 1385);
    for i in 0..16 {
        monitor.advance_menu(now + Duration::from_millis(1385 + i * 42));
        gpu.overlay = monitor
            .vertices(layout, Mode::K3, Profile::B, true)
            .to_vec();
        stream.write_all(&one(&mut gpu, pose, true)).unwrap();
    }
    let options = Options {
        smoke: true,
        dust: true,
        dust_power: 3,
        ..Default::default()
    };
    let mut fx = System::default();
    gpu.overlay.clear();
    gpu.ui_mode = None;
    let mut player = Player::new(&gpu.level, 20. / 9.);
    player.pose.feet = vec3(7.5, 0., -25.9);
    player.pose.yaw = pose.yaw;
    for tick in 0..200 {
        let before = player.pose;
        let was_grounded = player.grounded;
        let fall_speed = player.velocity.y;
        let direction = if tick / 50 % 2 == 0 { 0.52 } else { -0.52 };
        player.step(
            &gpu.level,
            Command {
                stick: vec2(direction, 0.),
                jump: tick == 34 || tick == 123,
                ..Default::default()
            },
        );
        fx.tick(
            &gpu.level,
            Contact {
                before,
                pose: player.pose,
                was_grounded,
                grounded: player.grounded,
                fall_speed,
                rig: None,
            },
            Sun::default(),
            0.5,
            options,
        );
        if tick % 2 == 0 {
            let frame = Pose {
                feet: player.pose.feet,
                height: player.pose.height,
                ..pose
            };
            gpu.particle_vertices.clear();
            gpu.particle_vertices
                .extend_from_slice(fx.build(frame, options));
            stream.write_all(&one(&mut gpu, frame, true)).unwrap();
        }
    }
    drop(stream);
    assert!(encode.wait().unwrap().success());
}
