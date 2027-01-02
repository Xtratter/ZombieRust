use super::{Device, Result, color_range, main_pass, vk};
use crate::pipeline::{Kind, allocate, create_pipeline};

pub const PAUSE: usize = 0;
pub const BEFORE: usize = 1;
pub const AFTER: usize = 2;
const BLURRED: usize = 3;

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Display {
    pub capture: Option<(usize, u64)>,
    pub first: usize,
    pub second: usize,
    pub divider: f32,
    pub blur: u8,
    pub grain: u8,
    pub grain_frame: u32,
    pub capture_spp: u32,
}

#[derive(Default)]
struct Target {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    frame: vk::Framebuffer,
    stamp: Option<u64>,
    bytes: u64,
}

impl Target {
    fn setup(
        &mut self,
        device: &Device,
        types: &vk::PhysicalDeviceMemoryProperties,
        format: vk::Format,
        depth: vk::ImageView,
        pass: vk::RenderPass,
        size: vk::Extent2D,
    ) -> Result<()> {
        self.image = unsafe {
            device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(format)
                    .extent(vk::Extent3D {
                        width: size.width,
                        height: size.height,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(
                        vk::ImageUsageFlags::COLOR_ATTACHMENT
                            | vk::ImageUsageFlags::TRANSFER_SRC
                            | vk::ImageUsageFlags::SAMPLED,
                    ),
                None,
            )?
        };
        let req = unsafe { device.get_image_memory_requirements(self.image) };
        self.memory = allocate(device, types, req, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
        self.bytes = req.size;
        unsafe {
            device.bind_image_memory(self.image, self.memory, 0)?;
            self.view = device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(self.image)
                    .format(format)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .subresource_range(color_range()),
                None,
            )?;
            self.frame = device.create_framebuffer(
                &vk::FramebufferCreateInfo::default()
                    .render_pass(pass)
                    .attachments(&[self.view, depth])
                    .width(size.width)
                    .height(size.height)
                    .layers(1),
                None,
            )?;
        }
        Ok(())
    }

    fn destroy(&mut self, device: &Device) {
        unsafe {
            device.destroy_framebuffer(self.frame, None);
            device.destroy_image_view(self.view, None);
            device.destroy_image(self.image, None);
            device.free_memory(self.memory, None);
        }
        *self = Self::default();
    }
}

#[derive(Default)]
pub(crate) struct Presenter {
    sampler: vk::Sampler,
    layout: vk::DescriptorSetLayout,
    pool: vk::DescriptorPool,
    sets: [vk::DescriptorSet; 4],
    pipe_layout: vk::PipelineLayout,
    screen: vk::Pipeline,
    blur: vk::Pipeline,
    pub capture: vk::RenderPass,
    frames: [Target; 4],
    blur_for: Option<(u64, u8)>,
    pub small: vk::Extent2D,
    format: vk::Format,
}

impl Presenter {
    pub fn setup(
        &mut self,
        device: &Device,
        format: vk::Format,
        depth: vk::Format,
        screen_pass: vk::RenderPass,
        full: vk::Extent2D,
        linear: bool,
    ) -> Result<()> {
        self.format = format;
        self.small = vk::Extent2D {
            width: full.width.div_ceil(4),
            height: full.height.div_ceil(4),
        };
        self.capture = main_pass(
            device,
            format,
            depth,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        )?;
        let filter = if linear {
            vk::Filter::LINEAR
        } else {
            vk::Filter::NEAREST
        };
        unsafe {
            self.sampler = device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(filter)
                    .min_filter(filter)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                None,
            )?;
            let bindings = [vk::DescriptorSetLayoutBinding::default()
                .descriptor_count(1)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)];
            self.layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            let sizes = [vk::DescriptorPoolSize::default()
                .descriptor_count(4)
                .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)];
            self.pool = device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(4)
                    .pool_sizes(&sizes),
                None,
            )?;
            let sets = device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(self.pool)
                    .set_layouts(&[self.layout; 4]),
            )?;
            self.sets.copy_from_slice(&sets);
            self.pipe_layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&[self.layout; 2])
                    .push_constant_ranges(&[vk::PushConstantRange::default()
                        .stage_flags(vk::ShaderStageFlags::FRAGMENT)
                        .size(32)]),
                None,
            )?;
        }
        self.screen = create_pipeline(
            device,
            screen_pass,
            self.pipe_layout,
            full,
            Kind::Background,
        )?;
        self.blur = create_pipeline(
            device,
            self.capture,
            self.pipe_layout,
            self.small,
            Kind::Background,
        )?;
        Ok(())
    }

    pub fn target(
        &mut self,
        device: &Device,
        types: &vk::PhysicalDeviceMemoryProperties,
        depth: vk::ImageView,
        full: vk::Extent2D,
        slot: usize,
    ) -> Result<vk::Framebuffer> {
        let target = &mut self.frames[slot];
        if target.frame == vk::Framebuffer::null() {
            let size = if slot == BLURRED { self.small } else { full };
            if let Err(error) = target.setup(device, types, self.format, depth, self.capture, size)
            {
                target.destroy(device);
                return Err(error);
            }
            unsafe {
                device.update_descriptor_sets(
                    &[vk::WriteDescriptorSet::default()
                        .dst_set(self.sets[slot])
                        .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                        .image_info(&[vk::DescriptorImageInfo::default()
                            .sampler(self.sampler)
                            .image_view(target.view)
                            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)])],
                    &[],
                );
            }
        }
        Ok(target.frame)
    }

    pub fn framebuffer(&self, slot: usize) -> vk::Framebuffer {
        self.frames[slot].frame
    }

    #[cfg(test)]
    pub fn image(&self, slot: usize) -> vk::Image {
        self.frames[slot].image
    }

    pub fn frame_bytes(&self, slot: usize) -> u64 {
        self.frames[slot].bytes
    }

    pub fn stamp(&self, slot: usize) -> Option<u64> {
        self.frames[slot].stamp
    }

    pub fn publish(
        &mut self,
        device: &Device,
        command: vk::CommandBuffer,
        slot: usize,
        stamp: Option<u64>,
    ) {
        self.frames[slot].stamp = stamp;
        let barrier = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(self.frames[slot].image)
            .subresource_range(color_range());
        unsafe {
            device.cmd_pipeline_barrier(
                command,
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[barrier],
            );
        }
    }

    pub fn blur_pause(
        &mut self,
        device: &Device,
        cmd: vk::CommandBuffer,
        display: Display,
        clears: &[vk::ClearValue],
    ) -> usize {
        let Some(stamp) = self.stamp(PAUSE) else {
            return PAUSE;
        };
        if display.blur == 0 || self.frames[BLURRED].frame == vk::Framebuffer::null() {
            return PAUSE;
        }
        if self.blur_for != Some((stamp, display.blur)) {
            let pass = vk::RenderPassBeginInfo::default()
                .render_pass(self.capture)
                .framebuffer(self.frames[BLURRED].frame)
                .render_area(vk::Rect2D::default().extent(self.small))
                .clear_values(clears);
            unsafe {
                device.cmd_begin_render_pass(cmd, &pass, vk::SubpassContents::INLINE);
            }
            self.draw(
                device,
                cmd,
                self.blur,
                self.small,
                [1., 0.],
                [PAUSE; 2],
                [
                    0.,
                    0.,
                    1.,
                    f32::from(display.blur)
                        * (self.small.width.max(self.small.height) as f32 / 96.).max(2.),
                ],
            );
            unsafe {
                device.cmd_end_render_pass(cmd);
            }
            self.publish(device, cmd, BLURRED, Some(stamp));
            self.blur_for = Some((stamp, display.blur));
        }
        BLURRED
    }

    pub fn show(
        &self,
        device: &Device,
        cmd: vk::CommandBuffer,
        full: vk::Extent2D,
        rotation: [f32; 2],
        display: Display,
    ) {
        self.draw(
            device,
            cmd,
            self.screen,
            full,
            rotation,
            [display.first, display.second],
            [
                f32::from(display.grain) * 0.024,
                (display.grain_frame % 2048) as f32,
                display.divider,
                0.,
            ],
        );
    }

    fn draw(
        &self,
        device: &Device,
        cmd: vk::CommandBuffer,
        pipeline: vk::Pipeline,
        size: vk::Extent2D,
        rotation: [f32; 2],
        slots: [usize; 2],
        effects: [f32; 4],
    ) {
        let [cos, sin] = rotation;
        let data = [
            size.width as f32,
            size.height as f32,
            cos,
            sin,
            effects[0],
            effects[1],
            effects[2],
            effects[3],
        ];
        unsafe {
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
            device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipe_layout,
                0,
                &slots.map(|slot| self.sets[slot]),
                &[],
            );
            let bytes = std::slice::from_raw_parts(data.as_ptr().cast(), size_of_val(&data));
            device.cmd_push_constants(
                cmd,
                self.pipe_layout,
                vk::ShaderStageFlags::FRAGMENT,
                0,
                bytes,
            );
            device.cmd_draw(cmd, 3, 1, 0, 0);
        }
    }

    pub fn release(&mut self, device: &Device, slot: usize) {
        self.frames[slot].destroy(device);
        if slot == BLURRED || slot == PAUSE {
            self.blur_for = None;
        }
    }

    pub fn destroy(&mut self, device: &Device) {
        for target in &mut self.frames {
            target.destroy(device);
        }
        unsafe {
            device.destroy_pipeline(self.blur, None);
            device.destroy_pipeline(self.screen, None);
            device.destroy_pipeline_layout(self.pipe_layout, None);
            device.destroy_descriptor_pool(self.pool, None);
            device.destroy_descriptor_set_layout(self.layout, None);
            device.destroy_sampler(self.sampler, None);
            device.destroy_render_pass(self.capture, None);
        }
        *self = Self::default();
    }
}
