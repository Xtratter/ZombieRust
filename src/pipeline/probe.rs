// Отдельный тест Vulkan без Activity, показа и записи экрана.
use super::{Graphics, Mode, Shadows, Sun, allocate, vk};
use crate::{
    input::{Input, Layout},
    level::Level,
    scene::Scene,
    sim::{Player, Pose},
    vulkan::main_pass,
};
use ash::{Device, Entry, Instance};
use glam::{Mat4, Vec2, Vec3, vec2, vec3};
const SIDE: u32 = 768;
const SIZE: u64 = (SIDE * SIDE * 4) as u64;
const EXTENT: vk::Extent2D = vk::Extent2D {
    width: SIDE,
    height: SIDE,
};
const FULL: vk::Extent3D = vk::Extent3D {
    width: SIDE,
    height: SIDE,
    depth: 1,
};
const COLOR: vk::Format = vk::Format::R8G8B8A8_UNORM;

struct Probe {
    _entry: Entry,
    instance: Instance,
    gpu: vk::PhysicalDevice,
    device: Device,
    queue: vk::Queue,
    graphics: Graphics,
    pass: vk::RenderPass,
    frame: vk::Framebuffer,
    image: vk::Image,
    image_memory: vk::DeviceMemory,
    view: vk::ImageView,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    pool: vk::CommandPool,
    cmd: vk::CommandBuffer,
    fence: vk::Fence,
    level: Level,
    scene: Scene,
}

impl Probe {
    fn new() -> Self {
        unsafe {
            let entry = Entry::load().unwrap();
            let app = vk::ApplicationInfo::default()
                .application_name(c"ZombieRust test")
                .api_version(vk::API_VERSION_1_1);
            let instance = entry
                .create_instance(
                    &vk::InstanceCreateInfo::default().application_info(&app),
                    None,
                )
                .unwrap();
            let gpu = instance.enumerate_physical_devices().unwrap()[0];
            let props = instance.get_physical_device_properties(gpu);
            println!("GPU {:?}", props.device_name_as_c_str());
            for format in [vk::Format::D16_UNORM, vk::Format::D32_SFLOAT] {
                let f = instance
                    .get_physical_device_format_properties(gpu, format)
                    .optimal_tiling_features;
                println!(
                    "format {} sampled {} linear {} depth {}",
                    format.as_raw(),
                    f.contains(vk::FormatFeatureFlags::SAMPLED_IMAGE),
                    f.contains(vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR),
                    f.contains(vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT)
                );
            }
            let family = instance
                .get_physical_device_queue_family_properties(gpu)
                .iter()
                .position(|q| q.queue_flags.contains(vk::QueueFlags::GRAPHICS))
                .unwrap() as u32;
            let queues = [vk::DeviceQueueCreateInfo::default()
                .queue_family_index(family)
                .queue_priorities(&[1.])];
            let device = instance
                .create_device(
                    gpu,
                    &vk::DeviceCreateInfo::default().queue_create_infos(&queues),
                    None,
                )
                .unwrap();
            let queue = device.get_device_queue(family, 0);
            let types = instance.get_physical_device_memory_properties(gpu);
            let depth = vk::Format::D32_SFLOAT;
            let pass = main_pass(
                &device,
                COLOR,
                depth,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            )
            .unwrap();
            let mut graphics = Graphics::default();
            graphics
                .setup(&device, &types, EXTENT, depth, pass)
                .unwrap();
            let image = device
                .create_image(
                    &vk::ImageCreateInfo::default()
                        .image_type(vk::ImageType::TYPE_2D)
                        .format(COLOR)
                        .extent(FULL)
                        .mip_levels(1)
                        .array_layers(1)
                        .samples(vk::SampleCountFlags::TYPE_1)
                        .tiling(vk::ImageTiling::OPTIMAL)
                        .usage(
                            vk::ImageUsageFlags::COLOR_ATTACHMENT
                                | vk::ImageUsageFlags::TRANSFER_SRC,
                        ),
                    None,
                )
                .unwrap();
            let image_memory = allocate(
                &device,
                &types,
                device.get_image_memory_requirements(image),
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )
            .unwrap();
            device.bind_image_memory(image, image_memory, 0).unwrap();
            let view = device
                .create_image_view(
                    &vk::ImageViewCreateInfo::default()
                        .image(image)
                        .format(COLOR)
                        .view_type(vk::ImageViewType::TYPE_2D)
                        .subresource_range(range()),
                    None,
                )
                .unwrap();
            let frame = device
                .create_framebuffer(
                    &vk::FramebufferCreateInfo::default()
                        .render_pass(pass)
                        .attachments(&[view, graphics.depth_view])
                        .width(SIDE)
                        .height(SIDE)
                        .layers(1),
                    None,
                )
                .unwrap();
            let buffer = device
                .create_buffer(
                    &vk::BufferCreateInfo::default()
                        .size(SIZE)
                        .usage(vk::BufferUsageFlags::TRANSFER_DST),
                    None,
                )
                .unwrap();
            let memory = allocate(
                &device,
                &types,
                device.get_buffer_memory_requirements(buffer),
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )
            .unwrap();
            device.bind_buffer_memory(buffer, memory, 0).unwrap();
            let pool = device
                .create_command_pool(
                    &vk::CommandPoolCreateInfo::default()
                        .queue_family_index(family)
                        .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                    None,
                )
                .unwrap();
            let cmd = device
                .allocate_command_buffers(
                    &vk::CommandBufferAllocateInfo::default()
                        .command_pool(pool)
                        .command_buffer_count(1),
                )
                .unwrap()[0];
            let fence = device
                .create_fence(&vk::FenceCreateInfo::default(), None)
                .unwrap();
            let level = Level::new();
            let scene = Scene::yard(&level);
            Self {
                _entry: entry,
                instance,
                gpu,
                device,
                queue,
                graphics,
                pass,
                frame,
                image,
                image_memory,
                view,
                buffer,
                memory,
                pool,
                cmd,
                fence,
                level,
                scene,
            }
        }
    }

    fn render(
        &mut self,
        pose: Pose,
        camera: Vec3,
        matrix: Mat4,
        sun: Sun,
        mode: Shadows,
    ) -> Vec<u8> {
        self.submit(pose, camera, matrix, sun, mode, true)
    }

    fn submit(
        &mut self,
        pose: Pose,
        camera: Vec3,
        matrix: Mat4,
        sun: Sun,
        mode: Shadows,
        read: bool,
    ) -> Vec<u8> {
        let d = &self.device;
        let cmd = self.cmd;
        let g = &mut self.graphics;
        g.configure(d, &self.instance, self.gpu, self.pass, EXTENT, mode, sun);
        assert_eq!(g.shadow.is_some(), mode != Shadows::Off, "{}", g.status());
        let fixed = self.scene.static_count();
        let data = self.scene.update(
            &self.level,
            pose,
            &Input::default(),
            Layout::new(Vec2::splat(SIDE as f32), Vec2::ZERO, Vec2::ZERO),
        );
        let world_count = data.iter().position(|v| v.normal == [0.; 3]).unwrap();
        g.upload(d, data, Mode::K3, fixed).unwrap();
        unsafe {
            d.reset_fences(&[self.fence]).unwrap();
            d.begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
            .unwrap();
            let clear = [
                vk::ClearValue {
                    color: vk::ClearColorValue {
                        float32: [0., 0., 0., 1.],
                    },
                },
                vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue {
                        depth: 1.,
                        stencil: 0,
                    },
                },
            ];
            let pass = vk::RenderPassBeginInfo::default()
                .render_pass(self.pass)
                .framebuffer(self.frame)
                .render_area(vk::Rect2D::default().extent(EXTENT))
                .clear_values(&clear);
            g.record(
                d,
                cmd,
                matrix,
                [1., 0.],
                camera.extend(0.).to_array(),
                world_count as u32,
                &pass,
            );
            if read {
                let barrier = [vk::ImageMemoryBarrier::default()
                    .image(self.image)
                    .subresource_range(range())
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                    .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                    .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_READ)];
                d.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &barrier,
                );
                let region = vk::BufferImageCopy::default()
                    .image_subresource(
                        vk::ImageSubresourceLayers::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .layer_count(1),
                    )
                    .image_extent(FULL);
                d.cmd_copy_image_to_buffer(
                    cmd,
                    self.image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    self.buffer,
                    &[region],
                );
            }
            d.end_command_buffer(cmd).unwrap();
            d.queue_submit(
                self.queue,
                &[vk::SubmitInfo::default().command_buffers(&[cmd])],
                self.fence,
            )
            .unwrap();
            d.wait_for_fences(&[self.fence], true, 5_000_000_000)
                .unwrap();
            if !read {
                return Vec::new();
            }
            let ptr = d
                .map_memory(self.memory, 0, SIZE, vk::MemoryMapFlags::empty())
                .unwrap();
            let pixels = std::slice::from_raw_parts(ptr.cast::<u8>(), SIZE as usize).to_vec();
            d.unmap_memory(self.memory);
            pixels
        }
    }

    fn overhead(&mut self, pose: Pose, center: Vec2, sun: Sun, mode: Shadows) -> Vec<u8> {
        let camera = vec3(center.x, 10., center.y);
        let matrix = Mat4::orthographic_lh(-4., 4., -4., 4., 0.1, 24.)
            * Mat4::look_to_lh(camera, -Vec3::Y, Vec3::Z);
        self.render(pose, camera, matrix, sun, mode)
    }
}

fn range() -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .layer_count(1)
        .level_count(1)
}

impl Drop for Probe {
    fn drop(&mut self) {
        unsafe {
            let d = &self.device;
            let _ = d.device_wait_idle();
            d.destroy_fence(self.fence, None);
            d.destroy_command_pool(self.pool, None);
            d.destroy_framebuffer(self.frame, None);
            self.graphics.destroy(d);
            d.destroy_render_pass(self.pass, None);
            d.destroy_image_view(self.view, None);
            d.destroy_image(self.image, None);
            d.free_memory(self.image_memory, None);
            d.destroy_buffer(self.buffer, None);
            d.free_memory(self.memory, None);
            d.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

fn pixel(data: &[u8], offset: Vec2) -> [u8; 3] {
    let pos = (offset + Vec2::splat(4.)) * (SIDE as f32 / 8.);
    let i = (pos.y as usize * SIDE as usize + pos.x as usize) * 4;
    data[i..i + 3].try_into().unwrap()
}

#[test]
#[ignore = "Требуется локальный Vulkan, запуск отдельно"]
fn gpu_shadow_readback() {
    let mut gpu = Probe::new();
    let mut pose = Player::new(&gpu.level, 1.).pose;
    let sun = Sun::default();
    let start = vec2(0., -25.);
    let first = gpu.overhead(pose, start, sun, Shadows::default());
    assert!(gpu.graphics.shadow.is_some());
    assert_ne!(first, gpu.overhead(pose, start, sun, Shadows::Off));
    pose.feet.z -= 0.55;
    let plain = gpu.overhead(pose, start, sun, Shadows::Off);
    for mode in [Shadows::Eco, Shadows::Quality] {
        let frame = gpu.overhead(pose, start, sun, mode);
        println!("{}", gpu.graphics.status());
        let mut changed = 0;
        let mut gold = 0;
        let mut white = 0;
        let mut black = 0;
        for (a, b) in plain.chunks_exact(4).zip(frame.chunks_exact(4)) {
            if a[0].saturating_sub(b[0]) > 10 && a[0] > 45 {
                changed += 1;
                if a[0] > 170 && a[2] < 80 && b[0] as u16 > b[2] as u16 * 2 {
                    gold += 1;
                }
                if a[0] > 170 && a[2] > 170 && b[2] > 80 {
                    white += 1;
                }
            }
            if a[0] < 40 && a[2] < 70 && a[0] > b[0] && b[2] < 45 {
                black += 1;
            }
        }
        println!("changed {changed} gold {gold} white {white} black {black}");
        for offset in [
            vec2(-0.2, 0.2),
            vec2(-0.4, 0.35),
            vec2(-0.65, 0.54),
            vec2(-0.95, 0.7),
            vec2(0.35, 0.2),
        ] {
            println!(
                "{offset:?} {:?} {:?}",
                pixel(&plain, offset),
                pixel(&frame, offset)
            );
        }
        assert!(changed > 1000 && gold > 10 && white > 10 && black > 10);
        assert_eq!(
            pixel(&frame, vec2(0.35, 0.2)),
            pixel(&plain, vec2(0.35, 0.2))
        );
    }
    pose.feet = vec3(-9.5, 0., -20.);
    let edge = vec2(-9.5, -20.);
    let on = gpu.overhead(pose, edge, sun, Shadows::Quality);
    let off = gpu.overhead(pose, edge, sun, Shadows::Off);
    for z in [-0.01, 0.01, 0.08, 0.21] {
        let p = vec2(-0.25, z);
        let a = pixel(&off, p);
        let b = pixel(&on, p);
        println!("edge {z} {a:?} {b:?}");
        assert!(b[0] + 10 < a[0]);
    }
    for z in [-0.001, 0.001] {
        pose.feet.z = edge.y + z;
        let frame = gpu.overhead(pose, edge, sun, Shadows::Quality);
        let changed = on
            .chunks_exact(4)
            .zip(frame.chunks_exact(4))
            .filter(|(a, b)| a[0].abs_diff(b[0]) > 25)
            .count();
        println!("cross {z} changed {changed}");
        assert!(changed < 3000);
    }
    pose.feet = vec3(0., 0., -25.);
    let column = vec2(-1.6, -2.);
    let off = gpu.overhead(pose, column, sun, Shadows::Off);
    let on = gpu.overhead(pose, column, sun, Shadows::Quality);
    for p in [
        vec2(-1.0, 0.6),
        vec2(-1.5, 1.0),
        vec2(-2.0, 1.3),
        vec2(-2.5, 1.64),
        vec2(-2.8, 1.8),
        vec2(1.0, 0.4),
    ] {
        println!("column {p:?} {:?} {:?}", pixel(&off, p), pixel(&on, p));
    }
    let rotated = gpu.overhead(
        pose,
        column,
        Sun {
            quarter: 1,
            low: false,
        },
        Shadows::Quality,
    );
    println!(
        "rotated {:?} {:?}",
        pixel(&rotated, vec2(-1.5, 1.0)),
        pixel(&rotated, vec2(1., 1.5))
    );
    let dark = vec2(-1.5, 1.0);
    let light = vec2(1., 1.5);
    assert_eq!(pixel(&on, light), pixel(&off, light));
    assert_eq!(pixel(&rotated, dark), pixel(&off, dark));
    assert!(pixel(&rotated, light)[0] < pixel(&off, light)[0]);
    let ratio = pixel(&on, dark)[0] as f32 / pixel(&off, dark)[0] as f32;
    let expected = 0.36 / (0.36 + 0.69 * sun.direction().y);
    assert!((ratio - expected).abs() < 0.015);
    let moved = gpu.overhead(pose, column + vec2(0.5, 0.25), sun, Shadows::Quality);
    assert_eq!(pixel(&on, dark), pixel(&moved, dark - vec2(0.5, 0.25)));
    let eye = vec3(column.x, 10., column.y);
    let turn = Mat4::orthographic_lh(-4., 4., -4., 4., 0.1, 24.)
        * Mat4::look_to_lh(eye, -Vec3::Y, Vec3::X);
    let rotated_camera = gpu.render(pose, eye, turn, sun, Shadows::Quality);
    let turned = vec2(-dark.y, dark.x);
    let color = pixel(&rotated_camera, turned);
    assert!(
        pixel(&on, dark)
            .iter()
            .zip(color)
            .all(|(a, b)| a.abs_diff(b) <= 2)
    );
    println!(
        "fixed world point camera turn {:?} {:?}",
        pixel(&on, dark),
        color
    );
    let low = gpu.overhead(
        pose,
        column,
        Sun {
            low: true,
            quarter: 0,
        },
        Shadows::Quality,
    );
    assert!(pixel(&low, vec2(-3.2, 2.1))[0] < pixel(&on, vec2(-3.2, 2.1))[0]);
    for mode in [Shadows::Eco, Shadows::Quality] {
        let map = gpu.overhead(pose, column, sun, mode);
        let mut length = 0.;
        for i in 0..450 {
            let dist = i as f32 / 96.;
            let p = vec2(-0.65, 0.43) * dist;
            if pixel(&map, p)[0] < 80 {
                length = dist;
            }
        }
        let error = (length - (3.2 + 0.6 / 0.65)).abs() * vec2(0.65, 0.43).length();
        println!("column {mode:?} projected distance {length} error {error:.5} m");
        // Сечение по центру включает полуширину колонны.
        let end = 3.2 + 0.6 / 0.65;
        assert!(error <= 2. * crate::sun::WIDTH / mode.size() as f32);
        assert!(length <= end + 0.2);
    }
    let mut hero = pose;
    hero.feet = vec3(0., 0., -23.);
    let center = vec2(0., -23.);
    let off = gpu.overhead(hero, center, sun, Shadows::Off);
    let stand = gpu.overhead(hero, center, sun, Shadows::Quality);
    let side = vec2(0.34, 0.32);
    assert_eq!(pixel(&stand, side), pixel(&off, side));
    assert!(pixel(&stand, vec2(-0.9, 0.6))[0] < pixel(&off, vec2(-0.9, 0.6))[0]);
    hero.height = crate::sim::CROUCH;
    let crouch = gpu.overhead(hero, center, sun, Shadows::Quality);
    assert!(pixel(&crouch, vec2(-0.9, 0.6))[0] > pixel(&stand, vec2(-0.9, 0.6))[0]);
    hero.height = crate::sim::STAND;
    hero.feet.y = 0.8;
    let air = gpu.overhead(hero, center, sun, Shadows::Quality);
    assert!(pixel(&air, vec2(-1.55, 1.03))[0] < pixel(&stand, vec2(-1.55, 1.03))[0]);
    hero.feet.y = 0.;
    let landed = gpu.overhead(hero, center, sun, Shadows::Quality);
    assert_eq!(landed, stand);
    println!("crouch, jump and landing validated");
}

#[test]
#[ignore = "Длительная проверка GPU без окна и вывода на экран"]
fn gpu_fence_cost() {
    use crate::{benchmark::Benchmark, metrics::Counts};
    use std::time::Instant;
    let mut gpu = Probe::new();
    let mut bench = Benchmark::new(&gpu.level, 1.);
    let mut mode = None;
    loop {
        let now = Instant::now();
        let pose = bench.pose(now);
        let current = bench.mode();
        if mode != Some(current) {
            println!("starting {current:?}");
            mode = Some(current);
        }
        gpu.submit(
            pose,
            pose.camera,
            pose.projection(1.),
            Sun::default(),
            current,
            false,
        );
        if let Some(report) = bench.record(Instant::now(), Counts::default(), gpu.graphics.status())
        {
            println!(
                "{}",
                report
                    .replace("SUBMIT", "FENCE")
                    .replace("presents", "frames")
                    .replace("sends/s", "fences/s")
            );
            break;
        }
    }
}

#[test]
#[ignore = "Проверка опорных кадров маршрута на Vulkan без окна"]
fn gpu_route_checkpoints() {
    use crate::benchmark::Benchmark;
    use crate::metrics::Counts;
    use std::time::{Duration, Instant};
    let mut gpu = Probe::new();
    let mut bench = Benchmark::new(&gpu.level, 1.);
    let start = Instant::now();
    bench.record(start, Counts::default(), "OFF");
    let ticks = [
        0, 150, 210, 270, 330, 360, 450, 510, 570, 630, 686, 756, 810,
    ];
    let mut reference = Vec::new();
    for hz in [30u64, 60, 90, 120] {
        let mut frames = Vec::new();
        for tick in ticks {
            let frame = tick * hz / 60;
            let pose = bench.pose(start + Duration::from_nanos(frame * 1_000_000_000 / hz));
            let sun = Sun::default();
            let off = gpu.render(pose, pose.camera, pose.projection(1.), sun, Shadows::Off);
            let on = gpu.render(
                pose,
                pose.camera,
                pose.projection(1.),
                sun,
                Shadows::Quality,
            );
            let changes = off
                .chunks_exact(4)
                .zip(on.chunks_exact(4))
                .filter(|(a, b)| a[0].saturating_sub(b[0]) > 10)
                .count();
            assert!(changes > 0);
            let hash = on
                .iter()
                .fold(0u64, |acc, &v| acc.wrapping_mul(31).wrapping_add(v as u64));
            frames.push((changes, hash));
        }
        println!(
            "route {hz} Hz, changed pixels {:?}",
            frames.iter().map(|f| f.0).collect::<Vec<_>>()
        );
        if reference.is_empty() {
            reference = frames;
        } else {
            assert_eq!(reference, frames);
        }
    }
}
