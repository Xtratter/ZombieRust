use super::{Mode, Player, Probe, Shadows, Sun, Vec2, vec2};
use crate::{input::Layout, monitor::Monitor, sim::Profile};

fn setup() -> (Probe, Layout) {
    let mut gpu = Probe::with_size(2400, 1080);
    gpu.with_workshop();
    gpu.graphics.pbr = true;
    gpu.graphics.normals = true;
    gpu.graphics.atmosphere = crate::atmosphere::Atmosphere::default().control(0.125);
    gpu.use_pose_pitch = true;
    gpu.ui_mode = Some(Mode::K3);
    let layout = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO).density(2.25);
    (gpu, layout)
}

fn capture(gpu: &mut Probe, file: &str) {
    let p = Player::new(&gpu.level, 20. / 9.).pose;
    let data = gpu.render(
        p,
        p.camera,
        p.projection(20. / 9.),
        Sun::default(),
        if gpu.ui_mode == Some(Mode::K2) {
            Shadows::Off
        } else {
            Shadows::Adaptive
        },
    );
    println!(
        "{file} len {} hud_start {} scene_len {} rgba {:?}",
        gpu.overlay.len(),
        gpu.graphics.hud_start,
        gpu.scene.data().0.len(),
        &data[0..4]
    );
    if file.starts_with("resolution-menu") {
        assert!(
            data.chunks_exact(4).all(|p| p[3] == 255),
            "HUD must preserve opaque scene alpha"
        );
    }
    if file == "menu" {
        assert!(data[0] < 50 && data[1] < 60);
    }
    let path = std::env::var_os("ZR_CAPTURE_DIR").unwrap();
    std::fs::write(
        std::path::Path::new(&path).join(format!("{file}.raw")),
        data,
    )
    .unwrap();
}

#[test]
#[ignore = "Сравнение HUD и меню на Vulkan"]
fn gpu_ui_export() {
    let (mut gpu, layout) = setup();
    let mut monitor = Monitor::new(None);
    monitor.set_active(true);
    gpu.overlay = monitor
        .vertices(layout, Mode::K3, Profile::B, true)
        .to_vec();
    capture(&mut gpu, "hud");
    monitor.open();
    gpu.overlay = monitor
        .vertices(layout, Mode::K3, Profile::B, true)
        .to_vec();
    capture(&mut gpu, "menu");
    use crate::monitor::{Action, Choice, Page};
    let scene = |m: &mut Monitor, gpu: &mut Probe, name: &str| {
        gpu.overlay = m.vertices(layout, Mode::K3, Profile::B, true).to_vec();
        capture(gpu, name);
    };
    let choose = |m: &mut Monitor, a: Action| {
        let p = m.center(layout, a);
        m.touch(layout, crate::input::Touch::Down, 1, p);
        m.touch(layout, crate::input::Touch::Up, 1, p)
    };
    choose(&mut monitor, Action::Open(Page::Graphics));
    scene(&mut monitor, &mut gpu, "graphics");
    choose(&mut monitor, Action::Open(Page::Quality));
    scene(&mut monitor, &mut gpu, "quality");
    choose(&mut monitor, Action::Back);
    choose(&mut monitor, Action::Open(Page::Shadows));
    scene(&mut monitor, &mut gpu, "shadows");
    choose(&mut monitor, Action::Back);
    choose(&mut monitor, Action::Open(Page::Materials));
    scene(&mut monitor, &mut gpu, "materials");
    choose(&mut monitor, Action::Apply(Choice::Local));
    scene(&mut monitor, &mut gpu, "local-settings");
    choose(&mut monitor, Action::Apply(Choice::Local));
    choose(&mut monitor, Action::Back);
    choose(&mut monitor, Action::Open(Page::Sky));
    scene(&mut monitor, &mut gpu, "atmosphere");
    let p = monitor.center(layout, Action::Step(Choice::Haze, 1));
    monitor.touch(layout, crate::input::Touch::Down, 1, p);
    scene(&mut monitor, &mut gpu, "haze-press");
    monitor.touch(layout, crate::input::Touch::Up, 1, p);
    scene(&mut monitor, &mut gpu, "haze");
    choose(&mut monitor, Action::Back);
    choose(&mut monitor, Action::Open(Page::Interface));
    scene(&mut monitor, &mut gpu, "interface");
    choose(&mut monitor, Action::Open(Page::Pick(Choice::Scale)));
    choose(&mut monitor, Action::Select(Choice::Scale, 2));
    scene(&mut monitor, &mut gpu, "large");
    choose(&mut monitor, Action::Open(Page::Tests));
    scene(&mut monitor, &mut gpu, "tests");
    choose(&mut monitor, Action::Open(Page::TestGroup(true)));
    let start = vec2(1500., 820.);
    monitor.touch(layout, crate::input::Touch::Down, 1, start);
    monitor.touch(layout, crate::input::Touch::Move, 1, start - Vec2::Y * 590.);
    monitor.touch(layout, crate::input::Touch::Up, 1, start - Vec2::Y * 590.);
    scene(&mut monitor, &mut gpu, "scroll");
    choose(&mut monitor, Action::Open(Page::Test(Choice::Long60)));
    scene(&mut monitor, &mut gpu, "card");
    choose(&mut monitor, Action::Back);
    scene(&mut monitor, &mut gpu, "returned");
    choose(&mut monitor, Action::Open(Page::Diagnostics));
    monitor.summary(format!(
        "Vulkan 1.1 / Adreno 650 / K3\n{}\n{}",
        gpu.graphics.status(),
        gpu.graphics.material_status()
    ));
    scene(&mut monitor, &mut gpu, "diagnostics");
    let report = std::env::var_os("ZR_UI_REPORT")
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    assert!(!report.contains("/data/"));
    monitor.report(report.clone());
    scene(&mut monitor, &mut gpu, "report");
    choose(&mut monitor, Action::Open(Page::Log));
    scene(&mut monitor, &mut gpu, "log");
    let copied = choose(&mut monitor, Action::Copy);
    assert_eq!(copied, Some(Choice::CopyReport));
    assert_eq!(monitor.report_text(), report);
    monitor.copied();
    scene(&mut monitor, &mut gpu, "copy");
    monitor.close();
    monitor.set_active(true);
    gpu.level = crate::level::Level::new();
    gpu.scene = crate::scene::Scene::new(&gpu.level);
    gpu.graphics.uploaded = None;
    gpu.ui_mode = Some(Mode::K2);
    gpu.graphics.atmosphere = None;
    gpu.overlay = monitor
        .vertices(layout, Mode::K2, Profile::B, true)
        .to_vec();
    capture(&mut gpu, "hud-k2");
    monitor.open();
    gpu.overlay = monitor
        .vertices(layout, Mode::K2, Profile::B, true)
        .to_vec();
    capture(&mut gpu, "menu-k2");
}

#[test]
#[ignore = "Стоимость HUD без меню при фиксированной позе"]
fn gpu_ui_cost() {
    let (mut gpu, layout) = setup();
    gpu.setup_profile();
    let p = Player::new(&gpu.level, 20. / 9.).pose;
    let mut monitor = Monitor::new(None);
    monitor.set_active(true);
    let overlay = monitor
        .vertices(layout, Mode::K3, Profile::B, true)
        .to_vec();
    for round in 0..2 {
        for active in [round == 1, round == 0] {
            gpu.ui_mode = active.then_some(Mode::K3);
            gpu.overlay = if active { overlay.clone() } else { Vec::new() };
            let mut data = Vec::new();
            for frame in 0..128 {
                gpu.submit(
                    p,
                    p.camera,
                    p.projection(20. / 9.),
                    Sun::default(),
                    Shadows::Adaptive,
                    false,
                );
                if frame >= 8 {
                    data.push(gpu.elapsed_gpu().unwrap()[2]);
                }
            }
            data.sort_by(f64::total_cmp);
            println!(
                "HUD {round} {active} vertices {} main mean {:.4} p95 {:.4} p99 {:.4} ms",
                gpu.overlay.len(),
                data.iter().sum::<f64>() / 120.,
                data[113],
                data[118]
            );
        }
    }
}

#[test]
#[ignore = "Проверка меню освещения на Vulkan при двух масштабах"]
fn gpu_lighting_menu() {
    use crate::input::Touch;
    use crate::monitor::{Action, Choice, Page};
    let (mut gpu, layout) = setup();
    let mut m = Monitor::new(None);
    m.enable_runner();
    m.open();
    let tap = |m: &mut Monitor, a| {
        let p = m.center(layout, a);
        m.touch(layout, Touch::Down, 1, p);
        m.touch(layout, Touch::Up, 1, p);
    };
    for (name, scale) in [("menu100", 0), ("menu130", 2)] {
        tap(&mut m, Action::Open(Page::Interface));
        tap(&mut m, Action::Open(Page::Pick(Choice::Scale)));
        tap(&mut m, Action::Select(Choice::Scale, scale));
        tap(&mut m, Action::Open(Page::Graphics));
        tap(&mut m, Action::Open(Page::Lighting));
        tap(&mut m, Action::Apply(Choice::Bounce));
        tap(&mut m, Action::Apply(Choice::Contact));
        assert_eq!(m.indirect(), [4, 4]);
        gpu.overlay = m.vertices(layout, Mode::K3, Profile::B, true).to_vec();
        capture(&mut gpu, name);
        tap(&mut m, Action::Open(Page::Confirm(Choice::ResetLight)));
        tap(&mut m, Action::Apply(Choice::ResetLight));
        assert_eq!(m.indirect(), [0, 0]);
        tap(&mut m, Action::Back);
    }
}

#[test]
#[ignore = "Отображение указателя в оптическом центре Vulkan"]
fn gpu_cursor_export() {
    let (mut gpu, layout) = setup();
    let mut m = Monitor::new(None);
    m.enable_runner();
    let mut p = Player::new(&gpu.level, 20. / 9.).pose;
    p.camera = super::vec3(8.5, 1.14, -26.8);
    let d = (super::vec3(7.54, 0.74, -28.698) - p.camera).normalize();
    p.yaw = d.x.atan2(d.z);
    p.pitch = d.y.asin();
    gpu.inspect = true;
    gpu.scene.update_view(p, &Default::default(), layout, true);
    let mat = p.projection(20. / 9.);
    assert_eq!(
        gpu.scene.pick_surface(p, mat, false),
        Some("Сталь · сатинированная")
    );
    m.aim(&gpu.scene, p, mat, true);
    gpu.overlay = m.vertices(layout, Mode::K3, Profile::B, true).to_vec();
    let a = gpu.render(p, p.camera, mat, Sun::default(), Shadows::Adaptive);
    let center = (540 * 2400 + 1200) * 4;
    assert!(a[center..center + 3].iter().all(|v| *v > 224));
    if let Some(path) = std::env::var_os("ZR_CAPTURE_DIR") {
        std::fs::write(std::path::Path::new(&path).join("cursor.raw"), a).unwrap();
    }
}

#[test]
#[ignore = "Меню и фактические лучевые проходы на Vulkan"]
fn gpu_rt_master_menu() {
    use crate::{
        input::Touch,
        monitor::{Action, Choice, Page},
    };
    let (mut gpu, layout) = setup();
    let mut m = Monitor::new(None);
    m.enable_runner();
    m.vertices(layout, Mode::K3, Profile::B, true);
    m.open();
    let press = |m: &mut Monitor, a| {
        let p = m.center(layout, a);
        m.touch(layout, Touch::Down, 1, p);
        m.touch(layout, Touch::Up, 1, p)
    };
    gpu.overlay = m.vertices(layout, Mode::K3, Profile::B, true).to_vec();
    capture(&mut gpu, "root");
    press(&mut m, Action::Open(Page::Ray));
    gpu.overlay = m.vertices(layout, Mode::K3, Profile::B, true).to_vec();
    capture(&mut gpu, "rt");
    press(&mut m, Action::Open(Page::RayShadows));
    press(&mut m, Action::Open(Page::Pick(Choice::RayShadow)));
    press(&mut m, Action::Select(Choice::RayShadow, 2));
    press(&mut m, Action::Open(Page::Ray));
    press(&mut m, Action::Open(Page::RayContact));
    press(&mut m, Action::Apply(Choice::RayAo));
    let pose = Player::new(&gpu.level, 20. / 9.).pose;
    let draw = |m: &Monitor, gpu: &mut Probe| {
        gpu.graphics.rays = m.ray_effects();
        gpu.submit(
            pose,
            pose.camera,
            pose.projection(20. / 9.),
            Sun::default(),
            m.shadows(),
            false,
        );
        assert!(gpu.graphics.pbr_active());
    };
    draw(&m, &mut gpu);
    assert!(gpu.graphics.shadow.as_ref().unwrap().mask.is_none());
    assert!(gpu.graphics.rt.is_none());
    assert_eq!(m.indirect()[1], 4);
    press(&mut m, Action::Open(Page::Ray));
    assert_eq!(press(&mut m, Action::Apply(Choice::RayEnable)), None);
    assert!(!m.rt_enabled());
    press(&mut m, Action::Apply(Choice::RayEnable));
    draw(&m, &mut gpu);
    assert!(gpu.graphics.shadow.as_ref().unwrap().mask.is_some());
    assert!(gpu.graphics.rt.is_some() && gpu.graphics.rays.enabled());
    assert_eq!(m.indirect()[1], 0);
    press(&mut m, Action::Apply(Choice::RayEnable));
    draw(&m, &mut gpu);
    assert!(gpu.graphics.shadow.as_ref().unwrap().mask.is_none());
    assert_eq!(
        gpu.graphics.shader_flags() & m.ray_effects().shader_bits(),
        0
    );
    assert!(!gpu.graphics.rays.enabled() && m.indirect()[1] == 4);
    press(&mut m, Action::Apply(Choice::RayEnable));
    press(&mut m, Action::Apply(Choice::RayEnable));
    draw(&m, &mut gpu);
    assert!(gpu.graphics.shadow.as_ref().unwrap().mask.is_some());
    assert_eq!(gpu.graphics.rays.power, [4, 0, 0]);
}

#[test]
#[ignore = "Меню с фактическими размерами PT на Vulkan"]
fn gpu_path_resolution_menu() {
    use crate::{
        input::Touch,
        monitor::{Action, Choice, Page},
    };
    let (mut gpu, layout) = setup();
    let mut m = Monitor::new(None);
    m.enable_runner();
    m.path_surface(2400, 1080);
    m.vertices(layout, Mode::K3, Profile::B, true);
    m.open();
    let mut press = |a| {
        let p = m.center(layout, a);
        m.touch(layout, Touch::Down, 1, p);
        m.touch(layout, Touch::Up, 1, p);
    };
    press(Action::Open(Page::Ray));
    press(Action::Open(Page::RenderMethod));
    press(Action::Open(Page::Pick(Choice::PtResolution)));
    gpu.overlay = m.vertices(layout, Mode::K3, Profile::B, true).to_vec();
    capture(&mut gpu, "resolution-menu-first");
    m.center(layout, Action::Select(Choice::PtResolution, 9));
    gpu.overlay = m.vertices(layout, Mode::K3, Profile::B, true).to_vec();
    capture(&mut gpu, "resolution-menu-last");
}

#[test]
#[ignore = "Меню движения К3.020 из Vulkan"]
fn gpu_body_menu() {
    use crate::{
        input::Touch,
        monitor::{Action, Choice, Page},
    };
    let (mut gpu, layout) = setup();
    let mut m = Monitor::new(None);
    m.enable_runner();
    m.vertices(layout, Mode::K3, Profile::B, true);
    m.open();
    let mut press = |a| {
        let p = m.center(layout, a);
        m.touch(layout, Touch::Down, 1, p);
        m.touch(layout, Touch::Up, 1, p);
    };
    press(Action::Open(Page::Game));
    press(Action::Open(Page::Movement));
    press(Action::Apply(Choice::Gait));
    press(Action::Apply(Choice::BodyMotion));
    assert!(m.movement().body && m.movement().gait && !m.movement().feet);
    gpu.overlay = m.vertices(layout, Mode::K3, Profile::B, true).to_vec();
    capture(&mut gpu, "body-menu");
}
