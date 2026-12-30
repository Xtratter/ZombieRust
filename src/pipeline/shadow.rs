use super::{Device, Kind, Result, STAGES, Shadows, View, allocate, create_pipeline, vk};
use std::mem::size_of;

#[derive(Default)]
pub(super) struct Map {
    pub mask: Option<super::mask::Mask>,
    pub bits: u32,
    pub bytes: u64,
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    sampler: vk::Sampler,
    pool: vk::DescriptorPool,
    pub(super) set_layout: vk::DescriptorSetLayout,
    pub set: vk::DescriptorSet,
    pub layout: vk::PipelineLayout,
    pub pipeline: vk::Pipeline,
    depth_pipeline: vk::Pipeline,
    pub(super) pass: vk::RenderPass,
    framebuffer: vk::Framebuffer,
    pub(super) extent: vk::Extent2D,
}

fn select_format(
    instance: &ash::Instance,
    gpu: vk::PhysicalDevice,
    size: u32,
) -> Result<(vk::Format, u32)> {
    let features =
        vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT | vk::FormatFeatureFlags::SAMPLED_IMAGE;
    let usage = vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED;
    for (format, bits) in [(vk::Format::D16_UNORM, 16), (vk::Format::D32_SFLOAT, 32)] {
        let properties = unsafe { instance.get_physical_device_format_properties(gpu, format) };
        if !properties.optimal_tiling_features.contains(features) {
            continue;
        }
        let limits = unsafe {
            instance.get_physical_device_image_format_properties(
                gpu,
                format,
                vk::ImageType::TYPE_2D,
                vk::ImageTiling::OPTIMAL,
                usage,
                vk::ImageCreateFlags::empty(),
            )
        };
        if limits.is_ok_and(|p| {
            p.max_extent.width >= size
                && p.max_extent.height >= size
                && p.sample_counts.contains(vk::SampleCountFlags::TYPE_1)
        }) {
            return Ok((format, bits));
        }
    }
    Err(vk::Result::ERROR_FORMAT_NOT_SUPPORTED)
}

impl Map {
    pub fn ray_status(&self, sun: crate::sun::Sun, mode: Shadows) -> String {
        let Some(mask) = &self.mask else {
            return "OFF".to_owned();
        };
        let (rays, _, near) = mode.parameters();
        let active = mask.active(mode);
        format!(
            "RT {} / {} rays 0-{near}m / blend to {}m / PCSS far\nMask {}x{} / {} B total / 3 passes",
            mode.short(),
            if sun.radius == 2 { 1 } else { rays },
            near + 2.,
            active.width,
            active.height,
            mask.bytes + self.bytes
        )
    }
    pub fn setup(
        &mut self,
        device: &Device,
        instance: &ash::Instance,
        gpu: vk::PhysicalDevice,
        main_pass: vk::RenderPass,
        screen: vk::Extent2D,
        mode: Shadows,
    ) -> Result<()> {
        let size = mode.size();
        self.extent = vk::Extent2D {
            width: size,
            height: size,
        };
        let (format, bits) = select_format(instance, gpu, size)?;
        self.bits = bits;
        let usage = vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED;
        // Промежуточные handles сохраняются немедленно для очистки при ошибке.
        unsafe {
            self.image = device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(format)
                    .extent(vk::Extent3D {
                        width: size,
                        height: size,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(usage),
                None,
            )?;
            let req = device.get_image_memory_requirements(self.image);
            self.bytes = req.size;
            self.memory = allocate(
                device,
                &instance.get_physical_device_memory_properties(gpu),
                req,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )?;
            device.bind_image_memory(self.image, self.memory, 0)?;
            let range = vk::ImageSubresourceRange::default()
                .aspect_mask(vk::ImageAspectFlags::DEPTH)
                .layer_count(1)
                .level_count(1);
            self.view = device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(self.image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(format)
                    .subresource_range(range),
                None,
            )?;
            self.sampler = device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::NEAREST)
                    .min_filter(vk::Filter::NEAREST)
                    .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                None,
            )?;
            let binding = [vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_count(1)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)];
            self.set_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&binding),
                None,
            )?;
            let sizes = [vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(1)];
            self.pool = device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(1)
                    .pool_sizes(&sizes),
                None,
            )?;
            let layouts = [self.set_layout];
            self.set = device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(self.pool)
                    .set_layouts(&layouts),
            )?[0];
            let image = [vk::DescriptorImageInfo::default()
                .sampler(self.sampler)
                .image_view(self.view)
                .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
            let write = [vk::WriteDescriptorSet::default()
                .dst_set(self.set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&image)];
            device.update_descriptor_sets(&write, &[]);
            let push = [vk::PushConstantRange::default()
                .stage_flags(STAGES)
                .size(size_of::<View>() as u32)];
            self.layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&layouts)
                    .push_constant_ranges(&push),
                None,
            )?;
            self.pass = create_pass(device, format)?;
            self.framebuffer = device.create_framebuffer(
                &vk::FramebufferCreateInfo::default()
                    .render_pass(self.pass)
                    .attachments(&[self.view])
                    .width(size)
                    .height(size)
                    .layers(1),
                None,
            )?;
            self.depth_pipeline =
                create_pipeline(device, self.pass, self.layout, self.extent, Kind::Depth)?;
            let (layout, kind) = match mode {
                shadow if shadow == Shadows::Ray || shadow.adaptive() => {
                    let mask = self.mask.insert(super::mask::Mask::default());
                    mask.setup(
                        device,
                        instance,
                        gpu,
                        screen,
                        self.set_layout,
                        self.sampler,
                        mode,
                    )?;
                    (
                        mask.layout,
                        if mode.adaptive() {
                            Kind::Adaptive
                        } else {
                            Kind::Hybrid
                        },
                    )
                }
                Shadows::Eco => (self.layout, Kind::Pcss),
                _ => (self.layout, Kind::Shadowed),
            };
            self.pipeline = create_pipeline(device, main_pass, layout, screen, kind)?;
        }
        Ok(())
    }

    pub fn record(
        &self,
        device: &Device,
        cmd: vk::CommandBuffer,
        data: &View,
        count: u32,
        #[cfg(test)] extra: Option<&super::probe::cluster::Batch>,
    ) {
        let clear = [vk::ClearValue {
            depth_stencil: vk::ClearDepthStencilValue {
                depth: 1.,
                stencil: 0,
            },
        }];
        let pass = vk::RenderPassBeginInfo::default()
            .render_pass(self.pass)
            .framebuffer(self.framebuffer)
            .render_area(vk::Rect2D::default().extent(self.extent))
            .clear_values(&clear);
        unsafe {
            device.cmd_begin_render_pass(cmd, &pass, vk::SubpassContents::INLINE);
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.depth_pipeline);
            let bytes =
                std::slice::from_raw_parts(std::ptr::from_ref(data).cast(), size_of::<View>());
            device.cmd_push_constants(cmd, self.layout, STAGES, 0, bytes);
            device.cmd_draw(cmd, count, 1, 0, 0);
            #[cfg(test)]
            if let Some(batch) = extra {
                batch.draw(device, cmd, true);
            }
            device.cmd_end_render_pass(cmd);
        }
    }

    pub fn destroy(&self, device: &Device) {
        unsafe {
            device.destroy_pipeline(self.pipeline, None);
            if let Some(mask) = &self.mask {
                mask.destroy(device);
            }
            device.destroy_pipeline(self.depth_pipeline, None);
            device.destroy_framebuffer(self.framebuffer, None);
            device.destroy_render_pass(self.pass, None);
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_descriptor_pool(self.pool, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
            device.destroy_sampler(self.sampler, None);
            device.destroy_image_view(self.view, None);
            device.destroy_image(self.image, None);
            device.free_memory(self.memory, None);
        }
    }
}

fn create_pass(device: &Device, format: vk::Format) -> Result<vk::RenderPass> {
    let attachments = [vk::AttachmentDescription::default()
        .format(format)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
    let depth = vk::AttachmentReference::default()
        .attachment(0)
        .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .depth_stencil_attachment(&depth)];
    let tests =
        vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS;
    let read = vk::PipelineStageFlags::FRAGMENT_SHADER;
    let write = vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE;
    let deps = [
        vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(read)
            .src_access_mask(vk::AccessFlags::SHADER_READ)
            .dst_stage_mask(tests)
            .dst_access_mask(write),
        vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(tests)
            .src_access_mask(write)
            .dst_stage_mask(read)
            .dst_access_mask(vk::AccessFlags::SHADER_READ),
    ];
    unsafe {
        device.create_render_pass(
            &vk::RenderPassCreateInfo::default()
                .attachments(&attachments)
                .subpasses(&subpass)
                .dependencies(&deps),
            None,
        )
    }
}
