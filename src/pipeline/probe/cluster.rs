use super::{Device, Player, Probe, Shadows, Sun, Vec3, vec3, vk};
use crate::{scene::Vertex, sim::FOV};
use std::f32::consts::TAU;
use std::time::Instant;

#[derive(Default)]
struct Mesh {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    groups: Vec<Group>,
}

struct Group {
    center: Vec3,
    radius: f32,
    error: f32,
    range: std::ops::Range<usize>,
}

fn vertex(position: Vec3, normal: Vec3) -> Vertex {
    Vertex {
        position: position.to_array(),
        normal: normal.to_array(),
        color: [0.54, 0.65, 0.69],
        material: 14,
    }
}

impl Mesh {
    fn cylinder(&mut self, center: Vec3, r: f32, h: f32, n: u32) {
        let start = self.indices.len();
        let base = self.vertices.len() as u32;
        for i in 0..n {
            let a = TAU * i as f32 / n as f32;
            let v = vec3(a.cos(), a.sin(), 0.);
            for sign in [-1., 1.] {
                let p = center + v * r + Vec3::Z * h * sign;
                self.vertices.push(vertex(p, v));
                self.vertices.push(vertex(p, Vec3::Z * sign));
            }
        }
        let cap = self.vertices.len() as u32;
        for sign in [-1., 1.] {
            self.vertices
                .push(vertex(center + Vec3::Z * h * sign, Vec3::Z * sign));
        }
        for i in 0..n {
            let a = base + 4 * i;
            let b = base + 4 * ((i + 1) % n);
            self.indices.extend([
                a,
                b,
                a + 2,
                a + 2,
                b,
                b + 2,
                a + 1,
                b + 1,
                cap,
                a + 3,
                b + 3,
                cap + 1,
            ]);
        }
        self.groups.push(Group {
            center,
            radius: r.hypot(h),
            error: r * (1. - (TAU * 0.5 / n as f32).cos()),
            range: start..self.indices.len(),
        });
    }

    fn valve(n: u32) -> Self {
        let mut mesh = Self::default();
        mesh.cylinder(Vec3::ZERO, 0.35, 0.26, n);
        for z in [-0.30, 0.30] {
            mesh.cylinder(Vec3::Z * z, 0.53, 0.055, n);
            for k in 0..8 {
                let a = TAU * k as f32 / 8.;
                let p = vec3(a.cos() * 0.43, a.sin() * 0.43, z);
                mesh.cylinder(p, 0.038, 0.085, n / 2);
            }
        }
        for k in 0..8 {
            let a = TAU * k as f32 / 8.;
            let p = vec3(a.cos() * 0.31, a.sin() * 0.31, 0.);
            mesh.cylinder(p, 0.059, 0.25, n / 2);
        }
        mesh
    }
}

fn choose(meshes: &[Mesh; 3], i: usize, projection: f32, depth: f32, limit: f32) -> usize {
    (0..3)
        .rev()
        .find(|&level| {
            let g = &meshes[level].groups[i];
            g.error * projection <= limit * (depth - g.radius).max(0.001)
        })
        .unwrap_or(0)
}

fn visible(center: Vec3, radius: f32, view: glam::Mat4) -> bool {
    let v = view.transpose();
    let w = v.w_axis;
    [
        w + v.x_axis,
        w - v.x_axis,
        w + v.y_axis,
        w - v.y_axis,
        v.z_axis,
        w - v.z_axis,
    ]
    .into_iter()
    .all(|p| p.dot(center.extend(1.)) >= -radius * p.truncate().length())
}

#[derive(Clone, Copy)]
enum Path {
    Indexed,
    Lod,
    Clusters,
}

struct Draw {
    offset: u32,
    count: u32,
    instances: u32,
    first: u32,
}
struct Selection {
    indices: Vec<u32>,
    offsets: Vec<[f32; 3]>,
    calls: Vec<Draw>,
    groups: usize,
}

impl Selection {
    fn build(
        meshes: &[Mesh; 3],
        objects: &[Vec3],
        path: Path,
        view: glam::Mat4,
        limit: f32,
    ) -> Self {
        let mut result = Self {
            indices: Vec::new(),
            offsets: Vec::new(),
            calls: Vec::new(),
            groups: 0,
        };
        let projection = 540. / (FOV * 0.5).tan();
        let base = [
            0,
            meshes[0].vertices.len() as u32,
            (meshes[0].vertices.len() + meshes[1].vertices.len()) as u32,
        ];
        let index_base = |level: usize| {
            meshes[..level]
                .iter()
                .map(|m| m.indices.len() as u32)
                .sum::<u32>()
        };
        if matches!(path, Path::Clusters) {
            result.offsets.push([0.; 3]);
            let stride = meshes.iter().map(|m| m.vertices.len() as u32).sum::<u32>();
            for (id, &object) in objects.iter().enumerate() {
                for (i, g) in meshes[0].groups.iter().enumerate() {
                    let center = object + g.center;
                    if !visible(center, g.radius, view) {
                        continue;
                    }
                    let level = choose(meshes, i, projection, (view * center.extend(1.)).w, limit);
                    let mesh = &meshes[level];
                    let offset = base[level] + id as u32 * stride;
                    result.indices.extend(
                        mesh.indices[mesh.groups[i].range.clone()]
                            .iter()
                            .map(|x| x + offset),
                    );
                    result.groups += 1;
                }
            }
            result.calls.push(Draw {
                offset: 0,
                count: result.indices.len() as u32,
                instances: 1,
                first: 0,
            });
        } else {
            for level in 0..3 {
                let first = result.offsets.len() as u32;
                for &object in objects {
                    if !visible(object, 0.76, view) {
                        continue;
                    }
                    let depth = (view * object.extend(1.)).w;
                    let pick = if matches!(path, Path::Indexed) {
                        0
                    } else {
                        choose(meshes, 1, projection, depth, limit)
                    };
                    if pick == level {
                        result.offsets.push(object.to_array());
                    }
                }
                let instances = result.offsets.len() as u32 - first;
                if instances != 0 {
                    result.groups += instances as usize * meshes[level].groups.len();
                    result.calls.push(Draw {
                        offset: index_base(level),
                        count: meshes[level].indices.len() as u32,
                        instances,
                        first,
                    });
                }
            }
        }
        result
    }
}

#[test]
fn bound_and_lod_selection() {
    let meshes = [Mesh::valve(32), Mesh::valve(16), Mesh::valve(8)];
    for m in &meshes {
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
        let mut start = 0;
        for g in &m.groups {
            assert_eq!(g.range.start, start);
            start = g.range.end;
            for &i in &m.indices[g.range.clone()] {
                assert!(
                    Vec3::from(m.vertices[i as usize].position).distance(g.center)
                        <= g.radius + 0.00001
                );
            }
        }
        assert_eq!(start, m.indices.len());
    }
    for i in 0..meshes[0].groups.len() {
        let mut last = 0;
        for depth in 1..100 {
            let level = choose(&meshes, i, 800., depth as f32, 1.);
            assert!(level >= last);
            last = level;
        }
    }
}

pub(crate) struct Batch {
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    main: vk::Pipeline,
    simple: vk::Pipeline,
    shadow: vk::Pipeline,
    vertex: u64,
    index: u64,
    instance: u64,
    all: Draw,
    calls: Vec<Draw>,
    basic: bool,
    clustered: bool,
    bytes: u64,
}

impl Batch {
    fn new(gpu: &Probe, meshes: &[Mesh; 3], objects: &[Vec3]) -> Self {
        use super::super::{Kind, create_variant};
        let d = &gpu.device;
        let map = gpu.graphics.shadow.as_ref().unwrap();
        let layout = gpu.graphics.materials.as_ref().unwrap().layout;
        let pipeline = |pbr: bool| {
            create_variant(
                d,
                gpu.pass,
                if pbr { layout } else { map.layout },
                gpu.extent,
                Kind::Shadowed,
                pbr.then_some(true),
                None,
                512 | 31,
            )
            .unwrap()
        };
        let shadow = create_variant(
            d,
            map.pass,
            map.layout,
            map.extent,
            Kind::Depth,
            None,
            None,
            512,
        )
        .unwrap();
        let vertices: Vec<_> = meshes
            .iter()
            .flat_map(|m| m.vertices.iter().copied())
            .collect();
        let mut expanded = Vec::with_capacity(vertices.len() * objects.len());
        for &origin in objects {
            expanded.extend(vertices.iter().map(|&v| Vertex {
                position: (Vec3::from(v.position) + origin).to_array(),
                ..v
            }));
        }
        let mut indices: Vec<u32> = Vec::new();
        let mut base = 0;
        for mesh in meshes {
            indices.extend(mesh.indices.iter().map(|&i| i + base));
            base += mesh.vertices.len() as u32;
        }
        let vertex = std::mem::size_of_val(&vertices[..]) as u64;
        let index = vertex + std::mem::size_of_val(&expanded[..]) as u64;
        let all_indices = std::mem::size_of_val(&indices[..]) as u64;
        let instance =
            index + all_indices + objects.len() as u64 * meshes[0].indices.len() as u64 * 4;
        let size = instance + objects.len() as u64 * 24 + 12;
        unsafe {
            let buffer = d
                .create_buffer(
                    &vk::BufferCreateInfo::default().size(size).usage(
                        vk::BufferUsageFlags::VERTEX_BUFFER | vk::BufferUsageFlags::INDEX_BUFFER,
                    ),
                    None,
                )
                .unwrap();
            let req = d.get_buffer_memory_requirements(buffer);
            let properties = gpu.instance.get_physical_device_memory_properties(gpu.gpu);
            let memory = super::allocate(
                d,
                &properties,
                req,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )
            .unwrap();
            d.bind_buffer_memory(buffer, memory, 0).unwrap();
            let ptr = d
                .map_memory(memory, 0, size, vk::MemoryMapFlags::empty())
                .unwrap()
                .cast::<u8>();
            let copy = |offset: u64, src: *const u8, bytes: u64| {
                std::ptr::copy_nonoverlapping(src, ptr.add(offset as usize), bytes as usize)
            };
            copy(0, vertices.as_ptr().cast(), vertex);
            copy(vertex, expanded.as_ptr().cast(), index - vertex);
            copy(index, indices.as_ptr().cast(), all_indices);
            copy(instance, objects.as_ptr().cast(), objects.len() as u64 * 12);
            d.unmap_memory(memory);
            Self {
                buffer,
                memory,
                main: pipeline(true),
                simple: pipeline(false),
                shadow,
                vertex,
                index,
                instance,
                all: Draw {
                    offset: 0,
                    count: meshes[0].indices.len() as u32,
                    instances: objects.len() as u32,
                    first: 0,
                },
                calls: Vec::new(),
                basic: false,
                clustered: false,
                bytes: req.size,
            }
        }
    }

    fn upload(&mut self, d: &Device, selection: Selection) {
        unsafe {
            let ptr = d
                .map_memory(self.memory, 0, self.bytes, vk::MemoryMapFlags::empty())
                .unwrap()
                .cast::<u8>();
            let index = self.index
                + u64::from(self.all.count + self.all.count / 2 + self.all.count / 4) * 4;
            if !selection.indices.is_empty() {
                std::ptr::copy_nonoverlapping(
                    selection.indices.as_ptr(),
                    ptr.add(index as usize).cast(),
                    selection.indices.len(),
                );
            }
            std::ptr::copy_nonoverlapping(
                selection.offsets.as_ptr(),
                ptr.add((self.instance + 12 * u64::from(self.all.instances)) as usize)
                    .cast(),
                selection.offsets.len(),
            );
            d.unmap_memory(self.memory);
        }
        self.clustered = !selection.indices.is_empty();
        self.calls = selection.calls;
        if !selection.indices.is_empty() {
            self.calls[0].offset = self.all.count + self.all.count / 2 + self.all.count / 4;
        }
    }

    pub(crate) fn draw(&self, d: &Device, cmd: vk::CommandBuffer, shadow: bool) {
        let clustered = !shadow && self.clustered;
        let offset = if shadow {
            self.instance
        } else {
            self.instance + 12 * u64::from(self.all.instances)
        };
        let pipeline = if shadow {
            self.shadow
        } else if self.basic {
            self.simple
        } else {
            self.main
        };
        unsafe {
            d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
            d.cmd_bind_vertex_buffers(
                cmd,
                0,
                &[self.buffer, self.buffer],
                &[if clustered { self.vertex } else { 0 }, offset],
            );
            d.cmd_bind_index_buffer(cmd, self.buffer, self.index, vk::IndexType::UINT32);
            let calls = if shadow {
                std::slice::from_ref(&self.all)
            } else {
                &self.calls
            };
            for call in calls {
                d.cmd_draw_indexed(cmd, call.count, call.instances, call.offset, 0, call.first);
            }
        }
    }
    pub(super) fn destroy(self, d: &Device) {
        unsafe {
            for p in [self.main, self.simple, self.shadow] {
                d.destroy_pipeline(p, None);
            }
            d.destroy_buffer(self.buffer, None);
            d.free_memory(self.memory, None);
        }
    }
}

#[test]
#[ignore = "Vulkan. Сравнение индексированного вывода, LOD и групп на одинаковых камерах"]
fn gpu_valves() {
    let mut gpu = Probe::with_size(2400, 1080);
    gpu.graphics.pbr = true;
    gpu.graphics.normals = true;
    let mode = Shadows::Quality;
    let aspect = 20. / 9.;
    let mut pose = Player::new(&gpu.level, aspect).pose;
    pose.feet = vec3(3., 0., -16.);
    pose.pitch = -0.08;
    gpu.render(
        pose,
        pose.camera,
        pose.projection(aspect),
        Sun::default(),
        mode,
    );
    gpu.graphics.timing = Some(
        unsafe {
            gpu.device.create_query_pool(
                &vk::QueryPoolCreateInfo::default()
                    .query_type(vk::QueryType::TIMESTAMP)
                    .query_count(crate::pipeline::GPU_QUERIES),
                None,
            )
        }
        .unwrap(),
    );
    let prep = Instant::now();
    let meshes = [Mesh::valve(32), Mesh::valve(16), Mesh::valve(8)];
    let objects: Vec<_> = (0..36)
        .map(|i| {
            vec3(
                3. + (i % 6) as f32 * 1.25 - 3.1,
                0.65 + (i / 6 % 2) as f32 * 0.25,
                -11. + (i / 6) as f32 * 2.4,
            )
        })
        .collect();
    println!(
        "mesh preparation {:.3}ms / triangles {:?} / {} groups",
        prep.elapsed().as_secs_f64() * 1000.,
        meshes.each_ref().map(|m| m.indices.len() / 3),
        meshes[0].groups.len()
    );
    for n in [1, 36] {
        let objects = if n == 1 { &objects[2..3] } else { &objects[..] };
        let start = Instant::now();
        gpu.graphics.extra = Some(Batch::new(&gpu, &meshes, objects));
        println!(
            "{n} instances prep {:.3}ms / memory {} B",
            start.elapsed().as_secs_f64() * 1000.,
            gpu.graphics.extra.as_ref().unwrap().bytes
        );
        let variants = [
            ("simple", Path::Indexed, 0.),
            ("indexed", Path::Indexed, 0.),
            ("lod05", Path::Lod, 0.5),
            ("cluster05", Path::Clusters, 0.5),
            ("lod1", Path::Lod, 1.),
            ("cluster1", Path::Clusters, 1.),
            ("lod2", Path::Lod, 2.),
            ("cluster2", Path::Clusters, 2.),
        ];
        // Контроль кадра на трёх точках движения отдельно от серии таймингов.
        for k in [0, 20, 39] {
            pose.yaw = (k as f32 - 20.) * 0.011;
            pose.camera = vec3(3. + (k as f32 - 20.) * 0.08, 1.9, -19.);
            let view = pose.projection(aspect);
            let mut reference = Vec::new();
            for &(name, path, limit) in &variants[1..] {
                let selection = Selection::build(&meshes, objects, path, view, limit);
                let batch = gpu.graphics.extra.as_mut().unwrap();
                batch.basic = false;
                batch.upload(&gpu.device, selection);
                let frame = gpu.render(pose, pose.camera, view, Sun::default(), mode);
                if reference.is_empty() {
                    reference = frame;
                    continue;
                }
                let mut changed = 0;
                let mut large = 0;
                let mut max = 0;
                for (p, q) in frame.chunks_exact(4).zip(reference.chunks_exact(4)) {
                    let delta = p.iter().zip(q).map(|(&a, &b)| a.abs_diff(b)).max().unwrap();
                    changed += usize::from(delta > 0);
                    large += usize::from(delta > 24);
                    max = max.max(delta);
                }
                println!("{n} {name} view {k} changed {changed} above24 {large} max {max}");
            }
        }
        for round in 0..2 {
            for i in 0..variants.len() {
                let (name, path, limit) = variants[if round == 0 {
                    i
                } else {
                    variants.len() - 1 - i
                }];
                let mut times = Vec::new();
                let mut cpu = Vec::new();
                let mut shadow = Vec::new();
                let mut main = Vec::new();
                let mut calls = 0;
                let mut triangles = 0;
                let mut groups = 0;
                for k in 0..40 {
                    pose.yaw = (k as f32 - 20.) * 0.011;
                    pose.camera = vec3(3. + (k as f32 - 20.) * 0.08, 1.9, -19.);
                    let view = pose.projection(aspect);
                    let begin = Instant::now();
                    let selection = Selection::build(&meshes, objects, path, view, limit);
                    let batch = gpu.graphics.extra.as_mut().unwrap();
                    batch.basic = name == "simple";
                    if k >= 8 {
                        groups += selection.groups;
                        calls += selection.calls.len();
                        triangles += selection
                            .calls
                            .iter()
                            .map(|call| call.count * call.instances / 3)
                            .sum::<u32>();
                    }
                    batch.upload(&gpu.device, selection);
                    let cost = begin.elapsed().as_secs_f64() * 1000.;
                    let begin = Instant::now();
                    gpu.submit(pose, pose.camera, view, Sun::default(), mode, false);
                    let elapsed = begin.elapsed().as_secs_f64() * 1000.;
                    if k >= 8 {
                        let query = gpu.elapsed_gpu().unwrap();
                        cpu.push(cost);
                        times.push(elapsed);
                        shadow.push(query[0]);
                        main.push(query[1] + query[2]);
                    }
                }
                let stats = |v: &mut Vec<f64>| {
                    v.sort_by(f64::total_cmp);
                    format!("{:.3}/{:.3}", v.iter().sum::<f64>() / 32., v[30])
                };
                println!(
                    "{n} {round} {name} cpu {} shadow {} main {} fence {} draws {:.2} triangles {:.0} groups {:.1}",
                    stats(&mut cpu),
                    stats(&mut shadow),
                    stats(&mut main),
                    stats(&mut times),
                    calls as f64 / 32.,
                    triangles as f64 / 32.,
                    groups as f64 / 32.
                );
            }
        }
        gpu.graphics.extra.take().unwrap().destroy(&gpu.device);
    }
}
