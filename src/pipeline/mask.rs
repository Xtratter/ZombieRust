use super::{Device, Kind, Result, STAGES, View, allocate, create_pipeline, vk};
use crate::trace::Node;
use std::mem::size_of;

const CAPACITY: usize = 1024;
const COLOR: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
const DEPTH: vk::Format = vk::Format::D16_UNORM;

#[derive(Default)]
struct Target {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
}

impl Target {
    fn setup(
        &mut self,
        device: &Device,
        types: &vk::PhysicalDeviceMemoryProperties,
        extent: vk::Extent2D,
        color: bool,
    ) -> Result<u64> {
        let (format, usage, aspect) = if color {
            (
                COLOR,
                vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
                vk::ImageAspectFlags::COLOR,
            )
        } else {
            (
                DEPTH,
                vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
                vk::ImageAspectFlags::DEPTH,
            )
        };
        unsafe {
            self.image = device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(format)
                    .extent(vk::Extent3D {
                        width: extent.width,
                        height: extent.height,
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
            self.memory = allocate(device, types, req, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
            device.bind_image_memory(self.image, self.memory, 0)?;
            let range = vk::ImageSubresourceRange::default()
                .aspect_mask(aspect)
                .level_count(1)
                .layer_count(1);
            self.view = device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(self.image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(format)
                    .subresource_range(range),
                None,
            )?;
            Ok(req.size)
        }
    }

    fn destroy(&self, device: &Device) {
        unsafe {
            device.destroy_image_view(self.view, None);
            device.destroy_image(self.image, None);
            device.free_memory(self.memory, None);
        }
    }
}

#[derive(Default)]
pub(super) struct Mask {
    pub bytes: u64,
    pub extent: vk::Extent2D,
    color: Target,
    depth: Target,
    pass: vk::RenderPass,
    framebuffer: vk::Framebuffer,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    pool: vk::DescriptorPool,
    set_layout: vk::DescriptorSetLayout,
    pub set: vk::DescriptorSet,
    pub layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
}

impl Mask {
    pub fn setup(
        &mut self,
        device: &Device,
        instance: &ash::Instance,
        gpu: vk::PhysicalDevice,
        screen: vk::Extent2D,
        map_layout: vk::DescriptorSetLayout,
        sampler: vk::Sampler,
    ) -> Result<()> {
        self.extent = vk::Extent2D {
            width: screen.width.div_ceil(3),
            height: screen.height.div_ceil(3),
        };
        let types = unsafe { instance.get_physical_device_memory_properties(gpu) };
        let features = unsafe { instance.get_physical_device_format_properties(gpu, COLOR) }
            .optimal_tiling_features;
        if !features.contains(
            vk::FormatFeatureFlags::COLOR_ATTACHMENT | vk::FormatFeatureFlags::SAMPLED_IMAGE,
        ) {
            return Err(vk::Result::ERROR_FORMAT_NOT_SUPPORTED);
        }
        self.bytes = self.color.setup(device, &types, self.extent, true)?;
        self.bytes += self.depth.setup(device, &types, self.extent, false)?;
        let bytes = (CAPACITY * size_of::<Node>()) as u64;
        unsafe {
            self.buffer = device.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(bytes)
                    .usage(vk::BufferUsageFlags::STORAGE_BUFFER),
                None,
            )?;
            let req = device.get_buffer_memory_requirements(self.buffer);
            self.bytes += req.size;
            self.memory = allocate(
                device,
                &types,
                req,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )?;
            device.bind_buffer_memory(self.buffer, self.memory, 0)?;
            let bindings = [
                vk::DescriptorType::STORAGE_BUFFER,
                vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
            ]
            .map(|ty| {
                vk::DescriptorSetLayoutBinding::default()
                    .descriptor_count(1)
                    .descriptor_type(ty)
                    .binding(u32::from(ty == vk::DescriptorType::COMBINED_IMAGE_SAMPLER))
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT)
            });
            self.set_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            let sizes = bindings.map(|b| {
                vk::DescriptorPoolSize::default()
                    .ty(b.descriptor_type)
                    .descriptor_count(1)
            });
            self.pool = device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(1)
                    .pool_sizes(&sizes),
                None,
            )?;
            self.set = device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(self.pool)
                    .set_layouts(&[self.set_layout]),
            )?[0];
            let buffer = [vk::DescriptorBufferInfo::default()
                .buffer(self.buffer)
                .range(bytes)];
            let image = [vk::DescriptorImageInfo::default()
                .sampler(sampler)
                .image_view(self.color.view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(self.set)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&buffer),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.set)
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                    .image_info(&image),
            ];
            device.update_descriptor_sets(&writes, &[]);
            let push = [vk::PushConstantRange::default()
                .stage_flags(STAGES)
                .size(size_of::<View>() as u32)];
            self.layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&[map_layout, self.set_layout])
                    .push_constant_ranges(&push),
                None,
            )?;
            self.pass = crate::vulkan::main_pass(
                device,
                COLOR,
                DEPTH,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            )?;
            self.framebuffer = device.create_framebuffer(
                &vk::FramebufferCreateInfo::default()
                    .render_pass(self.pass)
                    .attachments(&[self.color.view, self.depth.view])
                    .width(self.extent.width)
                    .height(self.extent.height)
                    .layers(1),
                None,
            )?;
            self.pipeline =
                create_pipeline(device, self.pass, self.layout, self.extent, Kind::Rays)?;
        }
        Ok(())
    }

    pub fn upload(&self, device: &Device, nodes: &[Node]) -> Result<()> {
        if nodes.len() > CAPACITY || nodes.is_empty() {
            return Err(vk::Result::ERROR_OUT_OF_HOST_MEMORY);
        }
        unsafe {
            let ptr = device.map_memory(
                self.memory,
                0,
                std::mem::size_of_val(nodes) as u64,
                vk::MemoryMapFlags::empty(),
            )?;
            std::ptr::copy_nonoverlapping(nodes.as_ptr(), ptr.cast::<Node>(), nodes.len());
            device.unmap_memory(self.memory);
        }
        Ok(())
    }

    pub fn record(&self, device: &Device, cmd: vk::CommandBuffer, view: &View, count: u32) {
        let clear = [
            vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: [1., -1., 0., 0.],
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
            .framebuffer(self.framebuffer)
            .render_area(vk::Rect2D::default().extent(self.extent))
            .clear_values(&clear);
        unsafe {
            device.cmd_begin_render_pass(cmd, &pass, vk::SubpassContents::INLINE);
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.layout,
                1,
                &[self.set],
                &[],
            );
            let bytes =
                std::slice::from_raw_parts(std::ptr::from_ref(view).cast(), size_of::<View>());
            device.cmd_push_constants(cmd, self.layout, STAGES, 0, bytes);
            device.cmd_draw(cmd, count, 1, 0, 0);
            device.cmd_end_render_pass(cmd);
            let range = vk::ImageSubresourceRange::default()
                .aspect_mask(vk::ImageAspectFlags::COLOR)
                .level_count(1)
                .layer_count(1);
            let barrier = [vk::ImageMemoryBarrier::default()
                .image(self.color.image)
                .subresource_range(range)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)];
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &barrier,
            );
        }
    }

    pub fn destroy(&self, device: &Device) {
        unsafe {
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_framebuffer(self.framebuffer, None);
            device.destroy_render_pass(self.pass, None);
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_descriptor_pool(self.pool, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
            device.destroy_buffer(self.buffer, None);
            device.free_memory(self.memory, None);
            self.color.destroy(device);
            self.depth.destroy(device);
        }
    }
}
