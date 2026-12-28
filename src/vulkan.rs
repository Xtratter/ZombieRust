use crate::state::Event;
use android_activity::ndk::native_window::NativeWindow;
use ash::{Device, Entry, Instance, khr, vk};
use std::ffi::CStr;

type Result<T> = std::result::Result<T, vk::Result>;
const COLORS: [[f32; 4]; 3] = [
    [0.005, 0.018, 0.12, 1.0],
    [0.0, 0.78, 0.68, 1.0],
    [1.0, 0.55, 0.02, 1.0],
];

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

    fn select(&self, info: &mut String) -> Result<(vk::PhysicalDevice, u32)> {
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
                        return Ok((gpu, index));
                    }
                }
            }
        }
        Err(vk::Result::ERROR_FEATURE_NOT_PRESENT)
    }
}

#[derive(Default)]
struct Image {
    handle: vk::Image,
    ready: vk::Semaphore,
    view: vk::ImageView,
    framebuffer: vk::Framebuffer,
}

pub struct Renderer {
    surface: Surface,
    device: Device,
    swap: khr::swapchain::Device,
    chain: vk::SwapchainKHR,
    queue: vk::Queue,
    extent: vk::Extent2D,
    images: Vec<Image>,
    pass: vk::RenderPass,
    pool: vk::CommandPool,
    command: vk::CommandBuffer,
    acquired: vk::Semaphore,
    fence: vk::Fence,
}

pub enum Frame {
    Presented,
    Retry,
    Rebuild(Event),
}

impl Renderer {
    pub fn new(window: NativeWindow, info: &mut String) -> Result<Self> {
        let surface = Surface::new(window, info)?;
        let (gpu, family) = surface.select(info)?;
        let priorities = [1.0];
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&priorities)];
        let extensions = [khr::swapchain::NAME.as_ptr()];
        let create = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&extensions);
        // Выбранная очередь поддерживает графику и показ на этой поверхности.
        unsafe {
            let device = surface.instance.create_device(gpu, &create, None)?;
            let swap = khr::swapchain::Device::new(&surface.instance, &device);
            let queue = device.get_device_queue(family, 0);
            let mut renderer = Self {
                surface,
                device,
                swap,
                queue,
                chain: vk::SwapchainKHR::null(),
                extent: vk::Extent2D::default(),
                images: Vec::new(),
                pass: vk::RenderPass::null(),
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
            let alpha = [
                vk::CompositeAlphaFlagsKHR::OPAQUE,
                vk::CompositeAlphaFlagsKHR::INHERIT,
                vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED,
                vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED,
            ]
            .into_iter()
            .find(|a| caps.supported_composite_alpha.contains(*a))
            .ok_or(vk::Result::ERROR_FEATURE_NOT_PRESENT)?;
            let usage = [
                vk::ImageUsageFlags::TRANSFER_DST,
                vk::ImageUsageFlags::COLOR_ATTACHMENT,
            ]
            .into_iter()
            .find(|u| caps.supported_usage_flags.contains(*u))
            .ok_or(vk::Result::ERROR_FEATURE_NOT_PRESENT)?;
            let count = if caps.max_image_count == 0 {
                caps.min_image_count + 1
            } else {
                (caps.min_image_count + 1).min(caps.max_image_count)
            };
            let create = vk::SwapchainCreateInfoKHR::default()
                .surface(surface.handle)
                .min_image_count(count)
                .image_format(format.format)
                .image_color_space(format.color_space)
                .image_extent(extent)
                .image_array_layers(1)
                .image_usage(usage)
                .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                .pre_transform(caps.current_transform)
                .composite_alpha(alpha)
                .present_mode(vk::PresentModeKHR::FIFO)
                .clipped(true);
            self.chain = self.swap.create_swapchain(&create, None)?;
            let handles = self.swap.get_swapchain_images(self.chain)?;
            let transfer = usage == vk::ImageUsageFlags::TRANSFER_DST;
            if !transfer {
                self.create_pass(format.format)?;
            }
            for handle in handles {
                self.images.push(Image {
                    handle,
                    ..Image::default()
                });
                let image = self.images.last_mut().unwrap();
                image.ready = self
                    .device
                    .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?;
                if !transfer {
                    let view = vk::ImageViewCreateInfo::default()
                        .image(handle)
                        .format(format.format)
                        .view_type(vk::ImageViewType::TYPE_2D)
                        .subresource_range(color_range());
                    image.view = self.device.create_image_view(&view, None)?;
                    let attachments = [image.view];
                    let fb = vk::FramebufferCreateInfo::default()
                        .render_pass(self.pass)
                        .attachments(&attachments)
                        .width(extent.width)
                        .height(extent.height)
                        .layers(1);
                    image.framebuffer = self.device.create_framebuffer(&fb, None)?;
                }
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
                "\n{}x{} FIFO / {}\nFormat {} / {}",
                extent.width,
                extent.height,
                self.images.len(),
                format.format.as_raw(),
                if transfer {
                    "TRANSFER_DST"
                } else {
                    "COLOR_ATTACHMENT"
                }
            ));
        }
        Ok(())
    }

    fn create_pass(&mut self, format: vk::Format) -> Result<()> {
        let attachments = [vk::AttachmentDescription::default()
            .format(format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .initial_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
        let colors = [vk::AttachmentReference::default()
            .attachment(0)
            .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
        let subpasses = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&colors)];
        let create = vk::RenderPassCreateInfo::default()
            .attachments(&attachments)
            .subpasses(&subpasses);
        // Массивы описаний сохраняются до возврата create_render_pass.
        self.pass = unsafe { self.device.create_render_pass(&create, None)? };
        Ok(())
    }

    pub fn draw(&mut self, color: usize) -> Result<Frame> {
        frame_result(self.submit(COLORS[color]))
    }

    fn submit(&mut self, color: [f32; 4]) -> Result<bool> {
        // Один буфер команд. Fence гарантирует завершение предыдущего submit
        // перед повторным использованием буфера и семафора получения.
        unsafe {
            if !self.device.get_fence_status(self.fence)? {
                return Err(vk::Result::NOT_READY);
            }
            let (index, suboptimal) =
                self.swap
                    .acquire_next_image(self.chain, 0, self.acquired, vk::Fence::null())?;
            let image = &self.images[index as usize];
            let stage = self.record(image, color)?;
            let commands = [self.command];
            let waits = [self.acquired];
            let stages = [stage];
            // Повторное получение того же изображения гарантирует, что
            // предыдущий present уже использовал его семафор.
            let signals = [image.ready];
            let submit = vk::SubmitInfo::default()
                .wait_semaphores(&waits)
                .wait_dst_stage_mask(&stages)
                .command_buffers(&commands)
                .signal_semaphores(&signals);
            self.device.reset_fences(&[self.fence])?;
            self.device
                .queue_submit(self.queue, &[submit], self.fence)?;
            let chains = [self.chain];
            let indices = [index];
            let present = vk::PresentInfoKHR::default()
                .wait_semaphores(&signals)
                .swapchains(&chains)
                .image_indices(&indices);
            let present_suboptimal = self.swap.queue_present(self.queue, &present)?;
            Ok(suboptimal || present_suboptimal)
        }
    }

    fn record(&self, image: &Image, color: [f32; 4]) -> Result<vk::PipelineStageFlags> {
        use vk::{AccessFlags as Access, ImageLayout as Layout, PipelineStageFlags as Stage};
        let transfer = self.pass == vk::RenderPass::null();
        let (layout, stage, access) = if transfer {
            (
                Layout::TRANSFER_DST_OPTIMAL,
                Stage::TRANSFER,
                Access::TRANSFER_WRITE,
            )
        } else {
            (
                Layout::COLOR_ATTACHMENT_OPTIMAL,
                Stage::COLOR_ATTACHMENT_OUTPUT,
                Access::COLOR_ATTACHMENT_WRITE,
            )
        };
        let barrier = vk::ImageMemoryBarrier::default()
            .image(image.handle)
            .subresource_range(color_range())
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
        let clear = vk::ClearColorValue { float32: color };
        // Изображение получено из swapchain, его прежнее содержимое отбрасываем.
        // Оба перехода входят в одну команду между acquire и present.
        unsafe {
            let begin = vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            self.device.begin_command_buffer(self.command, &begin)?;
            let start = barrier
                .old_layout(Layout::UNDEFINED)
                .new_layout(layout)
                .dst_access_mask(access);
            self.device.cmd_pipeline_barrier(
                self.command,
                stage,
                stage,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[start],
            );
            if transfer {
                self.device.cmd_clear_color_image(
                    self.command,
                    image.handle,
                    layout,
                    &clear,
                    &[color_range()],
                );
            } else {
                let clears = [vk::ClearValue { color: clear }];
                let area = vk::Rect2D::default().extent(self.extent);
                let pass = vk::RenderPassBeginInfo::default()
                    .render_pass(self.pass)
                    .framebuffer(image.framebuffer)
                    .render_area(area)
                    .clear_values(&clears);
                self.device
                    .cmd_begin_render_pass(self.command, &pass, vk::SubpassContents::INLINE);
                self.device.cmd_end_render_pass(self.command);
            }
            let end = barrier
                .old_layout(layout)
                .new_layout(Layout::PRESENT_SRC_KHR)
                .src_access_mask(access);
            self.device.cmd_pipeline_barrier(
                self.command,
                stage,
                Stage::BOTTOM_OF_PIPE,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[end],
            );
            self.device.end_command_buffer(self.command)?;
        }
        Ok(stage)
    }
}

fn frame_result(result: Result<bool>) -> Result<Frame> {
    match result {
        Ok(false) => Ok(Frame::Presented),
        Ok(true) => Ok(Frame::Rebuild(Event::Suboptimal)),
        Err(vk::Result::TIMEOUT | vk::Result::NOT_READY) => Ok(Frame::Retry),
        Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => Ok(Frame::Rebuild(Event::OutOfDate)),
        Err(vk::Result::ERROR_SURFACE_LOST_KHR) => Ok(Frame::Rebuild(Event::SurfaceLost)),
        Err(error) => Err(error),
    }
}

#[test]
fn swapchain_results() {
    assert!(matches!(frame_result(Ok(false)), Ok(Frame::Presented)));
    assert!(matches!(
        frame_result(Ok(true)),
        Ok(Frame::Rebuild(Event::Suboptimal))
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
            self.device.destroy_render_pass(self.pass, None);
            self.swap.destroy_swapchain(self.chain, None);
            self.device.destroy_device(None);
        }
    }
}
