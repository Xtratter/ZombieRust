use super::*;
use crate::{
    input::Touch,
    monitor::{Action, Choice, Monitor, Page},
    vulkan::presenter::{AFTER, BEFORE, Display, PAUSE, Presenter},
};
use std::{io::Write, time::Duration};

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
            false,
        );
        presenter.publish(&gpu.device, gpu.cmd, slot, Some(1));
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
    let pose = Player::new(&gpu.level, 20. / 9.).pose;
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
    for (slot, shadows) in [(PAUSE, Shadows::Quality), (BEFORE, Shadows::Adaptive)] {
        gpu.render(pose, pose.camera, pose.projection(20. / 9.), sun, shadows);
        capture(&gpu, &mut presenter, pose, slot);
    }
    gpu.graphics.path = crate::pipeline::pt::Options {
        enabled: true,
        frozen: true,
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
        if gpu.graphics.path_published().is_some() {
            break;
        }
    }
    assert!(gpu.graphics.path_published().is_some());
    capture(&gpu, &mut presenter, pose, AFTER);
    let images = [PAUSE, BEFORE, AFTER].map(|slot| raw(&gpu, &presenter, slot));
    for (first, second) in [(PAUSE, BEFORE), (BEFORE, AFTER), (PAUSE, AFTER)] {
        assert_ne!(images[first], images[second]);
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
    assert_ne!(blur, images[PAUSE]);
    assert_ne!(noise(1, &mut presenter), noise(2, &mut presenter));
    assert_eq!(raw(&gpu, &presenter, PAUSE), images[PAUSE]);

    let mut menu = Monitor::new(None);
    menu.context(level, Mode::K3, crate::sim::Profile::B, true);
    menu.open();
    let tap = |menu: &mut Monitor, action| {
        let p = menu.center(level, action);
        menu.touch(level, Touch::Down, 1, p);
        menu.touch(level, Touch::Up, 1, p);
    };
    tap(&mut menu, Action::Open(Page::Graphics));
    let mut shots = Vec::new();
    shots.push((
        "tiles",
        menu.vertices(level, Mode::K3, crate::sim::Profile::B, true)
            .to_vec(),
        paused,
    ));
    tap(&mut menu, Action::Open(Page::Lighting));
    shots.push((
        "settings",
        menu.vertices(level, Mode::K3, crate::sim::Profile::B, true)
            .to_vec(),
        paused,
    ));
    tap(&mut menu, Action::Select(Choice::RenderChoice, 1));
    let hybrid = Display {
        first: BEFORE,
        second: BEFORE,
        ..paused
    };
    shots.push((
        "hybrid",
        menu.vertices(level, Mode::K3, crate::sim::Profile::B, true)
            .to_vec(),
        hybrid,
    ));
    tap(&mut menu, Action::Select(Choice::RenderChoice, 2));
    menu.path_candidate_result(Ok(()));
    shots.push((
        "path",
        menu.vertices(level, Mode::K3, crate::sim::Profile::B, true)
            .to_vec(),
        Display {
            first: AFTER,
            second: AFTER,
            ..paused
        },
    ));
    tap(&mut menu, Action::Select(Choice::RenderChoice, 1));
    tap(&mut menu, Action::Apply(Choice::Compare));
    menu.comparison.ready = true;
    let geometry = menu
        .vertices(level, Mode::K3, crate::sim::Profile::B, true)
        .to_vec();
    let compare = |first, second, divider| Display {
        first,
        second,
        divider,
        ..paused
    };
    shots.push((
        "compare-after",
        geometry.clone(),
        compare(BEFORE, BEFORE, 1.),
    ));
    menu.touch(level, Touch::Down, 2, vec2(160., 470.));
    let held = menu
        .vertices(level, Mode::K3, crate::sim::Profile::B, true)
        .to_vec();
    shots.push(("compare-before", held, paused));
    menu.touch(level, Touch::Cancel, 2, Vec2::ZERO);
    let returned = menu
        .vertices(level, Mode::K3, crate::sim::Profile::B, true)
        .to_vec();
    shots.push(("compare-return", returned, hybrid));
    menu.touch(level, Touch::Down, 1, vec2(460., 470.));
    menu.touch(level, Touch::Up, 1, vec2(460., 470.));
    let mut movie = std::env::var_os("ZR_CAPTURE_DIR").map(|dir| {
        super::movement::motion_encoder(std::path::Path::new(&dir).join("ui.mp4"), "1200x540")
    });
    let mut stream = movie.as_mut().map(|process| process.stdin.take().unwrap());
    for (name, overlay, view) in shots {
        let frame = display(&gpu, &mut presenter, view, &overlay, None, true).0;
        assert!(frame.chunks_exact(4).all(|p| p[3] == 255), "{name}");
        let repeat = match name {
            "compare-after" => 18,
            "compare-before" => 16,
            "compare-return" => 14,
            _ => 24,
        };
        if let Some(video) = &mut stream {
            for _ in 0..repeat {
                video.write_all(&frame).unwrap();
            }
        }
    }
    let y = level.screen.y * 0.5;
    menu.touch(level, Touch::Down, 6, vec2(0., y));
    let samples = if stream.is_some() { 36 } else { 3 };
    for i in 0..samples {
        let x = (1. - (std::f32::consts::TAU * i as f32 / (samples - 1) as f32).cos()) * 0.5;
        menu.touch(level, Touch::Move, 6, vec2(x * level.screen.x, y));
        let shot = menu.comparison.baseline().unwrap();
        let view = menu.comparison.display(shot, false, 0, 0);
        assert!((view.divider - x).abs() < 0.001);
        let overlay = menu.vertices(level, Mode::K3, crate::sim::Profile::B, true);
        let frame = display(
            &gpu,
            &mut presenter,
            compare(PAUSE, BEFORE, view.divider),
            overlay,
            None,
            true,
        )
        .0;
        assert!(frame.chunks_exact(4).all(|p| p[3] == 255));
        if let Some(video) = &mut stream {
            video.write_all(&frame).unwrap();
        }
    }
    drop(stream);
    if let Some(mut process) = movie {
        assert!(process.wait().unwrap().success());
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
