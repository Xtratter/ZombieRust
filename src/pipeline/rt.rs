use super::{Device, Kind, Result, STAGES, View, allocate, create_pipeline, mask::Target, vk};
use crate::trace::Node;
use std::mem::size_of;

const CAPACITY: usize = super::CAPACITY / 3 * 2 + 32;
const COLOR: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
const DEPTH: vk::Format = vk::Format::D16_UNORM;
const BUFFER: u64 = (CAPACITY * size_of::<Node>()) as u64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub power: [u8; 3],
    pub quality: u8,
}
impl Options {
    pub fn enabled(self) -> bool {
        self.power != [0; 3]
    }
    pub fn divider(self) -> u32 {
        #[cfg(test)]
        if self.quality == 3 {
            return 1;
        }
        [5, 4, 3][usize::from(self.quality.min(2))]
    }
    pub(super) fn shader_bits(self) -> u32 {
        u32::from(self.power[0]) << 19
            | u32::from(self.power[1]) << 22
            | u32::from(self.power[2]) << 25
    }
    fn flags(self) -> u32 {
        self.power
            .into_iter()
            .enumerate()
            .fold(0, |flags, (i, v)| flags | (u32::from(v != 0) << i))
    }
}

#[derive(Default)]
pub(super) struct Geometry {
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    static_geometry: Option<(usize, usize)>,
    pub ready: bool,
    pub bytes: u64,
}

impl Geometry {
    pub fn estimate() -> u64 {
        BUFFER
    }
    pub fn setup(
        &mut self,
        device: &Device,
        types: &vk::PhysicalDeviceMemoryProperties,
    ) -> Result<()> {
        unsafe {
            self.buffer = device.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(BUFFER)
                    .usage(vk::BufferUsageFlags::STORAGE_BUFFER),
                None,
            )?;
            let req = device.get_buffer_memory_requirements(self.buffer);
            self.memory = allocate(
                device,
                &types,
                req,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )?;
            device.bind_buffer_memory(self.buffer, self.memory, 0)?;
            self.bytes = req.size;
        }
        Ok(())
    }

    pub fn info(&self) -> vk::DescriptorBufferInfo {
        vk::DescriptorBufferInfo::default()
            .buffer(self.buffer)
            .range(BUFFER)
    }

    pub fn upload(&mut self, device: &Device, geometry: (&[Node], usize)) -> Result<()> {
        let (nodes, fixed) = geometry;
        self.ready = false;
        if fixed == 0 || fixed > nodes.len() || nodes.len() > CAPACITY {
            return Ok(());
        }
        let fingerprint = (nodes.as_ptr() as usize, fixed);
        unsafe {
            let ptr = device
                .map_memory(self.memory, 0, BUFFER, vk::MemoryMapFlags::empty())?
                .cast::<Node>();
            if self.static_geometry != Some(fingerprint) {
                std::ptr::copy_nonoverlapping(nodes.as_ptr(), ptr, fixed);
                self.static_geometry = Some(fingerprint);
            } else {
                ptr.write(nodes[0]);
            }
            std::ptr::copy_nonoverlapping(
                nodes[fixed..].as_ptr(),
                ptr.add(fixed),
                nodes.len() - fixed,
            );
            device.unmap_memory(self.memory);
        }
        self.ready = true;
        Ok(())
    }

    pub fn destroy(&self, device: &Device) {
        unsafe {
            device.destroy_buffer(self.buffer, None);
            device.free_memory(self.memory, None);
        }
    }
}

#[derive(Default)]
pub(super) struct Rays {
    surfaces: [Target; 3],
    depth: Target,
    pub extent: vk::Extent2D,
    pub bytes: u64,
    pub sampler: vk::Sampler,
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    geom: Geometry,
    pass: vk::RenderPass,
    frame: vk::Framebuffer,
    pipeline: vk::Pipeline,
    pub prepare: std::time::Duration,
    pub upload_time: std::time::Duration,
}

impl Rays {
    pub fn views(&self) -> [vk::ImageView; 3] {
        self.surfaces.each_ref().map(|t| t.view)
    }

    pub fn extent(full: vk::Extent2D, q: Options) -> vk::Extent2D {
        let d = q.divider();
        vk::Extent2D {
            width: full.width.div_ceil(d),
            height: full.height.div_ceil(d),
        }
    }

    pub fn setup(
        &mut self,
        device: &Device,
        instance: &ash::Instance,
        gpu: vk::PhysicalDevice,
        extent: vk::Extent2D,
    ) -> Result<()> {
        self.extent = extent;
        unsafe {
            let time = std::time::Instant::now();
            let types = instance.get_physical_device_memory_properties(gpu);
            let format = instance
                .get_physical_device_format_properties(gpu, COLOR)
                .optimal_tiling_features;
            if !format.contains(
                vk::FormatFeatureFlags::COLOR_ATTACHMENT | vk::FormatFeatureFlags::SAMPLED_IMAGE,
            ) {
                return Err(vk::Result::ERROR_FORMAT_NOT_SUPPORTED);
            }
            for target in &mut self.surfaces {
                self.bytes += target.setup(device, &types, extent, true)?;
            }
            self.bytes += self.depth.setup(device, &types, extent, false)?;
            self.geom.setup(device, &types)?;
            self.bytes += self.geom.bytes;
            self.sampler = device.create_sampler(&vk::SamplerCreateInfo::default(), None)?;
            let bindings = [vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_count(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)];
            self.set_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            let push = [vk::PushConstantRange::default()
                .stage_flags(STAGES)
                .size(size_of::<View>() as u32)];
            self.layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&[self.set_layout])
                    .push_constant_ranges(&push),
                None,
            )?;
            let sizes = [vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)];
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
            let buffer = [self.geom.info()];
            device.update_descriptor_sets(
                &[vk::WriteDescriptorSet::default()
                    .dst_set(self.set)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&buffer)],
                &[],
            );
            self.pass = create_pass(device)?;
            let [a, b, c] = self.views();
            self.frame = device.create_framebuffer(
                &vk::FramebufferCreateInfo::default()
                    .render_pass(self.pass)
                    .attachments(&[a, b, c, self.depth.view])
                    .width(extent.width)
                    .height(extent.height)
                    .layers(1),
                None,
            )?;
            self.pipeline = create_pipeline(device, self.pass, self.layout, extent, Kind::Rt)?;
            self.prepare = time.elapsed();
        }
        Ok(())
    }

    pub fn upload(&mut self, device: &Device, geometry: (&[Node], usize)) -> Result<()> {
        let start = std::time::Instant::now();
        self.geom.upload(device, geometry)?;
        self.upload_time = start.elapsed();
        Ok(())
    }

    pub fn record(
        &self,
        device: &Device,
        cmd: vk::CommandBuffer,
        view: &View,
        count: u32,
        options: Options,
        feet_y: f32,
    ) {
        if !self.geom.ready {
            return;
        }
        let mut view = *view;
        view.map[0] = options.flags() as f32;
        view.map[1] = feet_y;
        let zero = vk::ClearValue {
            color: vk::ClearColorValue { float32: [0.; 4] },
        };
        let clear = [
            zero,
            zero,
            zero,
            vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.,
                    stencil: 0,
                },
            },
        ];
        let begin = vk::RenderPassBeginInfo::default()
            .render_pass(self.pass)
            .framebuffer(self.frame)
            .render_area(vk::Rect2D::default().extent(self.extent))
            .clear_values(&clear);
        unsafe {
            device.cmd_begin_render_pass(cmd, &begin, vk::SubpassContents::INLINE);
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.layout,
                0,
                &[self.set],
                &[],
            );
            let bytes =
                std::slice::from_raw_parts(std::ptr::from_ref(&view).cast(), size_of::<View>());
            device.cmd_push_constants(cmd, self.layout, STAGES, 0, bytes);
            device.cmd_draw(cmd, count, 1, 0, 0);
            device.cmd_end_render_pass(cmd);
        }
    }

    pub fn destroy(&mut self, device: &Device) {
        unsafe {
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_framebuffer(self.frame, None);
            device.destroy_render_pass(self.pass, None);
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_descriptor_pool(self.pool, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
            device.destroy_sampler(self.sampler, None);
            self.geom.destroy(device);
            for target in &self.surfaces {
                target.destroy(device);
            }
            self.depth.destroy(device);
        }
    }
}

fn create_pass(device: &Device) -> Result<vk::RenderPass> {
    let color = vk::AttachmentDescription::default()
        .format(COLOR)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL);
    let depth = vk::AttachmentDescription::default()
        .format(DEPTH)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
    let attachments = [color, color, color, depth];
    let colors = [0, 1, 2].map(|i| {
        vk::AttachmentReference::default()
            .attachment(i)
            .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
    });
    let depth_ref = vk::AttachmentReference::default()
        .attachment(3)
        .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
    let sub = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&colors)
        .depth_stencil_attachment(&depth_ref)];
    let deps = [vk::SubpassDependency::default()
        .src_subpass(0)
        .dst_subpass(vk::SUBPASS_EXTERNAL)
        .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
        .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
        .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
        .dst_access_mask(vk::AccessFlags::SHADER_READ)];
    unsafe {
        device.create_render_pass(
            &vk::RenderPassCreateInfo::default()
                .attachments(&attachments)
                .subpasses(&sub)
                .dependencies(&deps),
            None,
        )
    }
}
