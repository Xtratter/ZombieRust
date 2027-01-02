use super::{Device, Kind, Result, View, allocate, create_pipeline, rt, shader, vk};
use crate::trace::Node;
use glam::Mat4;
use std::{
    cell::Cell,
    mem::size_of,
    time::{Duration, Instant},
};

mod schedule;
use schedule::{Batch, History, Motion, MotionSample};

const STAGES: vk::ShaderStageFlags = vk::ShaderStageFlags::from_raw(
    vk::ShaderStageFlags::COMPUTE.as_raw() | vk::ShaderStageFlags::FRAGMENT.as_raw(),
);
const GROUP: u32 = 8;

pub const SCALES: [(&str, u64, u64); 10] = [
    ("1/16", 1, 16),
    ("1/12", 1, 12),
    ("1/8", 1, 8),
    ("1/6", 1, 6),
    ("1/4", 1, 4),
    ("1/3", 1, 3),
    ("1/2", 1, 2),
    ("2/3", 2, 3),
    ("3/4", 3, 4),
    ("1×", 1, 1),
];

pub const SETTLE_MS: [u64; 6] = [0, 100, 250, 500, 1000, 2000];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preview {
    pub enabled: bool,
    pub resolution: u8,
    pub samples: u8,
    pub auto: bool,
    pub settle: u8,
}

impl Default for Preview {
    fn default() -> Self {
        Self {
            enabled: true,
            resolution: 0,
            samples: 0,
            auto: true,
            settle: 2,
        }
    }
}

impl Preview {
    pub fn delay(self) -> std::time::Duration {
        std::time::Duration::from_millis(SETTLE_MS[usize::from(self.settle.min(5))])
    }
}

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
    pub preview: Preview,
    pub paused: bool,
}

impl Options {
    pub fn spp(self) -> u32 {
        1 << self.samples.min(2)
    }

    pub fn depth(self) -> u32 {
        1 + u32::from(self.bounces.min(2))
    }

    pub fn cap(self) -> u32 {
        [8, 32, 64][usize::from(self.limit.min(2))]
    }

    pub fn extent(self, full: vk::Extent2D) -> vk::Extent2D {
        let (_, num, den) = SCALES[usize::from(self.resolution.min(SCALES.len() as u8 - 1))];
        let scale = |v: u32| (u64::from(v) * num).div_ceil(den) as u32;
        vk::Extent2D {
            width: scale(full.width),
            height: scale(full.height),
        }
    }

    pub fn capacity_resolution(self) -> u8 {
        if self.preview.enabled {
            self.resolution.max(self.preview.resolution)
        } else {
            self.resolution
        }
    }

    pub fn preview_extent(self, full: vk::Extent2D) -> vk::Extent2D {
        Self {
            resolution: self.preview.resolution,
            ..self
        }
        .extent(full)
    }

    fn work(self, preview: bool, available: u8) -> Self {
        let resolution = if preview {
            self.preview.resolution
        } else {
            self.resolution
        };
        let samples = if preview {
            self.preview.samples
        } else {
            self.samples
        };
        Self {
            resolution: resolution.min(available),
            samples,
            accumulate: self.accumulate && !preview,
            ..self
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

#[derive(Clone, Copy)]
struct Snapshot {
    view: View,
    options: Options,
    signature: u64,
    preview: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Preview,
    Tracing,
    Accumulating,
    Complete,
    Paused,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Preview => "Предпросмотр",
            Self::Tracing => "Трассировка",
            Self::Accumulating => "Накопление",
            Self::Complete => "Завершено",
            Self::Paused => "Приостановлено",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub phase: Phase,
    pub busy: bool,
    pub progress: u32,
    pub requested: vk::Extent2D,
    pub preview_requested: Option<vk::Extent2D>,
    pub working: vk::Extent2D,
    pub capacity: vk::Extent2D,
    pub displayed: Option<(vk::Extent2D, u32)>,
    pub displayed_preview: bool,
    pub elapsed: Option<Duration>,
    pub refresh: Option<Duration>,
    pub frozen: bool,
    pub bytes: u64,
}

impl Status {
    pub fn label(self) -> String {
        let (extent, spp) = self.displayed.unwrap_or((self.working, 0));
        let mode = if self.displayed_preview
            && matches!(self.phase, Phase::Tracing | Phase::Accumulating)
        {
            "Предпросмотр на экране"
        } else {
            self.phase.label()
        };
        format!("{mode} {}×{} / {spp} spp", extent.width, extent.height)
    }

    pub fn slow(self) -> bool {
        self.phase != Phase::Paused
            && (self
                .refresh
                .or(self.elapsed)
                .is_some_and(|time| time >= Duration::from_millis(120)))
    }
}

#[derive(Default)]
pub(super) struct Tracer {
    capacity: vk::Extent2D,
    capacity_scale: u8,
    motion: Motion,
    snapshot: Option<Snapshot>,
    geom: rt::Geometry,
    raw: Buffer,
    output: Buffer,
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
    last_counts: [u32; 3],
}

const HOST: vk::MemoryPropertyFlags = vk::MemoryPropertyFlags::from_raw(
    vk::MemoryPropertyFlags::HOST_VISIBLE.as_raw()
        | vk::MemoryPropertyFlags::HOST_COHERENT.as_raw(),
);

impl Tracer {
    pub(super) fn reset_view(&mut self) {
        self.snapshot = None;
        self.motion = Motion::default();
        let mut history = History::default();
        history.serial = self.history.get().serial;
        self.history.set(history);
    }

    pub fn compatible(&self, pass: vk::RenderPass, full: vk::Extent2D) -> bool {
        self.pass == pass && self.full == full
    }

    pub fn fits(&self, pass: vk::RenderPass, full: vk::Extent2D, options: Options) -> bool {
        self.compatible(pass, full) && self.capacity_scale >= options.capacity_resolution()
    }

    pub fn supported(&self) -> u8 {
        self.capacity_scale
    }

    pub fn bytes(&self) -> u64 {
        self.geom.bytes + self.raw.bytes + self.output.bytes + self.counters.bytes
    }

    pub fn estimate(full: vk::Extent2D, options: Options) -> (u64, u64) {
        let extent = Options {
            resolution: options.capacity_resolution(),
            ..options
        }
        .extent(full);
        let pixels = u64::from(extent.width) * u64::from(extent.height);
        // Запас покрывает округление аллокаций и небольшой буфер счётчиков.
        (
            pixels * 32,
            pixels * 40 + rt::Geometry::estimate() + 64 * 1024,
        )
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
        self.capacity_scale = options.capacity_resolution();
        self.capacity = Options {
            resolution: self.capacity_scale,
            ..options
        }
        .extent(full);
        let pixels = u64::from(self.capacity.width) * u64::from(self.capacity.height);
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
        self.output.setup(
            device,
            types,
            pixels * 8,
            storage,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        )?;
        self.counters.setup(
            device,
            types,
            12,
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
                    .buffer(self.output.buffer)
                    .range(pixels * 8),
                vk::DescriptorBufferInfo::default()
                    .buffer(self.counters.buffer)
                    .range(12),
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

    pub fn upload(
        &mut self,
        device: &Device,
        geometry: (&[Node], usize),
        mut view: View,
        options: Options,
    ) -> Result<()> {
        let now = Instant::now();
        let mut history = self.history.get();
        history.acknowledge(now);
        // Дробная фаза неба относится к растеризации. Для PT она постоянна.
        if view.camera[3] >= 2. {
            view.camera[3] = view.camera[3].floor();
        }
        let m = Mat4::from_cols_array(&view.matrix);
        let sample = MotionSample {
            eye: glam::vec3(view.camera[0], view.camera[1], view.camera[2]),
            forward: glam::vec3(m.x_axis.w, m.y_axis.w, m.z_axis.w).normalize_or_zero(),
            right: glam::vec3(m.x_axis.x, m.y_axis.x, m.z_axis.x).normalize_or_zero(),
        };
        let preview = self.motion.preview(sample, options, now);
        let work = options.work(preview, self.capacity_scale);
        let matches = self.snapshot.is_some_and(|s| {
            s.preview == preview
                && s.options.resolution == work.resolution
                && s.options.integrator() == work.integrator()
        });
        if matches && (history.busy() || work.paused) {
            // Камера и BVH закреплены до завершения прохода.
            // Разрешено сменить только режим фильтрации или временно остановить расчёт.
            self.snapshot.as_mut().unwrap().options = work;
        } else {
            if !matches {
                history.interrupt();
                history.last_publish = None;
                history.interval = None;
            }
            self.geom.upload(device, geometry)?;
            if self.geom.ready {
                self.geometry_key = geometry_signature(geometry);
            }
            self.snapshot = Some(Snapshot {
                signature: integrator_signature(
                    view_signature(&view, self.geometry_key),
                    work,
                    preview,
                ),
                view,
                options: work,
                preview,
            });
        }
        self.history.set(history);
        if history.extent.width != 0 {
            unsafe {
                let ptr =
                    device.map_memory(self.counters.memory, 0, 12, vk::MemoryMapFlags::empty())?;
                self.last_counts = ptr.cast::<[u32; 3]>().read();
                device.unmap_memory(self.counters.memory);
            }
        }
        Ok(())
    }

    pub fn ready(&self) -> bool {
        self.geom.ready
    }

    pub fn status(&self, options: Options) -> Status {
        let h = self.history.get();
        let preview = self.snapshot.is_some_and(|s| s.preview);
        let working = self.snapshot.map_or_else(
            || options.extent(self.full),
            |s| s.options.extent(self.full),
        );
        let active = self.snapshot.map_or(options, |s| s.options);
        let displayed_current = h.published.filter(|p| p.signature == h.signature);
        let accumulating =
            active.accumulate && displayed_current.is_some_and(|p| p.spp < active.cap());
        let phase = if options.paused {
            Phase::Paused
        } else if preview {
            Phase::Preview
        } else if accumulating {
            Phase::Accumulating
        } else if h.progress() == 100 {
            Phase::Complete
        } else {
            Phase::Tracing
        };
        let progress = if phase == Phase::Accumulating {
            displayed_current.map_or(0, |p| p.spp * 100 / active.cap())
        } else {
            h.progress()
        };
        Status {
            phase,
            busy: (h.busy() || accumulating) && !options.paused,
            progress,
            requested: options.extent(self.full),
            preview_requested: options
                .preview
                .enabled
                .then(|| options.preview_extent(self.full)),
            working,
            capacity: self.capacity,
            displayed: h.published.map(|p| (p.extent, p.spp)),
            displayed_preview: h.published.is_some_and(|p| p.preview),
            elapsed: h.finished,
            refresh: h.interval.filter(|interval| {
                h.last_publish.is_some_and(|last| {
                    last.elapsed() <= (*interval * 3).max(Duration::from_secs(2))
                })
            }),
            frozen: options.frozen,
            bytes: self.bytes(),
        }
    }

    pub fn diagnostic(&self, options: Options) -> String {
        let h = self.history.get();
        let status = self.status(options);
        let time = status
            .elapsed
            .map_or_else(|| "—".into(), |d| format!("{:.3} с", d.as_secs_f64()));
        let mut text = format!(
            "{}\n{} {}% / {}\nОсновная {}×{} · расчёт {}×{} · ёмкость {}×{}\nОтражения {}/{} / лучей {}\n{} КиБ / проходы {}/{}",
            status.label(),
            status.phase.label(),
            status.progress,
            time,
            status.requested.width,
            status.requested.height,
            status.working.width,
            status.working.height,
            status.capacity.width,
            status.capacity.height,
            self.last_counts[1],
            options.depth(),
            self.last_counts[0],
            self.bytes() / 1024,
            h.passes[0],
            h.passes[1]
        );
        if let Some(size) = status.preview_requested {
            use std::fmt::Write;
            let _ = write!(
                text,
                "\nПредпросмотр {}×{} / {} spp",
                size.width,
                size.height,
                1 << options.preview.samples.min(2)
            );
        }
        if let Some(rate) = status.refresh {
            use std::fmt::Write;
            let _ = write!(
                text,
                "\nОбновление PT {:.1} Гц",
                1. / rate.as_secs_f64().max(0.000001)
            );
        }
        text
    }

    pub fn published(&self) -> Option<(vk::Extent2D, u32)> {
        let work = self.snapshot?;
        let history = self.history.get();
        history
            .published
            .filter(|p| {
                p.signature == work.signature
                    && !p.preview
                    && history.filter_ready(work.options.denoise)
            })
            .map(|p| (p.extent, p.spp))
    }

    #[cfg(test)]
    pub fn probe_seed(&self, seed: u32) {
        let mut history = History::default();
        history.serial = seed;
        self.history.set(history);
    }

    #[cfg(test)]
    pub fn probe_progress(&self) -> (vk::Extent2D, u32) {
        self.history
            .get()
            .published
            .map_or((vk::Extent2D::default(), 0), |p| (p.extent, p.spp))
    }

    #[cfg(test)]
    pub fn probe_coverage(&self, device: &Device, expected: u32) -> usize {
        let extent = self.history.get().extent;
        let pixels = (extent.width * extent.height) as usize;
        unsafe {
            let ptr = device
                .map_memory(
                    self.raw.memory,
                    0,
                    (pixels * 32) as u64,
                    vk::MemoryMapFlags::empty(),
                )
                .unwrap();
            let missing = std::slice::from_raw_parts(ptr.cast::<[f32; 8]>(), pixels)
                .iter()
                .filter(|p| p[3] != expected as f32)
                .count();
            device.unmap_memory(self.raw.memory);
            missing
        }
    }

    #[cfg(test)]
    pub fn probe_counts(&self, device: &Device) -> Vec<u32> {
        self.counters.read(device, 3).unwrap()
    }

    #[cfg(test)]
    pub fn diagnostics(&self, device: &Device) -> (u32, [u32; 2], Vec<[f32; 8]>) {
        let history = self.history.get();
        let pixels = self
            .raw
            .read::<[f32; 8]>(
                device,
                (history.extent.width * history.extent.height) as usize,
            )
            .unwrap();
        (history.spp, history.passes, pixels)
    }

    pub fn record(&self, device: &Device, cmd: vk::CommandBuffer) -> View {
        let work = self.snapshot.expect("поза PT загружена перед записью");
        let mut history = self.history.get();
        let options = work.options;
        let mut data = work.view;
        let plan = history.plan(
            work.signature,
            options,
            self.full,
            work.preview,
            Instant::now(),
        );
        self.history.set(history);

        data.transform_for_pt();
        data.focus = [options.depth() as f32, history.serial as f32];
        data.map = [
            history.extent.width as f32,
            history.extent.height as f32,
            0.,
            0.,
        ];
        unsafe {
            if plan.trace.is_some() || plan.resolve.is_some() {
                device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::COMPUTE,
                    self.layout,
                    0,
                    &[self.set],
                    &[],
                );
            }
            if let Some((batch, start, count)) = plan.trace {
                data.map[2] = start as f32;
                data.map[3] = count as f32;
                if batch.first == 0 {
                    device.cmd_fill_buffer(cmd, self.counters.buffer, 0, 12, 0);
                    let transfer = [vk::MemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                        .dst_access_mask(
                            vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE,
                        )];
                    device.cmd_pipeline_barrier(
                        cmd,
                        vk::PipelineStageFlags::TRANSFER,
                        vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::DependencyFlags::empty(),
                        &transfer,
                        &[],
                        &[],
                    );
                }
                self.dispatch(device, cmd, self.trace, data, batch, 0);
            }
            let stride = (self.capacity.width * self.capacity.height) as f32;
            if let Some((batch, denoise, slot)) = plan.resolve {
                data.map[2] = stride;
                self.dispatch(
                    device,
                    cmd,
                    self.denoise,
                    data,
                    batch,
                    u32::from(denoise) | (slot << 2),
                );
            }
            data.focus = [self.full.width as f32, self.full.height as f32];
            if let Some(frame) = history.published {
                data.sun[3] = f32::from_bits(0x3f80_0000 | options.flags() | (frame.slot << 2) | 8);
                data.map = [
                    frame.extent.width as f32,
                    frame.extent.height as f32,
                    stride,
                    0.,
                ];
            } else {
                data.sun[3] = 0.;
            }
        }
        data
    }

    unsafe fn dispatch(
        &self,
        device: &Device,
        cmd: vk::CommandBuffer,
        pipeline: vk::Pipeline,
        mut data: View,
        batch: Batch,
        flags: u32,
    ) {
        data.sun[3] = f32::from_bits(0x3f80_0000 | (batch.first << 4) | flags);
        unsafe {
            let bytes = std::slice::from_raw_parts(
                std::ptr::from_ref(&data).cast::<u8>(),
                size_of::<View>(),
            );
            device.cmd_push_constants(cmd, self.layout, STAGES, 0, bytes);
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, pipeline);
            device.cmd_dispatch(cmd, batch.groups, 1, 1);
            Self::barrier(device, cmd);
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

    pub fn display(&self, device: &Device, cmd: vk::CommandBuffer, mut view: View, smooth: bool) {
        if smooth {
            view.sun[3] = f32::from_bits(view.sun[3].to_bits() | 16);
        }
        unsafe {
            let bytes = std::slice::from_raw_parts(
                std::ptr::from_ref(&view).cast::<u8>(),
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
        self.output.destroy(device);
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

fn view_signature(view: &View, geometry: u64) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    geometry.hash(&mut hasher);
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

fn integrator_signature(scene: u64, options: Options, preview: bool) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    scene.hash(&mut h);
    options.integrator().hash(&mut h);
    options.resolution.hash(&mut h);
    preview.hash(&mut h);
    h.finish()
}

#[test]
fn all_resolution_steps_include_the_exact_surface() {
    let full = vk::Extent2D {
        width: 2400,
        height: 1080,
    };
    let expected = [
        (150, 68),
        (200, 90),
        (300, 135),
        (400, 180),
        (600, 270),
        (800, 360),
        (1200, 540),
        (1600, 720),
        (1800, 810),
        (2400, 1080),
    ];
    for (i, pair) in expected.into_iter().enumerate() {
        let extent = (Options {
            resolution: i as u8,
            ..Default::default()
        })
        .extent(full);
        assert_eq!((extent.width, extent.height), pair);
    }
    let odd = vk::Extent2D {
        width: 2411,
        height: 1081,
    };
    assert!(
        (Options {
            resolution: 9,
            ..Default::default()
        })
        .extent(odd)
            == odd
    );
}

#[test]
fn rc2_idle_interpolation_changed_exact_view_hash_without_camera_motion() {
    let level = crate::level::Level::with_workshop();
    let pose = crate::scene::workshop::comparison_view(&level, 20. / 9.);
    let mut keys = std::collections::BTreeSet::new();
    let mut motion = Motion::default();
    let now = Instant::now();
    for i in 0..127 {
        let jitter = pose.interpolate(pose, i as f32 / 127.);
        let matrix = jitter.projection(20. / 9.);
        let view = View {
            matrix: matrix.to_cols_array(),
            rotation: [1., 0.],
            focus: [0.; 2],
            camera: jitter.camera.extend(3.).to_array(),
            sun: [0., 1., 0., 0.],
            map: [0.; 4],
        };
        keys.insert(view_signature(&view, 23));
        let sample = MotionSample {
            eye: jitter.camera,
            forward: glam::vec3(matrix.x_axis.w, matrix.y_axis.w, matrix.z_axis.w)
                .normalize_or_zero(),
            right: glam::vec3(matrix.x_axis.x, matrix.y_axis.x, matrix.z_axis.x)
                .normalize_or_zero(),
        };
        assert!(!motion.preview(
            sample,
            Options::default(),
            now + Duration::from_millis(i * 16)
        ));
    }
    println!(
        "RC2: {} точных сигнатур из 127 интерполяций одной позы",
        keys.len()
    );
    assert!(keys.len() > 1, "RC2 различал одинаковые для игрока позы");
}
