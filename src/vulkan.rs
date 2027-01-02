use crate::metrics::Counts;
use crate::state::Event;
use crate::sun::{Shadows, Sun};
use crate::{
    pipeline::Graphics,
    scene::{Mode, Vertex},
};
use android_activity::ndk::native_window::NativeWindow;
use ash::{Device, Entry, Instance, google::display_timing, khr, vk};
use glam::Mat4;
use std::ffi::CStr;
use std::time::Duration;

type Result<T> = std::result::Result<T, vk::Result>;

// Android передаёт касания в координатах окна. Предпочитаем изображение
// в этих же координатах. Если поверхность требует предварительный поворот,
// поворачиваем и сцену, и HUD перед выводом в swapchain.
pub(crate) mod presenter;
use presenter::{Display, Presenter};

#[derive(Clone, Copy, Default)]
pub struct CaptureInfo {
    pub stamp: u64,
    pub gpu: Option<Duration>,
    pub first_pass: Option<Duration>,
    pub elapsed: Option<Duration>,
    pub bytes: Option<u64>,
    pub pt: Option<(vk::Extent2D, u32)>,
}

#[derive(Clone, Copy)]
struct CaptureQuery {
    slot: usize,
    stamp: u64,
    finished: bool,
    publication: Option<(vk::Extent2D, u32)>,
    bytes: u64,
}

fn orientation(
    caps: &vk::SurfaceCapabilitiesKHR,
) -> Result<(vk::SurfaceTransformFlagsKHR, [f32; 2])> {
    use vk::SurfaceTransformFlagsKHR as T;
    let transform = if caps.supported_transforms.contains(T::IDENTITY) {
        T::IDENTITY
    } else {
        caps.current_transform
    };
    let rotation = match transform {
        T::IDENTITY => [1., 0.],
        T::ROTATE_90 => [0., 1.],
        T::ROTATE_180 => [-1., 0.],
        T::ROTATE_270 => [0., -1.],
        _ => return Err(vk::Result::ERROR_FEATURE_NOT_PRESENT),
    };
    Ok((transform, rotation))
}

fn supports(extensions: &[vk::ExtensionProperties], name: &CStr) -> bool {
    extensions
        .iter()
        .any(|e| e.extension_name_as_c_str().ok() == Some(name))
}

fn version(v: u32) -> String {
    format!(
        "{}.{}.{}",
        vk::api_version_major(v),
        vk::api_version_minor(v),
        vk::api_version_patch(v)
    )
}

// Владеем ссылкой на окно до уничтожения поверхности, а загрузчиком — до
// уничтожения instance. Все вызовы Vulkan выполняются на одном потоке.
struct Surface {
    instance: Instance,
    loader: khr::surface::Instance,
    handle: vk::SurfaceKHR,
    _window: NativeWindow,
    _entry: Entry,
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            self.loader.destroy_surface(self.handle, None);
            self.instance.destroy_instance(None);
        }
    }
}

impl Surface {
    fn new(window: NativeWindow, info: &mut String) -> Result<Self> {
        // ash выбирает libvulkan.so для Android. Указатели живут вместе с Entry.
        unsafe {
            let entry = Entry::load().map_err(|_| vk::Result::ERROR_INITIALIZATION_FAILED)?;
            let api = entry
                .try_enumerate_instance_version()?
                .unwrap_or(vk::API_VERSION_1_0);
            *info = format!("Loader {}", version(api));
            if api < vk::API_VERSION_1_1 {
                return Err(vk::Result::ERROR_INCOMPATIBLE_DRIVER);
            }
            let extensions = entry.enumerate_instance_extension_properties(None)?;
            let names = [khr::surface::NAME, khr::android_surface::NAME];
            if !names.iter().all(|n| supports(&extensions, n)) {
                return Err(vk::Result::ERROR_EXTENSION_NOT_PRESENT);
            }
            let names = names.map(CStr::as_ptr);
            let app = vk::ApplicationInfo::default()
                .application_name(c"ZombieRust")
                .api_version(vk::API_VERSION_1_1);
            let instance = entry.create_instance(
                &vk::InstanceCreateInfo::default()
                    .application_info(&app)
                    .enabled_extension_names(&names),
                None,
            )?;
            let loader = khr::surface::Instance::new(&entry, &instance);
            let mut surface = Self {
                instance,
                loader,
                handle: vk::SurfaceKHR::null(),
                _window: window,
                _entry: entry,
            };
            let android = khr::android_surface::Instance::new(&surface._entry, &surface.instance);
            let create = vk::AndroidSurfaceCreateInfoKHR::default()
                .window(surface._window.ptr().as_ptr().cast());
            surface.handle = android.create_android_surface(&create, None)?;
            Ok(surface)
        }
    }

    fn select(&self, info: &mut String) -> Result<(vk::PhysicalDevice, u32, bool)> {
        // Физические устройства и очереди принадлежат живому instance.
        unsafe {
            for gpu in self.instance.enumerate_physical_devices()? {
                let properties = self.instance.get_physical_device_properties(gpu);
                let extensions = self.instance.enumerate_device_extension_properties(gpu)?;
                if properties.api_version < vk::API_VERSION_1_1
                    || !supports(&extensions, khr::swapchain::NAME)
                {
                    continue;
                }
                let families = self
                    .instance
                    .get_physical_device_queue_family_properties(gpu);
                for (index, family) in families.iter().enumerate() {
                    let index = index as u32;
                    if family.queue_count > 0
                        && family.queue_flags.contains(vk::QueueFlags::GRAPHICS)
                        && self.loader.get_physical_device_surface_support(
                            gpu,
                            index,
                            self.handle,
                        )?
                    {
                        let name = properties
                            .device_name_as_c_str()
                            .map(|n| n.to_string_lossy())
                            .unwrap_or_default();
                        info.push_str(&format!(
                            "\n{name}\nGPU API {}\nDriver {} (0x{:08x})\nQueue {index}",
                            version(properties.api_version),
                            properties.driver_version,
                            properties.driver_version
                        ));
                        info.push_str(&format!(
                            "\nVK timing {} perf query {} calibrated {}",
                            supports(&extensions, ash::google::display_timing::NAME) as u8,
                            supports(&extensions, khr::performance_query::NAME) as u8,
                            supports(&extensions, ash::ext::calibrated_timestamps::NAME) as u8
                        ));
                        return Ok((gpu, index, supports(&extensions, display_timing::NAME)));
                    }
                }
            }
        }
        Err(vk::Result::ERROR_FEATURE_NOT_PRESENT)
    }
}

#[derive(Default)]
struct Image {
    ready: vk::Semaphore,
    view: vk::ImageView,
    framebuffer: vk::Framebuffer,
}

#[derive(Default)]
struct History {
    sent: u32,
    since: u32,
    previous: Option<(u32, u64)>,
}

impl History {
    fn reset(&mut self) {
        self.since = self.sent;
        self.previous = None;
    }

    fn rate(
        &mut self,
        records: &mut [vk::PastPresentationTimingGOOGLE],
        period: Duration,
    ) -> Option<(f64, f64)> {
        records.sort_unstable_by_key(|r| r.present_id);
        let mut start = self.previous;
        for record in records {
            let id = record.present_id;
            let time = record.actual_present_time;
            if id <= self.since || self.previous.is_some_and(|(last, _)| id <= last) {
                continue;
            }
            if id > self.sent || time == 0 || time == u64::MAX {
                self.previous = None;
                return None;
            }
            if !self
                .previous
                .is_some_and(|(last, stamp)| id == last + 1 && time > stamp)
            {
                start = Some((id, time));
            }
            self.previous = Some((id, time));
        }
        let (first, begin) = start?;
        let (last, end) = self.previous?;
        let count = last - first;
        let elapsed = Duration::from_nanos(end - begin);
        if count == 0 || elapsed < period / 2 {
            return None;
        }
        let ms = elapsed.as_secs_f64() * 1000. / count as f64;
        Some((1000. / ms, ms))
    }
}

pub struct Renderer {
    surface: Surface,
    gpu: vk::PhysicalDevice,
    transform: vk::SurfaceTransformFlagsKHR,
    device: Device,
    swap: khr::swapchain::Device,
    timing: Option<display_timing::Device>,
    refresh_hz: Option<u32>,
    period: Option<u64>,
    pub trace: crate::timing::Trace,
    pub actual: u64,
    bits: u32,
    tick_ns: f64,
    measured: bool,
    gpu_time: Option<Duration>,
    acquire_time: Duration,
    present_time: Duration,
    acquire_code: Option<i32>,
    present_code: Option<i32>,
    last_caps: Option<(u32, u32, u32)>,
    tracking: bool,
    history: History,
    chain: vk::SwapchainKHR,
    queue: vk::Queue,
    extent: vk::Extent2D,
    rotation: [f32; 2],
    images: Vec<Image>,
    pass: vk::RenderPass,
    graphics: Graphics,
    presenter: Option<Presenter>,
    display: Option<Display>,
    hud_count: usize,
    color_format: vk::Format,
    depth_format: vk::Format,
    capture_info: [CaptureInfo; 3],
    capture_query: Option<CaptureQuery>,
    capture_start: Option<(usize, u64, std::time::Instant)>,
    capture_error: Option<vk::Result>,
    measuring_next: bool,
    compute: bool,
    shadows: Shadows,
    sun: Sun,
    pool: vk::CommandPool,
    command: vk::CommandBuffer,
    acquired: vk::Semaphore,
    fence: vk::Fence,
}

pub enum Frame {
    Presented { suboptimal: bool, changed: bool },
    Retry,
    Rebuild(Event),
}

impl Renderer {
    pub fn new(window: NativeWindow, info: &mut String) -> Result<Self> {
        let surface = Surface::new(window, info)?;
        let (gpu, family, mut timing) = surface.select(info)?;
        let priorities = [1.0];
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&priorities)];
        let extensions = [khr::swapchain::NAME.as_ptr(), display_timing::NAME.as_ptr()];
        let create = vk::DeviceCreateInfo::default().queue_create_infos(&queues);
        // Выбранная очередь поддерживает графику и показ на этой поверхности.
        unsafe {
            let device = match surface.instance.create_device(
                gpu,
                &create.enabled_extension_names(&extensions[..1 + timing as usize]),
                None,
            ) {
                Err(
                    vk::Result::ERROR_EXTENSION_NOT_PRESENT
                    | vk::Result::ERROR_INITIALIZATION_FAILED,
                ) if timing => {
                    timing = false;
                    surface.instance.create_device(
                        gpu,
                        &create.enabled_extension_names(&extensions[..1]),
                        None,
                    )?
                }
                result => result?,
            };
            let timing = timing.then(|| display_timing::Device::new(&surface.instance, &device));
            info.push_str(&format!(
                "\nDisplay timing enabled {}",
                timing.is_some() as u8
            ));
            let swap = khr::swapchain::Device::new(&surface.instance, &device);
            let queue = device.get_device_queue(family, 0);
            let surface_bits = surface
                .instance
                .get_physical_device_queue_family_properties(gpu)[family as usize]
                .timestamp_valid_bits;
            let tick_ns = surface
                .instance
                .get_physical_device_properties(gpu)
                .limits
                .timestamp_period as f64;
            let compute = surface
                .instance
                .get_physical_device_queue_family_properties(gpu)[family as usize]
                .queue_flags
                .contains(vk::QueueFlags::COMPUTE);
            let mut renderer = Self {
                surface,
                gpu,
                transform: vk::SurfaceTransformFlagsKHR::IDENTITY,
                device,
                swap,
                timing,
                refresh_hz: None,
                period: None,
                trace: Default::default(),
                actual: 0,
                bits: surface_bits,
                tick_ns,
                measured: false,
                gpu_time: None,
                acquire_time: Duration::ZERO,
                present_time: Duration::ZERO,
                acquire_code: None,
                present_code: None,
                last_caps: None,
                tracking: false,
                history: History::default(),
                queue,
                chain: vk::SwapchainKHR::null(),
                extent: vk::Extent2D::default(),
                rotation: [1., 0.],
                images: Vec::new(),
                pass: vk::RenderPass::null(),
                graphics: Graphics::default(),
                presenter: None,
                display: None,
                hud_count: 0,
                color_format: vk::Format::UNDEFINED,
                depth_format: vk::Format::UNDEFINED,
                capture_info: [CaptureInfo::default(); 3],
                capture_query: None,
                capture_start: None,
                capture_error: None,
                measuring_next: false,
                compute,
                shadows: Shadows::default(),
                sun: Sun::default(),
                pool: vk::CommandPool::null(),
                command: vk::CommandBuffer::null(),
                acquired: vk::Semaphore::null(),
                fence: vk::Fence::null(),
            };
            renderer.setup(gpu, family, info)?;
            Ok(renderer)
        }
    }

    fn setup(&mut self, gpu: vk::PhysicalDevice, family: u32, info: &mut String) -> Result<()> {
        // Каждый созданный ресурс сразу записывается в self для очистки при ошибке.
        unsafe {
            let surface = &self.surface;
            let caps = surface
                .loader
                .get_physical_device_surface_capabilities(gpu, surface.handle)?;
            let formats = surface
                .loader
                .get_physical_device_surface_formats(gpu, surface.handle)?;
            let modes = surface
                .loader
                .get_physical_device_surface_present_modes(gpu, surface.handle)?;
            if !modes.contains(&vk::PresentModeKHR::FIFO) || caps.max_image_array_layers < 1 {
                return Err(vk::Result::ERROR_FEATURE_NOT_PRESENT);
            }
            let mut format = formats
                .iter()
                .find(|f| f.format == vk::Format::R8G8B8A8_UNORM)
                .or_else(|| {
                    formats
                        .iter()
                        .find(|f| f.format == vk::Format::B8G8R8A8_UNORM)
                })
                .or_else(|| formats.first())
                .copied()
                .ok_or(vk::Result::ERROR_FORMAT_NOT_SUPPORTED)?;
            if format.format == vk::Format::UNDEFINED {
                format.format = vk::Format::R8G8B8A8_UNORM;
            }
            let mut extent = caps.current_extent;
            if extent.width == u32::MAX {
                let width = surface._window.width();
                let height = surface._window.height();
                if width <= 0 || height <= 0 {
                    return Err(vk::Result::NOT_READY);
                }
                extent.width =
                    (width as u32).clamp(caps.min_image_extent.width, caps.max_image_extent.width);
                extent.height = (height as u32)
                    .clamp(caps.min_image_extent.height, caps.max_image_extent.height);
            }
            if extent.width == 0 || extent.height == 0 {
                return Err(vk::Result::NOT_READY);
            }
            self.extent = extent;
            self.transform = caps.current_transform;
            let alpha = [
                vk::CompositeAlphaFlagsKHR::OPAQUE,
                vk::CompositeAlphaFlagsKHR::INHERIT,
                vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED,
                vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED,
            ]
            .into_iter()
            .find(|a| caps.supported_composite_alpha.contains(*a))
            .ok_or(vk::Result::ERROR_FEATURE_NOT_PRESENT)?;
            let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT;
            if !caps.supported_usage_flags.contains(usage)
                || !surface
                    .instance
                    .get_physical_device_format_properties(gpu, format.format)
                    .optimal_tiling_features
                    .contains(vk::FormatFeatureFlags::COLOR_ATTACHMENT)
            {
                return Err(vk::Result::ERROR_FORMAT_NOT_SUPPORTED);
            }
            let count = if caps.max_image_count == 0 {
                caps.min_image_count + 1
            } else {
                (caps.min_image_count + 1).min(caps.max_image_count)
            };
            let (transform, rotation) = orientation(&caps)?;
            self.rotation = rotation;
            let create = vk::SwapchainCreateInfoKHR::default()
                .surface(surface.handle)
                .min_image_count(count)
                .image_format(format.format)
                .image_color_space(format.color_space)
                .image_extent(extent)
                .image_array_layers(1)
                .image_usage(usage)
                .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                .pre_transform(transform)
                .composite_alpha(alpha)
                .present_mode(vk::PresentModeKHR::FIFO)
                .clipped(true);
            self.chain = self.swap.create_swapchain(&create, None)?;
            let handles = self.swap.get_swapchain_images(self.chain)?;
            let depth = [vk::Format::D32_SFLOAT, vk::Format::D16_UNORM]
                .into_iter()
                .find(|f| {
                    surface
                        .instance
                        .get_physical_device_format_properties(gpu, *f)
                        .optimal_tiling_features
                        .contains(vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT)
                })
                .ok_or(vk::Result::ERROR_FORMAT_NOT_SUPPORTED)?;
            let memory = surface.instance.get_physical_device_memory_properties(gpu);
            self.create_pass(format.format, depth)?;
            self.graphics
                .setup(&self.device, &memory, extent, depth, self.pass)?;
            self.graphics.init_materials(
                &self.device,
                &memory,
                self.queue,
                family,
                self.pass,
                extent,
                format.format,
            )?;
            for handle in handles {
                self.images.push(Image::default());
                let image = self.images.last_mut().unwrap();
                image.ready = self
                    .device
                    .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?;
                let view = vk::ImageViewCreateInfo::default()
                    .image(handle)
                    .format(format.format)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .subresource_range(color_range());
                image.view = self.device.create_image_view(&view, None)?;
                let attachments = [image.view, self.graphics.depth_view];
                let fb = vk::FramebufferCreateInfo::default()
                    .render_pass(self.pass)
                    .attachments(&attachments)
                    .width(extent.width)
                    .height(extent.height)
                    .layers(1);
                image.framebuffer = self.device.create_framebuffer(&fb, None)?;
            }
            let pool = vk::CommandPoolCreateInfo::default()
                .queue_family_index(family)
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
            self.pool = self.device.create_command_pool(&pool, None)?;
            let allocate = vk::CommandBufferAllocateInfo::default()
                .command_pool(self.pool)
                .command_buffer_count(1);
            self.command = self.device.allocate_command_buffers(&allocate)?[0];
            self.acquired = self
                .device
                .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?;
            self.fence = self.device.create_fence(
                &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                None,
            )?;
            info.push_str(&format!(
                "\nFIFO / {}  Color {} Depth {}\nTransform {} / supported {} / pre {}\nCurrent {}x{} / image {}x{}\nWindow {}x{}",
                self.images.len(),
                format.format.as_raw(),
                depth.as_raw(),
                caps.current_transform.as_raw(),
                caps.supported_transforms.as_raw(),
                transform.as_raw(),
                caps.current_extent.width,
                caps.current_extent.height,
                extent.width,
                extent.height,
                self.surface._window.width(),
                self.surface._window.height()
            ));
            if let Some(timing) = &self.timing {
                if let Ok(refresh) = timing.get_refresh_cycle_duration(self.chain) {
                    if refresh.refresh_duration > 0 {
                        self.period = Some(refresh.refresh_duration);
                        self.refresh_hz =
                            Some((1e9 / refresh.refresh_duration as f64).round() as u32);
                        info.push_str(&format!(
                            "\nDisplay period {} ns / {:.2} Hz",
                            refresh.refresh_duration,
                            1e9 / refresh.refresh_duration as f64
                        ));
                    }
                }
            }
            info.push_str(&format!(
                "\nSurface images {}..{} / extent {}x{}..{}x{} / layers {} / alpha {} / usage {}",
                caps.min_image_count,
                caps.max_image_count,
                caps.min_image_extent.width,
                caps.min_image_extent.height,
                caps.max_image_extent.width,
                caps.max_image_extent.height,
                caps.max_image_array_layers,
                alpha.as_raw(),
                usage.as_raw()
            ));
        }
        Ok(())
    }

    fn create_pass(&mut self, color: vk::Format, depth: vk::Format) -> Result<()> {
        self.color_format = color;
        self.depth_format = depth;
        self.pass = main_pass(&self.device, color, depth, vk::ImageLayout::PRESENT_SRC_KHR)?;
        Ok(())
    }

    pub fn atmosphere(&mut self, control: Option<f32>) {
        self.graphics.atmosphere = control;
    }

    pub fn lighting(&mut self, shadows: Shadows, sun: Sun) {
        self.shadows = shadows;
        self.sun = sun;
    }

    pub fn reset_view_history(&mut self) {
        self.graphics.reset_view_history();
    }

    pub fn temporal(&mut self, enabled: bool) {
        self.graphics.temporal = enabled;
    }

    pub fn indirect(
        &mut self,
        strengths: [u8; 2],
        level: &crate::level::Level,
        pose: Option<crate::sim::Pose>,
        rig: Option<crate::movement::Rig>,
    ) {
        [self.graphics.bounce, self.graphics.contact] = strengths;
        self.graphics.set_soles(level, pose, rig);
    }

    pub fn ray_effects(&mut self, options: crate::pipeline::rt::Options) {
        self.graphics.rays = options;
    }

    pub fn path_tracing(&mut self, mut options: crate::pipeline::pt::Options) {
        if options.enabled && !self.compute {
            options.enabled = false;
        }
        self.graphics.path = options;
    }

    pub fn display_menu(&mut self, display: Option<Display>, hud_count: usize) {
        self.display = display;
        self.hud_count = hud_count;
    }

    pub fn has_snapshot(&self, slot: usize, stamp: u64) -> bool {
        self.presenter
            .as_ref()
            .and_then(|presenter| presenter.stamp(slot))
            == Some(stamp)
    }

    pub fn capture_info(&self, slot: usize) -> CaptureInfo {
        self.capture_info[slot]
    }

    pub fn capture_error(&self) -> Option<vk::Result> {
        self.capture_error
    }

    fn prepare_display(&mut self, display: Display) -> Result<()> {
        let types = unsafe {
            self.surface
                .instance
                .get_physical_device_memory_properties(self.gpu)
        };
        if self.presenter.is_none() {
            let features = unsafe {
                self.surface
                    .instance
                    .get_physical_device_format_properties(self.gpu, self.color_format)
            }
            .optimal_tiling_features;
            if !features.contains(
                vk::FormatFeatureFlags::SAMPLED_IMAGE | vk::FormatFeatureFlags::COLOR_ATTACHMENT,
            ) {
                return Err(vk::Result::ERROR_FORMAT_NOT_SUPPORTED);
            }
            let mut presenter = Presenter::default();
            if let Err(error) = presenter.setup(
                &self.device,
                self.color_format,
                self.depth_format,
                self.pass,
                self.extent,
                features.contains(vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR),
            ) {
                presenter.destroy(&self.device);
                return Err(error);
            }
            self.presenter = Some(presenter);
        }
        let presenter = self.presenter.as_mut().unwrap();
        if let Some((slot, stamp)) = display.capture {
            if !self
                .capture_start
                .is_some_and(|(current, token, _)| (current, token) == (slot, stamp))
            {
                self.capture_start = Some((slot, stamp, std::time::Instant::now()));
                self.capture_info[slot] = CaptureInfo {
                    stamp,
                    ..Default::default()
                };
            }
            presenter.target(
                &self.device,
                &types,
                self.graphics.depth_view,
                self.extent,
                slot,
            )?;
        }
        if display.first == presenter::PAUSE {
            presenter.release(&self.device, presenter::AFTER);
        }
        if display.blur != 0 && display.first == presenter::PAUSE {
            // При нехватке памяти доступен уже готовый резкий снимок.
            let _ = presenter.target(
                &self.device,
                &types,
                self.graphics.depth_view,
                self.extent,
                3,
            );
        }
        Ok(())
    }

    pub fn path_surface(&self) -> vk::Extent2D {
        self.extent
    }

    pub fn path_error(&self) -> Option<vk::Result> {
        if self.compute {
            self.graphics.path_error()
        } else {
            Some(vk::Result::ERROR_FEATURE_NOT_PRESENT)
        }
    }

    pub fn path_state(&self) -> Option<crate::pipeline::pt::Status> {
        self.graphics.path_state()
    }

    pub fn path_status(&self) -> String {
        if !self.compute {
            "PT недоступен: очередь Vulkan без Compute".into()
        } else {
            self.graphics.path_status()
        }
    }

    pub fn reflection(&mut self, value: u8) {
        self.graphics.reflection = value;
    }
    pub fn materials(&mut self, pbr: bool, normals: bool, effects: u32) {
        self.graphics.pbr = pbr;
        self.graphics.normals = normals;
        self.graphics.effects = effects;
    }

    pub fn material_frame(&self) -> String {
        format!(
            "{}x{} / {}",
            self.extent.width,
            self.extent.height,
            self.material_status()
        )
    }

    pub fn material_status(&self) -> String {
        format!(
            "{} / {}",
            self.graphics.material_status(),
            self.graphics.rt_status()
        )
    }

    pub fn pbr_active(&self) -> bool {
        self.graphics.pbr_active()
    }

    pub fn shadow_status(&self) -> &str {
        self.graphics.status()
    }

    pub fn refresh(&self) -> Option<u32> {
        self.refresh_hz
    }

    pub fn wsi(&self) -> String {
        format!(
            "Last acquire {:?} / present {:?} / last currentTransform, extent {:?}",
            self.acquire_code, self.present_code, self.last_caps
        )
    }
}

pub(crate) fn main_pass(
    device: &Device,
    color: vk::Format,
    depth: vk::Format,
    target: vk::ImageLayout,
) -> Result<vk::RenderPass> {
    let attachments = [
        vk::AttachmentDescription::default()
            .format(color)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(target),
        vk::AttachmentDescription::default()
            .format(depth)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
    ];
    let colors = [vk::AttachmentReference::default()
        .attachment(0)
        .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
    let depth_ref = vk::AttachmentReference::default()
        .attachment(1)
        .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
    let subpasses = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&colors)
        .depth_stencil_attachment(&depth_ref)];
    let stages = vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
        | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
        | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS;
    let deps = [vk::SubpassDependency::default()
        .src_subpass(vk::SUBPASS_EXTERNAL)
        .dst_subpass(0)
        .src_stage_mask(stages)
        .dst_stage_mask(stages)
        .dst_access_mask(
            vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
        )];
    let create = vk::RenderPassCreateInfo::default()
        .attachments(&attachments)
        .subpasses(&subpasses)
        .dependencies(&deps);
    // Описание и ссылки на attachments живы до возврата Vulkan.
    unsafe { device.create_render_pass(&create, None) }
}

impl Renderer {
    pub fn surface_changed(&self) -> bool {
        unsafe {
            self.surface
                .loader
                .get_physical_device_surface_capabilities(self.gpu, self.surface.handle)
        }
        .is_ok_and(|caps| surface_changed(self.transform, self.extent, &caps))
    }

    pub fn period(&self) -> Option<u64> {
        self.period
    }

    pub fn measure(&mut self, enabled: bool) {
        if enabled && self.graphics.timing.is_none() && self.bits > 0 && self.tick_ns > 0. {
            self.graphics.timing = unsafe {
                self.device.create_query_pool(
                    &vk::QueryPoolCreateInfo::default()
                        .query_type(vk::QueryType::TIMESTAMP)
                        .query_count(crate::pipeline::GPU_QUERIES),
                    None,
                )
            }
            .ok();
        }
        self.measuring_next = enabled && self.graphics.timing.is_some();
        if !enabled {
            self.gpu_time = None;
        }
    }

    pub fn sample(&mut self, check: &mut crate::verify::Check) {
        self.trace.id = self.history.sent;
        self.trace.period = self.period.unwrap_or(0);
        check.trace(self.trace);
        if let Some(timing) = self.timing.as_ref() {
            self.period = unsafe { timing.get_refresh_cycle_duration(self.chain) }
                .ok()
                .map(|r| r.refresh_duration)
                .filter(|&ns| ns > 0);
            let mut records = [vk::PastPresentationTimingGOOGLE::default(); 128];
            let mut count = records.len() as u32;
            let result = unsafe {
                (timing.fp().get_past_presentation_timing_google)(
                    timing.device(),
                    self.chain,
                    &mut count,
                    records.as_mut_ptr(),
                )
            };
            if result == vk::Result::SUCCESS && count as usize <= records.len() {
                self.update_phase(&records[..count as usize]);
                check.history(self.history.sent, &records[..count as usize]);
            } else {
                check.history_error();
            }
        }
        check.frame(
            self.history.sent,
            self.period,
            self.extent,
            self.gpu_time,
            self.acquire_time,
            self.present_time,
        );
    }

    fn update_phase(&mut self, records: &[vk::PastPresentationTimingGOOGLE]) {
        let now = crate::timing::clock();
        for record in records {
            if record.present_id <= self.history.sent && record.actual_present_time <= now {
                self.actual = self.actual.max(record.actual_present_time);
            }
        }
    }
    pub fn track_frames(&mut self, enabled: bool) {
        self.tracking = enabled && self.timing.is_some();
        if !self.tracking {
            self.actual = 0;
        }
        if !self.tracking {
            self.history.reset();
        }
    }

    pub fn display_rate(&mut self, period: Duration) -> Option<(f64, f64)> {
        let timing = self.timing.as_ref().filter(|_| self.tracking)?;
        self.period = unsafe { timing.get_refresh_cycle_duration(self.chain) }
            .ok()
            .map(|r| r.refresh_duration)
            .filter(|&ns| ns > 0);
        // Запрашиваем только уже доступную историю, без ожидания показа.
        // Ограниченный буфер исключает выделения в цикле и повторный запрос.
        let mut records = [vk::PastPresentationTimingGOOGLE::default(); 128];
        let mut count = records.len() as u32;
        let result = unsafe {
            (timing.fp().get_past_presentation_timing_google)(
                timing.device(),
                self.chain,
                &mut count,
                records.as_mut_ptr(),
            )
        };
        if result != vk::Result::SUCCESS || count as usize > records.len() {
            self.history.reset();
            return None;
        }
        self.update_phase(&records[..count as usize]);
        self.history.rate(&mut records[..count as usize], period)
    }

    pub fn draw(
        &mut self,
        vertices: &[Vertex],
        nodes: &[crate::trace::Node],
        secondary: (&[crate::trace::Node], usize),
        mode: Mode,
        static_count: usize,
        matrix: Mat4,
        camera: [f32; 4],
        counts: &mut Counts,
    ) -> Result<Frame> {
        let mut frame = frame_result(self.submit(
            vertices,
            nodes,
            secondary,
            mode,
            static_count,
            matrix,
            camera,
            counts,
        ))?;
        if let Frame::Presented {
            suboptimal: true,
            changed,
        } = &mut frame
        {
            // При несовпадении preTransform и currentTransform Android может
            // постоянно возвращать SUBOPTIMAL. Кадр принят, пересоздаём
            // swapchain только при изменении реальных параметров поверхности.
            let caps = unsafe {
                self.surface
                    .loader
                    .get_physical_device_surface_capabilities(self.gpu, self.surface.handle)?
            };
            *changed = surface_changed(self.transform, self.extent, &caps);
            self.last_caps = Some((
                caps.current_transform.as_raw(),
                caps.current_extent.width,
                caps.current_extent.height,
            ));
        }
        Ok(frame)
    }

    fn submit(
        &mut self,
        vertices: &[Vertex],
        nodes: &[crate::trace::Node],
        secondary: (&[crate::trace::Node], usize),
        mode: Mode,
        static_count: usize,
        matrix: Mat4,
        camera: [f32; 4],
        counts: &mut Counts,
    ) -> Result<bool> {
        // Один кадр в работе. Общая глубина, буфер вершин и команды
        // повторно используются лишь после завершения предыдущего submit.
        unsafe {
            if !self.device.get_fence_status(self.fence)? {
                return Err(vk::Result::NOT_READY);
            }
            if self.measured {
                let mut values = [0u64; 4];
                self.gpu_time = self.graphics.timing.and_then(|pool| {
                    self.device
                        .get_query_pool_results(pool, 0, &mut values, vk::QueryResultFlags::TYPE_64)
                        .ok()?;
                    let mask = u64::MAX >> (64 - self.bits);
                    let ticks = values[3].wrapping_sub(values[0]) & mask;
                    (ticks > 0).then(|| Duration::from_secs_f64(ticks as f64 * self.tick_ns / 1e9))
                });
            }
            let shadows = if mode == Mode::K3 {
                self.shadows
            } else {
                Shadows::Off
            };
            if let Some(query) = self.capture_query.take() {
                let info = &mut self.capture_info[query.slot];
                if info.stamp == query.stamp {
                    let elapsed = self.capture_start.and_then(|(slot, stamp, started)| {
                        ((slot, stamp) == (query.slot, query.stamp)).then(|| started.elapsed())
                    });
                    if query.publication.is_some() && info.first_pass.is_none() {
                        info.first_pass = elapsed;
                    }
                    if query.finished {
                        info.gpu = self.gpu_time;
                        info.elapsed = elapsed;
                        info.pt = query.publication;
                        info.bytes = Some(query.bytes);
                    }
                }
            }
            self.capture_error = None;
            let mut display = self.display;
            if let Some(plan) = display {
                if let Some((slot, stamp)) = plan.capture
                    && slot != presenter::PAUSE
                    && self.capture_start.is_some_and(|(_, old, _)| old != stamp)
                {
                    self.graphics.release_comparison_path(&self.device);
                }
                if let Err(error) = self.prepare_display(plan) {
                    self.capture_error = Some(error);
                    display = None;
                }
            } else if let Some(mut presenter) = self.presenter.take() {
                presenter.destroy(&self.device);
                if self
                    .capture_start
                    .take()
                    .is_some_and(|(slot, _, _)| slot != presenter::PAUSE)
                {
                    self.graphics.release_comparison_path(&self.device);
                }
            }
            let render_scene = display.is_none_or(|plan| plan.capture.is_some());
            if !self.measuring_next
                && let Some(pool) = self.graphics.timing.take()
            {
                self.device.destroy_query_pool(pool, None);
            }
            if render_scene {
                self.graphics.configure(
                    &self.device,
                    &self.surface.instance,
                    self.gpu,
                    self.pass,
                    self.extent,
                    shadows,
                    self.sun,
                );
            }
            let begin = std::time::Instant::now();
            self.trace.acquire = crate::timing::clock();
            let acquired =
                self.swap
                    .acquire_next_image(self.chain, 0, self.acquired, vk::Fence::null());
            self.acquire_time = begin.elapsed();
            counts.acquire.record(acquired.map(|(_, sub)| sub));
            self.acquire_code =
                Some(acquired.map_or_else(|e| e.as_raw(), |(_, sub)| present_code(sub)));
            let (index, suboptimal) = acquired?;
            let image = &self.images[index as usize];
            if render_scene {
                self.graphics
                    .upload(&self.device, vertices, nodes, mode, static_count)?;
                self.graphics.upload_rays(
                    &self.device,
                    secondary,
                    matrix,
                    self.rotation,
                    camera,
                )?;
            }
            let hud = if display.is_some() {
                let overlay = &vertices[vertices.len().saturating_sub(self.hud_count)..];
                let offset = if render_scene {
                    ((vertices.len() - overlay.len()) * size_of::<Vertex>()) as u64
                } else {
                    self.graphics.upload_menu_overlay(&self.device, overlay)?
                };
                Some((offset, overlay.len()))
            } else {
                None
            };
            let begin = vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            self.device.begin_command_buffer(self.command, &begin)?;
            let clears = [
                vk::ClearValue {
                    color: vk::ClearColorValue {
                        float32: [0.40, 0.65, 0.82, 1.],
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
                .framebuffer(image.framebuffer)
                .render_area(vk::Rect2D::default().extent(self.extent))
                .clear_values(&clears);
            if let Some(mut view) = display {
                let presenter = self.presenter.as_mut().unwrap();
                if let Some((slot, stamp)) = view.capture {
                    let capture = vk::RenderPassBeginInfo::default()
                        .render_pass(presenter.capture)
                        .framebuffer(presenter.framebuffer(slot))
                        .render_area(vk::Rect2D::default().extent(self.extent))
                        .clear_values(&clears);
                    self.graphics.record_scene(
                        &self.device,
                        self.command,
                        matrix,
                        self.rotation,
                        camera,
                        vertices.len() as u32,
                        &capture,
                        if slot == presenter::PAUSE {
                            crate::pipeline::ScenePass::MenuBackground
                        } else {
                            crate::pipeline::ScenePass::Comparison
                        },
                    );
                    let pt = self.graphics.path_published();
                    let complete = view.capture_spp == 0
                        || pt.is_some_and(|(size, spp)| {
                            size == self.graphics.path.extent(self.extent)
                                && spp >= view.capture_spp
                        });
                    presenter.publish(&self.device, self.command, slot, complete.then_some(stamp));
                    let publication = pt.filter(|(size, _)| {
                        view.capture_spp > 0 && *size == self.graphics.path.extent(self.extent)
                    });
                    if complete || publication.is_some() {
                        self.capture_query = Some(CaptureQuery {
                            slot,
                            stamp,
                            finished: complete,
                            publication,
                            bytes: presenter.frame_bytes(slot)
                                + self.graphics.path_memory().unwrap_or(0),
                        });
                    }
                    if presenter.stamp(view.first).is_none()
                        || presenter.stamp(view.second).is_none()
                    {
                        view.first = slot;
                        view.second = slot;
                    }
                }
                if view.blur != 0 && view.first == presenter::PAUSE {
                    let slot = presenter.blur_pause(&self.device, self.command, view, &clears);
                    view.first = slot;
                    view.second = slot;
                }
                self.device
                    .cmd_begin_render_pass(self.command, &pass, vk::SubpassContents::INLINE);
                presenter.show(&self.device, self.command, self.extent, self.rotation, view);
                if let Some((offset, count)) = hud {
                    self.graphics.draw_menu_overlay(
                        &self.device,
                        self.command,
                        offset,
                        count,
                        self.rotation,
                    );
                }
                self.device.cmd_end_render_pass(self.command);
            } else {
                self.graphics.record(
                    &self.device,
                    self.command,
                    matrix,
                    self.rotation,
                    camera,
                    vertices.len() as u32,
                    &pass,
                );
            }
            self.measured = self.measuring_next && render_scene;
            self.device.end_command_buffer(self.command)?;
            let commands = [self.command];
            let waits = [self.acquired];
            let stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
            // Семафор показа принадлежит изображению и повторно используется после acquire.
            let signals = [image.ready];
            let submit = vk::SubmitInfo::default()
                .wait_semaphores(&waits)
                .wait_dst_stage_mask(&stages)
                .command_buffers(&commands)
                .signal_semaphores(&signals);
            self.device.reset_fences(&[self.fence])?;
            self.trace.submit = crate::timing::clock();
            self.device
                .queue_submit(self.queue, &[submit], self.fence)?;
            let chains = [self.chain];
            let indices = [index];
            let mut present = vk::PresentInfoKHR::default()
                .wait_semaphores(&signals)
                .swapchains(&chains)
                .image_indices(&indices);
            let times = [vk::PresentTimeGOOGLE::default()
                .present_id(self.history.sent.wrapping_add(1))
                .desired_present_time(self.trace.desired)];
            let mut timing = vk::PresentTimesInfoGOOGLE::default().times(&times);
            if self.tracking && times[0].present_id != 0 {
                self.history.sent = times[0].present_id;
                present = present.push_next(&mut timing);
            }
            let begin = std::time::Instant::now();
            self.trace.present = crate::timing::clock();
            let result = self.swap.queue_present(self.queue, &present);
            self.present_time = begin.elapsed();
            counts.present.record(result);
            self.present_code = Some(result.map_or_else(|e| e.as_raw(), present_code));
            Ok(suboptimal || result?)
        }
    }
}

fn present_code(suboptimal: bool) -> i32 {
    if suboptimal {
        vk::Result::SUBOPTIMAL_KHR.as_raw()
    } else {
        vk::Result::SUCCESS.as_raw()
    }
}

fn surface_changed(
    transform: vk::SurfaceTransformFlagsKHR,
    extent: vk::Extent2D,
    caps: &vk::SurfaceCapabilitiesKHR,
) -> bool {
    transform != caps.current_transform
        || (caps.current_extent.width != u32::MAX && extent != caps.current_extent)
}

fn frame_result(result: Result<bool>) -> Result<Frame> {
    match result {
        Ok(suboptimal) => Ok(Frame::Presented {
            suboptimal,
            changed: false,
        }),
        Err(vk::Result::TIMEOUT | vk::Result::NOT_READY) => Ok(Frame::Retry),
        Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => Ok(Frame::Rebuild(Event::OutOfDate)),
        Err(vk::Result::ERROR_SURFACE_LOST_KHR) => Ok(Frame::Rebuild(Event::SurfaceLost)),
        Err(error) => Err(error),
    }
}

#[test]
fn swapchain_results() {
    assert!(matches!(
        frame_result(Ok(false)),
        Ok(Frame::Presented {
            suboptimal: false,
            changed: false
        })
    ));
    assert!(matches!(
        frame_result(Ok(true)),
        Ok(Frame::Presented {
            suboptimal: true,
            changed: false
        })
    ));
    assert!(matches!(
        frame_result(Err(vk::Result::ERROR_OUT_OF_DATE_KHR)),
        Ok(Frame::Rebuild(Event::OutOfDate))
    ));
    assert!(matches!(
        frame_result(Err(vk::Result::ERROR_SURFACE_LOST_KHR)),
        Ok(Frame::Rebuild(Event::SurfaceLost))
    ));
    assert!(matches!(
        frame_result(Err(vk::Result::NOT_READY)),
        Ok(Frame::Retry)
    ));
    assert!(matches!(
        frame_result(Err(vk::Result::TIMEOUT)),
        Ok(Frame::Retry)
    ));
    assert!(matches!(
        frame_result(Err(vk::Result::ERROR_DEVICE_LOST)),
        Err(vk::Result::ERROR_DEVICE_LOST)
    ));
}

fn color_range() -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .level_count(1)
        .layer_count(1)
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // Дожидаемся только уже отправленной работы. Нулевые handles допустимы
        // для destroy при частичной инициализации. Surface освобождается последней.
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_command_pool(self.pool, None);
            self.device.destroy_fence(self.fence, None);
            self.device.destroy_semaphore(self.acquired, None);
            for image in &self.images {
                self.device.destroy_semaphore(image.ready, None);
                self.device.destroy_framebuffer(image.framebuffer, None);
                self.device.destroy_image_view(image.view, None);
            }
            if let Some(mut presenter) = self.presenter.take() {
                presenter.destroy(&self.device);
            }
            self.graphics.destroy(&self.device);
            self.device.destroy_render_pass(self.pass, None);
            self.swap.destroy_swapchain(self.chain, None);
            self.device.destroy_device(None);
        }
    }
}

#[test]
fn landscape_transform_preserves_game_and_touch_coordinates() {
    use crate::input::{Action, BUTTONS, Input, Layout, Touch};
    use glam::{Vec2, vec2};
    use vk::SurfaceTransformFlagsKHR as T;
    let screen = vec2(2400., 1080.);
    let layout = Layout::new(screen, Vec2::ZERO, screen);
    for current in [T::IDENTITY, T::ROTATE_90, T::ROTATE_180, T::ROTATE_270] {
        let caps = vk::SurfaceCapabilitiesKHR::default()
            .current_transform(current)
            .supported_transforms(current | T::IDENTITY);
        assert!(orientation(&caps).unwrap() == (T::IDENTITY, [1., 0.]));
        let caps = caps.supported_transforms(current);
        let (pre, [c, s]) = orientation(&caps).unwrap();
        assert!(pre == current);
        // Поворот в шейдере и обратная компенсация при показе должны
        // вернуть центр кнопки и её радиус в координатах Android.
        let displayed = |pos: Vec2| {
            let p = pos / screen * 2. - Vec2::ONE;
            let clip = vec2(c * p.x - s * p.y, s * p.x + c * p.y);
            let xy = match pre {
                T::ROTATE_90 => vec2(clip.y, -clip.x),
                T::ROTATE_180 => -clip,
                T::ROTATE_270 => vec2(-clip.y, clip.x),
                _ => clip,
            };
            (xy + Vec2::ONE) * screen * 0.5
        };
        for action in BUTTONS {
            let pos = layout.center(action);
            let radius = layout.radius(action);
            let mut input = Input::default();
            input.touch(layout, Touch::Down, 42, displayed(pos));
            assert!(input.held(action));
            for axis in [Vec2::X, Vec2::Y] {
                assert!((displayed(pos + axis * radius).distance(pos) - radius).abs() < 0.001);
            }
        }
        let mut input = Input::default();
        let stick = displayed(vec2(300., 820.));
        input.touch(layout, Touch::Down, 1, stick);
        input.touch(layout, Touch::Move, 1, displayed(vec2(300., 680.)));
        assert!(input.command(layout).stick.y > 0.9);
        assert!(layout.center(Action::Info).x > screen.x * 0.5);
    }
}

#[test]
fn suboptimal_distinguishes_changed_surface() {
    let transform = vk::SurfaceTransformFlagsKHR::ROTATE_90;
    let extent = vk::Extent2D {
        width: 2400,
        height: 1080,
    };
    let caps = vk::SurfaceCapabilitiesKHR::default()
        .current_transform(transform)
        .current_extent(extent);
    assert!(!surface_changed(transform, extent, &caps));
    assert!(surface_changed(
        vk::SurfaceTransformFlagsKHR::IDENTITY,
        extent,
        &caps
    ));
    assert!(surface_changed(
        transform,
        vk::Extent2D {
            width: 1080,
            height: 2400
        },
        &caps
    ));
}

#[test]
fn prerotation_model_preserves_screen_geometry() {
    use crate::{
        input::{Action, Layout},
        level::Level,
        sim::Player,
    };
    use glam::{Vec2, vec2, vec3};
    use vk::SurfaceTransformFlagsKHR as T;
    let screen = vec2(2400., 1080.);
    let layout = Layout::new(screen, Vec2::ZERO, screen);
    let player = Player::new(&Level::new(), screen.x / screen.y);
    let projected = player
        .pose
        .projection(player.aspect)
        .project_point3(vec3(0., 0., -15.));
    for transform in [T::IDENTITY, T::ROTATE_90, T::ROTATE_180, T::ROTATE_270] {
        let caps = vk::SurfaceCapabilitiesKHR::default()
            .current_transform(transform)
            .supported_transforms(T::IDENTITY | transform);
        // Путь 003 остаётся активным. Кандидат предварительного поворота
        // проверяется только на математической модели.
        assert!(orientation(&caps).unwrap().0 == T::IDENTITY);
        let (_, [c, s]) = orientation(&caps.supported_transforms(transform)).unwrap();
        let image = if c == 0. {
            vec2(screen.y, screen.x)
        } else {
            screen
        };
        let viewport = image;
        let scissor = image;
        let map = |p: Vec2| {
            let ndc = p / screen * 2. - Vec2::ONE;
            let clip = vec2(c * ndc.x - s * ndc.y, s * ndc.x + c * ndc.y);
            let xy = (clip + Vec2::ONE) * viewport * 0.5;
            assert!(xy.cmpge(Vec2::ZERO).all() && xy.cmple(scissor).all());
            match transform {
                T::ROTATE_90 => vec2(xy.y, image.x - xy.x),
                T::ROTATE_180 => image - xy,
                T::ROTATE_270 => vec2(image.y - xy.y, xy.x),
                _ => xy,
            }
        };
        let marker = (vec2(projected.x, projected.y) + Vec2::ONE) * screen * 0.5;
        let button = layout.center(Action::Jump);
        for pos in [marker, button, vec2(350., 800.)] {
            assert!(map(pos).distance(pos) < 0.001);
        }
        let edge = button + Vec2::X * layout.radius(Action::Jump);
        assert!((map(edge).distance(map(button)) - layout.radius(Action::Jump)).abs() < 0.001);
    }
}

#[test]
#[ignore = "Проверка расширений установленного драйвера без поверхности"]
fn local_driver_probe() {
    unsafe {
        let entry = Entry::load().expect("libvulkan.so");
        let app = vk::ApplicationInfo::default()
            .application_name(c"ZombieRust probe")
            .api_version(vk::API_VERSION_1_1);
        let instance = entry
            .create_instance(
                &vk::InstanceCreateInfo::default().application_info(&app),
                None,
            )
            .unwrap();
        let devices = instance.enumerate_physical_devices().unwrap();
        assert!(!devices.is_empty());
        for gpu in devices {
            let properties = instance.get_physical_device_properties(gpu);
            let names = instance.enumerate_device_extension_properties(gpu).unwrap();
            for name in [
                c"VK_KHR_ray_query",
                c"VK_KHR_acceleration_structure",
                c"VK_KHR_buffer_device_address",
                c"VK_EXT_buffer_device_address",
                c"VK_KHR_deferred_host_operations",
                c"VK_KHR_spirv_1_4",
                c"VK_KHR_shader_float_controls",
                c"VK_EXT_descriptor_indexing",
                c"VK_KHR_ray_tracing_pipeline",
                c"VK_KHR_storage_buffer_storage_class",
            ] {
                println!("{:?} {}", name, supports(&names, name));
            }
            let mut query = vk::PhysicalDeviceRayQueryFeaturesKHR::default();
            let mut accel = vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default();
            let mut address = vk::PhysicalDeviceBufferDeviceAddressFeatures::default();
            let mut features = vk::PhysicalDeviceFeatures2::default();
            if supports(&names, khr::ray_query::NAME) {
                features = features.push_next(&mut query);
            }
            if supports(&names, khr::acceleration_structure::NAME) {
                features = features.push_next(&mut accel);
            }
            if supports(&names, khr::buffer_device_address::NAME)
                || properties.api_version >= vk::API_VERSION_1_2
            {
                features = features.push_next(&mut address);
            }
            instance.get_physical_device_features2(gpu, &mut features);
            let core = features.features;
            println!(
                "core shaderInt64={} fragmentStoresAndAtomics={} storageBuffers={}",
                core.shader_int64,
                core.fragment_stores_and_atomics,
                properties.limits.max_per_stage_descriptor_storage_buffers
            );
            println!(
                "rayQuery={} accelerationStructure={} BDA={} (0 if extension unavailable)",
                query.ray_query, accel.acceleration_structure, address.buffer_device_address
            );
            println!(
                "driver {} vendor {:#x} device {:#x}",
                properties.driver_version, properties.vendor_id, properties.device_id
            );
            println!(
                "Termux Vulkan {:?} API {}",
                properties.device_name_as_c_str(),
                version(properties.api_version)
            );
            for name in [
                ash::google::display_timing::NAME,
                khr::performance_query::NAME,
                ash::ext::calibrated_timestamps::NAME,
                c"VK_KHR_present_wait",
                c"VK_KHR_present_id",
                c"VK_EXT_device_fault",
            ] {
                println!("{:?} {}", name, supports(&names, name));
            }
            for format in [vk::Format::D32_SFLOAT, vk::Format::D16_UNORM] {
                let features = instance.get_physical_device_format_properties(gpu, format);
                println!(
                    "depth {} {}",
                    format.as_raw(),
                    features
                        .optimal_tiling_features
                        .contains(vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT)
                );
            }
        }
        instance.destroy_instance(None);
    }
}

#[test]
fn actual_presentation_intervals_and_fallbacks() {
    let period = Duration::from_millis(250);
    let sample = |id, time| {
        vk::PastPresentationTimingGOOGLE::default()
            .present_id(id)
            .actual_present_time(time)
    };
    for hz in [30u64, 60, 90, 120] {
        let mut history = History {
            sent: hz as u32 + 1,
            ..History::default()
        };
        let mut times = (0..=hz)
            .rev()
            .map(|n| sample(n as u32 + 1, 100 + n * 1_000_000_000 / hz))
            .collect::<Vec<_>>();
        let rate = history.rate(&mut times, period).unwrap();
        assert!((rate.0 - hz as f64).abs() < 0.0001);
        assert!((rate.1 - 1000. / hz as f64).abs() < 0.0001);
        assert!(history.rate(&mut times, period).is_none());
        history.reset();
        assert!(history.rate(&mut times, period).is_none());
    }
    let mut history = History {
        sent: 9,
        ..History::default()
    };
    assert!(history.rate(&mut [], period).is_none());
    assert!(
        history
            .rate(&mut [sample(1, 0), sample(2, 1_000_000_000)], period)
            .is_none()
    );
    assert!(
        history
            .rate(&mut [sample(3, 10), sample(5, 200_000_000)], period)
            .is_none()
    );
    assert!(
        history
            .rate(&mut [sample(6, 100), sample(7, u64::MAX)], period)
            .is_none()
    );
    assert!(
        history
            .rate(&mut [sample(8, 200), sample(9, 300)], period)
            .is_none()
    );
    assert!(
        history
            .rate(&mut [sample(10, 1_000_000_000)], period)
            .is_none()
    );
}
