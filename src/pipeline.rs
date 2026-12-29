use crate::scene::{Mode, Vertex};
use ash::{Device, vk};
use glam::Mat4;
use std::{io::Cursor, mem::size_of};

type Result<T> = std::result::Result<T, vk::Result>;
pub const CAPACITY: usize = 16384;

#[repr(C)]
struct View {
    matrix: [f32; 16],
    rotation: [f32; 2],
    padding: [f32; 2],
    camera: [f32; 4],
}
const BUFFER_SIZE: u64 = (CAPACITY * size_of::<Vertex>()) as u64;

#[derive(Default)]
pub struct Graphics {
    depth: vk::Image,
    depth_memory: vk::DeviceMemory,
    pub depth_view: vk::ImageView,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    pipeline: vk::Pipeline,
    layout: vk::PipelineLayout,
    uploaded: Option<Mode>,
}

fn allocate(
    device: &Device,
    types: &vk::PhysicalDeviceMemoryProperties,
    req: vk::MemoryRequirements,
    flags: vk::MemoryPropertyFlags,
) -> Result<vk::DeviceMemory> {
    let index = (0..types.memory_type_count)
        .find(|i| {
            req.memory_type_bits & (1 << i) != 0
                && types.memory_types[*i as usize]
                    .property_flags
                    .contains(flags)
        })
        .ok_or(vk::Result::ERROR_FEATURE_NOT_PRESENT)?;
    // Тип памяти выбран из битовой маски конкретного ресурса.
    unsafe {
        device.allocate_memory(
            &vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(index),
            None,
        )
    }
}

impl Graphics {
    pub fn setup(
        &mut self,
        device: &Device,
        types: &vk::PhysicalDeviceMemoryProperties,
        size: vk::Extent2D,
        depth: vk::Format,
        pass: vk::RenderPass,
    ) -> Result<()> {
        // Все созданные handles принадлежат Renderer даже при частичной инициализации.
        unsafe {
            let image = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(depth)
                .extent(vk::Extent3D {
                    width: size.width,
                    height: size.height,
                    depth: 1,
                })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT);
            self.depth = device.create_image(&image, None)?;
            self.depth_memory = allocate(
                device,
                types,
                device.get_image_memory_requirements(self.depth),
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )?;
            device.bind_image_memory(self.depth, self.depth_memory, 0)?;
            let depth_range = vk::ImageSubresourceRange::default()
                .aspect_mask(vk::ImageAspectFlags::DEPTH)
                .layer_count(1)
                .level_count(1);
            let view = vk::ImageViewCreateInfo::default()
                .image(self.depth)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(depth)
                .subresource_range(depth_range);
            self.depth_view = device.create_image_view(&view, None)?;
            let buffer = vk::BufferCreateInfo::default()
                .usage(vk::BufferUsageFlags::VERTEX_BUFFER)
                .size(BUFFER_SIZE);
            self.buffer = device.create_buffer(&buffer, None)?;
            self.memory = allocate(
                device,
                types,
                device.get_buffer_memory_requirements(self.buffer),
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )?;
            device.bind_buffer_memory(self.buffer, self.memory, 0)?;
            let push = [vk::PushConstantRange::default()
                .stage_flags(vk::ShaderStageFlags::VERTEX)
                .size(size_of::<View>() as u32)];
            self.layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&push),
                None,
            )?;
            self.pipeline = create_pipeline(device, pass, self.layout, size)?;
        }
        Ok(())
    }

    pub fn upload(
        &mut self,
        device: &Device,
        vertices: &[Vertex],
        mode: Mode,
        static_count: usize,
    ) -> Result<()> {
        if vertices.len() > CAPACITY {
            return Err(vk::Result::ERROR_OUT_OF_HOST_MEMORY);
        }
        // Fence прошлого кадра уже сигнализирован. HOST_COHERENT позволяет
        // передать записанные данные через последующий submit без flush.
        unsafe {
            let dst =
                device.map_memory(self.memory, 0, BUFFER_SIZE, vk::MemoryMapFlags::empty())?;
            let start = if self.uploaded == Some(mode) {
                static_count
            } else {
                0
            };
            let update = &vertices[start..];
            std::ptr::copy_nonoverlapping(
                update.as_ptr(),
                dst.cast::<Vertex>().add(start),
                update.len(),
            );
            device.unmap_memory(self.memory);
            self.uploaded = Some(mode);
        }
        Ok(())
    }

    pub fn record(
        &self,
        device: &Device,
        cmd: vk::CommandBuffer,
        matrix: Mat4,
        rotation: [f32; 2],
        camera: [f32; 4],
        count: u32,
    ) {
        let data = View {
            matrix: matrix.to_cols_array(),
            rotation,
            padding: [0.; 2],
            camera,
        };
        // View содержит только плотно упакованные f32. Вершины уже загружены.
        unsafe {
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            device.cmd_bind_vertex_buffers(cmd, 0, &[self.buffer], &[0]);
            let bytes =
                std::slice::from_raw_parts(std::ptr::from_ref(&data).cast(), size_of::<View>());
            device.cmd_push_constants(cmd, self.layout, vk::ShaderStageFlags::VERTEX, 0, bytes);
            device.cmd_draw(cmd, count, 1, 0, 0);
        }
    }

    pub fn destroy(&self, device: &Device) {
        // Вызывается после device_wait_idle и уничтожения framebuffer.
        unsafe {
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_buffer(self.buffer, None);
            device.free_memory(self.memory, None);
            device.destroy_image_view(self.depth_view, None);
            device.destroy_image(self.depth, None);
            device.free_memory(self.depth_memory, None);
        }
    }
}

fn shader(device: &Device, binary: &[u8]) -> Result<vk::ShaderModule> {
    let code = ash::util::read_spv(&mut Cursor::new(binary))
        .map_err(|_| vk::Result::ERROR_INITIALIZATION_FAILED)?;
    // read_spv возвращает выровненные слова, действительные до окончания вызова.
    unsafe { device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None) }
}

fn create_pipeline(
    device: &Device,
    pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    extent: vk::Extent2D,
) -> Result<vk::Pipeline> {
    let vertex = shader(
        device,
        include_bytes!(concat!(env!("OUT_DIR"), "/course.vert.spv")),
    )?;
    let fragment = shader(
        device,
        include_bytes!(concat!(env!("OUT_DIR"), "/course.frag.spv")),
    );
    // Оба модуля нужны только при создании pipeline.
    unsafe {
        let fragment = match fragment {
            Ok(module) => module,
            Err(error) => {
                device.destroy_shader_module(vertex, None);
                return Err(error);
            }
        };
        let stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(vertex)
                .name(c"main"),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(fragment)
                .name(c"main"),
        ];
        let bindings = [vk::VertexInputBindingDescription::default()
            .binding(0)
            .stride(size_of::<Vertex>() as u32)];
        let attributes = [0, 1, 2, 3].map(|i| {
            vk::VertexInputAttributeDescription::default()
                .location(i)
                .binding(0)
                .format(if i == 3 {
                    vk::Format::R32_UINT
                } else {
                    vk::Format::R32G32B32_SFLOAT
                })
                .offset(i * 12)
        });
        let input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&bindings)
            .vertex_attribute_descriptions(&attributes);
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let views = [vk::Viewport::default()
            .width(extent.width as f32)
            .height(extent.height as f32)
            .max_depth(1.)];
        let scissors = [vk::Rect2D::default().extent(extent)];
        let viewport = vk::PipelineViewportStateCreateInfo::default()
            .viewports(&views)
            .scissors(&scissors);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::NONE)
            .line_width(1.);
        let multisample = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(true)
            .depth_write_enable(true)
            .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
        let writes = [vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(true)
            .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ZERO)
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&writes);
        let create = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&input)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .layout(layout)
            .render_pass(pass);
        let result = device.create_graphics_pipelines(vk::PipelineCache::null(), &[create], None);
        device.destroy_shader_module(vertex, None);
        device.destroy_shader_module(fragment, None);
        match result {
            Ok(pipelines) => Ok(pipelines[0]),
            Err((pipelines, error)) => {
                for pipeline in pipelines {
                    device.destroy_pipeline(pipeline, None);
                }
                Err(error)
            }
        }
    }
}

#[test]
fn shader_headers_and_vertex_layout() {
    assert_eq!(size_of::<Vertex>(), 40);
    assert_eq!(size_of::<View>(), 96);
    assert_eq!(std::mem::offset_of!(View, camera), 80);
    assert_eq!(std::mem::offset_of!(View, rotation), 64);
    for binary in [
        include_bytes!(concat!(env!("OUT_DIR"), "/course.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/course.frag.spv")).as_slice(),
    ] {
        let words = ash::util::read_spv(&mut Cursor::new(binary)).unwrap();
        assert_eq!(words[0], 0x07230203);
        assert!(words[1] <= 0x00010300);
        println!("SPIR-V version {:#x} words={}", words[1], words.len());
    }
}
