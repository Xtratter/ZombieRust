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
mod camera;
pub(super) mod cluster;
mod daylight;
mod gi;
mod lighting;
mod menu;
mod movement;
mod particles;
mod pt;
mod reflections;
mod rt;
mod ui;
mod walls;
const SIDE: u32 = 768;
const COLOR: vk::Format = vk::Format::R8G8B8A8_UNORM;

struct Probe {
    size: u64,
    extent: vk::Extent2D,
    full: vk::Extent3D,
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
    fixture: Option<crate::trace::Tree>,
    inspect: bool,
    movement: Option<crate::movement::Rig>,
    first_body: Option<crate::scene::FirstBody>,
    prepare_movement: std::time::Duration,
    use_pose_pitch: bool,
    ui_mode: Option<Mode>,
    overlay: Vec<crate::scene::Vertex>,
    particle_vertices: Vec<crate::scene::Vertex>,
    timestamp_bits: u32,
    timestamp_period: f64,
    variants: Vec<vk::Pipeline>,
    deferred: bool,
}

impl Probe {
    fn new() -> Self {
        Self::with_size(SIDE, SIDE)
    }

    fn with_size(width: u32, height: u32) -> Self {
        let size = (width * height * 4) as u64;
        let extent = vk::Extent2D { width, height };
        let full = vk::Extent3D {
            width,
            height,
            depth: 1,
        };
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
            let timestamp_bits = instance.get_physical_device_queue_family_properties(gpu)
                [family as usize]
                .timestamp_valid_bits;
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
                .setup(&device, &types, extent, depth, pass)
                .unwrap();
            graphics
                .init_materials(&device, &types, queue, family, pass, extent, COLOR)
                .unwrap();
            let image = device
                .create_image(
                    &vk::ImageCreateInfo::default()
                        .image_type(vk::ImageType::TYPE_2D)
                        .format(COLOR)
                        .extent(full)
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
                        .width(width)
                        .height(height)
                        .layers(1),
                    None,
                )
                .unwrap();
            let buffer = device
                .create_buffer(
                    &vk::BufferCreateInfo::default().size(size).usage(
                        vk::BufferUsageFlags::TRANSFER_DST | vk::BufferUsageFlags::STORAGE_BUFFER,
                    ),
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
                size,
                extent,
                full,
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
                fixture: None,
                inspect: false,
                movement: None,
                first_body: None,
                prepare_movement: std::time::Duration::ZERO,
                use_pose_pitch: false,
                ui_mode: None,
                overlay: Vec::new(),
                particle_vertices: Vec::new(),
                timestamp_bits,
                timestamp_period: props.limits.timestamp_period as f64,
                variants: Vec::new(),
                deferred: false,
            }
        }
    }

    fn with_workshop(&mut self) {
        self.level = Level::with_workshop();
        self.scene = Scene::yard(&self.level);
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

    fn setup_profile(&mut self) {
        let d = &self.device;
        self.graphics.configure(
            d,
            &self.instance,
            self.gpu,
            self.pass,
            self.extent,
            Shadows::Adaptive,
            Sun::default(),
        );
        let layout = self.graphics.materials.as_ref().unwrap().layout;
        for (normal, mode) in [(true, 0), (false, 0), (true, 1), (true, 2)] {
            self.variants.push(
                super::create_variant(
                    d,
                    self.pass,
                    layout,
                    self.extent,
                    super::Kind::Adaptive,
                    Some(normal),
                    Some(mode),
                    0,
                )
                .unwrap(),
            );
        }
        for effects in [
            0, 1, 2, 4, 8, 15, 14, 13, 11, 7, 31, 47, 79, 95, 223, 351, 87,
        ] {
            self.variants.push(
                super::create_variant(
                    d,
                    self.pass,
                    layout,
                    self.extent,
                    super::Kind::Adaptive,
                    Some(true),
                    None,
                    effects,
                )
                .unwrap(),
            );
        }
        println!(
            "Frame {}x{} / {} / {} / valid bits {} / ns per tick {}",
            self.extent.width,
            self.extent.height,
            self.graphics.status(),
            self.graphics.material_status(),
            self.timestamp_bits,
            self.timestamp_period
        );
        if self.timestamp_bits > 0 && self.timestamp_period > 0. {
            let create = vk::QueryPoolCreateInfo::default()
                .query_type(vk::QueryType::TIMESTAMP)
                .query_count(super::GPU_QUERIES);
            self.graphics.timing = unsafe { d.create_query_pool(&create, None) }.ok();
        }
    }

    fn variant(&mut self, n: usize) {
        self.graphics.pbr = n != 0;
        self.graphics.normals = true;
        self.graphics.diagnostic = n.checked_sub(1).and_then(|i| self.variants.get(i).copied());
    }

    fn elapsed_gpu(&self) -> Option<[f64; 3]> {
        let mut ticks = [0u64; 4];
        let pool = self.graphics.timing?;
        unsafe {
            self.device
                .get_query_pool_results(pool, 0, &mut ticks, vk::QueryResultFlags::TYPE_64)
                .ok()?;
        }
        let mask = u64::MAX >> (64 - self.timestamp_bits);
        Some(std::array::from_fn(|i| {
            (ticks[i + 1].wrapping_sub(ticks[i]) & mask) as f64 * self.timestamp_period / 1e6
        }))
    }

    fn elapsed_rt(&self) -> Option<f64> {
        let pool = self.graphics.timing?;
        let mut ticks = [0u64; 2];
        unsafe {
            self.device
                .get_query_pool_results(pool, 4, &mut ticks, vk::QueryResultFlags::TYPE_64)
                .ok()?;
        }
        let mask = u64::MAX >> (64 - self.timestamp_bits);
        Some((ticks[1].wrapping_sub(ticks[0]) & mask) as f64 * self.timestamp_period / 1e6)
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
        g.configure(
            d,
            &self.instance,
            self.gpu,
            self.pass,
            self.extent,
            mode,
            sun,
        );
        if g.tracer.is_none() {
            assert_eq!(g.shadow.is_some(), mode != Shadows::Off, "{}", g.status());
        }
        let prepare = std::time::Instant::now();
        let fixed = self.scene.static_count();
        self.scene.update_camera(
            pose,
            &Input::default(),
            Layout::new(
                vec2(self.extent.width as f32, self.extent.height as f32),
                Vec2::ZERO,
                Vec2::ZERO,
            ),
            self.inspect,
            self.movement,
            self.first_body,
        );
        self.scene
            .add_particles(&self.particle_vertices, self.overlay.len());
        self.scene.add_overlay(&self.overlay);
        if g.rays.enabled() || g.path.enabled {
            self.scene.prepare_ray_geometry(pose.feet);
        }
        let (data, nodes) = self.scene.data();
        let nodes = self
            .fixture
            .as_ref()
            .map_or(nodes, |tree| tree.nodes.as_slice());
        let world_count = if self.ui_mode.is_some() {
            data.len()
        } else {
            data.iter().position(|v| v.normal == [0.; 3]).unwrap()
        };
        g.set_soles(&self.level, (!self.inspect).then_some(pose), self.movement);
        g.upload(d, data, nodes, self.ui_mode.unwrap_or(Mode::K3), fixed)
            .unwrap();
        let geometry = if g.path.enabled {
            self.fixture.as_ref().map_or_else(
                || self.scene.ray_geometry(),
                |t| (t.nodes.as_slice(), t.fixed()),
            )
        } else {
            self.scene.ray_geometry()
        };
        let view_camera = camera
            .extend(if self.use_pose_pitch { pose.pitch } else { 0. })
            .to_array();
        g.upload_rays(d, geometry, matrix, [1., 0.], view_camera)
            .unwrap();
        self.prepare_movement = prepare.elapsed();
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
                .render_area(vk::Rect2D::default().extent(self.extent))
                .clear_values(&clear);
            g.record(
                d,
                cmd,
                matrix,
                [1., 0.],
                view_camera,
                world_count as u32,
                &pass,
            );
            if read {
                self.copy_color_to_host();
            }
            d.end_command_buffer(cmd).unwrap();
            d.queue_submit(
                self.queue,
                &[vk::SubmitInfo::default().command_buffers(&[cmd])],
                self.fence,
            )
            .unwrap();
            if self.deferred {
                assert!(!read);
                return Vec::new();
            }
            d.wait_for_fences(&[self.fence], true, 5_000_000_000)
                .unwrap();
            if !read {
                return Vec::new();
            }
            self.read_color()
        }
    }

    unsafe fn copy_color_to_host(&self) {
        let d = &self.device;
        let cmd = self.cmd;
        unsafe {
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
                .image_extent(self.full);
            d.cmd_copy_image_to_buffer(
                cmd,
                self.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                self.buffer,
                &[region],
            );
        }
    }

    unsafe fn read_color(&self) -> Vec<u8> {
        let d = &self.device;
        unsafe {
            let ptr = d
                .map_memory(self.memory, 0, self.size, vk::MemoryMapFlags::empty())
                .unwrap();
            let pixels = std::slice::from_raw_parts(ptr.cast::<u8>(), self.size as usize).to_vec();
            d.unmap_memory(self.memory);
            pixels
        }
    }

    fn capture_current(&self) -> Vec<u8> {
        let d = &self.device;
        unsafe {
            d.reset_fences(&[self.fence]).unwrap();
            d.begin_command_buffer(
                self.cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
            .unwrap();
            self.copy_color_to_host();
            d.end_command_buffer(self.cmd).unwrap();
            d.queue_submit(
                self.queue,
                &[vk::SubmitInfo::default().command_buffers(&[self.cmd])],
                self.fence,
            )
            .unwrap();
            d.wait_for_fences(&[self.fence], true, 5_000_000_000)
                .unwrap();
            self.read_color()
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
            for pipeline in self.variants.drain(..) {
                d.destroy_pipeline(pipeline, None);
            }
            if let Some(pool) = self.graphics.timing.take() {
                d.destroy_query_pool(pool, None);
            }
            if let Some(batch) = self.graphics.extra.take() {
                batch.destroy(d);
            }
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
#[ignore = "Диагностика стоимости материалов на одинаковых позах"]
fn gpu_profile_materials() {
    use std::time::{Duration, Instant};
    for (width, height) in [(768, 768), (2400, 1080)] {
        let mut gpu = Probe::with_size(width, height);
        gpu.with_workshop();
        gpu.setup_profile();
        let aspect = width as f32 / height as f32;
        let start = Instant::now();
        let mut bench = crate::benchmark::Benchmark::new(&gpu.level, aspect);
        bench.record(start, Default::default(), "test");
        let mut frames = Vec::new();
        let names = [
            "Classic",
            "RC1",
            "NoNormals",
            "NoMap",
            "NoSpecular",
            "Micro",
            "Wear",
            "Rough",
            "AO",
            "IBL",
            "RC2",
            "NoWear",
            "NoRough",
            "NoAO",
            "NoIBL",
            "Matte",
            "Fused",
            "Early",
            "Final",
            "RC2Control",
            "Analytic",
            "NoIBLFinal",
        ];
        for n in 0..names.len() {
            gpu.variant(n);
            let p = bench.pose(start + Duration::from_secs(1));
            let frame = gpu.render(
                p,
                p.camera,
                p.projection(aspect),
                Sun::default(),
                Shadows::Adaptive,
            );
            let diff = frames.get(1).map_or(0, |base: &Vec<u8>| {
                frame.iter().zip(base).filter(|(x, y)| x != y).count()
            });
            println!("{} changed bytes vs RC1 {diff}", names[n]);
            if (2..=14).contains(&n) {
                assert!(diff > 0);
            }
            if (15..=18).contains(&n) {
                let base: &Vec<u8> = &frames[10];
                let changes = frame
                    .chunks_exact(4)
                    .zip(base.chunks_exact(4))
                    .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 2))
                    .count();
                println!(
                    "{} pixels above 2 units vs RC2 {changes}/{}",
                    names[n],
                    frame.len() / 4
                );
                if n == 18 {
                    assert!(changes * 100 <= frame.len() / 4);
                }
            }
            frames.push(frame);
        }
        for round in 0..2 {
            for offset in 0..names.len() {
                let n = if round == 0 {
                    offset
                } else {
                    names.len() - 1 - offset
                };
                gpu.variant(n);
                let mut times = Vec::new();
                let mut gpu_times = [0.; 3];
                for step in 0..72 {
                    let pose = bench.pose(start + Duration::from_millis(step * 215));
                    let begin = Instant::now();
                    gpu.submit(
                        pose,
                        pose.camera,
                        pose.projection(aspect),
                        Sun::default(),
                        Shadows::Adaptive,
                        false,
                    );
                    let elapsed = begin.elapsed().as_secs_f64() * 1000.;
                    if step >= 8 {
                        times.push(elapsed);
                        if let Some(dt) = gpu.elapsed_gpu() {
                            for i in 0..3 {
                                gpu_times[i] += dt[i];
                            }
                        }
                    }
                }
                times.sort_by(f64::total_cmp);
                let mean = times.iter().sum::<f64>() / times.len() as f64;
                let p95 = times[(times.len() * 95).div_ceil(100) - 1];
                let gpu_ms = if gpu_times[2] > 0. {
                    format!(
                        "{:.3}/{:.3}/{:.3}",
                        gpu_times[0] / 64.,
                        gpu_times[1] / 64.,
                        gpu_times[2] / 64.
                    )
                } else {
                    "N/A".to_owned()
                };
                println!(
                    "{width}x{height} {round} {} mean {mean:.3} p95 {p95:.3} GPU {gpu_ms}",
                    names[n]
                );
            }
        }
    }
}

#[test]
#[ignore = "Проверка материалов, нормалей и возврата к классике на Vulkan"]
fn gpu_material_readback() {
    let mut gpu = Probe::new();
    let pose = Player::new(&gpu.level, 1.).pose;
    let center = vec2(0., -23.);
    let sun = Sun::default();
    let mode = Shadows::Adaptive;
    let classic = gpu.overhead(pose, center, sun, mode);
    gpu.graphics.pbr = true;
    gpu.graphics.normals = false;
    let flat = gpu.overhead(pose, center, sun, mode);
    assert!(gpu.graphics.pbr_active());
    assert_ne!(flat, classic);
    gpu.graphics.normals = true;
    let detailed = gpu.overhead(pose, center, sun, mode);
    let changed = detailed
        .chunks_exact(4)
        .zip(flat.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    println!(
        "Normals change {changed} pixels, {}",
        gpu.graphics.material_status()
    );
    assert!(changed > 100);
    assert_eq!(detailed, gpu.overhead(pose, center, sun, mode));
    gpu.graphics.normals = false;
    assert_eq!(flat, gpu.overhead(pose, center, sun, mode));
    gpu.graphics.normals = true;
    gpu.graphics.material_error = Some(vk::Result::ERROR_FORMAT_NOT_SUPPORTED);
    assert_eq!(classic, gpu.overhead(pose, center, sun, mode));
    assert!(gpu.graphics.material_status().contains("fallback"));
    gpu.graphics.material_error = None;
    for mode in [
        Shadows::Off,
        Shadows::Eco,
        Shadows::Quality,
        Shadows::Ray,
        Shadows::Adaptive,
    ] {
        let frame = gpu.overhead(pose, center, sun, mode);
        assert!(gpu.graphics.pbr_active());
        assert!(frame.chunks_exact(4).all(|p| p[3] == 255));
        println!(
            "{mode:?} concrete {:?} marking {:?}",
            pixel(&frame, vec2(1., 1.)),
            pixel(&frame, vec2(0., 1.))
        );
    }
    let blue = gpu.overhead(pose, vec2(-10., -17.), sun, mode);
    let green = gpu.overhead(pose, vec2(-10., -8.), sun, mode);
    let b = pixel(&blue, vec2(1., 0.5));
    let g = pixel(&green, vec2(1., 0.5));
    println!("Pads blue {b:?} green {g:?}");
    assert!(b[2] > b[1] && b[1] > b[0] && g[1] > g[0] && g[1] > g[2]);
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
            vertical: false,
            radius: 0,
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
            vertical: false,
            radius: 0,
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
    fence_cost(false, SIDE, SIDE);
}

#[test]
#[ignore = "Сравнение классики 009 и PBR на фиксированном RT 009"]
fn gpu_material_cost() {
    fence_cost(true, SIDE, SIDE);
}

#[test]
#[ignore = "Сравнение материалов в разрешении 2400×1080 без окна"]
fn gpu_material_wide() {
    fence_cost(true, 2400, 1080);
}

fn fence_cost(materials: bool, width: u32, height: u32) {
    use crate::{benchmark::Benchmark, metrics::Counts};
    use std::time::Instant;
    let mut gpu = Probe::with_size(width, height);
    if materials {
        gpu.with_workshop();
    }
    let aspect = width as f32 / height as f32;
    let mut bench = Benchmark::new(&gpu.level, aspect);
    if materials {
        bench.materials();
        gpu.graphics.normals = true;
    }
    let sensors = crate::monitor::hardware::Worker::start(
        crate::monitor::hardware::RAM
            | crate::monitor::hardware::CPU_TEMP
            | crate::monitor::hardware::GPU_TEMP
            | crate::monitor::hardware::THERMAL,
    );
    bench.set_budget(std::time::Duration::from_secs_f64(1. / 120.));
    let mut mode = None;
    loop {
        let now = Instant::now();
        let pose = bench.pose(now);
        let current = bench.mode();
        gpu.graphics.pbr = bench.pbr().unwrap_or(false);
        if mode != Some(current) {
            println!("starting {current:?}");
            mode = Some(current);
        }
        gpu.submit(
            pose,
            pose.camera,
            pose.projection(aspect),
            Sun::default(),
            current,
            false,
        );
        if let Some(data) = sensors.as_ref().and_then(|w| w.read()) {
            bench.observe(data);
        }
        let description;
        let status = if materials {
            assert_eq!(gpu.graphics.pbr_active(), gpu.graphics.pbr);
            description = format!(
                "{}\n{width}x{height} / {}",
                gpu.graphics.status(),
                gpu.graphics.material_status()
            );
            &description
        } else {
            gpu.graphics.status()
        };
        if let Some(report) = bench.record(Instant::now(), Counts::default(), status) {
            println!(
                "{}",
                report
                    .replace("SUBMIT", &format!("FENCE / {width}x{height} / no window"))
                    .replace("presents", "frames")
                    .replace("sends/s", "fences/s")
                    .replace("Sub acq 0.0% / present 0.0%", "WSI N/A")
                    .replace("Rebuilds 0 / errors acq 0 present 0", "No swapchain")
                    .replace(" / PASS", " / PASS (FENCE only)")
                    .replace(" / FAIL", " / FAIL (FENCE only)")
            );
            assert!(
                report.contains("Reverse order")
                    && report.matches("Complete").count() == if materials { 4 } else { 6 }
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
    bench.record(start, Counts::default(), "Map 007");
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
            let traced = gpu.render(pose, pose.camera, pose.projection(1.), sun, Shadows::Ray);
            let ray_changes = off
                .chunks_exact(4)
                .zip(traced.chunks_exact(4))
                .filter(|(a, b)| a[0].saturating_sub(b[0]) > 10)
                .count();
            assert!(ray_changes > 0);
            let ray_hash = traced
                .iter()
                .fold(0u64, |acc, &v| acc.wrapping_mul(31).wrapping_add(v as u64));
            let adaptive = gpu.render(
                pose,
                pose.camera,
                pose.projection(1.),
                sun,
                Shadows::Adaptive,
            );
            let adaptive_changes = off
                .chunks_exact(4)
                .zip(adaptive.chunks_exact(4))
                .filter(|(a, b)| a[0].saturating_sub(b[0]) > 10)
                .count();
            assert!(adaptive_changes > 0);
            let adaptive_hash = adaptive
                .iter()
                .fold(0u64, |acc, &v| acc.wrapping_mul(31).wrapping_add(v as u64));
            frames.push((
                changes,
                hash,
                ray_changes,
                ray_hash,
                adaptive_changes,
                adaptive_hash,
            ));
        }
        println!(
            "route {hz} Hz, changed pixels {:?}",
            frames.iter().map(|f| f.0).collect::<Vec<_>>()
        );
        println!(
            "RT {hz} Hz, changed pixels {:?}",
            frames.iter().map(|f| f.2).collect::<Vec<_>>()
        );
        println!(
            "RT009 {hz} Hz, changed pixels {:?}",
            frames.iter().map(|f| f.4).collect::<Vec<_>>()
        );
        if reference.is_empty() {
            reference = frames;
        } else {
            assert_eq!(reference, frames);
        }
    }
}

#[test]
#[ignore = "Репроекция и сброс истории на Vulkan без окна"]
fn gpu_temporal_history() {
    let mut gpu = Probe::new();
    let mut pose = Player::new(&gpu.level, 1.).pose;
    let center = vec2(0., -23.);
    pose.feet = vec3(center.x, 0., center.y);
    let sun = Sun::default();
    let mode = Shadows::Adaptive;
    let initial = gpu.overhead(pose, center, sun, mode);
    gpu.graphics.temporal = true;
    assert_eq!(initial, gpu.overhead(pose, center, sun, mode));
    assert_eq!(initial, gpu.overhead(pose, center, sun, mode));
    let moved = gpu.overhead(pose, center + vec2(0.01, 0.), sun, mode);
    let jump = gpu.overhead(
        Pose {
            feet: pose.feet + Vec3::Y * 0.8,
            ..pose
        },
        center,
        sun,
        mode,
    );
    assert_ne!(jump, initial);
    assert_eq!(initial, gpu.overhead(pose, center, sun, mode));
    let other = Sun { quarter: 1, ..sun };
    let switched = gpu.overhead(pose, center, other, mode);
    assert_eq!(initial, gpu.overhead(pose, center, sun, mode));
    let fast = gpu.overhead(pose, center, sun, Shadows::Fast);
    assert_eq!(initial, gpu.overhead(pose, center, sun, mode));
    gpu.graphics.temporal = false;
    let direct = gpu.overhead(pose, center + vec2(0.01, 0.), sun, mode);
    assert_eq!(switched, gpu.overhead(pose, center, other, mode));
    assert_eq!(fast, gpu.overhead(pose, center, sun, Shadows::Fast));
    let changed = moved.iter().zip(&direct).filter(|(a, b)| a != b).count();
    println!(
        "Reprojected bytes changed {changed} / {}. Landing, sun and tier reset exact",
        moved.len()
    );
    for history in [false, true, true, false] {
        gpu.graphics.temporal = history;
        let camera = vec3(center.x, 10., center.y);
        let matrix = Mat4::orthographic_lh(-4., 4., -4., 4., 0.1, 24.)
            * Mat4::look_to_lh(camera, -Vec3::Y, Vec3::Z);
        let mut elapsed = Vec::new();
        for i in 0..160 {
            let start = std::time::Instant::now();
            gpu.submit(pose, camera, matrix, sun, mode, false);
            if i >= 40 {
                elapsed.push(start.elapsed().as_secs_f64() * 1000.);
            }
        }
        elapsed.sort_by(f64::total_cmp);
        println!(
            "History {history} / mean {:.3} ms / p95 {:.3} ms",
            elapsed.iter().sum::<f64>() / elapsed.len() as f64,
            elapsed[113]
        );
    }
}

#[test]
#[ignore = "Программная трассировка на устройстве"]
fn gpu_ray_visibility() {
    let mut gpu = Probe::new();
    let mut pose = Player::new(&gpu.level, 1.).pose;
    let sun = Sun::default();
    let center = vec2(0., -23.);
    pose.feet = vec3(center.x, 0., center.y);
    let plain = gpu.overhead(pose, center, sun, Shadows::Off);
    let map = gpu.overhead(pose, center, sun, Shadows::Quality);
    let ray = gpu.overhead(pose, center, sun, Shadows::Ray);
    println!(
        "{} nodes {}",
        gpu.graphics.status(),
        gpu.scene.data().1.len()
    );
    assert!(gpu.graphics.shadow.as_ref().unwrap().mask.is_some());
    let repeat = gpu.overhead(pose, center, sun, Shadows::Ray);
    assert_eq!(repeat, ray);
    for p in [
        vec2(-0.9, 0.6),
        vec2(0.35, 0.2),
        vec2(-0.25, 0.01),
        vec2(-0.95, 0.56),
        vec2(-1.1, 0.72),
    ] {
        println!(
            "{p:?} off {:?} map {:?} ray {:?}",
            pixel(&plain, p),
            pixel(&map, p),
            pixel(&ray, p)
        );
    }
    assert!(pixel(&ray, vec2(-0.9, 0.6))[0] < pixel(&plain, vec2(-0.9, 0.6))[0]);
    assert_eq!(pixel(&ray, vec2(0.35, 0.2)), pixel(&plain, vec2(0.35, 0.2)));
    pose.feet.y = 0.8;
    let jump = gpu.overhead(pose, center, sun, Shadows::Ray);
    assert!(pixel(&jump, vec2(-1.55, 1.03))[0] < pixel(&ray, vec2(-1.55, 1.03))[0]);
    pose.feet.y = 0.;
    let landed = gpu.overhead(pose, center, sun, Shadows::Ray);
    assert_eq!(landed, ray);
    let column = vec2(-1.6, -2.);
    pose.feet = vec3(-2., 0., -3.);
    let shadow = gpu.overhead(pose, column, sun, Shadows::Ray);
    println!(
        "column {:?} lit {:?}",
        pixel(&shadow, vec2(-1.5, 1.)),
        pixel(&shadow, vec2(1., 1.5))
    );
    assert!(pixel(&shadow, vec2(-1.5, 1.))[0] < 80);
    assert!(pixel(&shadow, vec2(1., 1.5))[0] > 90);
    let edge = gpu.overhead(pose, column + vec2(-4.85, 1.), sun, Shadows::Ray);
    let probe = vec2(3.35, 0.);
    assert!(pixel(&edge, probe)[0] < 80);
}

// Контрольная пластина вне камеры. В тесте передаётся только её геометрия,
// а приёмником служит реальный бетон двора.
fn plate_width(gpu: &mut Probe, height: f32, radius: u8, distance: f32) -> f32 {
    measure_plate(gpu, height, radius, distance, Shadows::Ray)
}

fn adaptive_plate_width(gpu: &mut Probe, height: f32, radius: u8, distance: f32) -> f32 {
    measure_plate(gpu, height, radius, distance, Shadows::Adaptive)
}

fn measure_plate(gpu: &mut Probe, height: f32, radius: u8, distance: f32, mode: Shadows) -> f32 {
    use crate::{
        level::Solid,
        trace::{Node, Tree},
    };
    let center = vec3(6., 0., -23.);
    let plate = Solid {
        min: center + vec3(-2., height, -2.),
        max: center + vec3(0., height + 0.001, 2.),
        rise: 0.,
        color: Vec3::ONE,
    };
    let mut tree = Tree::default();
    tree.leaves
        .push(Node::cuboid(plate, glam::Quat::IDENTITY, Vec3::ZERO));
    tree.seal();
    tree.update(center);
    gpu.fixture = Some(tree);
    let mut pose = Player::new(&gpu.level, 1.).pose;
    pose.feet = vec3(0., 0., -25.);
    let sun = Sun {
        vertical: true,
        radius,
        ..Default::default()
    };
    let half = height * 0.55f32.to_radians().tan() * 3.;
    let eye = center + Vec3::Y * distance;
    let matrix = Mat4::orthographic_lh(-half, half, -half, half, 0.1, 24.)
        * Mat4::look_to_lh(eye, -Vec3::Y, Vec3::Z);
    let pixels = gpu.render(pose, eye, matrix, sun, mode);
    let row = &pixels[(SIDE * SIDE * 2) as usize..][..SIDE as usize * 4];
    let a = row[0] as f32;
    let b = row[row.len() - 4] as f32;
    assert!(b - a > 60., "plate endpoints {a} {b}");
    let threshold = |v: f32| {
        row.chunks_exact(4)
            .position(|rgba| rgba[0] as f32 >= a + v * (b - a))
            .unwrap()
    };
    let width = (threshold(0.9) - threshold(0.1)) as f32 * 2. * half / SIDE as f32;
    println!(
        "{mode:?} height {height} radius {} camera {distance} width {width:.7} mask step {:.7}",
        sun.angle(),
        2. * half / (SIDE / mode.parameters().1) as f32
    );
    width
}

#[test]
#[ignore = "Реальный GPU, контрольная пластина"]
fn gpu_plate_penumbra() {
    let mut gpu = Probe::new();
    let mut disk = Vec::new();
    for i in 0..65536 {
        let r = ((i as f64 + 0.5) / 65536.).sqrt();
        let angle = i as f64 * 2.399963229728653;
        disk.push((r * angle.cos()) as f32);
    }
    disk.sort_unstable_by(f32::total_cmp);
    let factor = disk[58982] - disk[6553];
    println!("reference factor {factor:.6}");
    let mut previous = [0.; 2];
    for h in [0.1, 1., 4.] {
        let step = h * 0.55f32.to_radians().tan() * 6. / 256.;
        let mut widths = [0.; 2];
        for radius in 0..2 {
            let sun = Sun {
                radius,
                ..Default::default()
            };
            let expected = factor * h * sun.angle().to_radians().tan();
            let a = plate_width(&mut gpu, h, radius, 8.);
            let b = plate_width(&mut gpu, h, radius, 16.);
            println!(
                "reference {expected:.7} error {:.3}%",
                100. * (a / expected - 1.)
            );
            assert!((a - expected).abs() <= 0.20 * expected + step * 2.);
            assert!((a - b).abs() <= step * 2.);
            assert!(a > previous[radius as usize]);
            widths[radius as usize] = a;
        }
        assert!(widths[1] > widths[0]);
        assert!(plate_width(&mut gpu, h, 2, 8.) <= step * 2.);
        previous = widths;
    }
    let mut previous = 0.;
    for height in [0.1, 1., 4.] {
        let a = adaptive_plate_width(&mut gpu, height, 0, 8.);
        let b = adaptive_plate_width(&mut gpu, height, 1, 8.);
        assert!(a > previous && b > a);
        previous = a;
    }
}

#[test]
#[ignore = "Вывод контрольных кадров Vulkan в локальный каталог"]
fn gpu_visual_export() {
    visual_export(false);
}

#[test]
#[ignore = "Парный вывод классики 009 и PBR"]
fn gpu_pbr_export() {
    visual_export(true);
}

fn visual_export(materials: bool) {
    let output = std::env::var_os("ZR_CAPTURE_DIR").expect("ZR_CAPTURE_DIR");
    let path = std::path::Path::new(&output);
    let mut gpu = Probe::with_size(1600, 720);
    if materials && std::env::var_os("ZR_ARCHIVE").is_none() {
        gpu.with_workshop();
    }
    let aspect = 20. / 9.;
    let mut player = Player::new(&gpu.level, aspect);
    let mut shots = vec![
        ("column", vec3(0.50, 0., -1.65), 0.29, -0.32),
        (
            "barrier",
            vec3(-9.76, 0., 14.2),
            std::f32::consts::PI,
            -0.29,
        ),
        ("blue", vec3(-9.68, 0., -13.8), std::f32::consts::PI, -0.30),
        ("stairs", vec3(10., 0.48, 12.6), 0.1, -0.36),
        ("jump", vec3(10., 0.8, 18.5), 0.2, -0.34),
    ];
    if materials {
        gpu.setup_profile();
        if let Some(pool) = gpu.graphics.timing.take() {
            unsafe { gpu.device.destroy_query_pool(pool, None) };
        }
        shots.truncate(3);
        if std::env::var_os("ZR_ARCHIVE").is_none() {
            gpu.inspect = true;
            gpu.graphics.pbr = true;
            for (name, steel) in [("inspect", false), ("steel-close", true)] {
                let p = crate::scene::workshop::inspect(&gpu.level, aspect, steel);
                let data = gpu.render(
                    p,
                    p.camera,
                    p.projection(aspect),
                    Sun::default(),
                    Shadows::Adaptive,
                );
                std::fs::write(path.join(format!("{name}.raw")), data).unwrap();
            }
            gpu.inspect = false;
        }
        if std::env::var_os("ZR_ARCHIVE").is_none() {
            for (name, tick) in [
                ("yard", 0),
                ("painted", 160),
                ("steel", 270),
                ("wet", 430),
                ("shade", 740),
            ] {
                let view = crate::scene::workshop::route(&gpu.level, aspect)[tick];
                shots.push((name, view.feet, view.yaw, view.pitch));
            }
            shots.push(("rack", vec3(7.1, 0., -27.5), std::f32::consts::PI, -0.26));
        }
        shots.push(("start", vec3(0.65, 0., -25.85), 0.18, -0.36));
        shots.push(("ramp", vec3(10., 0.4, 15.5), 0.35, -0.36));
    }
    for (name, feet, yaw, pitch) in shots {
        player.pose.feet = feet;
        player.pose.yaw = yaw;
        player.pose.pitch = pitch;
        player.camera(&gpu.level);
        let pose = player.pose;
        println!("{name} feet {feet:?} yaw {yaw} pitch {pitch}");
        let pair: &[(&str, Shadows)] = if materials {
            &[
                ("009", Shadows::Adaptive),
                ("rc1", Shadows::Adaptive),
                ("rc2", Shadows::Adaptive),
                ("analytic", Shadows::Adaptive),
                ("noibl", Shadows::Adaptive),
                ("pbr", Shadows::Adaptive),
            ]
        } else {
            &[("008", Shadows::Ray), ("009", Shadows::Adaptive)]
        };
        for &(tag, mode) in pair {
            gpu.graphics.pbr = tag == "pbr";
            if tag == "rc1" {
                gpu.variant(1);
            } else if tag == "rc2" {
                gpu.variant(19);
            } else if tag == "analytic" {
                gpu.variant(20);
            } else if tag == "noibl" {
                gpu.variant(21);
            } else {
                gpu.graphics.diagnostic = None;
            }
            gpu.graphics.normals = true;
            let buffer = gpu.render(
                pose,
                pose.camera,
                pose.projection(aspect),
                Sun::default(),
                mode,
            );
            std::fs::write(path.join(format!("{name}-{tag}.raw")), buffer).unwrap();
            assert_eq!(gpu.graphics.pbr_active(), gpu.graphics.pbr);
            println!("{}", gpu.graphics.material_status());
            println!("{}", gpu.graphics.status());
        }
    }
    let frames = std::env::var("ZR_CAPTURE_FRAMES")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    if frames > 0 {
        use std::io::Write;
        let mut file = std::fs::File::create(path.join("turn.raw")).unwrap();
        if materials {
            let poses = crate::scene::workshop::route(&gpu.level, aspect);
            for i in 0..frames {
                let pose = poses[480 + i * 419 / (frames - 1).max(1)];
                let data = gpu.render(
                    pose,
                    pose.camera,
                    pose.projection(aspect),
                    Sun::default(),
                    Shadows::Adaptive,
                );
                file.write_all(&data).unwrap();
            }
            return;
        }
        let mut actor = Player::new(&gpu.level, aspect);
        actor.pose.feet = vec3(0.39, 0., -2.);
        actor.pose.yaw = 0.1;
        actor.pose.pitch = -0.30;
        actor.camera(&gpu.level);
        for i in 0..frames {
            let look = if i < frames / 3 || i >= 5 * frames / 6 {
                vec2(0., 0.)
            } else {
                vec2(0.003, 0.)
            };
            let stick = if i < frames / 3 {
                vec2(0., 0.27)
            } else {
                Vec2::ZERO
            };
            for _ in 0..2 {
                actor.step(
                    &gpu.level,
                    crate::sim::Command {
                        look,
                        stick,
                        ..Default::default()
                    },
                );
            }
            let pose = actor.pose;
            let data = gpu.render(
                pose,
                pose.camera,
                pose.projection(aspect),
                Sun::default(),
                Shadows::Adaptive,
            );
            file.write_all(&data).unwrap();
        }
    }
}

#[test]
#[ignore = "Пересечения треугольников, наклонных граней и повёрнутых коробок на GPU"]
fn gpu_geometry_intersections() {
    use crate::{
        level::Solid,
        trace::{Node, Tree},
    };
    let mut gpu = Probe::new();
    let pose = Player::new(&gpu.level, 1.).pose;
    let center = vec3(6., 0., -23.);
    let sun = Sun {
        vertical: true,
        radius: 2,
        ..Default::default()
    };
    for mode in [Shadows::Ray, Shadows::Detail, Shadows::Adaptive] {
        let capture = |gpu: &mut Probe, leaf: Node| {
            let mut tree = Tree::default();
            tree.leaves.push(leaf);
            tree.seal();
            tree.update(center);
            gpu.fixture = Some(tree);
            gpu.overhead(pose, vec2(center.x, center.z), sun, mode)
        };
        let triangle = Node::triangle(
            center + vec3(-1., 1., -1.),
            center + vec3(1., 1., -1.),
            center + vec3(-1., 2., 1.),
        );
        let frame = capture(&mut gpu, triangle);
        assert!(pixel(&frame, vec2(-0.3, -0.3))[0] < 70);
        assert!(pixel(&frame, vec2(0.5, 0.5))[0] > 90);
        let box_shape = Solid {
            min: vec3(-0.8, 1., -0.1),
            max: vec3(0.8, 1.3, 0.1),
            rise: 0.,
            color: Vec3::ONE,
        };
        let frame = capture(
            &mut gpu,
            Node::cuboid(
                box_shape,
                glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_4),
                center,
            ),
        );
        assert!(pixel(&frame, vec2(0.3, -0.3))[0] < 70);
        assert!(pixel(&frame, vec2(0.3, 0.3))[0] > 90);
        let tilted = Solid {
            min: vec3(-0.15, 0., -0.8),
            max: vec3(0.15, 0.3, 0.8),
            rise: 0.,
            color: Vec3::ONE,
        };
        let frame = capture(
            &mut gpu,
            Node::oriented_cuboid(
                tilted,
                glam::Quat::from_rotation_x(0.25),
                center + Vec3::Y * 1.1,
            ),
        );
        assert!(pixel(&frame, vec2(0., 0.4))[0] < 70);
        assert!(pixel(&frame, vec2(0.5, 0.4))[0] > 90);
        let ground = Solid {
            min: vec3(-1., -0.3, -1.),
            max: vec3(1., 0., 1.),
            rise: 0.,
            color: Vec3::ONE,
        };
        let frame = capture(&mut gpu, Node::cuboid(ground, glam::Quat::IDENTITY, center));
        assert!(pixel(&frame, vec2(0.3, 0.3))[0] > 90);
        println!("{mode:?} inclined triangle, oriented box, self-intersection passed");
    }
}

#[test]
#[ignore = "Последовательное сравнение вариантов RT на тех же позах"]
fn gpu_tier_costs() {
    use std::time::{Duration, Instant};
    let mut gpu = Probe::new();
    let mut bench = crate::benchmark::Benchmark::new(&gpu.level, 1.);
    let start = Instant::now();
    bench.record(start, Default::default(), "Map 007");
    let mut samples = Vec::new();
    for mode in [
        Shadows::Ray,
        Shadows::Detail,
        Shadows::Four,
        Shadows::Adaptive,
        Shadows::Low,
        Shadows::Two,
        Shadows::Fast,
    ] {
        let mut times = Vec::new();
        for n in 0..=180u64 {
            let pose = bench.pose(start + Duration::from_millis(n * 80));
            let begin = Instant::now();
            gpu.submit(
                pose,
                pose.camera,
                pose.projection(1.),
                Sun::default(),
                mode,
                false,
            );
            if n > 0 {
                times.push(begin.elapsed().as_secs_f64() * 1000.);
            }
        }
        times.sort_by(f64::total_cmp);
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        println!(
            "{mode:?} {} mean {mean:.3} ms p95 {:.3} ms",
            gpu.graphics.status(),
            times[170]
        );
        samples.push(mean);
    }
    assert!(samples.iter().all(|n| n.is_finite() && *n > 0.));
}

#[test]
#[ignore = "Ремонтный двор, смена направления солнца и контроль отражений на Vulkan"]
fn gpu_workshop() {
    let mut gpu = Probe::with_size(2400, 1080);
    gpu.with_workshop();
    gpu.setup_profile();
    let poses = crate::scene::workshop::route(&gpu.level, 20. / 9.);
    let render = |gpu: &mut Probe, index: usize, sun: Sun| {
        let p = poses[index];
        gpu.render(p, p.camera, p.projection(20. / 9.), sun, Shadows::Adaptive)
    };
    let mut cpu = Vec::new();
    let mut gpu_times = Vec::new();
    for tick in [0, 120, 240, 360, 480, 544, 600, 700, 780, 870, 899] {
        let sun = Sun::default();
        gpu.variant(18);
        let normal = render(&mut gpu, tick, sun);
        gpu.variant(20);
        let analytic = render(&mut gpu, tick, sun);
        gpu.variant(21);
        let off = render(&mut gpu, tick, sun);
        let pixels = |a: &[u8], b: &[u8]| {
            a.chunks_exact(4)
                .zip(b.chunks_exact(4))
                .filter(|(p, q)| p != q)
                .count()
        };
        let delta = pixels(&normal, &analytic);
        assert!(delta > 0);
        println!(
            "workshop {tick} cube vs analytic {delta} / vs off {}",
            pixels(&normal, &off)
        );
        let other = Sun {
            quarter: 1,
            ..Default::default()
        };
        gpu.variant(18);
        let rotated = render(&mut gpu, tick, other);
        gpu.variant(20);
        let fallback = render(&mut gpu, tick, other);
        assert_eq!(pixels(&rotated, &fallback), 0);
        assert!(pixels(&normal, &rotated) > 0);
    }
    gpu.variant(18);
    for i in 0..248 {
        let p = poses[i * 899 / 247];
        let begin = std::time::Instant::now();
        gpu.submit(
            p,
            p.camera,
            p.projection(20. / 9.),
            Sun::default(),
            Shadows::Adaptive,
            false,
        );
        if i >= 8 {
            cpu.push(begin.elapsed().as_secs_f64() * 1000.);
            gpu_times.push(gpu.elapsed_gpu().unwrap().iter().sum::<f64>());
        }
    }
    for (name, data) in [("FENCE", &mut cpu), ("GPU", &mut gpu_times)] {
        data.sort_by(f64::total_cmp);
        println!(
            "workshop {name} n {} mean {:.3} p95 {:.3} p99 {:.3} max {:.3}",
            data.len(),
            data.iter().sum::<f64>() / data.len() as f64,
            data[227],
            data[237],
            data[239]
        );
    }
}

#[test]
#[ignore = "RC4. Стоимость двора в том же ракурсе при 2400×1080"]
fn gpu_workshop_cost() {
    let mut gpu = Probe::with_size(2400, 1080);
    gpu.with_workshop();
    gpu.setup_profile();
    gpu.variant(18);
    let poses = crate::scene::workshop::route(&gpu.level, 20. / 9.);
    for round in 0..2 {
        for full in [round == 0, round != 0] {
            let level = if full {
                Level::with_workshop()
            } else {
                Level::new()
            };
            gpu.scene = Scene::yard(&level);
            gpu.graphics.uploaded = None;
            let mut total = Vec::new();
            let mut main = Vec::new();
            let mut shadows = Vec::new();
            for i in 0..248 {
                let pose = poses[i * 899 / 247];
                gpu.submit(
                    pose,
                    pose.camera,
                    pose.projection(20. / 9.),
                    Sun::default(),
                    Shadows::Adaptive,
                    false,
                );
                if i >= 8 {
                    let t = gpu.elapsed_gpu().unwrap();
                    shadows.push(t[0] + t[1]);
                    main.push(t[2]);
                    total.push(t.iter().sum::<f64>());
                }
            }
            for (name, values) in [
                ("GPU", &mut total),
                ("main", &mut main),
                ("shadows", &mut shadows),
            ] {
                values.sort_by(f64::total_cmp);
                println!(
                    "round {round} full {full} {name} mean {:.3} p95 {:.3} p99 {:.3} max {:.3} ms",
                    values.iter().sum::<f64>() / values.len() as f64,
                    values[227],
                    values[237],
                    values[239]
                );
            }
        }
    }
}
