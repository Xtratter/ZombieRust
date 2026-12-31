use super::{Probe, Sun, Vec3, vec3, vk};
use crate::trace::{Node, Tree};

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Query {
    point: [f32; 4],
    normal: [f32; 4],
    direction: [f32; 4],
    value: [f32; 4],
    facts: [f32; 4],
}

impl Query {
    fn new(
        point: Vec3,
        normal: Vec3,
        direction: Vec3,
        limit: f32,
        material: u32,
        mode: u32,
    ) -> Self {
        Self {
            point: point.extend(material as f32).to_array(),
            normal: normal.extend(mode as f32).to_array(),
            direction: direction.extend(limit).to_array(),
            ..Default::default()
        }
    }
}

struct Dispatch<'a> {
    gpu: &'a Probe,
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    offset: u64,
}

impl<'a> Dispatch<'a> {
    fn new(gpu: &'a Probe, code: &[u8]) -> Self {
        let d = &gpu.device;
        unsafe {
            let properties = gpu.instance.get_physical_device_properties(gpu.gpu);
            let families = gpu
                .instance
                .get_physical_device_queue_family_properties(gpu.gpu);
            let queue = families
                .iter()
                .find(|f| f.queue_flags.contains(vk::QueueFlags::GRAPHICS))
                .unwrap();
            assert!(queue.queue_flags.contains(vk::QueueFlags::COMPUTE));
            let offset = (gpu.size / 2)
                .next_multiple_of(properties.limits.min_storage_buffer_offset_alignment);
            let bindings = [0, 1].map(|i| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(i)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
            });
            let set_layout = d
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                    None,
                )
                .unwrap();
            let push = [vk::PushConstantRange::default()
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .size(16)];
            let layout = d
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default()
                        .set_layouts(&[set_layout])
                        .push_constant_ranges(&push),
                    None,
                )
                .unwrap();
            let sizes = [vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(2)];
            let pool = d
                .create_descriptor_pool(
                    &vk::DescriptorPoolCreateInfo::default()
                        .max_sets(1)
                        .pool_sizes(&sizes),
                    None,
                )
                .unwrap();
            let set = d
                .allocate_descriptor_sets(
                    &vk::DescriptorSetAllocateInfo::default()
                        .descriptor_pool(pool)
                        .set_layouts(&[set_layout]),
                )
                .unwrap()[0];
            let module = super::super::shader(d, code).unwrap();
            let stage = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(module)
                .name(c"main");
            let info = vk::ComputePipelineCreateInfo::default()
                .stage(stage)
                .layout(layout);
            let pipeline = d
                .create_compute_pipelines(vk::PipelineCache::null(), &[info], None)
                .unwrap()[0];
            d.destroy_shader_module(module, None);
            Self {
                gpu,
                pool,
                set,
                set_layout,
                layout,
                pipeline,
                offset,
            }
        }
    }

    fn trace(&self, nodes: &[Node], requests: &mut [Query], sun: Sun) {
        let light = sun.direction().extend(0.).to_array();
        self.run(nodes, requests, light.map(f32::to_bits));
    }

    fn run<T>(&self, nodes: &[T], requests: &mut [Query], params: [u32; 4]) {
        let gpu = self.gpu;
        let d = &gpu.device;
        let bytes = size_of_val(nodes) as u64;
        let count = size_of_val(requests) as u64;
        assert!(bytes > 0 && bytes <= self.offset && count > 0 && self.offset + count <= gpu.size);
        let info = [
            vk::DescriptorBufferInfo::default()
                .buffer(gpu.buffer)
                .range(bytes),
            vk::DescriptorBufferInfo::default()
                .buffer(gpu.buffer)
                .offset(self.offset)
                .range(count),
        ];
        let writes = [0, 1].map(|i| {
            vk::WriteDescriptorSet::default()
                .dst_set(self.set)
                .dst_binding(i)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&info[i as usize..=i as usize])
        });
        unsafe {
            d.update_descriptor_sets(&writes, &[]);
            let data = d
                .map_memory(gpu.memory, 0, gpu.size, vk::MemoryMapFlags::empty())
                .unwrap()
                .cast::<u8>();
            let result = data.add(self.offset as usize).cast::<Query>();
            std::ptr::copy_nonoverlapping(nodes.as_ptr(), data.cast::<T>(), nodes.len());
            std::ptr::copy_nonoverlapping(requests.as_ptr(), result, requests.len());
            d.reset_fences(&[gpu.fence]).unwrap();
            d.begin_command_buffer(
                gpu.cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
            .unwrap();
            d.cmd_bind_pipeline(gpu.cmd, vk::PipelineBindPoint::COMPUTE, self.pipeline);
            d.cmd_bind_descriptor_sets(
                gpu.cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.layout,
                0,
                &[self.set],
                &[],
            );
            d.cmd_push_constants(
                gpu.cmd,
                self.layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                std::slice::from_raw_parts(params.as_ptr().cast::<u8>(), size_of_val(&params)),
            );
            d.cmd_dispatch(gpu.cmd, (requests.len() as u32).div_ceil(64), 1, 1);
            d.end_command_buffer(gpu.cmd).unwrap();
            d.queue_submit(
                gpu.queue,
                &[vk::SubmitInfo::default().command_buffers(&[gpu.cmd])],
                gpu.fence,
            )
            .unwrap();
            d.wait_for_fences(&[gpu.fence], true, 5_000_000_000)
                .unwrap();
            std::ptr::copy_nonoverlapping(result, requests.as_mut_ptr(), requests.len());
            d.unmap_memory(gpu.memory);
        }
    }
}

impl Drop for Dispatch<'_> {
    fn drop(&mut self) {
        unsafe {
            let d = &self.gpu.device;
            d.destroy_pipeline(self.pipeline, None);
            d.destroy_pipeline_layout(self.layout, None);
            d.destroy_descriptor_pool(self.pool, None);
            d.destroy_descriptor_set_layout(self.set_layout, None);
        }
    }
}

#[test]
#[ignore = "Вычислительный стенд RallyNVX на Vulkan"]
fn gpu_rally_rt() {
    let mut gpu = Probe::new();
    gpu.with_workshop();
    let mut tree = Tree::surfaces(&gpu.scene.data().0[..gpu.scene.static_count()]);
    let dispatch = Dispatch::new(
        &gpu,
        include_bytes!(concat!(env!("OUT_DIR"), "/rt.comp.spv")),
    );
    let at = |p, direction, limit| Query::new(p, Vec3::Y, direction, limit, 0, 0);
    let mut queries = [
        at(vec3(6.5, 1., -27.), Vec3::Y, 4.),
        at(vec3(6.5, 1., -27.), Vec3::Y, 1.),
        at(vec3(6.7, 0.74, -27.), -Vec3::Z, 4.),
        at(vec3(6.5, 1., -27.), -Vec3::Y, 4.),
        at(vec3(0., 1., -20.), Vec3::Y, 10.),
        Query::new(vec3(6.5, 0., -27.), Vec3::Y, Vec3::Y, 0.5, 2, 1),
        Query::new(vec3(6.5, 0., -27.), Vec3::Y, Vec3::Y, 4., 2, 2),
        Query::new(vec3(12.8, 0.025, -27.), Vec3::Y, Vec3::Y, 4., 18, 2),
        Query::new(vec3(6.5, 0., -27.), Vec3::Y, Vec3::Y, 10., 2, 3),
    ];
    dispatch.trace(&tree.nodes, &mut queries, Sun::default());
    let id = |i: usize| queries[i].facts[0] as u32;
    assert_eq!(id(0), 1);
    assert!((queries[0].value[3] - 1.55).abs() < 0.001);
    assert_eq!(id(1), 0);
    assert_eq!(id(2), 19);
    assert_eq!(id(3), 2);
    assert_eq!(id(4), 0);
    assert_eq!(queries[6].facts[1], 0.);
    assert_eq!(queries[7].facts[1], 1.);
    assert_eq!(queries[8].facts[1], 1.);
    let weights = |depth: f32, other: f32, material: u32, n: Vec3| {
        Query::new(vec3(depth, other, 2.), Vec3::Y, n, 0., material, 4)
    };
    let mut filter = [
        weights(3., 3., 2, Vec3::Y),
        weights(3., 3.02, 2, Vec3::Y),
        weights(3., 3., 3, Vec3::Y),
        weights(3., 3.5, 2, Vec3::Y),
        weights(3., 3., 2, Vec3::X),
    ];
    dispatch.trace(&tree.nodes, &mut filter, Sun::default());
    assert_eq!(filter[0].facts[3], 1.);
    assert!((0.0..1.0).contains(&filter[1].facts[3]));
    assert!(filter[2..].iter().all(|q| q.facts[3] == 0.));
    let mut samples = [Query::default(); 512];
    for (i, q) in samples.iter_mut().enumerate() {
        let p = vec3(9.25, 0., -25.43);
        *q = if i < 256 {
            Query::new(p, Vec3::Y, Vec3::Y, 0.6, 2, 1)
        } else {
            Query::new(vec3(6.5, 0.008, -27.9), Vec3::Y, Vec3::Y, 10., 15, 3)
        };
    }
    dispatch.trace(&tree.nodes, &mut samples, Sun::default());
    for (name, group) in [("AO", &samples[..256]), ("GI", &samples[256..])] {
        let hits = group.iter().filter(|q| q.facts[2] == 1.).count();
        let rays = group.iter().map(|q| q.facts[1] as usize).sum::<usize>();
        let energy = group.iter().map(|q| q.value[0]).sum::<f32>();
        println!(
            "{name}: rays {rays} hits {hits} misses {} energy {energy:.4}",
            rays - hits
        );
        assert!(hits > 0 && energy > 0. && rays == 256);
    }
    // Проверяем, что смена солнца меняет свет от найденных поверхностей.
    let before = samples;
    dispatch.trace(
        &tree.nodes,
        &mut samples,
        Sun {
            quarter: 2,
            low: true,
            ..Default::default()
        },
    );
    assert!(
        before[256..]
            .iter()
            .zip(&samples[256..])
            .any(|(a, b)| a.value != b.value)
    );
    assert!(
        before[..256]
            .iter()
            .zip(&samples[..256])
            .all(|(a, b)| a.value == b.value)
    );
    let fixed = tree.nodes.len();
    let mut scene = crate::scene::Scene::yard(&gpu.level);
    let mut p = super::Player::new(&gpu.level, 20. / 9.).pose;
    let layout = super::Layout::new(
        super::vec2(2400., 1080.),
        super::Vec2::ZERO,
        super::Vec2::ZERO,
    );
    let mut reflection = [Query::default(); 64];
    let mut grounded = None;
    let mut animated = crate::movement::Animator::default();
    let mut actor = super::Player::new(&gpu.level, 20. / 9.);
    for y in [0.025, 0.865, 0.025] {
        p.feet = vec3(12.8, y, -26.9);
        actor.pose = p;
        actor.grounded = y < 0.5;
        animated.step(
            &gpu.level,
            p,
            0.,
            &actor,
            crate::movement::Options::ON,
            true,
        );
        let rig = animated.sample(&gpu.level, p, 1.);
        let vertices = scene.update_visual(p, &super::Input::default(), layout, false, rig);
        tree.add_surfaces(
            &vertices[gpu.scene.static_count()..],
            gpu.scene.static_count(),
        );
        tree.update(p.feet);
        assert!(tree.nodes.len() > fixed);
        for (i, q) in reflection.iter_mut().enumerate() {
            let origin = vec3(12.6 + i as f32 * 0.006, 0.025, -27.5);
            *q = Query::new(origin, Vec3::Y, vec3(0., 0.22, -1.).normalize(), 4., 18, 2);
        }
        dispatch.trace(&tree.nodes, &mut reflection, Sun::default());
        let count = reflection.iter().filter(|q| q.facts[0] == 9.).count();
        println!("reflection y {y:.3} / hero {count} / 64");
        if y > 0.5 {
            assert_eq!(count, 0);
        } else {
            assert!(count > 0);
            if let Some(first) = grounded {
                assert_eq!(first, count);
            }
            grounded = Some(count);
        }
    }
    println!(
        "nodes {} / {} bytes",
        tree.nodes.len(),
        size_of_val(tree.nodes.as_slice())
    );
}

#[test]
#[ignore = "Восстановление на границе нормалей, глубины и материалов"]
fn gpu_rally_resolve() {
    let gpu = Probe::new();
    let dispatch = Dispatch::new(
        &gpu,
        include_bytes!(concat!(env!("OUT_DIR"), "/rt_resolve.comp.spv")),
    );
    let sample = |id, depth, normal, value| {
        let mut q = Query::new(Vec3::ZERO, normal, Vec3::Y, depth, id, 3);
        q.value = [value, 0., 0., 0.];
        q.facts[1] = 1.;
        q
    };
    let mut low = [
        sample(2, 2., Vec3::Y, 0.2),
        sample(2, 2., Vec3::Y, 0.6),
        sample(3, 2., Vec3::Y, 0.9),
        sample(2, 5., Vec3::Y, 0.9),
        sample(2, 2., Vec3::X, 0.9),
    ];
    let mut full = [sample(2, 2., Vec3::Y, 0.1); 20];
    full[16].point[3] = 10.;
    for filter in [0, 1] {
        dispatch.run(&low, &mut full, [20, 1, 4, filter]);
        assert!(full[..16].iter().all(|q| q.value[0] <= 0.60001));
        assert!(full[3].value[0] > 0.2 && full[3].value[0] < 0.6);
        assert!(full[16].facts[3] == 0. && full[16].value[0] == 0.1);
        assert!(full[5].facts[3] > 0.);
        println!(
            "filter {filter} / seam {:.4} / fallback {:.4}",
            full[3].value[0], full[16].value[0]
        );
    }
    for q in &mut low {
        q.normal[3] = 2.;
        q.facts[0] = 0.;
    }
    for q in &mut full {
        q.normal[3] = 2.;
        q.value[0] = 0.25;
    }
    dispatch.run(&low, &mut full, [20, 1, 4, 0]);
    assert!(full.iter().all(|q| q.value[0] == 0.25 && q.facts[3] == 0.));
}

fn setup_scene() -> Probe {
    let mut gpu = Probe::with_size(2400, 1080);
    gpu.with_workshop();
    gpu.graphics.pbr = true;
    gpu.graphics.normals = true;
    gpu.graphics.atmosphere = crate::atmosphere::Atmosphere::default().control(0.125);
    gpu.use_pose_pitch = true;
    gpu
}

fn point_camera(gpu: &Probe, eye: Vec3, target: Vec3) -> super::Pose {
    let mut p = super::Player::new(&gpu.level, 20. / 9.).pose;
    p.camera = eye;
    let v = (target - eye).normalize();
    p.yaw = v.x.atan2(v.z);
    p.pitch = v.y.asin();
    p
}

fn pixels(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(p, q)| p != q)
        .count()
}

#[test]
#[ignore = "Реальные вторичные лучи, переключения и сравнения на основном рендерере Vulkan"]
fn gpu_rt_effects_export() {
    let mut gpu = setup_scene();
    let sun = Sun::default();
    let ao = point_camera(&gpu, vec3(8.7, 1.15, -23.8), vec3(9.25, 0., -25.58));
    let reflection = point_camera(&gpu, vec3(14.65, 1.52, -26.85), vec3(12.6, 0.025, -26.85));
    let gi = crate::scene::workshop::inspect(&gpu.level, 20. / 9., false);
    gpu.inspect = true;
    let mode = super::Shadows::Adaptive;
    let shoot = |gpu: &mut Probe, p: super::Pose, strength: [u8; 3], sun| {
        gpu.graphics.rays = crate::pipeline::rt::Options {
            power: strength,
            quality: 1,
        };
        let pixels = gpu.render(p, p.camera, p.projection(20. / 9.), sun, mode);
        assert!(gpu.graphics.pbr_active());
        pixels
    };
    for (i, (name, p)) in [("contact", ao), ("reflection", reflection), ("bounce", gi)]
        .into_iter()
        .enumerate()
    {
        let a = shoot(&mut gpu, p, [0; 3], sun);
        let mut power = [0; 3];
        power[i] = 4;
        let b = shoot(&mut gpu, p, power, sun);
        let n = pixels(&a, &b);
        println!("RT {name} changed {n} / {}", gpu.graphics.rt_status());
        assert!(n > 20, "{name} no visible response");
        assert!(a == shoot(&mut gpu, p, [0; 3], sun));
        assert!(
            b != shoot(
                &mut gpu,
                p,
                power,
                Sun {
                    quarter: 1,
                    ..Default::default()
                }
            )
        );
        if let Some(output) = std::env::var_os("ZR_CAPTURE_DIR") {
            let path = std::path::Path::new(&output);
            let old = match i {
                0 => {
                    gpu.graphics.contact = 4;
                    let c = shoot(&mut gpu, p, [0; 3], sun);
                    gpu.graphics.contact = 0;
                    c
                }
                1 => {
                    gpu.graphics.reflection = 4;
                    let c = shoot(&mut gpu, p, [0; 3], sun);
                    gpu.graphics.reflection = 0;
                    c
                }
                _ => {
                    gpu.graphics.bounce = 4;
                    let c = shoot(&mut gpu, p, [0; 3], sun);
                    gpu.graphics.bounce = 0;
                    c
                }
            };
            for (tag, bytes) in [("base", a), ("rt", b), ("previous", old)] {
                std::fs::write(path.join(format!("{name}-{tag}.raw")), bytes).unwrap();
            }
        }
    }
    let dry = point_camera(&gpu, vec3(-7., 1.5, -15.), vec3(-6., 0., -10.));
    assert!(shoot(&mut gpu, dry, [0; 3], sun) == shoot(&mut gpu, dry, [0, 4, 0], sun));
    let before = shoot(&mut gpu, gi, [4; 3], sun);
    shoot(&mut gpu, dry, [4; 3], sun);
    assert!(
        before == shoot(&mut gpu, gi, [4; 3], sun),
        "растровые буферы должны обновиться после скачка"
    );
}

#[test]
#[ignore = "Стоимость RT, 8 кадров прогрева и 120 рабочих выборок"]
fn gpu_rt_effects_cost() {
    use super::{Vec2, vec2};
    use crate::{
        input::Layout,
        monitor::Monitor,
        movement::{Animator, Options},
        replay::scenarios,
        scene::Mode,
        sim::Profile,
    };
    let mut gpu = setup_scene();
    gpu.ui_mode = Some(Mode::K3);
    let mut monitor = Monitor::new(None);
    monitor.set_active(true);
    gpu.overlay = monitor
        .vertices(
            Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO),
            Mode::K3,
            Profile::B,
            true,
        )
        .to_vec();
    gpu.setup_profile();
    let mut sequence = Vec::new();
    let mut body = scenarios::spawn(&gpu.level, 5);
    let mut motion = Animator::default();
    for t in 0..256 {
        let old = body.pose;
        let vy = body.velocity.y;
        body.step(&gpu.level, scenarios::command(5, t));
        motion.step(&gpu.level, old, vy, &body, Options::ON, false);
        if t % 2 == 0 {
            sequence.push((body.pose, motion.sample(&gpu.level, body.pose, 1.)));
        }
    }
    let workshop = crate::scene::workshop::route(&gpu.level, 20. / 9.);
    let modes = [[0, 0, 0], [4, 0, 0], [0, 4, 0], [0, 0, 4], [4, 4, 4]];
    for route in ["mixed", "workshop"] {
        for round in 0..2 {
            for j in 0..modes.len() {
                let mode = if round == 0 { j } else { modes.len() - 1 - j };
                gpu.graphics.rays = crate::pipeline::rt::Options {
                    power: modes[mode],
                    quality: 1,
                };
                let mut costs = [[0.; 120]; 3];
                for (i, (p, rig)) in sequence.iter().copied().enumerate() {
                    let view = if route == "mixed" && i % 2 == 0 {
                        p
                    } else {
                        workshop[i * 899 / 127]
                    };
                    gpu.movement = rig.map(|mut rig| {
                        for foot in &mut rig.feet {
                            foot.sole += view.feet - p.feet;
                        }
                        rig
                    });
                    gpu.submit(
                        view,
                        view.camera,
                        view.projection(20. / 9.),
                        Sun::default(),
                        super::Shadows::Adaptive,
                        false,
                    );
                    assert!(gpu.graphics.pbr_active());
                    if i >= 8 {
                        costs[0][i - 8] = gpu.elapsed_gpu().unwrap().iter().sum::<f64>();
                        costs[1][i - 8] = gpu.prepare_movement.as_secs_f64() * 1000.;
                        costs[2][i - 8] = gpu.graphics.rt_upload_ms();
                    }
                }
                println!(
                    "RT {route} round {round} mode {mode} / {}",
                    gpu.graphics.rt_status()
                );
                for (idx, label) in ["GPU", "CPU", "BVH"].into_iter().enumerate() {
                    let values = &mut costs[idx];
                    values.sort_by(f64::total_cmp);
                    println!(
                        "{label} {route} {round} {mode} mean {:.3} p95 {:.3} p99 {:.3}",
                        values.iter().sum::<f64>() / 120.,
                        values[113],
                        values[118]
                    );
                }
            }
        }
    }
}
