use super::{Mode, Pose, Probe, Shadows, Sun, Vec2, Vec3, vec2, vec3};
use crate::{
    atmosphere::Atmosphere,
    input::Layout,
    movement::{Animator, Options, Rig},
    replay::scenarios,
    sim::{Player, Profile},
};
use std::{io::Write, time::Instant};

fn setup(width: u32, height: u32) -> Probe {
    let mut gpu = Probe::with_size(width, height);
    gpu.with_workshop();
    gpu.graphics.pbr = true;
    gpu.graphics.normals = true;
    gpu.graphics.atmosphere = Atmosphere::default().control(0.125);
    gpu.use_pose_pitch = true;
    gpu
}

fn step(
    p: &mut Player,
    level: &crate::level::Level,
    anim: &mut Animator,
    case: usize,
    t: u64,
    options: Options,
) -> (Pose, Rig) {
    let before = p.pose;
    let vy = p.velocity.y;
    let cmd = if case == 6 {
        let start = 6..=160;
        let restart = 325..=391;
        crate::sim::Command {
            stick: if start.contains(&t) || restart.contains(&t) {
                vec2(0., 0.55)
            } else {
                Vec2::ZERO
            },
            released: t == 161 || t == 392,
            jump: t == 247,
            ..Default::default()
        }
    } else {
        scenarios::command(case, t)
    };
    p.step(level, cmd);
    anim.step(level, before, vy, p, options, false);
    (p.pose, anim.sample(level, p.pose, 1.).unwrap())
}

fn camera(mut pose: Pose, offset: Vec3) -> Pose {
    let view = vec3(0., 0.78, 0.);
    pose.camera = pose.feet + view + offset;
    let d = -offset.normalize();
    pose.yaw = d.x.atan2(d.z);
    pose.pitch = d.y.asin();
    pose
}

fn image(gpu: &mut Probe, body: Pose, view: Pose, rig: Option<Rig>, shadows: Shadows) -> Vec<u8> {
    gpu.movement = rig;
    let aspect = gpu.extent.width as f32 / gpu.extent.height as f32;
    gpu.render(
        body,
        view.camera,
        view.projection(aspect),
        Sun::default(),
        shadows,
    )
}

#[test]
#[ignore = "Vulkan: тени, контакты, отключение и позы в движении + локальные материалы"]
fn gpu_movement_export() {
    let mut gpu = setup(960, 432);
    let output = std::env::var_os("ZR_CAPTURE_DIR").map(std::path::PathBuf::from);
    let mut anim = Animator::default();
    let mut player = scenarios::spawn(&gpu.level, 5);
    let mut file = output.as_ref().map(|root| {
        std::io::BufWriter::new(std::fs::File::create(root.join("movement.raw")).unwrap())
    });
    let mut peak = 0.0_f32;
    let mut last_land = None;
    for t in 0..420 {
        let (body, rig) = step(&mut player, &gpu.level, &mut anim, 6, t, Options::ON);
        peak = peak.max(body.feet.y);
        if t == 24 {
            let view = camera(body, vec3(-3.2, 0.05, 0.2));
            let original = image(&mut gpu, body, view, None, Shadows::Adaptive);
            let animated = image(&mut gpu, body, view, Some(rig), Shadows::Adaptive);
            assert!(original != animated);
            assert!(original == image(&mut gpu, body, view, None, Shadows::Adaptive));
            let a = image(&mut gpu, body, view, None, Shadows::Off);
            let b = image(&mut gpu, body, view, Some(rig), Shadows::Off);
            assert!(a != b, "Движение работает при выключенных тенях");
            gpu.graphics.contact = 4;
            assert!(b != image(&mut gpu, body, view, Some(rig), Shadows::Off));
            gpu.graphics.contact = 0;
        }
        if t > 247 && last_land.is_none() && player.grounded {
            last_land = Some(t);
        }
        if let Some(video) = file.as_mut().filter(|_| t * 24 / 60 != (t + 1) * 24 / 60) {
            // Следуем только по горизонтали. Подъём и посадка видны относительно пола.
            let mut view = camera(body, vec3(-2.95, 0.12, -0.55));
            view.camera.y -= body.feet.y * 0.75;
            video
                .write_all(&image(&mut gpu, body, view, Some(rig), Shadows::Adaptive))
                .unwrap();
        }
    }
    if let Some(video) = file.as_mut() {
        video.flush().unwrap();
    }
    assert!(peak > 0.8 && last_land.is_some());
    println!(
        "video 168x960x432 at 24 FPS / jump {peak:.3}m / land tick {}",
        last_land.unwrap()
    );
    let mut ramp = scenarios::spawn(&gpu.level, 1);
    let mut animator = Animator::default();
    for t in 0..156 {
        let (body, rig) = step(&mut ramp, &gpu.level, &mut animator, 1, t, Options::ON);
        if t == 155 {
            let view = camera(body, vec3(-2.5, -0.1, 1.3));
            let shot = image(&mut gpu, body, view, Some(rig), Shadows::Adaptive);
            if let Some(path) = &output {
                std::fs::write(path.join("ramp.raw"), shot).unwrap();
            }
        }
    }
}

#[test]
#[ignore = "POCO F3: одинаковые позы с прежней и новой моделью, прямой и обратный порядок"]
fn gpu_movement_cost() {
    let mut gpu = setup(2400, 1080);
    gpu.ui_mode = Some(Mode::K3);
    let mut monitor = crate::monitor::Monitor::new(None);
    monitor.set_active(true);
    let layout = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
    gpu.overlay = monitor
        .vertices(layout, Mode::K3, Profile::B, true)
        .to_vec();
    gpu.setup_profile();
    let mut p = scenarios::spawn(&gpu.level, 5);
    let mut poses = Vec::new();
    for t in 0..256 {
        let old = p.pose;
        let vy = p.velocity.y;
        p.step(&gpu.level, scenarios::command(5, t));
        poses.push((old, vy, p.pose, p.grounded, p.velocity));
    }
    for (round, modes) in [[false, true], [true, false]].into_iter().enumerate() {
        for active in modes {
            let mut motion = Animator::default();
            let mut costs = [0.; 120];
            let mut gpu_ms = [0.; 120];
            let mut setup = [0.; 120];
            for (i, (old, vy, pose, ground, vel)) in poses.iter().copied().enumerate() {
                p.pose = pose;
                p.grounded = ground;
                p.velocity = vel;
                let start = Instant::now();
                motion.step(
                    &gpu.level,
                    old,
                    vy,
                    &p,
                    if active {
                        Options::ON
                    } else {
                        Options::default()
                    },
                    false,
                );
                gpu.movement = motion.sample(&gpu.level, pose, 1.);
                let cpu = start.elapsed();
                if i % 2 != 0 {
                    continue;
                }
                let view = camera(pose, vec3(-3.2, 0.12, 0.15));
                gpu.submit(
                    pose,
                    view.camera,
                    view.projection(20. / 9.),
                    Sun::default(),
                    Shadows::Adaptive,
                    false,
                );
                assert!(gpu.graphics.pbr_active());
                if i >= 16 {
                    let ix = i / 2 - 8;
                    costs[ix] = cpu.as_secs_f64() * 1000.;
                    setup[ix] = gpu.prepare_movement.as_secs_f64() * 1000.;
                    gpu_ms[ix] = gpu.elapsed_gpu().unwrap().iter().sum::<f64>();
                }
            }
            println!("movement round {round} active {active}");
            for (label, data) in [
                ("CPU_pose", &mut costs),
                ("CPU_mesh", &mut setup),
                ("GPU", &mut gpu_ms),
            ] {
                data.sort_by(f64::total_cmp);
                println!(
                    "{label} mean {:.4} p95 {:.4} p99 {:.4} ms",
                    data.iter().sum::<f64>() / 120.,
                    data[113],
                    data[118]
                );
            }
        }
    }
}
