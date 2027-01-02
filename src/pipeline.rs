use crate::scene::{Mode, Vertex};
use crate::sun::{DEPTH, Shadows, Sun, WIDTH};
use ash::{Device, vk};
use glam::Mat4;
use std::{io::Cursor, mem::size_of};
mod environment;
mod hud;
mod lighting;
mod mask;
mod material;
#[cfg(test)]
mod probe;
pub(crate) mod pt;
pub(crate) mod rt;
mod shadow;
mod wear;

type Result<T> = std::result::Result<T, vk::Result>;
pub const CAPACITY: usize = 16384;
pub(crate) const GPU_QUERIES: u32 = if cfg!(test) { 6 } else { 4 };

#[repr(C)]
#[derive(Clone, Copy)]
struct View {
    matrix: [f32; 16],
    rotation: [f32; 2],
    focus: [f32; 2],
    camera: [f32; 4],
    sun: [f32; 4],
    map: [f32; 4],
}
// Хвост общего буфера выделен под uniform после всех вершин.
// 640 КиБ кратны допустимому выравниванию uniform offset Vulkan.
const SOLES_OFFSET: u64 = (CAPACITY * size_of::<Vertex>()) as u64;
const SOLES_SIZE: u64 = size_of::<lighting::Soles>() as u64;
const BUFFER_SIZE: u64 = SOLES_OFFSET + SOLES_SIZE;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScenePass {
    Game,
    Comparison,
    MenuBackground,
}

#[derive(Default)]
pub struct Graphics {
    hud: hud::Hud,
    hud_start: u32,
    particle_start: u32,
    particle_pipeline: Option<vk::Pipeline>,
    particle_failed: bool,
    main_pass: vk::RenderPass,
    main_extent: vk::Extent2D,
    depth: vk::Image,
    depth_memory: vk::DeviceMemory,
    pub depth_view: vk::ImageView,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    pipeline: vk::Pipeline,
    layout: vk::PipelineLayout,
    uploaded: Option<Mode>,
    shadow: Option<shadow::Map>,
    requested: Shadows,
    sun: Sun,
    focus: [f32; 2],
    status: String,
    pub temporal: bool,
    materials: Option<material::Materials>,
    material_error: Option<vk::Result>,
    pub pbr: bool,
    pub normals: bool,
    pub effects: u32,
    #[cfg(test)]
    audit_walls: bool,
    #[cfg(test)]
    freeze_ray_seed: bool,
    #[cfg(test)]
    audit_gi: u32,
    #[cfg(test)]
    gi_probe_samples: u32,
    #[cfg(test)]
    gi_probe_legacy: bool,
    pub reflection: u8,
    pub bounce: u8,
    pub contact: u8,
    pub rays: rt::Options,
    pub path: pt::Options,
    tracer: Option<pt::Tracer>,
    pt_failure: Option<(vk::RenderPass, vk::Extent2D, u8, vk::Result)>,
    pt_peak: u64,
    #[cfg(test)]
    pt_test_available: Option<u64>,
    rt: Option<rt::Rays>,
    rt_failure: Option<(vk::Extent2D, vk::Result)>,
    feet_y: f32,
    soles: lighting::Soles,
    pub atmosphere: Option<f32>,
    pub(crate) timing: Option<vk::QueryPool>,
    #[cfg(test)]
    diagnostic: Option<vk::Pipeline>,
    #[cfg(test)]
    extra: Option<probe::cluster::Batch>,
}

const STAGES: vk::ShaderStageFlags = vk::ShaderStageFlags::from_raw(
    vk::ShaderStageFlags::VERTEX.as_raw() | vk::ShaderStageFlags::FRAGMENT.as_raw(),
);

pub(crate) fn allocate(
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
    pub fn init_materials(
        &mut self,
        device: &Device,
        types: &vk::PhysicalDeviceMemoryProperties,
        queue: vk::Queue,
        family: u32,
        pass: vk::RenderPass,
        size: vk::Extent2D,
        format: vk::Format,
    ) -> Result<()> {
        self.hud.setup(device, types, queue, family, pass, size)?;
        if !matches!(
            format,
            vk::Format::R8G8B8A8_UNORM | vk::Format::B8G8R8A8_UNORM
        ) {
            self.material_error = Some(vk::Result::ERROR_FORMAT_NOT_SUPPORTED);
            return Ok(());
        }
        let mut materials = material::Materials::default();
        if let Err(error) = materials.setup(device, types, queue, family) {
            materials.destroy(device);
            self.material_error = Some(error);
            return Ok(());
        }
        materials.bind_soles(device, self.buffer);
        self.materials = Some(materials);
        self.effects = 15;
        self.configure_materials(device, pass, size);
        Ok(())
    }

    fn shader_flags(&self) -> u32 {
        let local = if self
            .materials
            .as_ref()
            .is_some_and(|m| m.local_error.is_none())
        {
            self.reflection
        } else {
            0
        };
        #[cfg(test)]
        let audit = if self.audit_walls {
            1 << 31
        } else {
            self.audit_gi << 29
        };
        #[cfg(not(test))]
        let audit = 0;
        audit
            | self.effects
            | (u32::from(local) << 10)
            | (u32::from(self.bounce) << 13)
            | (u32::from(self.contact) << 16)
            | if self.rt.is_some() && self.rt_failure.is_none() {
                self.rays.shader_bits()
            } else {
                0
            }
    }

    fn configure_path(
        &mut self,
        device: &Device,
        instance: &ash::Instance,
        gpu: vk::PhysicalDevice,
        pass: vk::RenderPass,
        extent: vk::Extent2D,
    ) {
        if !self.path.enabled {
            if let Some(mut pt) = self.tracer.take() {
                pt.destroy(device);
            }
            self.pt_failure = None;
            self.pt_peak = 0;
            return;
        }
        if self
            .tracer
            .as_ref()
            .is_some_and(|p| p.fits(pass, extent, self.path))
        {
            self.pt_failure = None;
            return;
        }
        if self.pt_failure.is_some_and(|(p, e, res, _)| {
            (p, e, res) == (pass, extent, self.path.capacity_resolution())
        }) {
            return;
        }

        let types = unsafe { instance.get_physical_device_memory_properties(gpu) };
        let limits = unsafe { instance.get_physical_device_properties(gpu).limits };
        let heap = types.memory_heaps[..types.memory_heap_count as usize]
            .iter()
            .filter(|h| h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL))
            .map(|h| h.size)
            .max()
            .unwrap_or_default();
        let available = std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|text| {
                text.lines().find_map(|line| {
                    line.strip_prefix("MemAvailable:")
                        .and_then(|value| value.split_whitespace().next()?.parse::<u64>().ok())
                })
            })
            .map_or(u64::MAX, |kb| kb.saturating_mul(1024));
        #[cfg(test)]
        let available = self.pt_test_available.unwrap_or(available);
        let current = self.tracer.as_ref().map_or(0, pt::Tracer::bytes);

        let attempt = |path: pt::Options| -> Result<pt::Tracer> {
            let (range, bytes) = pt::Tracer::estimate(extent, path);
            if range > u64::from(limits.max_storage_buffer_range) {
                return Err(vk::Result::ERROR_FEATURE_NOT_PRESENT);
            }
            if bytes > available || bytes.saturating_add(current) > heap {
                return Err(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
            }
            let mut next = pt::Tracer::default();
            if let Err(error) = next.setup(device, &types, pass, extent, path) {
                next.destroy(device);
                return Err(error);
            }
            Ok(next)
        };

        let result = attempt(self.path);
        let next = match result {
            Ok(next) => {
                self.pt_failure = None;
                Some(next)
            }
            Err(error) => {
                self.pt_failure = Some((pass, extent, self.path.capacity_resolution(), error));
                // Совместимый предыдущий набор остаётся рабочим при отказе.
                if self
                    .tracer
                    .as_ref()
                    .is_some_and(|pt| pt.compatible(pass, extent))
                {
                    return;
                }
                (self.path.capacity_resolution() != 0)
                    .then(|| {
                        attempt(pt::Options {
                            resolution: 0,
                            preview: pt::Preview {
                                resolution: 0,
                                ..self.path.preview
                            },
                            ..self.path
                        })
                        .ok()
                    })
                    .flatten()
            }
        };
        if let Some(pt) = &next {
            self.pt_peak = self.pt_peak.max(current + pt.bytes());
        }
        if let Some(mut old) = std::mem::replace(&mut self.tracer, next) {
            old.destroy(device);
        }
    }

    pub fn reset_view_history(&mut self) {
        if let Some(tracer) = &mut self.tracer {
            tracer.reset_view();
        }
        if let Some(mask) = self.shadow.as_ref().and_then(|shadow| shadow.mask.as_ref()) {
            mask.reset_view();
        }
    }

    pub fn path_error(&self) -> Option<vk::Result> {
        self.pt_failure.map(|(_, _, _, error)| error)
    }

    pub fn path_state(&self) -> Option<pt::Status> {
        self.tracer.as_ref().map(|pt| pt.status(self.path))
    }

    pub fn path_status(&self) -> String {
        if !self.path.enabled {
            return String::new();
        }
        let status = self
            .tracer
            .as_ref()
            .map_or_else(String::new, |pt| pt.diagnostic(self.path));
        let Some((_, extent, _, error)) = self.pt_failure else {
            return status;
        };
        let reason = match error {
            vk::Result::ERROR_OUT_OF_DEVICE_MEMORY | vk::Result::ERROR_OUT_OF_HOST_MEMORY => {
                "Недостаточно памяти".into()
            }
            vk::Result::ERROR_FEATURE_NOT_PRESENT => "Сетка превышает лимит Vulkan".into(),
            _ => error.to_string(),
        };
        let Some(pt) = &self.tracer else {
            return format!("PT недоступен · {reason}");
        };
        let working = pt::Options {
            resolution: pt.supported(),
            ..self.path
        }
        .extent(extent);
        format!(
            "{status}\nPT · {reason}\nПроверенный максимум {}×{}",
            working.width, working.height
        )
    }

    fn configure_rays(
        &mut self,
        device: &Device,
        instance: &ash::Instance,
        gpu: vk::PhysicalDevice,
        extent: vk::Extent2D,
    ) {
        if !self.rays.enabled() || !self.pbr || self.materials.is_none() {
            return;
        }
        let size = rt::Rays::extent(extent, self.rays);
        if self.rt.as_ref().is_some_and(|r| r.extent == size) {
            self.rt_failure = None;
            return;
        }
        if self
            .rt_failure
            .is_some_and(|(previous, _)| previous == size)
        {
            return;
        }
        let mut next = rt::Rays::default();
        match next.setup(device, instance, gpu, size) {
            Ok(()) => {
                self.materials
                    .as_ref()
                    .unwrap()
                    .bind_rays(device, Some(&next));
                if let Some(mut old) = self.rt.replace(next) {
                    old.destroy(device);
                }
                self.rt_failure = None;
            }
            Err(error) => {
                next.destroy(device);
                self.rt_failure = Some((size, error));
            }
        }
    }

    pub fn upload_rays(
        &mut self,
        device: &Device,
        geometry: (&[crate::trace::Node], usize),
        matrix: Mat4,
        rotation: [f32; 2],
        camera: [f32; 4],
    ) -> Result<()> {
        if self.tracer.is_some() {
            let mut view = self.view(matrix, rotation, camera);
            if let Some(control) = self.atmosphere {
                view.camera[3] = control;
            }
            return self
                .tracer
                .as_mut()
                .unwrap()
                .upload(device, geometry, view, self.path);
        }
        if self.rays.enabled()
            && self.rt_failure.is_none()
            && let Some(rt) = &mut self.rt
        {
            rt.upload(device, geometry)?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn rt_upload_ms(&self) -> f64 {
        if self.rays.enabled() {
            self.rt
                .as_ref()
                .map_or(0., |r| r.upload_time.as_secs_f64() * 1000.)
        } else {
            0.
        }
    }

    pub fn rt_status(&self) -> String {
        if let Some((_, error)) = self.rt_failure {
            return format!("RT FX {error}");
        }
        self.rt.as_ref().map_or_else(
            || "RT FX OFF".into(),
            |r| {
                format!(
                    "RT FX {:?} {}×{} / {} B / prep {:.3}ms / update {:.3}ms",
                    self.rays.power,
                    r.extent.width,
                    r.extent.height,
                    r.bytes,
                    r.prepare.as_secs_f64() * 1000.,
                    r.upload_time.as_secs_f64() * 1000.
                )
            },
        )
    }
    fn configure_materials(&mut self, device: &Device, pass: vk::RenderPass, size: vk::Extent2D) {
        let flags = self.shader_flags();
        let Some(materials) = &mut self.materials else {
            return;
        };
        let kind = match self.requested {
            Shadows::Off => Kind::Plain,
            Shadows::Eco => Kind::Pcss,
            Shadows::Quality => Kind::Shadowed,
            Shadows::Ray => Kind::Hybrid,
            _ => Kind::Adaptive,
        };
        let kind = if self.shadow.is_none() {
            Kind::Plain
        } else {
            kind
        };
        if let Err(error) =
            materials.configure(device, pass, size, self.shadow.as_ref(), kind, flags)
        {
            materials.clear(device);
            self.material_error = Some(error);
        } else {
            self.material_error = None;
        }
    }

    fn active_materials(&self) -> Option<&material::Materials> {
        self.materials.as_ref().filter(|_| {
            self.pbr && self.material_error.is_none() && self.uploaded == Some(Mode::K3)
        })
    }

    pub fn material_status(&self) -> String {
        let bytes = self.materials.as_ref().map_or(0, |m| m.bytes);
        let active = if self.active_materials().is_some() {
            if self.normals {
                "PBR RC3 / normals ON"
            } else {
                "PBR RC3 / normals OFF"
            }
        } else if self.pbr && self.uploaded == Some(Mode::K3) {
            "Classic 009 / fallback"
        } else {
            "Classic 009"
        };
        let local = self.materials.as_ref().map_or_else(String::new, |m| {
            format!(
                " / local {}% {}px {} B / prep {:.2} ms / error {:?}",
                self.reflection * 25,
                m.local_side,
                m.local.bytes,
                m.local_time.as_secs_f64() * 1000.,
                m.local_error
            )
        });
        let indirect = self.materials.as_ref().map_or_else(String::new, |m| {
            format!(
                " / grid {} B / prep {:.2} ms",
                m.indirect.bytes,
                m.indirect_time.as_secs_f64() * 1000.
            )
        });
        format!(
            "{active} / effects {} / texture {bytes} B / error {:?}{local}{indirect}",
            self.effects, self.material_error
        )
    }

    pub fn pbr_active(&self) -> bool {
        self.active_materials().is_some()
    }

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
                .usage(vk::BufferUsageFlags::VERTEX_BUFFER | vk::BufferUsageFlags::UNIFORM_BUFFER)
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
                .stage_flags(STAGES)
                .size(size_of::<View>() as u32)];
            self.layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&push),
                None,
            )?;
            self.pipeline = create_pipeline(device, pass, self.layout, size, Kind::Plain)?;
            self.main_pass = pass;
            self.main_extent = size;
            self.requested = Shadows::Off;
            self.status = "OFF / 1 pass".to_owned();
        }
        Ok(())
    }

    pub fn configure(
        &mut self,
        device: &Device,
        instance: &ash::Instance,
        gpu: vk::PhysicalDevice,
        pass: vk::RenderPass,
        extent: vk::Extent2D,
        mode: Shadows,
        sun: Sun,
    ) {
        self.configure_path(device, instance, gpu, pass, extent);
        if self.tracer.is_some() {
            self.sun = sun;
            return;
        }
        self.configure_rays(device, instance, gpu, extent);
        let radius_changed = self.sun.radius != sun.radius;
        self.sun = sun;
        if self.requested == mode || (self.requested.adaptive() && mode.adaptive()) {
            let changed = self.requested != mode;
            self.requested = mode;
            if (radius_changed || changed)
                && let Some(map) = self.shadow.as_ref().filter(|map| map.mask.is_some())
            {
                self.status = map.ray_status(sun, mode);
            }
            if self
                .materials
                .as_ref()
                .is_some_and(|m| m.effects != self.shader_flags())
            {
                self.configure_materials(device, pass, extent);
            }
            return;
        }
        self.requested = mode;
        if let Some(materials) = &mut self.materials {
            materials.clear(device);
        }
        if let Some(map) = self.shadow.take() {
            map.destroy(device);
        }
        self.status = "OFF / 1 pass".to_owned();
        if mode == Shadows::Off {
            self.configure_materials(device, pass, extent);
            return;
        }
        let mut map = shadow::Map::default();
        match map.setup(device, instance, gpu, pass, extent, mode) {
            Ok(()) => {
                let algorithm = match mode {
                    Shadows::Quality => "Map 007",
                    Shadows::Eco => "PCSS",
                    Shadows::Ray => "RT GPU + PCSS",
                    Shadows::Off => "OFF",
                    _ => "RT 009",
                };
                self.status = format!(
                    "{algorithm} {}x{} D{} {} B / 2 passes",
                    mode.size(),
                    mode.size(),
                    map.bits,
                    map.bytes
                );
                if map.mask.is_some() {
                    self.status = map.ray_status(sun, mode);
                }
                self.shadow = Some(map);
            }
            Err(error) => {
                map.destroy(device);
                self.status = format!("OFF / 1 pass / {error}");
            }
        }
        self.configure_materials(device, pass, extent);
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn set_soles(
        &mut self,
        level: &crate::level::Level,
        pose: Option<crate::sim::Pose>,
        rig: Option<crate::movement::Rig>,
    ) {
        if self.contact != 0 {
            self.soles = if let Some(rig) = rig {
                lighting::Soles::from_rig(rig)
            } else {
                pose.map_or_else(Default::default, |p| lighting::Soles::from_pose(level, p))
            };
        }
    }

    pub fn upload(
        &mut self,
        device: &Device,
        vertices: &[Vertex],
        nodes: &[crate::trace::Node],
        mode: Mode,
        static_count: usize,
    ) -> Result<()> {
        if vertices.len() > CAPACITY {
            return Err(vk::Result::ERROR_OUT_OF_HOST_MEMORY);
        }
        let dynamic = &vertices[static_count..];
        let first = dynamic
            .iter()
            .position(|v| {
                v.normal == [0.; 3]
                    || matches!(v.material, 10 | 11)
                    || v.material & 0xFF == crate::particles::MATERIAL
            })
            .map_or(vertices.len(), |i| i + static_count);
        self.particle_start = first as u32;
        self.hud_start = first as u32;
        if vertices
            .get(first)
            .is_some_and(|v| v.material & 0xFF == crate::particles::MATERIAL)
        {
            self.hud_start += vertices[first..]
                .iter()
                .take_while(|v| v.material & 0xFF == crate::particles::MATERIAL)
                .count() as u32;
            if self.particle_pipeline.is_none() && !self.particle_failed {
                match create_pipeline(
                    device,
                    self.main_pass,
                    self.layout,
                    self.main_extent,
                    Kind::Particle,
                ) {
                    Ok(pipeline) => self.particle_pipeline = Some(pipeline),
                    Err(_) => self.particle_failed = true,
                }
            }
        }
        if self.tracer.is_none()
            && let Some(mask) = self.shadow.as_ref().and_then(|map| map.mask.as_ref())
        {
            mask.upload(device, nodes)?;
        }
        if let Some(root) = nodes.first() {
            self.focus = root.focus();
            self.feet_y = root.feet_height();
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
            if self.contact != 0 {
                dst.cast::<u8>()
                    .add(SOLES_OFFSET as usize)
                    .cast::<lighting::Soles>()
                    .write(self.soles);
            }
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
        pass: &vk::RenderPassBeginInfo<'_>,
    ) {
        self.record_scene(
            device,
            cmd,
            matrix,
            rotation,
            camera,
            count,
            pass,
            ScenePass::Game,
        );
    }

    fn view(&self, matrix: Mat4, rotation: [f32; 2], camera: [f32; 4]) -> View {
        View {
            matrix: matrix.to_cols_array(),
            rotation,
            focus: self.focus,
            camera,
            sun: self.sun.direction().extend(1. / DEPTH).to_array(),
            map: [0., 0., 0., 1. / WIDTH],
        }
    }

    pub fn record_scene(
        &self,
        device: &Device,
        cmd: vk::CommandBuffer,
        matrix: Mat4,
        rotation: [f32; 2],
        camera: [f32; 4],
        count: u32,
        pass: &vk::RenderPassBeginInfo<'_>,
        output: ScenePass,
    ) {
        let overlay = output == ScenePass::Game;
        let data = self.view(matrix, rotation, camera);
        // View содержит только плотно упакованные f32. Вершины уже загружены.
        unsafe {
            let mut data = data;
            let mut layout = self.layout;
            let mut pipeline = self.pipeline;
            let materials = self.active_materials();
            if let Some(pool) = self.timing {
                device.cmd_reset_query_pool(cmd, pool, 0, GPU_QUERIES);
                device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, pool, 0);
            }
            device.cmd_bind_vertex_buffers(cmd, 0, &[self.buffer], &[0]);
            #[cfg(test)]
            if let Some(pool) = self.timing {
                device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, pool, 4);
            }
            if let Some(pt) = self.tracer.as_ref().filter(|pt| pt.ready()) {
                let view = pt.record(device, cmd);
                if let Some(pool) = self.timing {
                    #[cfg(test)]
                    device.cmd_write_timestamp(
                        cmd,
                        vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                        pool,
                        5,
                    );
                    for i in [1, 2] {
                        device.cmd_write_timestamp(
                            cmd,
                            vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                            pool,
                            i,
                        );
                    }
                }
                device.cmd_begin_render_pass(cmd, pass, vk::SubpassContents::INLINE);
                pt.display(device, cmd, view, output == ScenePass::MenuBackground);
                if overlay {
                    self.draw_hud(device, cmd, count, &rotation);
                }
                device.cmd_end_render_pass(cmd);
                if let Some(pool) = self.timing {
                    device.cmd_write_timestamp(
                        cmd,
                        vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                        pool,
                        3,
                    );
                }
                return;
            }
            let world = count.min(self.particle_start);
            let opaque = if self.particle_start < self.hud_start {
                world
            } else {
                count
            };
            if materials.is_some()
                && self.rays.enabled()
                && self.rt_failure.is_none()
                && let Some(rays) = &self.rt
            {
                let mut rt_view = data;
                rt_view.map[3] = 0.;
                #[cfg(test)]
                {
                    rt_view.map[2] = -f32::from(
                        u8::from(self.freeze_ray_seed) | (u8::from(self.gi_probe_legacy) << 1),
                    );
                    rt_view.map[3] = self.gi_probe_samples as f32;
                }
                if let Some(control) = self.atmosphere {
                    rt_view.camera[3] = control;
                }
                rays.record(device, cmd, &rt_view, world, self.rays, self.feet_y);
            }
            #[cfg(test)]
            if let Some(pool) = self.timing {
                device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, pool, 5);
            }
            if let Some(map) = &self.shadow {
                let size = self.requested.size() as f32;
                data.map = [
                    1. / size,
                    WIDTH / size,
                    self.sun.angle().to_radians().tan(),
                    1. / WIDTH,
                ];
                map.record(
                    device,
                    cmd,
                    &data,
                    opaque,
                    #[cfg(test)]
                    self.extra.as_ref(),
                );
                if let Some(pool) = self.timing {
                    device.cmd_write_timestamp(
                        cmd,
                        vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                        pool,
                        1,
                    );
                }
                layout = map.layout;
                pipeline = map.pipeline;
                if let Some(mask) = &map.mask {
                    if self.requested.adaptive() {
                        data.map[3] = self.requested.tier_index() as f32;
                    }
                    mask.record(device, cmd, &data, opaque, self.requested, self.temporal);
                    if let Some(pool) = self.timing {
                        device.cmd_write_timestamp(
                            cmd,
                            vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                            pool,
                            2,
                        );
                    }
                    layout = mask.layout;
                    if let Some(m) = materials {
                        layout = m.layout;
                    }
                    device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        layout,
                        1,
                        &[mask.set],
                        &[],
                    );
                } else if let Some(pool) = self.timing {
                    device.cmd_write_timestamp(
                        cmd,
                        vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                        pool,
                        2,
                    );
                }
                if let Some(m) = materials {
                    layout = m.layout;
                }
                device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    layout,
                    0,
                    &[map.set],
                    &[],
                );
            }
            if self.shadow.is_none() {
                if let Some(pool) = self.timing {
                    for index in [1, 2] {
                        device.cmd_write_timestamp(
                            cmd,
                            vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                            pool,
                            index,
                        );
                    }
                }
            }
            if let Some(m) = materials {
                layout = m.layout;
                pipeline = m.pipelines[self.normals as usize];
                #[cfg(test)]
                if let Some(variant) = self.diagnostic {
                    pipeline = variant;
                }
                device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    layout,
                    2,
                    &[m.set],
                    &[],
                );
            }
            if let Some(control) = self.atmosphere {
                data.camera[3] = control;
            }
            device.cmd_begin_render_pass(cmd, pass, vk::SubpassContents::INLINE);
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
            if self.requested.adaptive() && self.shadow.is_some() {
                // После уменьшенной маски обе области задаются заново для всей сцены.
                let area = pass.render_area;
                device.cmd_set_viewport(
                    cmd,
                    0,
                    &[vk::Viewport::default()
                        .width(area.extent.width as f32)
                        .height(area.extent.height as f32)
                        .max_depth(1.)],
                );
                device.cmd_set_scissor(cmd, 0, &[area]);
            }
            let bytes =
                std::slice::from_raw_parts(std::ptr::from_ref(&data).cast(), size_of::<View>());
            device.cmd_push_constants(cmd, layout, STAGES, 0, bytes);
            device.cmd_draw(cmd, world, 1, 0, 0);
            let hud = count.min(self.hud_start);
            if world < hud
                && let Some(pipeline) = self.particle_pipeline
            {
                device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
                device.cmd_push_constants(cmd, self.layout, STAGES, 0, bytes);
                device.cmd_draw(cmd, hud - world, 1, world, 0);
            }
            if overlay {
                self.draw_hud(device, cmd, count, &rotation);
            }
            #[cfg(test)]
            if let Some(batch) = &self.extra {
                batch.draw(device, cmd, false);
            }
            device.cmd_end_render_pass(cmd);
            if let Some(pool) = self.timing {
                device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, pool, 3);
            }
        }
    }

    pub fn upload_menu_overlay(&self, device: &Device, vertices: &[Vertex]) -> Result<u64> {
        let start = CAPACITY
            .checked_sub(vertices.len())
            .ok_or(vk::Result::ERROR_OUT_OF_HOST_MEMORY)?;
        unsafe {
            let ptr =
                device.map_memory(self.memory, 0, BUFFER_SIZE, vk::MemoryMapFlags::empty())?;
            std::ptr::copy_nonoverlapping(
                vertices.as_ptr(),
                ptr.cast::<Vertex>().add(start),
                vertices.len(),
            );
            device.unmap_memory(self.memory);
        }
        Ok((start * size_of::<Vertex>()) as u64)
    }

    pub fn draw_menu_overlay(
        &self,
        device: &Device,
        cmd: vk::CommandBuffer,
        offset: u64,
        count: usize,
        rotation: [f32; 2],
    ) {
        if count == 0 {
            return;
        }
        unsafe {
            device.cmd_bind_vertex_buffers(cmd, 0, &[self.buffer], &[offset]);
            self.hud.draw(device, cmd, &rotation, count as u32);
        }
    }

    pub fn release_comparison_path(&mut self, device: &Device) {
        if let Some(mut path) = self.tracer.take() {
            path.destroy(device);
        }
        self.pt_failure = None;
    }

    pub fn path_published(&self) -> Option<(vk::Extent2D, u32)> {
        self.tracer.as_ref()?.published()
    }

    pub fn path_memory(&self) -> Option<u64> {
        self.tracer.as_ref().map(pt::Tracer::bytes)
    }

    unsafe fn draw_hud(
        &self,
        device: &Device,
        cmd: vk::CommandBuffer,
        count: u32,
        rotation: &[f32; 2],
    ) {
        let start = count.min(self.hud_start);
        if start < count {
            unsafe {
                device.cmd_bind_vertex_buffers(
                    cmd,
                    0,
                    &[self.buffer],
                    &[u64::from(start) * size_of::<Vertex>() as u64],
                );
                self.hud.draw(device, cmd, rotation, count - start);
            }
        }
    }

    pub fn destroy(&mut self, device: &Device) {
        if let Some(mut pt) = self.tracer.take() {
            pt.destroy(device);
        }
        // Вызывается после device_wait_idle и уничтожения framebuffer.
        unsafe {
            if let Some(pool) = self.timing.take() {
                device.destroy_query_pool(pool, None);
            }
            if let Some(materials) = &mut self.materials {
                materials.destroy(device);
            }
            if let Some(map) = &self.shadow {
                map.destroy(device);
            }
            if let Some(rays) = &mut self.rt {
                rays.destroy(device);
            }
            self.hud.destroy(device);
            if let Some(pipeline) = self.particle_pipeline.take() {
                device.destroy_pipeline(pipeline, None);
            }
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

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Hud,
    Particle,
    Plain,
    Shadowed,
    Pcss,
    Rays,
    AdaptiveRays,
    Rt,
    PathDisplay,
    Background,
    Adaptive,
    Hybrid,
    Depth,
}

pub(crate) fn create_pipeline(
    device: &Device,
    pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    extent: vk::Extent2D,
    kind: Kind,
) -> Result<vk::Pipeline> {
    create_material_pipeline(device, pass, layout, extent, kind, None, 0)
}

fn create_material_pipeline(
    device: &Device,
    pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    extent: vk::Extent2D,
    kind: Kind,
    normals: Option<bool>,
    effects: u32,
) -> Result<vk::Pipeline> {
    create_variant(device, pass, layout, extent, kind, normals, None, effects)
}

fn create_variant(
    device: &Device,
    pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    extent: vk::Extent2D,
    kind: Kind,
    normals: Option<bool>,
    rc1: Option<u32>,
    effects: u32,
) -> Result<vk::Pipeline> {
    let vertex = shader(
        device,
        match (kind, normals.is_some()) {
            (Kind::Depth, false) if effects & 512 != 0 => {
                include_bytes!(concat!(env!("OUT_DIR"), "/cluster-sun.vert.spv"))
            }
            (Kind::Shadowed, false) if effects & 512 != 0 => {
                include_bytes!(concat!(env!("OUT_DIR"), "/cluster-shadowed.vert.spv"))
            }
            (Kind::Shadowed, true) if effects & 512 != 0 => {
                include_bytes!(concat!(env!("OUT_DIR"), "/pbr-cluster-shadowed.vert.spv"))
            }
            (Kind::Adaptive, true) if rc1.is_some() => {
                include_bytes!(concat!(env!("OUT_DIR"), "/pbr-rc1-adaptive.vert.spv"))
            }
            (Kind::Adaptive, true) if effects & 128 != 0 => {
                include_bytes!(concat!(env!("OUT_DIR"), "/pbr-rc2-adaptive.vert.spv"))
            }
            (Kind::Plain, true) => include_bytes!(concat!(env!("OUT_DIR"), "/pbr-course.vert.spv")),
            (Kind::Shadowed | Kind::Pcss, true) => {
                include_bytes!(concat!(env!("OUT_DIR"), "/pbr-shadowed.vert.spv"))
            }
            (Kind::Hybrid, true) => {
                include_bytes!(concat!(env!("OUT_DIR"), "/pbr-hybrid.vert.spv"))
            }
            (Kind::Adaptive, true) => {
                include_bytes!(concat!(env!("OUT_DIR"), "/pbr-adaptive.vert.spv"))
            }
            _ => match kind {
                Kind::PathDisplay | Kind::Background => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pt.vert.spv"))
                }
                Kind::Hud => include_bytes!(concat!(env!("OUT_DIR"), "/hud.vert.spv")),
                Kind::Particle => include_bytes!(concat!(env!("OUT_DIR"), "/particle.vert.spv")),
                Kind::Depth => include_bytes!(concat!(env!("OUT_DIR"), "/sun.vert.spv")),
                Kind::Plain | Kind::Rays | Kind::AdaptiveRays | Kind::Rt => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/course.vert.spv"))
                }
                Kind::Shadowed | Kind::Pcss => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/shadowed.vert.spv"))
                }
                Kind::Hybrid => include_bytes!(concat!(env!("OUT_DIR"), "/hybrid.vert.spv")),
                Kind::Adaptive => include_bytes!(concat!(env!("OUT_DIR"), "/adaptive.vert.spv")),
            },
        },
    )?;
    let audit = effects & (1 << 31) != 0;
    let fragment = if normals.is_some() {
        let code = if audit {
            match kind {
                Kind::Plain => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pbr-wall-course.frag.spv")).as_slice()
                }
                Kind::Shadowed => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pbr-wall-shadowed.frag.spv"))
                        .as_slice()
                }
                Kind::Pcss => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pbr-wall-pcss.frag.spv")).as_slice()
                }
                Kind::Hybrid => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pbr-wall-hybrid.frag.spv")).as_slice()
                }
                Kind::Adaptive => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pbr-wall-adaptive.frag.spv"))
                        .as_slice()
                }
                _ => unreachable!(),
            }
        } else {
            match kind {
                Kind::Plain => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pbr-course.frag.spv")).as_slice()
                }
                Kind::Shadowed => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pbr-shadowed.frag.spv")).as_slice()
                }
                Kind::Pcss => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pbr-pcss.frag.spv")).as_slice()
                }
                Kind::Hybrid => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pbr-hybrid.frag.spv")).as_slice()
                }
                Kind::Adaptive if rc1.is_some() => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pbr-rc1-adaptive.frag.spv"))
                        .as_slice()
                }
                Kind::Adaptive if effects & 128 != 0 => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pbr-rc2-adaptive.frag.spv"))
                        .as_slice()
                }
                Kind::Adaptive if effects & 64 != 0 => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pbr-early-adaptive.frag.spv"))
                        .as_slice()
                }
                Kind::Adaptive => {
                    include_bytes!(concat!(env!("OUT_DIR"), "/pbr-adaptive.frag.spv")).as_slice()
                }
                _ => unreachable!(),
            }
        };
        shader(device, code)
    } else {
        match kind {
            Kind::Hud => shader(
                device,
                include_bytes!(concat!(env!("OUT_DIR"), "/hud.frag.spv")),
            ),
            Kind::Particle => shader(
                device,
                include_bytes!(concat!(env!("OUT_DIR"), "/particle.frag.spv")),
            ),
            Kind::Plain => shader(
                device,
                include_bytes!(concat!(env!("OUT_DIR"), "/course.frag.spv")),
            ),
            Kind::Shadowed => shader(
                device,
                include_bytes!(concat!(env!("OUT_DIR"), "/shadowed.frag.spv")),
            ),
            Kind::Depth => Ok(vk::ShaderModule::null()),
            Kind::Adaptive => shader(
                device,
                include_bytes!(concat!(env!("OUT_DIR"), "/adaptive.frag.spv")),
            ),
            Kind::AdaptiveRays => shader(
                device,
                include_bytes!(concat!(env!("OUT_DIR"), "/adaptive-rays.frag.spv")),
            ),
            Kind::Pcss => shader(
                device,
                include_bytes!(concat!(env!("OUT_DIR"), "/pcss.frag.spv")),
            ),
            Kind::Background => shader(
                device,
                include_bytes!(concat!(env!("OUT_DIR"), "/menu_background.frag.spv")),
            ),
            Kind::PathDisplay => shader(
                device,
                include_bytes!(concat!(env!("OUT_DIR"), "/pt_display.frag.spv")),
            ),
            Kind::Rt => shader(
                device,
                include_bytes!(concat!(env!("OUT_DIR"), "/rt_effect.frag.spv")),
            ),
            Kind::Rays => shader(
                device,
                include_bytes!(concat!(env!("OUT_DIR"), "/rays.frag.spv")),
            ),
            Kind::Hybrid => shader(
                device,
                include_bytes!(concat!(env!("OUT_DIR"), "/hybrid.frag.spv")),
            ),
        }
    };
    // Оба модуля нужны только при создании pipeline.
    unsafe {
        let fragment = match fragment {
            Ok(module) => module,
            Err(error) => {
                device.destroy_shader_module(vertex, None);
                return Err(error);
            }
        };
        let mut stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(vertex)
                .name(c"main"),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(fragment)
                .name(c"main"),
        ];
        let entry = [
            vk::SpecializationMapEntry {
                constant_id: 0,
                offset: 0,
                size: 4,
            },
            vk::SpecializationMapEntry {
                constant_id: 1,
                offset: 4,
                size: 4,
            },
        ];
        let mut flag = [0u8; 8];
        flag[..4].copy_from_slice(&u32::from(normals.unwrap_or(false)).to_ne_bytes());
        flag[4..].copy_from_slice(&rc1.unwrap_or(effects & !128).to_ne_bytes());
        let specialization = vk::SpecializationInfo::default()
            .map_entries(&entry)
            .data(&flag);
        if normals.is_some() {
            if rc1.is_none() && effects & 128 == 0 {
                stages[0] = stages[0].specialization_info(&specialization);
            }
            stages[1] = stages[1].specialization_info(&specialization);
        }
        let bindings = [
            vk::VertexInputBindingDescription::default()
                .binding(0)
                .stride(size_of::<Vertex>() as u32),
            vk::VertexInputBindingDescription::default()
                .binding(1)
                .stride(12)
                .input_rate(vk::VertexInputRate::INSTANCE),
        ];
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
        let mut inputs = [vk::VertexInputAttributeDescription::default(); 5];
        inputs[..4].copy_from_slice(&attributes);
        inputs[4] = vk::VertexInputAttributeDescription::default()
            .location(4)
            .binding(1)
            .format(vk::Format::R32G32B32_SFLOAT);
        let instanced = usize::from(effects & 512 != 0);
        let input = vk::PipelineVertexInputStateCreateInfo::default();
        let input = if matches!(kind, Kind::PathDisplay | Kind::Background) {
            input
        } else {
            input
                .vertex_binding_descriptions(&bindings[..1 + instanced])
                .vertex_attribute_descriptions(&inputs[..4 + instanced])
        };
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
            .depth_test_enable(!matches!(
                kind,
                Kind::Hud | Kind::PathDisplay | Kind::Background
            ))
            .depth_write_enable(!matches!(
                kind,
                Kind::Hud | Kind::Particle | Kind::PathDisplay | Kind::Background
            ))
            .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
        let color = vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(
                !audit
                    && !matches!(
                        kind,
                        Kind::Rays
                            | Kind::AdaptiveRays
                            | Kind::Rt
                            | Kind::PathDisplay
                            | Kind::Background
                    ),
            )
            .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(if kind == Kind::Hud {
                vk::BlendFactor::ONE_MINUS_SRC_ALPHA
            } else {
                vk::BlendFactor::ZERO
            })
            .color_write_mask(vk::ColorComponentFlags::RGBA);
        let writes = [color; 3];
        let blend = vk::PipelineColorBlendStateCreateInfo::default()
            .attachments(&writes[..if kind == Kind::Rt { 3 } else { 1 }]);
        let create = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages[..if kind == Kind::Depth { 1 } else { 2 }])
            .vertex_input_state(&input)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth)
            .layout(layout)
            .render_pass(pass);
        let create = if kind == Kind::Depth {
            create
        } else {
            create.color_blend_state(&blend)
        };
        let states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&states);
        let create = if matches!(kind, Kind::AdaptiveRays | Kind::Adaptive) {
            create.dynamic_state(&dynamic)
        } else {
            create
        };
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
    assert_eq!(size_of::<View>(), 128);
    assert_eq!(std::mem::offset_of!(View, sun), 96);
    assert_eq!(std::mem::offset_of!(View, map), 112);
    assert_eq!(std::mem::offset_of!(View, camera), 80);
    assert_eq!(std::mem::offset_of!(View, rotation), 64);
    for binary in [
        include_bytes!(concat!(env!("OUT_DIR"), "/course.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/course.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/shadowed.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/shadowed.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/sun.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/cluster-sun.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/cluster-shadowed.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-cluster-shadowed.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pcss.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/rays.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/hud.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/hud.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/hybrid.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/hybrid.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/adaptive.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/adaptive.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/adaptive-rays.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-course.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-shadowed.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-pcss.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-hybrid.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-adaptive.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-course.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-shadowed.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-hybrid.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-adaptive.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-rc1-adaptive.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-rc1-adaptive.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-early-adaptive.frag.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-rc2-adaptive.vert.spv")).as_slice(),
        include_bytes!(concat!(env!("OUT_DIR"), "/pbr-rc2-adaptive.frag.spv")).as_slice(),
    ] {
        let words = ash::util::read_spv(&mut Cursor::new(binary)).unwrap();
        assert_eq!(words[0], 0x07230203);
        assert!(words[1] <= 0x00010300);
        println!("SPIR-V version {:#x} words={}", words[1], words.len());
    }
}
