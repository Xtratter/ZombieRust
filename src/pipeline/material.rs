use super::{Device, Kind, Result, STAGES, View, allocate, create_material_pipeline, vk};
use std::mem::size_of;

const SIDE: usize = 128;
const LEVELS: u32 = SIDE.ilog2() + 1;
const FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;

// Один периодический набор данных. Каналы: две производные высоты,
// вариация шероховатости и затемнение пор. Для mip усредняются сами данные.
fn tile() -> Vec<u8> {
    let mut seed = 0x510a_73d3u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 24) as u8
    };
    let height: Vec<_> = (0..SIDE * SIDE)
        .map(|_| {
            let value = noise();
            if value < 13 { 16 } else { 107 + value / 6 }
        })
        .collect();
    let at = |x: usize, y: usize| height[(y % SIDE) * SIDE + x % SIDE] as i32;
    let mut bytes = Vec::with_capacity(SIDE * SIDE * 6);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let dx = at(x + SIDE - 1, y) - at(x + 1, y);
            let dy = at(x, y + SIDE - 1) - at(x, y + 1);
            bytes.extend_from_slice(&[(128 + dx) as u8, (128 + dy) as u8, noise(), at(x, y) as u8]);
        }
    }
    mips(&mut bytes, SIDE);
    bytes
}

pub(super) fn mips(bytes: &mut Vec<u8>, mut size: usize) {
    while size > 1 {
        let start = bytes.len() - size * size * 4;
        for y in (0..size).step_by(2) {
            for x in (0..size).step_by(2) {
                for channel in 0..4 {
                    let a = start + (y * size + x) * 4 + channel;
                    let b = a + size * 4;
                    let sum = bytes[a] as u16
                        + bytes[a + 4] as u16
                        + bytes[b] as u16
                        + bytes[b + 4] as u16;
                    bytes.push(((sum + 2) / 4) as u8);
                }
            }
        }
        size /= 2;
    }
}

fn range() -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .level_count(LEVELS)
        .layer_count(1)
}

#[derive(Default)]
pub(super) struct Staging {
    pool: vk::CommandPool,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
}

impl Staging {
    pub(super) fn upload(
        &mut self,
        device: &Device,
        types: &vk::PhysicalDeviceMemoryProperties,
        queue: vk::Queue,
        family: u32,
        image: vk::Image,
        edge: usize,
        layers: u32,
        levels: u32,
        stride: u32,
        bytes: &[u8],
    ) -> Result<()> {
        let size = bytes.len() as u64;
        // Только при создании renderer. Очередь завершается до освобождения staging.
        unsafe {
            self.buffer = device.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(size)
                    .usage(vk::BufferUsageFlags::TRANSFER_SRC),
                None,
            )?;
            self.memory = allocate(
                device,
                types,
                device.get_buffer_memory_requirements(self.buffer),
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )?;
            device.bind_buffer_memory(self.buffer, self.memory, 0)?;
            let ptr = device.map_memory(self.memory, 0, size, vk::MemoryMapFlags::empty())?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast(), bytes.len());
            device.unmap_memory(self.memory);
            self.pool = device.create_command_pool(
                &vk::CommandPoolCreateInfo::default().queue_family_index(family),
                None,
            )?;
            let commands = device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(self.pool)
                    .command_buffer_count(1),
            )?;
            let cmd = commands[0];
            device.begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            let barrier = vk::ImageMemoryBarrier::default()
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(image)
                .subresource_range(range().level_count(levels).layer_count(layers));
            let transfer = vk::ImageLayout::TRANSFER_DST_OPTIMAL;
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[barrier
                    .old_layout(vk::ImageLayout::UNDEFINED)
                    .new_layout(transfer)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)],
            );
            let mut offset = 0;
            let mut regions = Vec::with_capacity(levels as usize);
            for index in 0..levels * layers {
                let level = index % levels;
                let edge = (edge as u32) >> level;
                let layer = vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .mip_level(level)
                    .base_array_layer(index / levels)
                    .layer_count(1);
                regions.push(
                    vk::BufferImageCopy::default()
                        .buffer_offset(offset)
                        .image_subresource(layer)
                        .image_extent(vk::Extent3D {
                            width: edge,
                            height: edge,
                            depth: 1,
                        }),
                );
                offset += u64::from(edge * edge * stride);
            }
            debug_assert_eq!(offset, size);
            device.cmd_copy_buffer_to_image(cmd, self.buffer, image, transfer, &regions);
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[barrier
                    .old_layout(transfer)
                    .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ)],
            );
            device.end_command_buffer(cmd)?;
            device.queue_submit(
                queue,
                &[vk::SubmitInfo::default().command_buffers(&commands)],
                vk::Fence::null(),
            )?;
            device.queue_wait_idle(queue)
        }
    }

    pub(super) fn destroy(&self, device: &Device) {
        unsafe {
            device.destroy_command_pool(self.pool, None);
            device.destroy_buffer(self.buffer, None);
            device.free_memory(self.memory, None);
        }
    }
}

#[derive(Default)]
pub(super) struct Materials {
    surfaces: Texture,
    cube: Texture,
    pub indirect: Texture,
    pub indirect_time: std::time::Duration,
    pub local: Texture,
    pub local_error: Option<vk::Result>,
    pub local_time: std::time::Duration,
    pub local_side: usize,
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    sampler: vk::Sampler,
    pool: vk::DescriptorPool,
    set_layout: vk::DescriptorSetLayout,
    empty: vk::DescriptorSetLayout,
    pub set: vk::DescriptorSet,
    pub bytes: u64,
    pub layout: vk::PipelineLayout,
    pub pipelines: [vk::Pipeline; 2],
    pub effects: u32,
    wear_image: vk::Image,
    wear_memory: vk::DeviceMemory,
    wear_view: vk::ImageView,
}

impl Materials {
    pub fn setup(
        &mut self,
        device: &Device,
        types: &vk::PhysicalDeviceMemoryProperties,
        queue: vk::Queue,
        family: u32,
    ) -> Result<()> {
        unsafe {
            self.image = device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(FORMAT)
                    .extent(vk::Extent3D {
                        width: SIDE as u32,
                        height: SIDE as u32,
                        depth: 1,
                    })
                    .mip_levels(LEVELS)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST),
                None,
            )?;
            let req = device.get_image_memory_requirements(self.image);
            self.bytes = req.size;
            self.memory = allocate(device, types, req, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
            device.bind_image_memory(self.image, self.memory, 0)?;
            let mut staging = Staging::default();
            let result = staging.upload(
                device,
                types,
                queue,
                family,
                self.image,
                SIDE,
                1,
                LEVELS,
                4,
                &tile(),
            );
            staging.destroy(device);
            result?;
            self.view = device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(self.image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(FORMAT)
                    .subresource_range(range()),
                None,
            )?;
            self.wear_image = device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(FORMAT)
                    .extent(vk::Extent3D {
                        width: 256,
                        height: 256,
                        depth: 1,
                    })
                    .mip_levels(9)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST),
                None,
            )?;
            let req = device.get_image_memory_requirements(self.wear_image);
            self.bytes += req.size;
            self.wear_memory = allocate(device, types, req, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
            device.bind_image_memory(self.wear_image, self.wear_memory, 0)?;
            let mut staging = Staging::default();
            let result = staging.upload(
                device,
                types,
                queue,
                family,
                self.wear_image,
                256,
                1,
                9,
                4,
                &super::wear::map(),
            );
            staging.destroy(device);
            result?;
            self.wear_view = device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(self.wear_image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(FORMAT)
                    .subresource_range(range().level_count(9)),
                None,
            )?;
            self.surfaces.setup(
                device,
                types,
                queue,
                family,
                256,
                super::wear::LAYERS,
                false,
                &super::wear::surfaces(),
            )?;
            self.cube.setup(
                device,
                types,
                queue,
                family,
                super::environment::SIDE,
                6,
                true,
                &super::environment::bake(),
            )?;
            let begin = std::time::Instant::now();
            self.indirect.setup(
                device,
                types,
                queue,
                family,
                super::lighting::SIDE,
                1,
                false,
                &super::lighting::bake(),
            )?;
            self.indirect_time = begin.elapsed();
            self.bytes += self.surfaces.bytes + self.cube.bytes + self.indirect.bytes;
            let begin = std::time::Instant::now();
            let (side, bytes) = super::environment::workshop();
            self.local_side = side;
            if let Err(error) = self
                .local
                .setup(device, types, queue, family, side, 6, true, bytes)
            {
                self.local.destroy(device);
                self.local = Texture::default();
                self.local_error = Some(error);
            }
            self.local_time = begin.elapsed();
            self.bytes += self.local.bytes;
            self.sampler = device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                    .max_lod(8.),
                None,
            )?;
            self.empty = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default(),
                None,
            )?;
            let mut binding = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(|index| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(index)
                    .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT)
            });
            binding[6].descriptor_type = vk::DescriptorType::UNIFORM_BUFFER;
            self.set_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&binding),
                None,
            )?;
            let sizes = [
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                    .descriptor_count(9),
                vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::UNIFORM_BUFFER)
                    .descriptor_count(1),
            ];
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
            let data = [
                self.view,
                self.wear_view,
                self.surfaces.view,
                self.cube.view,
                if self.local_error.is_some() {
                    self.cube.view
                } else {
                    self.local.view
                },
                self.indirect.view,
            ]
            .map(|view| {
                vk::DescriptorImageInfo::default()
                    .sampler(self.sampler)
                    .image_view(view)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            });
            let writes = [0, 1, 2, 3, 4, 5].map(|index| {
                vk::WriteDescriptorSet::default()
                    .dst_set(self.set)
                    .dst_binding(index)
                    .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                    .image_info(&data[index as usize..=index as usize])
            });
            device.update_descriptor_sets(&writes, &[]);
        }
        self.bind_rays(device, None);
        Ok(())
    }

    pub fn bind_rays(&self, device: &Device, rays: Option<&super::rt::Rays>) {
        let (views, sampler) =
            rays.map_or(([self.view; 3], self.sampler), |r| (r.views(), r.sampler));
        let infos = views.map(|view| {
            vk::DescriptorImageInfo::default()
                .image_view(view)
                .sampler(sampler)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
        });
        let writes = [0, 1, 2].map(|i| {
            vk::WriteDescriptorSet::default()
                .dst_set(self.set)
                .dst_binding(7 + i)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&infos[i as usize..=i as usize])
        });
        unsafe {
            device.update_descriptor_sets(&writes, &[]);
        }
    }

    pub fn bind_soles(&self, device: &Device, buffer: vk::Buffer) {
        let info = [vk::DescriptorBufferInfo::default()
            .buffer(buffer)
            .offset(super::SOLES_OFFSET)
            .range(super::SOLES_SIZE)];
        let write = vk::WriteDescriptorSet::default()
            .dst_set(self.set)
            .dst_binding(6)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .buffer_info(&info);
        unsafe { device.update_descriptor_sets(&[write], &[]) };
    }

    pub fn configure(
        &mut self,
        device: &Device,
        pass: vk::RenderPass,
        extent: vk::Extent2D,
        map: Option<&super::shadow::Map>,
        kind: Kind,
        effects: u32,
    ) -> Result<()> {
        self.clear(device);
        let layouts = [
            map.map_or(self.empty, |m| m.set_layout),
            map.and_then(|m| m.mask.as_ref())
                .map_or(self.empty, |m| m.set_layout),
            self.set_layout,
        ];
        let push = [vk::PushConstantRange::default()
            .stage_flags(STAGES)
            .size(size_of::<View>() as u32)];
        self.layout = unsafe {
            device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&layouts)
                    .push_constant_ranges(&push),
                None,
            )?
        };
        for normals in [false, true] {
            self.pipelines[normals as usize] = create_material_pipeline(
                device,
                pass,
                self.layout,
                extent,
                kind,
                Some(normals),
                if kind == Kind::Adaptive {
                    effects | 80
                } else {
                    effects | 16
                },
            )?;
        }
        self.effects = effects;
        Ok(())
    }

    pub fn clear(&mut self, device: &Device) {
        unsafe {
            for pipeline in self.pipelines {
                device.destroy_pipeline(pipeline, None);
            }
            device.destroy_pipeline_layout(self.layout, None);
        }
        self.pipelines = Default::default();
        self.layout = vk::PipelineLayout::null();
    }

    pub fn destroy(&mut self, device: &Device) {
        self.clear(device);
        unsafe {
            device.destroy_descriptor_pool(self.pool, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
            device.destroy_descriptor_set_layout(self.empty, None);
            device.destroy_sampler(self.sampler, None);
            self.surfaces.destroy(device);
            self.cube.destroy(device);
            self.indirect.destroy(device);
            self.local.destroy(device);
            device.destroy_image_view(self.wear_view, None);
            device.destroy_image(self.wear_image, None);
            device.free_memory(self.wear_memory, None);
            device.destroy_image_view(self.view, None);
            device.destroy_image(self.image, None);
            device.free_memory(self.memory, None);
        }
    }
}

#[test]
fn periodic_data_and_mips() {
    let data = tile();
    assert_eq!(data, tile());
    assert_eq!(data.len(), 87380);
    assert_eq!(LEVELS, 8);
    let last = &data[data.len() - 4..];
    assert!(last[0].abs_diff(128) <= 4 && last[1].abs_diff(128) <= 4);
    assert!(data[..SIDE * SIDE * 4].chunks_exact(4).any(|p| p[3] < 20));
}

#[test]
fn srgb_round_trip_and_breakpoints() {
    let decode = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let encode = |v: f32| {
        if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        }
    };
    assert!((decode(0.5) - 0.21404114).abs() < 0.000001);
    for v in (0..=255).map(|i| i as f32 / 255.).chain([0.04045, 0.04046]) {
        assert!((encode(decode(v)) - v).abs() < 0.00001);
    }
}

#[test]
fn ggx_smith_schlick_limits() {
    let response = |rough: f32, metal: f32, nv: f32, nl: f32, nh: f32, vh: f32| {
        let alpha2 = rough.clamp(0.22, 1.).powi(4);
        let nv = nv.max(0.001);
        let d = nh * nh * (alpha2 - 1.) + 1.;
        let ggx = alpha2 / (d * d).max(0.000001);
        let smith = 0.5
            / (nl * (nv * nv * (1. - alpha2) + alpha2).sqrt()
                + nv * (nl * nl * (1. - alpha2) + alpha2).sqrt())
            .max(0.0001);
        let f0 = 0.04 * (1. - metal) + 0.65 * metal;
        let f = f0 + (1. - f0) * (1. - vh).powi(5);
        let diffuse = (1. - f) * (1. - metal) * 0.65;
        let light = (diffuse + f * ggx * smith) * nl;
        assert!(light.is_finite() && light >= 0.);
        assert!(diffuse + f <= 1. && (metal != 1. || diffuse == 0.));
        light
    };
    for rough in [0., 0.22, 0.29, 0.82, 1.] {
        for metal in [0., 0.5, 1.] {
            for angle in [0., 0.000001, 0.1, 0.5, 1.] {
                response(rough, metal, angle, angle, angle, angle);
                assert_eq!(response(rough, metal, angle, 0., 0., 0.), 0.);
            }
        }
    }
    assert!(response(0.29, 0., 1., 1., 1., 1.) > response(0.82, 0., 1., 1., 1., 1.));
}

#[derive(Default)]
pub(super) struct Texture {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    pub bytes: u64,
}

impl Texture {
    fn setup(
        &mut self,
        device: &Device,
        types: &vk::PhysicalDeviceMemoryProperties,
        queue: vk::Queue,
        family: u32,
        side: usize,
        layers: u32,
        cube: bool,
        bytes: &[u8],
    ) -> Result<()> {
        let levels = side.ilog2() + 1;
        unsafe {
            self.image = device.create_image(
                &vk::ImageCreateInfo::default()
                    .flags(if cube {
                        vk::ImageCreateFlags::CUBE_COMPATIBLE
                    } else {
                        vk::ImageCreateFlags::empty()
                    })
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(FORMAT)
                    .extent(vk::Extent3D {
                        width: side as u32,
                        height: side as u32,
                        depth: 1,
                    })
                    .mip_levels(levels)
                    .array_layers(layers)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST),
                None,
            )?;
            let req = device.get_image_memory_requirements(self.image);
            self.bytes = req.size;
            self.memory = allocate(device, types, req, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
            device.bind_image_memory(self.image, self.memory, 0)?;
            let mut staging = Staging::default();
            let result = staging.upload(
                device, types, queue, family, self.image, side, layers, levels, 4, bytes,
            );
            staging.destroy(device);
            result?;
            self.view = device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(self.image)
                    .view_type(if cube {
                        vk::ImageViewType::CUBE
                    } else {
                        vk::ImageViewType::TYPE_2D_ARRAY
                    })
                    .format(FORMAT)
                    .subresource_range(range().level_count(levels).layer_count(layers)),
                None,
            )?;
        }
        Ok(())
    }

    fn destroy(&self, device: &Device) {
        unsafe {
            device.destroy_image_view(self.view, None);
            device.destroy_image(self.image, None);
            device.free_memory(self.memory, None);
        }
    }
}
