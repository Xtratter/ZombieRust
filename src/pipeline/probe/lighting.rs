use super::{Mode, Player, Pose, Probe, Shadows, Sun, Vec3, vec3};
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
