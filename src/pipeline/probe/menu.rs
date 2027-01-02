use super::*;
use crate::{
    input::Touch,
    monitor::{
        Action, Choice, Monitor, Page,
        comparison::{Comparison, Control},
    },
    vulkan::presenter::{AFTER, BEFORE, Display, PAUSE, Presenter},
};
use std::{
    io::Write,
    time::{Duration, Instant},
};

fn clear_values() -> [vk::ClearValue; 2] {
    [
        vk::ClearValue {
            color: vk::ClearColorValue {
                float32: [0.4, 0.65, 0.82, 1.],
            },
        },
        vk::ClearValue {
            depth_stencil: vk::ClearDepthStencilValue {
                depth: 1.,
                stencil: 0,
            },
        },
    ]
}

fn record(gpu: &Probe, work: impl FnOnce()) {
    let d = &gpu.device;
    unsafe {
        d.reset_fences(&[gpu.fence]).unwrap();
        d.begin_command_buffer(
            gpu.cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )
        .unwrap();
        work();
        d.end_command_buffer(gpu.cmd).unwrap();
        d.queue_submit(
            gpu.queue,
            &[vk::SubmitInfo::default().command_buffers(&[gpu.cmd])],
            gpu.fence,
        )
        .unwrap();
        d.wait_for_fences(&[gpu.fence], true, 10_000_000_000)
            .unwrap();
    }
}

fn capture(gpu: &Probe, presenter: &mut Presenter, pose: Pose, slot: usize) {
    capture_with(
        gpu,
        presenter,
        pose,
        slot,
        crate::pipeline::ScenePass::Comparison,
    );
}

fn capture_with(
    gpu: &Probe,
    presenter: &mut Presenter,
    pose: Pose,
    slot: usize,
    output: crate::pipeline::ScenePass,
) {
    let types = unsafe { gpu.instance.get_physical_device_memory_properties(gpu.gpu) };
    let frame = presenter
        .target(
            &gpu.device,
            &types,
            gpu.graphics.depth_view,
            gpu.extent,
            slot,
        )
        .unwrap();
    let clears = clear_values();
    let render = vk::RenderPassBeginInfo::default()
        .render_pass(presenter.capture)
        .framebuffer(frame)
        .render_area(vk::Rect2D::default().extent(gpu.extent))
        .clear_values(&clears);
    record(gpu, || {
        gpu.graphics.record_scene(
            &gpu.device,
            gpu.cmd,
            pose.projection(gpu.full.width as f32 / gpu.full.height as f32),
            [1., 0.],
            pose.camera.extend(pose.pitch).to_array(),
            gpu.scene.data().0.len() as u32,
            &render,
            output,
        );
        let stamp = if output == crate::pipeline::ScenePass::MenuBackground {
            2
        } else {
            1
        };
        presenter.publish(&gpu.device, gpu.cmd, slot, Some(stamp));
    });
}

fn display(
    gpu: &Probe,
    presenter: &mut Presenter,
    mut view: Display,
    overlay: &[crate::scene::Vertex],
    query: Option<vk::QueryPool>,
    read: bool,
) -> (Vec<u8>, Option<Duration>) {
    let clears = clear_values();
    let d = &gpu.device;
    let offset = gpu.graphics.upload_menu_overlay(d, overlay).unwrap();
    let render = vk::RenderPassBeginInfo::default()
        .render_pass(gpu.pass)
        .framebuffer(gpu.frame)
        .render_area(vk::Rect2D::default().extent(gpu.extent))
        .clear_values(&clears);
    record(gpu, || unsafe {
        if let Some(q) = query {
            d.cmd_reset_query_pool(gpu.cmd, q, 0, 2);
            d.cmd_write_timestamp(gpu.cmd, vk::PipelineStageFlags::TOP_OF_PIPE, q, 0);
        }
        if view.blur != 0 {
            view.first = presenter.blur_pause(d, gpu.cmd, view, &clears);
            view.second = view.first;
        }
        d.cmd_begin_render_pass(gpu.cmd, &render, vk::SubpassContents::INLINE);
        presenter.show(d, gpu.cmd, gpu.extent, [1., 0.], view);
        gpu.graphics
            .draw_menu_overlay(d, gpu.cmd, offset, overlay.len(), [1., 0.]);
        d.cmd_end_render_pass(gpu.cmd);
        if let Some(q) = query {
            d.cmd_write_timestamp(gpu.cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, q, 1);
        }
        if read {
            gpu.copy_color_to_host();
        }
    });
    let time = query.map(|q| unsafe {
        let mut ticks = [0u64; 2];
        d.get_query_pool_results(q, 0, &mut ticks, vk::QueryResultFlags::TYPE_64)
            .unwrap();
        let mask = u64::MAX >> (64 - gpu.timestamp_bits);
        Duration::from_secs_f64(
            (ticks[1].wrapping_sub(ticks[0]) & mask) as f64 * gpu.timestamp_period / 1e9,
        )
    });
    (
        if read {
            unsafe { gpu.read_color() }
        } else {
            Vec::new()
        },
        time,
    )
}

fn raw(gpu: &Probe, p: &Presenter, slot: usize) -> Vec<u8> {
    let image = p.image(slot);
    let transfer = |from, to| {
        vk::ImageMemoryBarrier::default()
            .old_layout(from)
            .new_layout(to)
            .image(image)
            .subresource_range(range())
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
    };
    record(gpu, || unsafe {
        let d = &gpu.device;
        let sampled = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
        let copy = vk::ImageLayout::TRANSFER_SRC_OPTIMAL;
        d.cmd_pipeline_barrier(
            gpu.cmd,
            vk::PipelineStageFlags::ALL_COMMANDS,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[transfer(sampled, copy)
                .src_access_mask(vk::AccessFlags::MEMORY_WRITE | vk::AccessFlags::MEMORY_READ)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ)],
        );
        d.cmd_copy_image_to_buffer(
            gpu.cmd,
            image,
            copy,
            gpu.buffer,
            &[vk::BufferImageCopy::default()
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .layer_count(1),
                )
                .image_extent(gpu.full)],
        );
        d.cmd_pipeline_barrier(
            gpu.cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[transfer(copy, sampled)
                .src_access_mask(vk::AccessFlags::TRANSFER_READ)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)],
        );
    });
    unsafe { gpu.read_color() }
}

#[test]
#[ignore = "Сравнение Rasterization, Hybrid RT и PT, альфа, Blur и зерно Vulkan"]
fn gpu_menu_comparison() {
    let mut gpu = Probe::with_size(1200, 540);
    gpu.with_workshop();
    let pose = crate::scene::workshop::comparison_view(&gpu.level, 20. / 9.);
    gpu.inspect = true;
    let sun = Sun::default();
    let level = Layout::new(vec2(1200., 540.), Vec2::ZERO, Vec2::ZERO);
    let mut presenter = Presenter::default();
    presenter
        .setup(
            &gpu.device,
            COLOR,
            vk::Format::D32_SFLOAT,
            gpu.pass,
            gpu.extent,
            true,
        )
        .unwrap();
    let types = unsafe { gpu.instance.get_physical_device_memory_properties(gpu.gpu) };
    presenter
        .target(&gpu.device, &types, gpu.graphics.depth_view, gpu.extent, 3)
        .unwrap();
    gpu.setup_profile();
    gpu.graphics.pbr = true;
    gpu.graphics.effects = 15;
    gpu.graphics.normals = true;
    gpu.graphics.atmosphere = crate::atmosphere::Atmosphere::default().control(0.125);
    gpu.use_pose_pitch = true;
    for (slot, shadows) in [(PAUSE, Shadows::Off), (BEFORE, Shadows::Adaptive)] {
        gpu.graphics.rays = if slot == BEFORE {
            crate::pipeline::rt::Options {
                power: [4, 4, 4],
                quality: 1,
            }
        } else {
            Default::default()
        };
        gpu.render(pose, pose.camera, pose.projection(20. / 9.), sun, shadows);
        capture(&gpu, &mut presenter, pose, slot);
    }
    gpu.graphics.path = crate::pipeline::pt::Options {
        enabled: true,
        frozen: true,
        accumulate: true,
        resolution: 2,
        ..Default::default()
    };
    for _ in 0..15 {
        gpu.submit(
            pose,
            pose.camera,
            pose.projection(20. / 9.),
            sun,
            Shadows::Off,
            false,
        );
        if gpu
            .graphics
            .path_published()
            .is_some_and(|(_, spp)| spp == 8)
        {
            break;
        }
    }
    assert!(
        gpu.graphics
            .path_published()
            .is_some_and(|(_, spp)| spp == 8)
    );
    capture(&gpu, &mut presenter, pose, AFTER);
    let images = [PAUSE, BEFORE, AFTER].map(|slot| raw(&gpu, &presenter, slot));
    if let Some(output) = std::env::var_os("ZR_COMPARISON_CAPTURE") {
        std::fs::write(output, &images[BEFORE]).unwrap();
    }
    for (first, second) in [(PAUSE, BEFORE), (BEFORE, AFTER), (PAUSE, AFTER)] {
        let diff = |a: &[u8], b: &[u8]| {
            (0..3)
                .map(|i| usize::from(a[i].abs_diff(b[i])))
                .sum::<usize>()
        };
        let pixels = images[first]
            .chunks_exact(4)
            .zip(images[second].chunks_exact(4));
        let (total, signal) = pixels.fold((0, 0), |(sum, count), (a, b)| {
            let d = diff(a, b);
            (sum + d, count + usize::from(d > 24))
        });
        let pixels = images[first].len() / 4;
        println!(
            "METHOD {first}/{second} MAE {:.3}, >8 RGB {:.2}%",
            total as f64 / (pixels * 3) as f64,
            signal as f64 * 100. / pixels as f64
        );
        assert!(signal > pixels / 100, "Методы должны визуально различаться");
        for divider in [0., 0.5, 1.] {
            let frame = display(
                &gpu,
                &mut presenter,
                Display {
                    first,
                    second,
                    divider,
                    ..Default::default()
                },
                &[],
                None,
                true,
            )
            .0;
            let width = gpu.extent.width as usize;
            for (p, value) in frame.chunks_exact(4).enumerate() {
                let slot = if (p % width) as f32 + 0.5 < divider * width as f32 {
                    first
                } else {
                    second
                };
                assert_eq!(value, &images[slot][p * 4..p * 4 + 4]);
            }
        }
    }
    let paused = Display {
        first: PAUSE,
        second: PAUSE,
        divider: 1.,
        ..Default::default()
    };
    let blur = display(
        &gpu,
        &mut presenter,
        Display { blur: 4, ..paused },
        &[],
        None,
        true,
    )
    .0;
    let noise = |frame, presenter: &mut Presenter| {
        display(
            &gpu,
            presenter,
            Display {
                grain: 4,
                grain_frame: frame,
                ..paused
            },
            &[],
            None,
            true,
        )
        .0
    };
    let distance = |a: &[u8], b: &[u8]| {
        let n = a.len() / 4;
        a.chunks_exact(4)
            .zip(b.chunks_exact(4))
            .map(|(a, b)| (0..3).map(|i| u64::from(a[i].abs_diff(b[i]))).sum::<u64>())
            .sum::<u64>() as f64
            / (3 * n) as f64
    };
    let grain = noise(1, &mut presenter);
    let next_grain = noise(2, &mut presenter);
    println!(
        "BACKGROUND blur MAE {:.3}, grain MAE {:.3}, successive grain MAE {:.3}",
        distance(&blur, &images[PAUSE]),
        distance(&grain, &images[PAUSE]),
        distance(&grain, &next_grain)
    );
    assert_ne!(blur, images[PAUSE]);
    assert_ne!(grain, next_grain);
    assert_eq!(raw(&gpu, &presenter, PAUSE), images[PAUSE]);

    let mut menu = Monitor::new(None);
    menu.context(level, Mode::K3, crate::sim::Profile::B, true);
    menu.path_surface(1200, 540);
    menu.open();
    let dir = std::env::var_os("ZR_CAPTURE_DIR").map(std::path::PathBuf::from);
    let save = |name: &str, frame: &[u8]| {
        assert!(frame.chunks_exact(4).all(|p| p[3] == 255), "{name}");
        if let Some(dir) = &dir {
            std::fs::write(dir.join(format!("{name}.raw")), frame).unwrap();
        }
    };
    let tap = |menu: &mut Monitor, action| {
        let p = menu.center(level, action);
        menu.touch(level, Touch::Down, 1, p);
        menu.touch(level, Touch::Up, 1, p);
    };
    let control = |menu: &mut Monitor, key| {
        let p = Comparison::control_center(level, key);
        menu.touch(level, Touch::Down, 1, p);
        menu.touch(level, Touch::Up, 1, p);
    };
    let still = |menu: &mut Monitor, p: &mut Presenter, name: &str, view: Display| {
        let overlay = menu.vertices(level, Mode::K3, crate::sim::Profile::B, true);
        let frame = display(&gpu, p, view, overlay, None, true).0;
        save(name, &frame);
    };
    let frosted = Display {
        blur: 2,
        grain: 1,
        grain_frame: 17,
        ..paused
    };
    if let Some(output) = std::env::var_os("ZR_CAMERA_MENU_CAPTURE") {
        tap(&mut menu, Action::Open(Page::Camera));
        let overlay = menu.vertices(level, Mode::K3, crate::sim::Profile::B, true);
        let frame = display(&gpu, &mut presenter, frosted, overlay, None, true).0;
        std::fs::write(output, &frame).unwrap();
        tap(&mut menu, Action::Open(Page::Game));
    }
    still(&mut menu, &mut presenter, "game", frosted);
    tap(&mut menu, Action::Open(Page::Interface));
    still(&mut menu, &mut presenter, "interface", frosted);
    tap(&mut menu, Action::Open(Page::Appearance));
    tap(&mut menu, Action::Select(Choice::Scale, 2));
    tap(&mut menu, Action::Open(Page::Graphics));
    still(&mut menu, &mut presenter, "graphics-130", frosted);
    tap(&mut menu, Action::Open(Page::Interface));
    tap(&mut menu, Action::Open(Page::Appearance));
    tap(&mut menu, Action::Select(Choice::Scale, 0));
    tap(&mut menu, Action::Open(Page::Interface));
    tap(&mut menu, Action::Open(Page::HudEditor));
    tap(&mut menu, Action::Apply(Choice::EditHud));
    still(&mut menu, &mut presenter, "hud-editor", paused);
    assert!(menu.back());
    tap(&mut menu, Action::Open(Page::Tools));
    still(&mut menu, &mut presenter, "tools", frosted);

    tap(&mut menu, Action::Open(Page::Graphics));
    still(&mut menu, &mut presenter, "ref5-raster", frosted);
    tap(&mut menu, Action::Select(Choice::RenderChoice, 1));
    still(&mut menu, &mut presenter, "graphics", frosted);
    tap(&mut menu, Action::Open(Page::Lighting));
    still(&mut menu, &mut presenter, "ref4-light", frosted);
    assert!(menu.back());
    tap(&mut menu, Action::Select(Choice::RenderChoice, 2));
    menu.path_candidate_result(Ok(()));
    still(&mut menu, &mut presenter, "ref6-path", frosted);
    tap(&mut menu, Action::Open(Page::RenderMethod));
    tap(&mut menu, Action::Open(Page::Pick(Choice::PtResolution)));
    tap(&mut menu, Action::Select(Choice::PtResolution, 2));
    menu.path_candidate_result(Ok(()));
    still(&mut menu, &mut presenter, "pt-settings", frosted);
    let pos = menu.center(level, Action::Open(Page::Pick(Choice::PtResolution)));
    let t = Instant::now();
    menu.touch_at(level, Touch::Down, 2, pos, t);
    menu.advance_menu(t + Duration::from_millis(450));
    still(&mut menu, &mut presenter, "help", frosted);
    menu.touch_at(level, Touch::Up, 2, pos, t + Duration::from_millis(490));
    assert!(menu.back());
    assert!(menu.back());
    tap(&mut menu, Action::Select(Choice::RenderChoice, 1));
    tap(&mut menu, Action::Open(Page::Ray));
    tap(&mut menu, Action::Select(Choice::RayShadow, 2));
    for setting in [Choice::RayReflection, Choice::RayAo, Choice::RayGi] {
        tap(&mut menu, Action::Apply(setting));
        tap(&mut menu, Action::Apply(setting));
    }
    assert!(menu.back());
    let mut original = menu
        .look()
        .with_method(crate::monitor::RenderMethod::Rasterization);
    original.settings.raster_shadows = Shadows::Off;
    original.settings.shadows = Shadows::Off;
    menu.comparison.anchor(original);
    tap(&mut menu, Action::Apply(Choice::Compare));
    control(&mut menu, Control::Scene);
    control(&mut menu, Control::Perf);
    assert!(menu.comparison.demo);
    menu.comparison.ready = true;

    let mut movie = dir
        .as_ref()
        .map(|dir| super::movement::motion_encoder(dir.join("compare.mp4"), "1200x540"));
    let mut stream = movie.as_mut().map(|process| process.stdin.take().unwrap());
    // В пробы PAUSE, BEFORE и AFTER записаны Rasterization, Hybrid RT и PT.
    // Состояние сравнения управляет тем же показом, меняются только индексы снимков.
    let map = |slot| if slot == BEFORE { PAUSE } else { BEFORE };
    let render_compare = |menu: &mut Monitor, p: &mut Presenter| {
        let shot = menu.comparison.baseline().unwrap();
        let mut view = menu.comparison.display(shot, false, 0, 0);
        view.first = map(view.first);
        view.second = map(view.second);
        let overlay = menu.vertices(level, Mode::K3, crate::sim::Profile::B, true);
        display(&gpu, p, view, overlay, None, true).0
    };
    let hold = Comparison::control_center(level, Control::Hold);
    for (key, frames) in [(Touch::Cancel, 36), (Touch::Down, 35), (Touch::Up, 27)] {
        menu.touch(level, key, 2, hold);
        let frame = render_compare(&mut menu, &mut presenter);
        assert!(frame.chunks_exact(4).all(|p| p[3] == 255));
        if let Some(video) = &mut stream {
            for _ in 0..frames {
                video.write_all(&frame).unwrap();
            }
        }
    }
    control(&mut menu, Control::Split);
    let y = level.screen.y * 0.5;
    let (screen, middle) = (level.screen.x, level.screen.x * 0.5);
    menu.touch(level, Touch::Down, 6, vec2(middle, y));
    let count = if stream.is_some() { 70 } else { 5 };
    for i in 0..count {
        let angle = std::f32::consts::TAU * i as f32 / (count - 1) as f32;
        let x = 0.5 + 0.40 * angle.sin();
        menu.touch(level, Touch::Move, 6, vec2(x * screen, y));
        let frame = render_compare(&mut menu, &mut presenter);
        if i == 0 {
            save("ref8-compare", &frame);
        }
        if let Some(video) = &mut stream {
            video.write_all(&frame).unwrap();
        }
    }
    menu.touch(level, Touch::Up, 6, vec2(middle, y));
    drop(stream);
    if let Some(mut process) = movie {
        assert!(process.wait().unwrap().success());
    }

    capture_with(
        &gpu,
        &mut presenter,
        pose,
        PAUSE,
        crate::pipeline::ScenePass::MenuBackground,
    );
    let smooth = raw(&gpu, &presenter, PAUSE);
    let flat = &images[AFTER];
    let detail = |pixels: &[u8]| {
        pixels
            .chunks_exact(4)
            .zip(pixels.chunks_exact(4).skip(1))
            .filter(|(a, b)| a[0].abs_diff(b[0]) > 25)
            .count()
    };
    println!(
        "PT background sharp horizontal steps {} -> {}",
        detail(flat),
        detail(&smooth)
    );
    assert_ne!(*flat, smooth);
    assert!(detail(&smooth) < detail(flat));
    save("pt-background", &smooth);

    if dir.is_some() {
        menu.close();
        menu.open();
        tap(&mut menu, Action::Open(Page::Graphics));
        tap(&mut menu, Action::Select(Choice::RenderChoice, 2));
        menu.path_candidate_result(Ok(()));
        {
            // Отчётные кадры RT/PT используют настоящий отфильтрованный снимок PT.
            let overlay = menu.vertices(level, Mode::K3, crate::sim::Profile::B, true);
            save(
                "ref6-path",
                &display(&gpu, &mut presenter, frosted, overlay, None, true).0,
            );
        }
        tap(&mut menu, Action::Open(Page::RenderMethod));
        {
            let overlay = menu.vertices(level, Mode::K3, crate::sim::Profile::B, true);
            save(
                "pt-settings",
                &display(&gpu, &mut presenter, frosted, overlay, None, true).0,
            );
        }
        let pos = menu.center(level, Action::Open(Page::Pick(Choice::PtResolution)));
        let t = Instant::now();
        menu.touch_at(level, Touch::Down, 7, pos, t);
        menu.advance_menu(t + Duration::from_millis(450));
        {
            let overlay = menu.vertices(level, Mode::K3, crate::sim::Profile::B, true);
            save(
                "help",
                &display(&gpu, &mut presenter, frosted, overlay, None, true).0,
            );
        }
        menu.touch_at(
            level,
            Touch::Cancel,
            7,
            Vec2::ZERO,
            t + Duration::from_millis(500),
        );
    }

    if dir.is_some() {
        menu.close();
        menu.set_active(true);
        gpu.graphics.path.enabled = false;
        gpu.graphics.rays = Default::default();
        gpu.inspect = false;
        gpu.ui_mode = Some(Mode::K3);
        let play = Player::new(&gpu.level, 20. / 9.).pose;
        let mut measured = false;
        for _ in 0..96 {
            gpu.submit(
                play,
                play.camera,
                play.projection(20. / 9.),
                sun,
                Shadows::Adaptive,
                false,
            );
            if menu.present(Instant::now()).is_some() {
                measured = true;
                break;
            }
        }
        assert!(measured, "Один полный интервал FPS SUBMIT");
        menu.aim(&gpu.scene, play, play.projection(20. / 9.), true);
        gpu.overlay = menu
            .vertices(level, Mode::K3, crate::sim::Profile::B, true)
            .to_vec();
        let hud = gpu.render(
            play,
            play.camera,
            play.projection(20. / 9.),
            sun,
            Shadows::Adaptive,
        );
        save("hud", &hud);
    }
    presenter.destroy(&gpu.device);
}

#[test]
#[ignore = "POCO F3 2400×1080: GPU-стоимость панели паузы и зерна"]
fn gpu_pause_cost() {
    let mut gpu = Probe::with_size(2400, 1080);
    let pose = Player::new(&gpu.level, 20. / 9.).pose;
    let levels = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
    let mut presenter = Presenter::default();
    presenter
        .setup(
            &gpu.device,
            COLOR,
            vk::Format::D32_SFLOAT,
            gpu.pass,
            gpu.extent,
            true,
        )
        .unwrap();
    let types = unsafe { gpu.instance.get_physical_device_memory_properties(gpu.gpu) };
    presenter
        .target(&gpu.device, &types, gpu.graphics.depth_view, gpu.extent, 3)
        .unwrap();
    gpu.setup_profile();
    gpu.render(
        pose,
        pose.camera,
        pose.projection(20. / 9.),
        Sun::default(),
        Shadows::Adaptive,
    );
    capture(&gpu, &mut presenter, pose, PAUSE);
    let mut menu = Monitor::new(None);
    menu.open();
    let overlay = menu.vertices(levels, Mode::K3, crate::sim::Profile::B, true);
    let query = unsafe {
        gpu.device.create_query_pool(
            &vk::QueryPoolCreateInfo::default()
                .query_type(vk::QueryType::TIMESTAMP)
                .query_count(2),
            None,
        )
    }
    .unwrap();
    for grains in [[0, 1], [1, 0]] {
        for grain in grains {
            let mut times = Vec::new();
            for grain_frame in 0..58 {
                let view = Display {
                    first: PAUSE,
                    second: PAUSE,
                    divider: 1.,
                    blur: 2,
                    grain,
                    grain_frame,
                    ..Default::default()
                };
                let (_, time) = display(&gpu, &mut presenter, view, overlay, Some(query), false);
                if grain_frame >= 10 {
                    times.push(time.unwrap());
                }
            }
            times.sort_unstable();
            let p95 = times[(times.len() * 95).div_ceil(100) - 1];
            println!(
                "Menu grain {grain}: n={} GPU p95 {:.3}ms",
                times.len(),
                p95.as_secs_f64() * 1e3
            );
        }
    }
    unsafe {
        gpu.device.destroy_query_pool(query, None);
    }
    presenter.destroy(&gpu.device);
}
