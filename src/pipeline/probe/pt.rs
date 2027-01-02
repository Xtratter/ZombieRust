use super::{Pose, Probe, Shadows, Sun, Vec3, vec3};
use crate::{pipeline::pt::Options, scene::Vertex, trace::Tree};
use std::io::Write;

const ASPECT: f32 = 20. / 9.;
const SIZE: [u32; 2] = [640, 288];

fn fixture(red: bool) -> Tree {
    let mut vertices = Vec::new();
    let mut quad = |p: [Vec3; 4], n: Vec3, color: [f32; 3]| {
        for i in [0, 1, 2, 0, 2, 3] {
            vertices.push(Vertex {
                position: p[i].to_array(),
                normal: n.to_array(),
                color,
                material: 2,
            });
        }
    };
    quad(
        [
            vec3(-4., 0., -3.),
            vec3(-4., 0., 3.),
            vec3(4., 0., 3.),
            vec3(4., 0., -3.),
        ],
        Vec3::Y,
        [0.65; 3],
    );
    quad(
        [
            vec3(-2.2, 0., -0.8),
            vec3(2.2, 0., -0.8),
            vec3(2.2, 1.9, -0.8),
            vec3(-2.2, 1.9, -0.8),
        ],
        Vec3::Z,
        if red { [0.88, 0.12, 0.09] } else { [0.55; 3] },
    );
    quad(
        [
            vec3(1.05, 0., -0.7),
            vec3(1.05, 0., 1.4),
            vec3(1.05, 1.7, 1.4),
            vec3(1.05, 1.7, -0.7),
        ],
        -Vec3::X,
        [0.55; 3],
    );
    Tree::surfaces(&vertices)
}

fn view(gpu: &Probe) -> Pose {
    let mut p = super::Player::new(&gpu.level, ASPECT).pose;
    p.camera = vec3(0., 1.04, 1.30);
    let direction = (vec3(0., 0.20, -0.38) - p.camera).normalize();
    p.yaw = direction.x.atan2(direction.z);
    p.pitch = direction.y.asin();
    p
}

fn submit(gpu: &mut Probe, p: Pose, read: bool) -> Vec<u8> {
    gpu.submit(
        p,
        p.camera,
        p.projection(ASPECT),
        Sun::default(),
        Shadows::Off,
        read,
    )
}

fn raw(gpu: &Probe) -> (u32, [u32; 2], Vec<[f32; 8]>) {
    gpu.graphics
        .tracer
        .as_ref()
        .unwrap()
        .diagnostics(&gpu.device)
}

fn mean(p: &[f32; 8], channel: usize) -> f64 {
    f64::from(p[channel]) / f64::from(p[3].max(1.))
}

fn error(image: &[[f32; 8]], reference: &[[f32; 8]]) -> f64 {
    let mut sum = 0.;
    let mut n = 0;
    for (p, r) in image.iter().zip(reference) {
        if p[5] <= 0.95 || r[5] <= 0.95 {
            continue;
        }
        for c in 0..3 {
            sum += (mean(p, c) - mean(r, c)).abs();
            n += 1;
        }
    }
    assert!(n > 90, "floor fixture visible");
    sum / f64::from(n)
}

fn export(name: &str, data: &[u8]) {
    if let Some(dir) = std::env::var_os("ZR_CAPTURE_DIR") {
        let path = std::path::PathBuf::from(dir).join(format!("{name}.raw"));
        std::fs::File::create(path)
            .unwrap()
            .write_all(data)
            .unwrap();
    }
}

#[test]
#[ignore = "PT Vulkan: независимые режимы, HDR, отражения и сброс"]
fn gpu_path_integrator() {
    let mut gpu = Probe::with_size(SIZE[0], SIZE[1]);
    gpu.fixture = Some(fixture(true));
    gpu.graphics.path = Options {
        enabled: true,
        bounces: 1,
        ..Default::default()
    };
    gpu.graphics.path.preview.enabled = false;
    let p = view(&gpu);
    let hybrid = {
        gpu.graphics.path.enabled = false;
        let result = submit(&mut gpu, p, true);
        gpu.graphics.path.enabled = true;
        result
    };

    let first = submit(&mut gpu, p, true);
    let (samples, pass, initial) = raw(&gpu);
    assert_eq!((samples, pass), (1, [1, 0]));
    let counts = gpu
        .graphics
        .tracer
        .as_ref()
        .unwrap()
        .probe_counts(&gpu.device);
    assert!(
        counts[0] > 100 && counts[1] == 2,
        "actual GPU rays {counts:?}"
    );
    let cached = submit(&mut gpu, p, true);
    assert_eq!((raw(&gpu).0, raw(&gpu).1), (1, [1, 0]));
    assert_eq!(first, cached);
    gpu.graphics.path.reset += 1;
    let fresh = submit(&mut gpu, p, true);
    assert_eq!((raw(&gpu).0, raw(&gpu).1), (1, [2, 0]));
    assert_ne!(first, fresh);
    export("pt-raw-1", &first);

    gpu.graphics.path.denoise = true;
    gpu.graphics.tracer.as_ref().unwrap().probe_seed(0);
    let filtered = submit(&mut gpu, p, true);
    let (samples, pass, same) = raw(&gpu);
    assert_eq!((samples, pass), (1, [1, 1]));
    assert_eq!(initial, same, "Denoise touches only its own buffer");
    assert_ne!(filtered, first);

    gpu.graphics.path.accumulate = true;
    gpu.graphics.path.denoise = false;
    gpu.graphics.path.limit = 1;
    gpu.graphics.tracer.as_ref().unwrap().probe_seed(0);
    let mut convergence = Vec::new();
    for i in 1..=32 {
        submit(&mut gpu, p, false);
        if matches!(i, 1 | 8 | 32) {
            convergence.push(raw(&gpu).2);
        }
    }
    let raw32 = submit(&mut gpu, p, true);
    let (samples, pass, image) = raw(&gpu);
    assert_eq!((samples, pass), (32, [32, 0]));
    export("pt-raw-32", &raw32);

    gpu.graphics.path.denoise = true;
    let clean32 = submit(&mut gpu, p, true);
    assert_ne!(clean32, raw32);
    assert_eq!(raw(&gpu), (32, [32, 1], image.clone()));
    export("pt-filter-32", &clean32);
    gpu.graphics.path.denoise = false;
    assert_eq!(submit(&mut gpu, p, true), raw32);
    gpu.graphics.path.pixels = true;
    let one_to_one = submit(&mut gpu, p, true);
    assert_ne!(one_to_one, raw32);
    assert_eq!(raw(&gpu).2, image);
    gpu.graphics.path.pixels = false;

    gpu.graphics.path.limit = 2;
    gpu.graphics.path.samples = 1;
    gpu.graphics.tracer.as_ref().unwrap().probe_seed(444);
    for _ in 0..32 {
        submit(&mut gpu, p, false);
    }
    let reference = raw(&gpu).2;
    let e: Vec<_> = convergence
        .iter()
        .map(|pixels| error(pixels, &reference))
        .collect();
    println!("PT convergence linear MAE 1/8/32={e:?}; actual 2-bounce ray counters {counts:?}");
    assert!(e[2] < e[1] && e[1] < e[0]);

    gpu.graphics.path.reset += 1;
    submit(&mut gpu, p, false);
    assert_eq!(raw(&gpu).0, 2);
    submit(&mut gpu, p, false);
    assert_eq!(raw(&gpu).0, 4);
    let mut moved = p;
    moved.camera.x += 0.1;
    submit(&mut gpu, moved, false);
    assert_eq!(raw(&gpu).0, 2);
    submit(&mut gpu, moved, false);
    assert_eq!(raw(&gpu).0, 4);
    let shifted = Sun {
        quarter: 1,
        ..Sun::default()
    };
    gpu.submit(
        moved,
        moved.camera,
        moved.projection(ASPECT),
        shifted,
        Shadows::Off,
        false,
    );
    assert_eq!(raw(&gpu).0, 2, "изменение света сбрасывает накопление");
    gpu.graphics.path.bounces = 0;
    gpu.graphics.tracer.as_ref().unwrap().probe_seed(0);
    for _ in 0..16 {
        submit(&mut gpu, p, false);
    }
    let single = raw(&gpu).2;
    let bounce_error = error(&single, &image);
    assert!(bounce_error > 0.001, "two successive continuations");

    gpu.fixture = Some(fixture(false));
    submit(&mut gpu, p, false);
    assert_eq!(raw(&gpu).0, 2, "geometry change invalidates history");
    gpu.graphics.path.bounces = 1;
    gpu.graphics.tracer.as_ref().unwrap().probe_seed(0);
    for _ in 0..16 {
        submit(&mut gpu, p, false);
    }
    let neutral = raw(&gpu).2;
    let color = |img: &[[f32; 8]]| {
        let v: Vec<_> = img
            .iter()
            .filter(|p| p[5] > 0.95)
            .map(|p| mean(p, 0) - mean(p, 1))
            .collect();
        v.iter().sum::<f64>() / v.len() as f64
    };
    let red = color(&image) - color(&neutral);
    println!("PT second bounce MAE {bounce_error:.5} / red transfer {red:.5}");
    assert!(red > 0.001, "перенос цвета на пол");
    gpu.graphics.path.enabled = false;
    assert_eq!(submit(&mut gpu, p, true), hybrid);
    assert!(gpu.graphics.tracer.is_none());
}

#[test]
#[ignore = "PT Vulkan и текущая поза. p95 на POCO F3 при 2400×1080"]
fn gpu_path_cost() {
    use crate::{
        gi_replay,
        movement::{Animator, Options as MotionOptions},
        replay::scenarios,
    };
    let mut gpu = Probe::with_size(2400, 1080);
    gpu.with_workshop();
    gpu.graphics.pbr = true;
    gpu.graphics.atmosphere = crate::atmosphere::Atmosphere::default().control(0.125);
    gpu.setup_profile();
    gpu.inspect = true;
    let position = gi_replay::pose(&gpu.level, ASPECT, 111.);
    for (name, denoise, accumulate) in [
        ("raw-A", false, false),
        ("denoise-A", true, false),
        ("denoise-B", true, false),
        ("raw-B", false, false),
        ("32 spp", false, true),
    ] {
        gpu.graphics.path = Options {
            enabled: true,
            denoise,
            accumulate,
            bounces: 1,
            limit: 1,
            reset: gpu.graphics.path.reset + 1,
            ..Default::default()
        };
        // Исключаем компиляцию Vulkan и холодный старт из сравнения.
        let paused = accumulate;
        gpu.graphics.path.accumulate = false;
        for _ in 0..8 {
            submit(&mut gpu, position, false);
        }
        gpu.graphics.path.accumulate = paused;
        gpu.graphics.path.reset += 1;
        let mut times = [[0.; 32]; 2];
        let start = std::time::Instant::now();
        for i in 0..32 {
            if !accumulate {
                gpu.graphics.path.reset += 1;
            }
            submit(&mut gpu, position, false);
            times[0][i] = gpu.elapsed_gpu().unwrap().iter().sum::<f64>();
            times[1][i] = gpu.prepare_movement.as_secs_f64() * 1000.;
        }
        let seconds = start.elapsed().as_secs_f64();
        let capture = match name {
            "raw-B" => Some("workshop-raw-1"),
            "denoise-B" => Some("workshop-denoise-1"),
            "32 spp" => Some("workshop-raw-32"),
            _ => None,
        };
        if let Some(tag) = capture.filter(|_| std::env::var_os("ZR_CAPTURE_DIR").is_some()) {
            export(tag, &submit(&mut gpu, position, true));
        }
        for t in &mut times {
            t.sort_by(f64::total_cmp);
        }
        println!(
            "PT_COST {name} GPU_p95={:.3} CPU_p95={:.3} seconds={seconds:.3} {}",
            times[0][30],
            times[1][30],
            gpu.graphics.path_status()
        );
        let target = if accumulate { 32 } else { 1 };
        assert_eq!(raw(&gpu).0, target);
    }
    gpu.inspect = false;
    gpu.graphics.path.reset += 1;
    let mut player = scenarios::spawn(&gpu.level, 5);
    let mut animator = Animator::default();
    for tick in 0..32 {
        let before = player.pose;
        let vy = player.velocity.y;
        player.step(&gpu.level, scenarios::command(5, tick));
        animator.step(&gpu.level, before, vy, &player, MotionOptions::ON, false);
        gpu.movement = animator.sample(&gpu.level, player.pose, 1.);
        gpu.submit(
            player.pose,
            position.camera,
            position.projection(ASPECT),
            Sun::default(),
            Shadows::Off,
            false,
        );
        if tick > 8 {
            assert_eq!(raw(&gpu).0, 1, "движущаяся модель сбрасывает накопление");
        }
    }
}

fn complete(gpu: &mut Probe, p: Pose, resolution: u8, spp: u32) -> u32 {
    let desired = Options {
        resolution,
        ..Default::default()
    }
    .extent(gpu.extent);
    for frames in 1..=6000 {
        submit(gpu, p, false);
        let pt = gpu.graphics.tracer.as_ref().unwrap();
        assert!(pt.supported() >= resolution, "выделение памяти PT");
        let (extent, n) = pt.probe_progress();
        if extent == desired && n == spp {
            let count = pt.probe_counts(&gpu.device);
            assert_eq!(
                count[2],
                extent.width * extent.height,
                "ровно одна выборка на пиксель за проход"
            );
            assert_eq!(
                pt.probe_coverage(&gpu.device, spp),
                0,
                "пропуски или дубли на сетке"
            );
            return frames;
        }
    }
    panic!("полный проход превышает число ожидаемых обновлений");
}

#[test]
#[ignore = "Покрытие всех ступеней на реальном Vulkan и размеры вне кратности 8"]
fn gpu_path_resolution_odd() {
    let mut gpu = Probe::with_size(421, 203);
    gpu.fixture = Some(fixture(true));
    let p = view(&gpu);
    for resolution in 0..10 {
        gpu.graphics.path = Options {
            enabled: true,
            resolution,
            frozen: true,
            ..Default::default()
        };
        complete(&mut gpu, p, resolution, 1);
    }
    let unfiltered = gpu.capture_current();
    let (spp, passes, pixels) = raw(&gpu);
    gpu.graphics.path.denoise = true;
    for _ in 0..10 {
        submit(&mut gpu, p, false);
        if raw(&gpu).1[1] > passes[1] {
            break;
        }
    }
    let (now, filtered_passes, accumulator) = raw(&gpu);
    assert_eq!((now, filtered_passes), (spp, [passes[0], passes[1] + 1]));
    assert_eq!(accumulator, pixels);
    assert_ne!(gpu.capture_current(), unfiltered);

    gpu.graphics.path.frozen = false;
    let mut moved = p;
    moved.camera.x += 0.08;
    submit(&mut gpu, moved, false);
    let (preview, n) = gpu.graphics.tracer.as_ref().unwrap().probe_progress();
    assert!(preview.width < gpu.extent.width && n == 1);
    gpu.graphics.path.frozen = true;
    submit(&mut gpu, moved, false);
    assert!(gpu.graphics.tracer.as_ref().unwrap().probe_progress().0 == preview);

    // Запрашиваем увеличение при искусственно исчерпанной памяти.
    gpu.graphics.path.enabled = false;
    submit(&mut gpu, p, false);
    assert!(gpu.graphics.tracer.is_none());
    gpu.graphics.path = Options {
        enabled: true,
        resolution: 2,
        ..Default::default()
    };
    complete(&mut gpu, p, 2, 1);
    gpu.graphics.pt_test_available = Some(0);
    gpu.graphics.path.resolution = 9;
    submit(&mut gpu, p, false);
    assert!(gpu.graphics.path_status().contains("Недостаточно памяти"));
    assert_eq!(gpu.graphics.path.resolution, 9);
    assert_eq!(gpu.graphics.tracer.as_ref().unwrap().supported(), 2);
    gpu.graphics.path.resolution = 2;
    submit(&mut gpu, p, false);
    assert!(gpu.graphics.pt_failure.is_none());
}

#[test]
#[ignore = "Замеры всех ступеней PT вплоть до 2400×1080 при 1 и 8 spp"]
fn gpu_path_resolution_cost() {
    let mut gpu = Probe::with_size(2400, 1080);
    gpu.with_workshop();
    gpu.inspect = true;
    gpu.graphics.atmosphere = crate::atmosphere::Atmosphere::default().control(0.125);
    let p = crate::gi_replay::pose(&gpu.level, ASPECT, 111.);
    for resolution in 0..10 {
        gpu.graphics.path = Options {
            enabled: true,
            frozen: true,
            accumulate: true,
            resolution,
            bounces: 1,
            ..Default::default()
        };
        let start = std::time::Instant::now();
        let updates = complete(&mut gpu, p, resolution, 1);
        let first = start.elapsed();
        let capture_at = std::time::Instant::now();
        if matches!(resolution, 0 | 4 | 6 | 9) && std::env::var_os("ZR_CAPTURE_DIR").is_some() {
            export(&format!("resolution-{resolution}"), &gpu.capture_current());
        }
        let capture = capture_at.elapsed();
        let rest = complete(&mut gpu, p, resolution, 8);
        let total = start.elapsed().saturating_sub(capture);
        let pt = gpu.graphics.tracer.as_ref().unwrap();
        let (extent, _) = pt.probe_progress();
        println!(
            "SCALE {resolution} {}x{} primary={} first={:.3}s eight={:.3}s updates={}/{} bytes={} peak={}",
            extent.width,
            extent.height,
            extent.width * extent.height,
            first.as_secs_f64(),
            total.as_secs_f64(),
            updates,
            updates + rest,
            pt.bytes(),
            gpu.graphics.pt_peak
        );
    }

    // Отмена сразу после постановки части нативного прохода в очередь.
    gpu.graphics.path.reset += 1;
    gpu.deferred = true;
    submit(&mut gpu, p, false);
    let instant = std::time::Instant::now();
    gpu.graphics.path.enabled = false;
    gpu.deferred = false;
    unsafe {
        gpu.device
            .wait_for_fences(&[gpu.fence], true, 5_000_000_000)
            .unwrap();
    }
    let fence = instant.elapsed();
    submit(&mut gpu, p, false);
    assert!(gpu.graphics.tracer.is_none());
    println!(
        "CANCEL previous={:.2}ms hybrid={:.2}ms",
        fence.as_secs_f64() * 1000.,
        instant.elapsed().as_secs_f64() * 1000.
    );
}

#[test]
#[ignore = "Накопление Vulkan не сбрасывается при неизменной позе К3.020"]
fn gpu_path_frozen_body() {
    use crate::movement::{Animator, Options as MotionOptions, route::Route};
    let mut gpu = Probe::with_size(320, 144);
    gpu.with_workshop();
    let route = Route::Sprint;
    let mut p = route.spawn(&gpu.level);
    let mut anim = Animator::default();
    for t in 0..60 {
        let old = p.pose;
        let y = p.velocity.y;
        p.step(&gpu.level, route.command(t));
        anim.step(&gpu.level, old, y, &p, MotionOptions::WITH_BODY, false);
    }
    anim.sync();
    gpu.graphics.path = Options {
        enabled: true,
        accumulate: true,
        frozen: true,
        ..Default::default()
    };
    for expected in 1..=8 {
        gpu.movement = anim.sample(&gpu.level, p.pose, 0.);
        submit(&mut gpu, p.pose, false);
        assert_eq!(
            gpu.graphics.tracer.as_ref().unwrap().probe_progress().1,
            expected
        );
    }
}

#[test]
#[ignore = "Vulkan: независимый предпросмотр, остановка камеры и цельный нативный кадр в движении"]
fn gpu_path_preview_rc3() {
    use crate::pipeline::pt::Phase;
    let extent = ash::vk::Extent2D {
        width: 768,
        height: 344,
    };
    let mut gpu = Probe::with_size(extent.width, extent.height);
    gpu.fixture = Some(fixture(true));
    let p = view(&gpu);
    let mut settings = Options {
        enabled: true,
        resolution: 9,
        ..Default::default()
    };
    settings.preview.resolution = 4;
    settings.preview.samples = 1;
    settings.preview.settle = 3;
    gpu.graphics.path = settings;
    let mut moved = p;
    submit(&mut gpu, moved, false);
    moved.camera.x += 0.10;
    for _ in 0..12 {
        submit(&mut gpu, moved, false);
        if gpu.graphics.path_state().unwrap().displayed_preview {
            break;
        }
    }
    let check = gpu.graphics.path_state().unwrap();
    assert_eq!(check.phase, Phase::Preview);
    assert_eq!(
        check.displayed.map(|(e, spp)| (e.width, e.height, spp)),
        Some((192, 86, 2))
    );
    assert!(!check.busy);
    std::thread::sleep(std::time::Duration::from_millis(520));
    let frames = complete(&mut gpu, moved, 9, 1);
    let status = gpu.graphics.path_state().unwrap();
    assert_eq!(status.phase, Phase::Complete);
    assert!(!status.busy);
    println!("PREVIEW 192x86 2 spp -> 768x344 1 spp, проход после остановки: {frames} порций");

    // Перед началом нового большого кадра переключаемся на вариант без предпросмотра.
    settings.preview.enabled = false;
    settings.paused = false;
    settings.reset += 1;
    gpu.graphics.path = settings;
    gpu.graphics.tracer.as_ref().unwrap().probe_seed(0);
    gpu.fixture = Some(fixture(true));
    submit(&mut gpu, p, false);
    let midway = gpu.graphics.path_state().unwrap();
    assert_eq!(midway.phase, Phase::Tracing);
    assert!(midway.busy && !midway.displayed_preview);
    gpu.graphics.path.paused = true;
    submit(&mut gpu, moved, false);
    let paused = gpu.graphics.path_state().unwrap();
    assert_eq!(paused.phase, Phase::Paused);
    assert_eq!(paused.progress, midway.progress);
    gpu.graphics.path.paused = false;
    let mut changed = p;
    for i in 0..128 {
        changed.camera.x = p.camera.x + (i + 1) as f32 * 0.035;
        gpu.fixture = Some(fixture(false));
        submit(&mut gpu, changed, false);
        if gpu.graphics.path_state().unwrap().displayed.is_some() {
            break;
        }
    }
    let full = gpu.graphics.path_state().unwrap();
    assert_eq!(
        full.displayed.map(|(e, spp)| (e.width, e.height, spp)),
        Some((768, 344, 1))
    );
    assert!(!full.displayed_preview);
    let captured = raw(&gpu).2;

    let mut reference = Probe::with_size(extent.width, extent.height);
    reference.fixture = Some(fixture(true));
    reference.graphics.path = settings;
    complete(&mut reference, p, 9, 1);
    assert_eq!(
        captured,
        raw(&reference).2,
        "один полный проход использует исходную камеру и BVH"
    );
    println!("FORCE 768x344 1 spp с движением: все HDR-пиксели совпали с первым снимком геометрии");
}
