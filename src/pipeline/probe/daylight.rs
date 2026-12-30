use super::{Player, Pose, Probe, Shadows, Sun, Vec3, vec3};
use crate::{atmosphere::Atmosphere, scene::workshop};
use std::io::Write;

const ASPECT: f32 = 20. / 9.;

fn view(gpu: &Probe, eye: Vec3, direction: Vec3) -> Pose {
    let mut p = Player::new(&gpu.level, ASPECT).pose;
    p.camera = eye;
    p.yaw = direction.x.atan2(direction.z);
    p.pitch = direction.normalize().y.asin();
    p
}

fn setup(gpu: &mut Probe) {
    gpu.with_workshop();
    gpu.use_pose_pitch = true;
    gpu.graphics.pbr = true;
    gpu.graphics.normals = true;
}

fn photo(gpu: &mut Probe, p: Pose, sun: Sun, control: Option<f32>) -> Vec<u8> {
    gpu.graphics.atmosphere = control;
    gpu.render(p, p.camera, p.projection(ASPECT), sun, Shadows::Adaptive)
}

fn center(frame: &[u8], width: usize, height: usize) -> [u8; 3] {
    let i = (width * (height / 2) + width / 2) * 4;
    frame[i..i + 3].try_into().unwrap()
}

#[test]
#[ignore = "Дневное небо, солнечный диск, затенение и облака на Adreno"]
fn gpu_daylight() {
    let mut gpu = Probe::with_size(1600, 720);
    setup(&mut gpu);
    gpu.inspect = true;
    let daylight = Atmosphere {
        coverage: 0,
        ..Default::default()
    }
    .control(0.);
    let eye = vec3(3., 1.7, -8.);
    let mut skies = Vec::new();
    for quarter in 0..4 {
        for low in [false, true] {
            let sun = Sun {
                quarter,
                low,
                ..Default::default()
            };
            let dir = sun.direction();
            let p = view(&gpu, eye, dir);
            let image = photo(&mut gpu, p, sun, daylight);
            let disk = center(&image, 1600, 720);
            let turned = photo(
                &mut gpu,
                p,
                Sun {
                    quarter: (quarter + 1) % 4,
                    low,
                    ..Default::default()
                },
                daylight,
            );
            let other = center(&turned, 1600, 720);
            println!("sun {quarter} low {low} center {disk:?} turned {other:?}");
            assert!(disk[0] > 230 && disk[1] > 220 && other[0] < 230);
            let projected =
                crate::sun::project(eye + dir * 6., sun) - crate::sun::project(eye, sun);
            assert!(projected.truncate().length() < 0.00001 && projected.z < 0.);
            skies.push(image);
        }
    }
    assert!(skies.chunks_exact(2).all(|pair| pair[0] != pair[1]));
    let sun = Sun {
        low: true,
        ..Default::default()
    };
    let hidden = view(&gpu, vec3(-12., 1.6, -29.), sun.direction());
    let image = photo(&mut gpu, hidden, sun, daylight);
    let shadow = center(&image, 1600, 720);
    println!("building occlusion {shadow:?}");
    assert!(shadow[0] < 220);
    let pose = view(&gpu, eye, vec3(0., 0.6, 1.));
    let weather = Atmosphere::default();
    let fixed = photo(&mut gpu, pose, sun, weather.control(0.125));
    assert_eq!(fixed, photo(&mut gpu, pose, sun, weather.control(0.125)));
    // Сдвиг камеры по азимуту переносит прежний центральный луч
    // на соседний пиксель. Проверяем, что облако осталось на месте.
    let mut turned = pose;
    turned.yaw += 0.18;
    let rotated = photo(&mut gpu, turned, sun, weather.control(0.125));
    let clip = turned.projection(ASPECT) * (eye + vec3(0., 0.6, 1.) * 10.).extend(1.);
    let x = ((clip.x / clip.w + 1.) * 800.) as usize;
    let y = ((clip.y / clip.w + 1.) * 360.) as usize;
    let index = 4 * (y * 1600 + x);
    let sample = &rotated[index..index + 3];
    let original = center(&fixed, 1600, 720);
    println!("World cloud at ({x},{y}) {original:?} / {sample:?}");
    assert!(
        sample
            .iter()
            .zip(original)
            .all(|(&a, b)| a.abs_diff(b) <= 3)
    );
    let shifted = photo(&mut gpu, pose, sun, weather.control(0.21));
    let clear = photo(&mut gpu, pose, sun, daylight);
    assert_ne!(fixed, shifted);
    assert_ne!(fixed, clear);
    let off = photo(&mut gpu, pose, sun, None);
    assert_ne!(fixed, off);
    assert_eq!(
        off,
        photo(
            &mut gpu,
            pose,
            sun,
            Atmosphere {
                enabled: false,
                ..weather
            }
            .control(0.21)
        )
    );
    // Сравнение одного и того же фрагмента с дымкой и без неё.
    let no_haze = Atmosphere { haze: 0, ..weather };
    let near = view(&gpu, eye, vec3(0., -1., 1.));
    let far = view(&gpu, vec3(0., 1.7, -19.), vec3(0., 0.03, 1.));
    for (p, close) in [(near, true), (far, false)] {
        let a = center(&photo(&mut gpu, p, sun, no_haze.control(0.125)), 1600, 720);
        let b = center(&photo(&mut gpu, p, sun, weather.control(0.125)), 1600, 720);
        println!("haze close {close} {a:?} {b:?}");
        assert_eq!(a == b, close);
    }
    // Земля позади оранжевой колонны по направлению от источника.
    let target = vec3(-2.7, 0., -1.27);
    let offset = vec3(0., 2.0, -3.);
    let ground = view(&gpu, target + offset, -offset);
    let cast = center(
        &photo(&mut gpu, ground, Sun::default(), daylight),
        1600,
        720,
    );
    let lit = center(
        &photo(
            &mut gpu,
            ground,
            Sun {
                quarter: 2,
                ..Default::default()
            },
            daylight,
        ),
        1600,
        720,
    );
    println!("column shadow {cast:?} lit {lit:?}");
    assert!(cast[0] + 15 < lit[0]);
    let rack = workshop::inspect(&gpu.level, ASPECT, true);
    let metal = photo(&mut gpu, rack, Sun::default(), weather.control(0.125));
    let next = photo(
        &mut gpu,
        rack,
        Sun {
            quarter: 1,
            ..Default::default()
        },
        weather.control(0.125),
    );
    assert_ne!(metal, next);
    let low = photo(&mut gpu, rack, sun, weather.control(0.125));
    assert_ne!(metal, low);
    // Вне исходного азимута и высоты отключение статической пробы
    // не должно изменить результат. Это проверяет именно отражения.
    gpu.graphics.effects |= 256;
    let rotated = Sun {
        quarter: 1,
        ..Default::default()
    };
    assert_eq!(next, photo(&mut gpu, rack, rotated, weather.control(0.125)));
    assert_eq!(low, photo(&mut gpu, rack, sun, weather.control(0.125)));
    assert_ne!(
        metal,
        photo(&mut gpu, rack, Sun::default(), weather.control(0.125))
    );
    println!("Rotated and low sun equal to analytic, default uses probe");
    println!("Clouds fixed equal, moving changed, disabled equal, metal changed");
}

#[test]
#[ignore = "Парные кадры двух режимов и видео двора"]
fn gpu_sky_export() {
    let output = std::env::var_os("ZR_CAPTURE_DIR").unwrap();
    let path = std::path::Path::new(&output);
    let mut gpu = Probe::with_size(2400, 1080);
    setup(&mut gpu);
    let sun = Sun::default();
    let weather = Atmosphere::default();
    let frames = [
        (
            "start",
            workshop::pose(&gpu.level, ASPECT, vec3(0.65, 0., -25.85), 0.18, -0.36),
        ),
        (
            "ramp",
            workshop::pose(&gpu.level, ASPECT, vec3(10., 0.4, 15.5), 0.35, -0.36),
        ),
        (
            "column",
            workshop::pose(&gpu.level, ASPECT, vec3(0.50, 0., -1.65), 0.29, -0.32),
        ),
        (
            "shelter",
            workshop::pose(&gpu.level, ASPECT, vec3(6., 0., -26.25), 3.05, -0.21),
        ),
        (
            "wet",
            view(&gpu, vec3(11.45, 1.5, -24.85), vec3(0., -0.64, -1.)),
        ),
        ("sun", view(&gpu, vec3(2., 1.7, -6.), sun.direction())),
        (
            "opposite",
            view(
                &gpu,
                vec3(2., 1.7, -6.),
                vec3(-sun.direction().x, 0.55, -sun.direction().z),
            ),
        ),
        ("steel", workshop::inspect(&gpu.level, ASPECT, true)),
        ("rack", workshop::inspect(&gpu.level, ASPECT, false)),
    ];
    for (i, (name, p)) in frames.into_iter().enumerate() {
        gpu.inspect = i >= 4;
        let old = photo(&mut gpu, p, sun, None);
        assert!(gpu.graphics.pbr_active());
        let new = photo(&mut gpu, p, sun, weather.control(0.125));
        let changed = old
            .chunks_exact(4)
            .zip(new.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        println!(
            "{name} changed {changed}/{} / {:?} / {:?}",
            old.len() / 4,
            center(&old, 2400, 1080),
            center(&new, 2400, 1080)
        );
        assert!(changed > 0);
        std::fs::write(path.join(format!("{name}-rc4.raw")), old).unwrap();
        std::fs::write(path.join(format!("{name}-sky.raw")), new).unwrap();
    }
    drop(gpu);
    if std::env::var_os("ZR_CAPTURE_FRAMES").is_none() {
        return;
    }
    let mut gpu = Probe::with_size(1600, 720);
    setup(&mut gpu);
    let mut video = std::fs::File::create(path.join("walk.raw")).unwrap();
    let mut player = Player::new(&gpu.level, ASPECT);
    player.pose.feet = vec3(10.7, 0., -23.6);
    player.pose.yaw = 2.2;
    player.pose.pitch = 0.25;
    player.camera(&gpu.level);
    for i in 0..180 {
        let t = i as f32 / 179.;
        let curve = |x: f32| {
            let s = x.clamp(0., 1.);
            s * s * (3. - 2. * s)
        };
        let turn = curve(t / 0.56);
        let yaw = 2.2 + 1.86 * turn - 0.76 * curve((t - 0.68) / 0.32);
        let pitch = 0.25 - 0.47 * turn;
        for _ in 0..2 {
            let cmd = crate::sim::Command {
                look: glam::vec2(yaw - player.pose.yaw, pitch - player.pose.pitch),
                stick: glam::Vec2::Y * (0.60 * curve((t - 0.40) / 0.12) * curve((0.96 - t) / 0.10)),
                ..Default::default()
            };
            player.step(&gpu.level, cmd);
        }
        let data = photo(
            &mut gpu,
            player.pose,
            sun,
            weather.control(0.125 + t / 100.),
        );
        video.write_all(&data).unwrap();
    }
    let feet = player.pose.feet;
    println!("Entrance under canopy {feet:?}");
    assert!((3.75..9.25).contains(&feet.x) && (-28.4..-25.5).contains(&feet.z));
}

#[test]
#[ignore = "Стоимость атмосферы на одинаковых позах, RT 009"]
fn gpu_sky_cost() {
    let mut gpu = Probe::with_size(2400, 1080);
    setup(&mut gpu);
    gpu.setup_profile();
    let poses = workshop::route(&gpu.level, ASPECT);
    let mut route = crate::benchmark::Benchmark::new(&gpu.level, ASPECT);
    let start = std::time::Instant::now();
    route.record(start, Default::default(), "daylight");
    let weather = Atmosphere::default();
    let configs = [
        ("RC4", None),
        (
            "Sky",
            Atmosphere {
                coverage: 0,
                haze: 0,
                ..weather
            }
            .control(0.125),
        ),
        (
            "Haze",
            Atmosphere {
                coverage: 0,
                ..weather
            }
            .control(0.125),
        ),
        ("Full", weather.control(0.125)),
    ];
    for round in 0..2 {
        for j in 0..configs.len() {
            let (name, control) = configs[if round == 0 { j } else { configs.len() - 1 - j }];
            gpu.graphics.atmosphere = control;
            let mut total = Vec::new();
            let mut main = Vec::new();
            let mut fence = Vec::new();
            for i in 0..128 {
                let pose = if i % 2 == 0 {
                    route.pose(start + std::time::Duration::from_millis(i as u64 * 113))
                } else {
                    poses[i * 899 / 127]
                };
                let begin = std::time::Instant::now();
                gpu.submit(
                    pose,
                    pose.camera,
                    pose.projection(ASPECT),
                    Sun::default(),
                    Shadows::Adaptive,
                    false,
                );
                if i == 0 && round == 0 && j == 0 {
                    println!("{}", gpu.graphics.material_status());
                    assert!(gpu.graphics.pbr_active());
                }
                if i >= 8 {
                    fence.push(begin.elapsed().as_secs_f64() * 1000.);
                    let t = gpu.elapsed_gpu().unwrap();
                    total.push(t.iter().sum::<f64>());
                    main.push(t[2]);
                }
            }
            for (pass, values) in [
                ("GPU", &mut total),
                ("main", &mut main),
                ("FENCE", &mut fence),
            ] {
                values.sort_by(f64::total_cmp);
                println!(
                    "{round} {name} {pass} mean {:.3} p95 {:.3} p99 {:.3} max {:.3} ms",
                    values.iter().sum::<f64>() / 120.,
                    values[113],
                    values[118],
                    values[119]
                );
            }
        }
    }
}
