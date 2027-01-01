use super::{Device, Kind, Result, View, allocate, create_pipeline, rt, shader, vk};
use crate::trace::Node;
use glam::Mat4;
use std::{cell::Cell, mem::size_of};

const STAGES: vk::ShaderStageFlags = vk::ShaderStageFlags::from_raw(
    vk::ShaderStageFlags::COMPUTE.as_raw() | vk::ShaderStageFlags::FRAGMENT.as_raw(),
);
const GROUP: u32 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub enabled: bool,
    pub frozen: bool,
    pub denoise: bool,
    pub accumulate: bool,
    pub pixels: bool,
    pub resolution: u8,
    pub samples: u8,
    pub bounces: u8,
    pub limit: u8,
    pub reset: u32,
}

impl Options {
    pub fn divider(self) -> u32 {
        [16, 12, 8][usize::from(self.resolution.min(2))]
    }

    pub fn spp(self) -> u32 {
        1 << self.samples.min(1)
    }

    pub fn depth(self) -> u32 {
        1 + u32::from(self.bounces.min(2))
    }

    pub fn cap(self) -> u32 {
        [8, 32, 64][usize::from(self.limit.min(2))]
    }

    fn extent(self, full: vk::Extent2D) -> vk::Extent2D {
        let d = self.divider();
        vk::Extent2D {
            width: full.width.div_ceil(d),
            height: full.height.div_ceil(d),
        }
    }

    fn flags(self) -> u32 {
        u32::from(self.denoise) | (u32::from(self.pixels) << 1)
    }

    fn integrator(self) -> [u32; 5] {
        [
            self.depth(),
            self.spp(),
            self.cap(),
            self.reset,
            u32::from(self.accumulate),
        ]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct History {
    signature: u64,
    spp: u32,
    serial: u32,
    filtered: bool,
    passes: [u32; 2],
}

impl History {
    fn next(&mut self, signature: u64, options: Options) -> (u32, u32, bool, u32) {
        if self.signature != signature || !options.accumulate {
            self.signature = signature;
            self.spp = 0;
            self.filtered = false;
        }
        let start = self.spp;
        let count = if options.accumulate {
            options.spp().min(options.cap().saturating_sub(start))
        } else {
            options.spp()
        };
        if count != 0 {
            self.spp += count;
            self.passes[0] += 1;
            self.filtered = false;
            if start == 0 {
                self.serial = self.serial.wrapping_add(1) & 0x00ff_ffff;
            }
        }
        let filter = options.denoise && !self.filtered;
        if filter {
            self.filtered = true;
            self.passes[1] += 1;
        }
        (start, count, filter, self.serial)
    }
}

#[derive(Default)]
struct Buffer {
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    bytes: u64,
}

impl Buffer {
    fn setup(
        &mut self,
        device: &Device,
        types: &vk::PhysicalDeviceMemoryProperties,
        size: u64,
        flags: vk::BufferUsageFlags,
        placement: vk::MemoryPropertyFlags,
    ) -> Result<()> {
        unsafe {
            self.buffer = device.create_buffer(
                &vk::BufferCreateInfo::default().size(size).usage(flags),
                None,
            )?;
            let req = device.get_buffer_memory_requirements(self.buffer);
            self.memory = allocate(device, types, req, placement)?;
            device.bind_buffer_memory(self.buffer, self.memory, 0)?;
            self.bytes = req.size;
        }
        Ok(())
    }

    #[cfg(test)]
    fn read<T: Copy>(&self, device: &Device, count: usize) -> Result<Vec<T>> {
        unsafe {
            let ptr = device.map_memory(
                self.memory,
                0,
                (count * size_of::<T>()) as u64,
                vk::MemoryMapFlags::empty(),
            )?;
            let data = std::slice::from_raw_parts(ptr.cast::<T>(), count).to_vec();
            device.unmap_memory(self.memory);
            Ok(data)
        }
    }

    fn destroy(&self, device: &Device) {
        unsafe {
            device.destroy_buffer(self.buffer, None);
            device.free_memory(self.memory, None);
        }
    }
}

#[derive(Default)]
pub(super) struct Tracer {
    extent: vk::Extent2D,
    geom: rt::Geometry,
    raw: Buffer,
    filtered: Buffer,
    counters: Buffer,
    pass: vk::RenderPass,
    full: vk::Extent2D,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    trace: vk::Pipeline,
    denoise: vk::Pipeline,
    display: vk::Pipeline,
    history: Cell<History>,
    geometry_key: u64,
    last_counts: [u32; 2],
}

const HOST: vk::MemoryPropertyFlags = vk::MemoryPropertyFlags::from_raw(
    vk::MemoryPropertyFlags::HOST_VISIBLE.as_raw()
        | vk::MemoryPropertyFlags::HOST_COHERENT.as_raw(),
);

impl Tracer {
    pub fn fits(&self, pass: vk::RenderPass, full: vk::Extent2D, options: Options) -> bool {
        self.pass == pass && self.full == full && self.extent == options.extent(full)
    }

    pub fn setup(
        &mut self,
        device: &Device,
        types: &vk::PhysicalDeviceMemoryProperties,
        pass: vk::RenderPass,
        full: vk::Extent2D,
        options: Options,
    ) -> Result<()> {
        self.pass = pass;
        self.full = full;
        self.extent = options.extent(full);
        let pixels = u64::from(self.extent.width) * u64::from(self.extent.height);
        let storage = vk::BufferUsageFlags::STORAGE_BUFFER;
        self.geom.setup(device, types)?;
        self.raw.setup(
            device,
            types,
            pixels * 32,
            storage,
            if cfg!(test) {
                HOST
            } else {
                vk::MemoryPropertyFlags::DEVICE_LOCAL
            },
        )?;
        self.filtered.setup(
            device,
            types,
            pixels * 16,
            storage,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        )?;
        self.counters.setup(
            device,
            types,
            8,
            storage | vk::BufferUsageFlags::TRANSFER_DST,
            HOST,
        )?;
        unsafe {
            let bindings = [0, 1, 2, 3].map(|i| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(i)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .descriptor_count(1)
                    .stage_flags(if i == 0 || i == 3 {
                        vk::ShaderStageFlags::COMPUTE
                    } else {
                        STAGES
                    })
            });
            self.set_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            let ranges = [vk::PushConstantRange::default()
                .stage_flags(STAGES)
                .size(size_of::<View>() as u32)];
            self.layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&[self.set_layout])
                    .push_constant_ranges(&ranges),
                None,
            )?;
            let sizes = [vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(4)];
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
            let infos = [
                self.geom.info(),
                vk::DescriptorBufferInfo::default()
                    .buffer(self.raw.buffer)
                    .range(pixels * 32),
                vk::DescriptorBufferInfo::default()
                    .buffer(self.filtered.buffer)
                    .range(pixels * 16),
                vk::DescriptorBufferInfo::default()
                    .buffer(self.counters.buffer)
                    .range(8),
            ];
            let writes = [0, 1, 2, 3].map(|i| {
                vk::WriteDescriptorSet::default()
                    .dst_set(self.set)
                    .dst_binding(i)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&infos[i as usize..i as usize + 1])
            });
            device.update_descriptor_sets(&writes, &[]);
        }
        self.trace = self.compute(
            device,
            include_bytes!(concat!(env!("OUT_DIR"), "/pt.comp.spv")),
        )?;
        self.denoise = self.compute(
            device,
            include_bytes!(concat!(env!("OUT_DIR"), "/pt_denoise.comp.spv")),
        )?;
        self.display = create_pipeline(device, pass, self.layout, full, Kind::PathDisplay)?;
        Ok(())
    }

    fn compute(&self, device: &Device, bytes: &[u8]) -> Result<vk::Pipeline> {
        let module = shader(device, bytes)?;
        unsafe {
            let stage = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(module)
                .name(c"main");
            let result = device.create_compute_pipelines(
                vk::PipelineCache::null(),
                &[vk::ComputePipelineCreateInfo::default()
                    .layout(self.layout)
                    .stage(stage)],
                None,
            );
            device.destroy_shader_module(module, None);
            match result {
                Ok(pipelines) => Ok(pipelines[0]),
                Err((partial, error)) => {
                    for pipeline in partial {
                        device.destroy_pipeline(pipeline, None);
                    }
                    Err(error)
                }
            }
        }
    }

    pub fn upload(&mut self, device: &Device, geometry: (&[Node], usize)) -> Result<()> {
        if self.history.get().passes[0] != 0 {
            unsafe {
                let ptr =
                    device.map_memory(self.counters.memory, 0, 8, vk::MemoryMapFlags::empty())?;
                self.last_counts = ptr.cast::<[u32; 2]>().read();
                device.unmap_memory(self.counters.memory);
            }
        }
        self.geom.upload(device, geometry)?;
        if self.geom.ready {
            self.geometry_key = geometry_signature(geometry);
        }
        Ok(())
    }

    pub fn ready(&self) -> bool {
        self.geom.ready
    }

    pub fn status(&self, options: Options) -> String {
        let history = self.history.get();
        format!(
            "PT {}×{} / {} spp\nОтражения {}/{} / лучей {}\n{} КиБ / проходы {}/{}",
            self.extent.width,
            self.extent.height,
            history.spp,
            self.last_counts[1],
            options.depth(),
            self.last_counts[0],
            (self.geom.bytes + self.raw.bytes + self.filtered.bytes + self.counters.bytes) / 1024,
            history.passes[0],
            history.passes[1]
        )
    }

    #[cfg(test)]
    pub fn probe_seed(&self, seed: u32) {
        self.history.set(History {
            serial: seed,
            ..History::default()
        });
    }

    #[cfg(test)]
    pub fn probe_counts(&self, device: &Device) -> Vec<u32> {
        self.counters.read(device, 2).unwrap()
    }

    #[cfg(test)]
    pub fn diagnostics(&self, device: &Device) -> (u32, [u32; 2], Vec<[f32; 8]>) {
        let history = self.history.get();
        let pixels = self
            .raw
            .read::<[f32; 8]>(device, (self.extent.width * self.extent.height) as usize)
            .unwrap();
        (history.spp, history.passes, pixels)
    }

    pub fn record(
        &self,
        device: &Device,
        cmd: vk::CommandBuffer,
        view: &View,
        options: Options,
    ) -> View {
        let mut history = self.history.get();
        let (start, count, filter, serial) =
            history.next(view_signature(view, options, self.geometry_key), options);
        self.history.set(history);
        let mut data = *view;
        data.transform_for_pt();
        data.focus = [options.depth() as f32, serial as f32];
        data.sun[3] = options.flags() as f32;
        data.map = [
            self.extent.width as f32,
            self.extent.height as f32,
            start as f32,
            count as f32,
        ];
        let bytes = |data: &View| unsafe {
            std::slice::from_raw_parts(std::ptr::from_ref(data).cast::<u8>(), size_of::<View>())
        };
        unsafe {
            if count != 0 || filter {
                device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::COMPUTE,
                    self.layout,
                    0,
                    &[self.set],
                    &[],
                );
                device.cmd_push_constants(cmd, self.layout, STAGES, 0, bytes(&data));
            }
            if count != 0 {
                device.cmd_fill_buffer(cmd, self.counters.buffer, 0, 8, 0);
                let transfer = [vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE)];
                device.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::DependencyFlags::empty(),
                    &transfer,
                    &[],
                    &[],
                );
                self.dispatch(device, cmd, self.trace);
                Self::barrier(device, cmd);
            }
            if filter {
                self.dispatch(device, cmd, self.denoise);
                Self::barrier(device, cmd);
            }
        }
        data.focus = [self.full.width as f32, self.full.height as f32];
        data
    }

    unsafe fn dispatch(&self, device: &Device, cmd: vk::CommandBuffer, pipeline: vk::Pipeline) {
        unsafe {
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, pipeline);
            device.cmd_dispatch(
                cmd,
                self.extent.width.div_ceil(GROUP),
                self.extent.height.div_ceil(GROUP),
                1,
            );
        }
    }

    unsafe fn barrier(device: &Device, cmd: vk::CommandBuffer) {
        let sync = [vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
            .dst_access_mask(
                vk::AccessFlags::SHADER_READ
                    | vk::AccessFlags::SHADER_WRITE
                    | vk::AccessFlags::HOST_READ,
            )];
        unsafe {
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER
                    | vk::PipelineStageFlags::FRAGMENT_SHADER
                    | vk::PipelineStageFlags::HOST,
                vk::DependencyFlags::empty(),
                &sync,
                &[],
                &[],
            );
        }
    }

    pub fn display(&self, device: &Device, cmd: vk::CommandBuffer, view: &View) {
        unsafe {
            let bytes = std::slice::from_raw_parts(
                std::ptr::from_ref(view).cast::<u8>(),
                size_of::<View>(),
            );
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.display);
            device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.layout,
                0,
                &[self.set],
                &[],
            );
            device.cmd_push_constants(cmd, self.layout, STAGES, 0, bytes);
            device.cmd_draw(cmd, 3, 1, 0, 0);
        }
    }

    pub fn destroy(&mut self, device: &Device) {
        unsafe {
            device.destroy_pipeline(self.display, None);
            device.destroy_pipeline(self.denoise, None);
            device.destroy_pipeline(self.trace, None);
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_descriptor_pool(self.pool, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
        }
        self.counters.destroy(device);
        self.filtered.destroy(device);
        self.raw.destroy(device);
        self.geom.destroy(device);
    }
}

impl View {
    fn transform_for_pt(&mut self) {
        self.matrix = Mat4::from_cols_array(&self.matrix)
            .inverse()
            .to_cols_array();
    }
}

fn geometry_signature((nodes, fixed): (&[Node], usize)) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    nodes.as_ptr().hash(&mut hasher);
    fixed.hash(&mut hasher);
    for node in &nodes[fixed..] {
        let bytes = unsafe {
            std::slice::from_raw_parts(std::ptr::from_ref(node).cast::<u8>(), size_of::<Node>())
        };
        hasher.write(bytes);
    }
    hasher.finish()
}

fn view_signature(view: &View, options: Options, geometry: u64) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    geometry.hash(&mut hasher);
    options.integrator().hash(&mut hasher);
    for value in view
        .matrix
        .into_iter()
        .chain(view.rotation)
        .chain(view.camera)
        .chain(view.sun)
    {
        value.to_bits().hash(&mut hasher);
    }
    hasher.finish()
}

#[test]
fn history_bypasses_filter_and_resets_independently() {
    let mut h = History::default();
    let mut o = Options {
        accumulate: true,
        ..Options::default()
    };
    assert_eq!(h.next(1, o), (0, 1, false, 1));
    assert_eq!(h.next(1, o), (1, 1, false, 1));
    o.denoise = true;
    for _ in 2..8 {
        assert!(h.next(1, o).2);
    }
    assert_eq!(h.next(1, o), (8, 0, false, 1));
    o.denoise = false;
    assert_eq!(h.next(1, o), (8, 0, false, 1));
    assert_eq!(h.next(2, o), (0, 1, false, 2));
    o.accumulate = false;
    assert_eq!(h.next(3, o), (0, 1, false, 3));
    assert_eq!(h.next(3, o), (0, 1, false, 4));
}
