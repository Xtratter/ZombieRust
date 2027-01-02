mod adaptive;
mod atmosphere;
mod benchmark;
mod camera;
mod dialog;
mod gait_replay;
mod gi_replay;
mod input;
mod level;
mod metrics;
mod monitor;
mod movement;
mod particles;
mod pipeline;
#[cfg(test)]
mod replay;
mod scene;
mod sim;
mod state;
mod sun;
mod timing;
mod trace;
mod verify;
mod vulkan;
mod wall_replay;
mod window;

use android_activity::{
    AndroidApp, InputStatus, MainEvent, PollEvent,
    input::{InputEvent, KeyAction, Keycode, MotionAction, Source},
};
use glam::{Vec2, vec2};
use input::{Input, Layout, Touch};
use level::Level;
use metrics::{Counts, Sample};
use monitor::{Choice, Monitor};
use scene::Scene;
use sim::{Clock, Player, Pose, Profile};
use state::{Event, State};
use std::time::{Duration, Instant};
use vulkan::{Frame, Renderer};

struct Game {
    state: State,
    window: window::Window,
    level: Level,
    other_level: Level,
    scene: Scene,
    other_scene: Scene,
    player: Player,
    previous: Pose,
    camera: camera::Controller,
    rendered_camera: Option<camera::Settings>,
    motion: movement::Animator,
    particles: particles::System,
    return_player: Option<Player>,
    inspection: Option<bool>,
    sample_view: Option<usize>,
    sequence: bool,
    short_result: Option<String>,
    writer: Option<std::sync::mpsc::Sender<(&'static str, String)>>,
    trace: timing::Trace,
    long_result: bool,
    copy_short: bool,
    report_file: Option<&'static str>,
    running: Option<Choice>,
    clipboard: Option<std::sync::mpsc::Receiver<bool>>,
    input: Input,
    info_press: Option<(i32, Instant, bool, f32)>,
    monitor: Monitor,
    benchmark: Option<benchmark::Benchmark>,
    adaptive: adaptive::Adaptive,
    wind: atmosphere::Wind,
    pacer: adaptive::Pacer,
    work_start: Option<Instant>,
    checkpoint: Option<Instant>,
    bench_result: String,
    save_result: bool,
    copy_result: bool,
    open_menu: bool,
    layout: Layout,
    renderer: Option<Renderer>,
    info: String,
    error: String,
    clock: Clock,
    last_tick: Option<Instant>,
    sample: Sample,
    counts: Counts,
    focused: bool,
    frames: u64,
    suboptimal: u64,
    moving_ticks: u64,
    instance: u64,
    process: u64,
    in_process: u64,
    failed: bool,
}

impl Game {
    fn new(app: &AndroidApp) -> Self {
        static INSTANCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let in_process = INSTANCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let instance = instance_id(app, "instance");
        static PROCESS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        let process = *PROCESS.get_or_init(|| instance_id(app, "process"));
        let mut game = Self::with_ids(process, instance, in_process);
        game.monitor = Monitor::new(app.internal_data_path().map(|dir| dir.join("monitor.v1")));
        game.adaptive.reset(game.monitor.options());
        if let Some(dir) = app.internal_data_path() {
            let (tx, rx) = std::sync::mpsc::channel::<(&'static str, String)>();
            if std::thread::Builder::new()
                .name("zr-report".into())
                .spawn(move || {
                    while let Ok((name, report)) = rx.recv() {
                        let target = dir.join(name);
                        let temporary = target.with_extension("tmp");
                        if std::fs::write(&temporary, report).is_ok() {
                            let _ = std::fs::rename(temporary, target);
                        }
                    }
                })
                .is_ok()
            {
                game.writer = Some(tx);
            }
        }
        game.bench_result = app
            .internal_data_path()
            .and_then(|dir| std::fs::read_to_string(dir.join("shadow-test.txt")).ok())
            .unwrap_or_default();
        if let Some(dir) = app.internal_data_path() {
            for key in monitor::TESTS {
                if let Ok(text) = std::fs::read_to_string(dir.join(key.result_file())) {
                    game.monitor.remember(key, &text);
                }
            }
        }
        game
    }

    fn with_ids(process: u64, instance: u64, in_process: u64) -> Self {
        let level = Level::with_workshop();
        let scene = Scene::yard(&level);
        let other_level = Level::new();
        let other_scene = Scene::new(&other_level);
        let player = Player::new(&level, 20. / 9.);
        Self {
            state: State::default(),
            window: window::Window::default(),
            previous: player.pose,
            camera: Default::default(),
            rendered_camera: None,
            motion: Default::default(),
            particles: Default::default(),
            return_player: None,
            inspection: None,
            sample_view: None,
            sequence: false,
            short_result: None,
            writer: None,
            trace: Default::default(),
            long_result: false,
            copy_short: false,
            report_file: None,
            running: None,
            clipboard: None,
            level,
            other_level,
            scene,
            other_scene,
            player,
            input: Input::default(),
            info_press: None,
            monitor: Monitor::new(None),
            benchmark: None,
            adaptive: adaptive::Adaptive::default(),
            wind: Default::default(),
            pacer: adaptive::Pacer::default(),
            work_start: None,
            checkpoint: None,
            bench_result: String::new(),
            save_result: false,
            copy_result: false,
            open_menu: false,
            layout: {
                let layout = Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO);
                if cfg!(test) {
                    layout.density(2.25)
                } else {
                    layout
                }
            },
            renderer: None,
            info: String::new(),
            error: String::new(),
            clock: Clock::default(),
            last_tick: None,
            sample: Sample::default(),
            counts: Counts::default(),
            focused: true,
            frames: 0,
            suboptimal: 0,
            moving_ticks: 0,
            instance,
            process,
            in_process,
            failed: false,
        }
    }

    fn change(&mut self, event: Event) {
        self.pacer.reset();
        self.adaptive.pause();
        self.wind.pause();
        self.work_start = None;
        self.cancel_with(&format!("{event:?}"));
        let was_active = self.state.active();
        self.state.update(event);
        if self.state.active() {
            self.window.request();
        } else {
            self.window.suspend();
        }
        if self.renderer.take().is_some() {
            self.counts.rebuilds += 1;
            match event {
                Event::Pause => self.counts.pause += 1,
                Event::Window(_) | Event::Close | Event::Resume => self.counts.window += 1,
                Event::Resize(_) => self.counts.resize += 1,
                Event::Suboptimal => self.counts.suboptimal += 1,
                Event::OutOfDate => self.counts.outdated += 1,
                Event::SurfaceLost => self.counts.lost += 1,
            }
        }
        self.failed = false;
        // Пересоздание swapchain в активном окне не является паузой.
        // Сохраняем дробный остаток шага даже при повторных ошибках WSI.
        if was_active != self.state.active() {
            self.motion.sync();
            self.clock.pause();
            self.last_tick = None;
            self.previous = self.player.pose;
            if self.state.active() {
                self.sample.restart();
            } else {
                self.sample.interrupt(self.counts);
            }
        }
        if !self.state.active() {
            self.clear_input();
            self.monitor.set_active(false);
            self.monitor.cancel_gesture();
            self.open_menu = false;
        }
    }

    fn clear_input(&mut self) {
        self.monitor.cancel_gesture();
        self.input.clear();
        self.info_press = None;
        self.player.interrupt();
    }

    fn touch(&mut self, action: Touch, id: i32, pos: Vec2, now: Instant) {
        self.layout = self.layout.with_hud(self.monitor.hud_layout());
        self.monitor.context(
            self.layout,
            self.scene.mode,
            self.player.profile,
            self.player.at_rest(),
        );
        if let Some(check) = self.benchmark.as_mut().and_then(|b| b.check.as_mut()) {
            check.input(now);
        }
        if self.benchmark.is_some() {
            if matches!(action, Touch::Down)
                && pos.distance(self.layout.center(input::Action::Info))
                    <= self.layout.radius(input::Action::Info)
            {
                self.cancel_with("Info tap");
                self.enter_menu();
            }
            return;
        }
        if self.monitor.menu {
            match self.monitor.touch_at(self.layout, action, id, pos, now) {
                Some(Choice::View) => self.toggle_view(),
                Some(key @ (Choice::MaterialPrevious | Choice::MaterialNext)) => {
                    let step = if key == Choice::MaterialPrevious {
                        -1
                    } else {
                        1
                    };
                    let count = scene::workshop::SAMPLE_COUNT as isize;
                    let pick = self
                        .sample_view
                        .map_or(0, |i| (i as isize + step).rem_euclid(count) as usize);
                    self.sample_view = Some(pick);
                    self.monitor.material_wall(true);
                }
                Some(Choice::MaterialReturn) => {
                    self.sample_view = None;
                    self.monitor.material_wall(false);
                }

                Some(key @ (Choice::Inspect | Choice::Steel))
                    if self.scene.mode == scene::Mode::K3 =>
                {
                    let steel = key == Choice::Steel;
                    self.inspection = if self.inspection == Some(steel) {
                        None
                    } else {
                        Some(steel)
                    };
                    self.monitor.close();
                    self.last_tick = None;
                    self.sample.restart();
                }
                Some(Choice::Workshop) if self.scene.mode == scene::Mode::K3 => {
                    self.inspection = None;
                    let player = if let Some(saved) = self.return_player.take() {
                        saved
                    } else {
                        let mut next = Player::new(&self.level, self.player.aspect);
                        next.profile = self.player.profile;
                        next.pose = scene::workshop::overview(&self.level, self.player.aspect);
                        self.return_player = Some(std::mem::replace(&mut self.player, next));
                        self.motion.reset();
                        self.particles.reset();
                        self.monitor.close();
                        self.previous = self.player.pose;
                        self.last_tick = None;
                        self.sample.restart();
                        return;
                    };
                    self.player = player;
                    self.motion.reset();
                    self.particles.reset();
                    self.previous = self.player.pose;
                    self.last_tick = None;
                    self.monitor.close();
                    self.sample.restart();
                }
                Some(Choice::Brake) if self.player.at_rest() => self.toggle_brake(),
                Some(Choice::Diagnostics) => self.input.info = true,
                Some(Choice::Long) => self.report_file = Some("poco-60-long.txt"),
                Some(Choice::Journal) => self.report_file = Some("vulkan.txt"),
                Some(Choice::TestReport(file)) => self.report_file = Some(file),
                Some(Choice::CopyReport) => self.report_file = Some("clipboard"),
                Some(Choice::Last) => self.copy_result = true,
                Some(Choice::Short) => self.copy_short = true,
                Some(
                    key @ (Choice::Benchmark
                    | Choice::Endurance
                    | Choice::MaterialTest
                    | Choice::Verify
                    | Choice::Quick
                    | Choice::Sequence
                    | Choice::Long60
                    | Choice::WallReplay
                    | Choice::GiReplay
                    | Choice::GaitReplay),
                ) if self.scene.mode == scene::Mode::K3 => {
                    let mut bench = benchmark::Benchmark::new(&self.level, self.player.aspect);
                    bench.rt_gate(self.monitor.rt_enabled(), self.monitor.raster_shadows());
                    bench.set_budget(
                        self.monitor
                            .options()
                            .budget(self.renderer.as_ref().and_then(Renderer::refresh)),
                    );
                    if key == Choice::GaitReplay {
                        bench.gait(
                            gait_replay::Tape::build(
                                &self.level,
                                self.player.aspect,
                                self.player.profile,
                                self.monitor.movement(),
                            ),
                            self.monitor.shadows(),
                        );
                        self.inspection = None;
                    } else if key == Choice::GiReplay {
                        bench.cubes(&self.level, self.player.aspect);
                        self.inspection = None;
                    } else if key == Choice::WallReplay {
                        bench.walls(&self.level, self.player.aspect, self.monitor.shadows());
                        self.inspection = None;
                    } else if key == Choice::Endurance {
                        bench.endurance();
                    } else if key == Choice::Long60 {
                        bench.verify(&self.level, self.player.aspect, true);
                    } else if matches!(key, Choice::Verify | Choice::Quick | Choice::Sequence) {
                        bench.verify(&self.level, self.player.aspect, false);
                        if key == Choice::Quick {
                            bench.check.as_mut().unwrap().quick();
                        }
                        self.inspection = None;
                    } else if key == Choice::MaterialTest {
                        bench.materials();
                    }
                    self.running = Some(key);
                    self.sequence = key == Choice::Sequence;
                    self.long_result = key == Choice::Long60;
                    self.benchmark = Some(bench);
                    self.adaptive.reset(self.options());
                    if matches!(key, Choice::Endurance | Choice::Long60) {
                        let options = self.options();
                        let mode = self.adaptive.mode(options, sun::Shadows::Adaptive);
                        self.benchmark
                            .as_mut()
                            .unwrap()
                            .change_quality(mode, "START", now);
                    }
                    self.pacer.reset();
                    self.checkpoint = None;
                    self.bench_result.clear();
                    self.short_result = None;
                    self.monitor.close();
                    self.sample = Sample::default();
                }
                Some(
                    Choice::Poco
                    | Choice::Shadows
                    | Choice::RasterShadowSwitch
                    | Choice::RayEnable
                    | Choice::RenderChoice
                    | Choice::QualityPreset
                    | Choice::RayShadow
                    | Choice::Azimuth
                    | Choice::Elevation
                    | Choice::Radius
                    | Choice::Target
                    | Choice::Priority
                    | Choice::Load
                    | Choice::Thermal
                    | Choice::Sensitivity
                    | Choice::Min
                    | Choice::Max
                    | Choice::Pcss
                    | Choice::Temporal
                    | Choice::Reset,
                ) => {
                    self.particles.apply(self.monitor.particles());
                    self.sample = Sample::default();
                    self.adaptive.reset(self.monitor.options());
                    self.pacer.reset();
                }
                Some(Choice::Smoke | Choice::Dust) => {
                    self.particles.apply(self.monitor.particles())
                }
                Some(Choice::Gait | Choice::FootPlacement) => {
                    self.motion.reset();
                    self.particles.reset();
                }
                Some(Choice::Close) => {
                    self.monitor.close();
                    self.sample_view = None;
                    self.monitor.material_wall(false);
                    self.clear_input();
                    self.sample.restart();
                    self.last_tick = None;
                }
                Some(
                    Choice::Materials
                    | Choice::Normals
                    | Choice::Effect(_)
                    | Choice::Local
                    | Choice::Intensity
                    | Choice::ResetLocal
                    | Choice::Bounce
                    | Choice::BouncePower
                    | Choice::Contact
                    | Choice::ContactPower
                    | Choice::ResetLight,
                ) => {
                    self.sample = Sample::default();
                }
                _ => {}
            }
            return;
        }
        if matches!(action, Touch::Down)
            && pos.distance(self.layout.center(input::Action::Info))
                > self.layout.radius(input::Action::Info)
            && self.monitor.pt_cancel_hit(self.layout, pos)
        {
            self.monitor.stop_path();
            self.clear_input();
            self.clock.pause();
            self.last_tick = None;
            return;
        }
        self.input.touch(self.layout, action, id, pos);
        if std::mem::take(&mut self.input.switch_camera) {
            self.cycle_camera();
        }
        if matches!(action, Touch::Cancel) {
            self.info_press = None;
            self.player.interrupt();
        }
        let resting = self.player.at_rest() && self.input.stick.is_none();
        if matches!(action, Touch::Down) && std::mem::take(&mut self.input.info) {
            self.info_press = Some((id, now, resting, pos.x));
        }
        if let Some((owner, start, allowed, start_x)) = self.info_press {
            if matches!(action, Touch::Up) && id == owner {
                self.info_press = None;
                if start_x - pos.x >= self.layout.unit * 0.12 {
                    self.toggle_view();
                } else if allowed
                    && resting
                    && now.duration_since(start) >= Duration::from_millis(650)
                {
                    self.toggle_brake();
                } else if now.duration_since(start) < Duration::from_millis(650)
                    && pos.distance(self.layout.center(input::Action::Info))
                        <= self.layout.radius(input::Action::Info)
                {
                    self.open_menu = true;
                }
                self.input.info = true;
            }
        }
    }

    fn toggle_view(&mut self) {
        self.motion.reset();
        if let Some(saved) = self.return_player.take() {
            self.player = saved;
            self.previous = self.player.pose;
        }
        self.inspection = None;
        std::mem::swap(&mut self.scene, &mut self.other_scene);
        std::mem::swap(&mut self.level, &mut self.other_level);
        self.sample = Sample::default();
    }

    fn cancel_with(&mut self, reason: &str) {
        if let Some(mut bench) = self.benchmark.take() {
            self.sequence = false;
            self.bench_result = if let Some(check) = &mut bench.check {
                let context = format!(
                    "{reason} / focus {} surface {} active {} window {} / {}",
                    self.focused,
                    self.renderer.is_some(),
                    self.state.active(),
                    self.window.generation,
                    self.counts.causes()
                );
                check.stop(Instant::now(), &context)
            } else {
                bench.interrupted(self.counts)
            };
            self.save_result = true;
            self.adaptive.reset(self.monitor.options());
            self.pacer.reset();
            self.last_tick = None;
            self.sample.restart();
        }
    }

    fn options(&self) -> adaptive::Options {
        let mut options = self.monitor.options();
        if let Some(test) = &self.benchmark {
            if test.is_replay() {
                return options;
            }
            if let Some(check) = &test.check {
                options = adaptive::Options::poco();
                if !check.long() {
                    options.thermal = false;
                    options.load = false;
                }
            } else if test.long() {
                if !options.thermal && !options.load {
                    options.thermal = true;
                    options.load = true;
                }
            } else {
                options.target = 0;
                options.thermal = false;
                options.load = false;
                options.temporal = false;
            }
        }
        options
    }

    fn toggle_brake(&mut self) {
        self.player.profile = match self.player.profile {
            Profile::A => Profile::B,
            Profile::B => Profile::A,
        };
    }

    fn commit_look(&mut self) {
        let settings = self.monitor.camera();
        let delta = settings.preset().look(self.input.take_look());
        self.player.look(delta, settings.mode);
    }

    fn cycle_camera(&mut self) {
        self.commit_look();
        self.monitor.cycle_camera();
    }

    fn enter_menu(&mut self) {
        self.commit_look();
        self.pacer.reset();
        self.adaptive.pause();
        self.work_start = None;
        self.sample.interrupt(self.counts);
        self.monitor.context(
            self.layout,
            self.scene.mode,
            self.player.profile,
            self.player.at_rest(),
        );
        self.monitor.open();
        self.clear_input();
        self.motion.sync();
        self.previous = self.player.pose;
        self.last_tick = None;
        self.clock.pause();
    }

    fn window(&mut self, app: &AndroidApp, created: bool) {
        let size = app
            .native_window()
            .map(|w| vec2(w.width() as f32, w.height() as f32))
            .unwrap_or_default();
        let valid = size.min_element() > 0.;
        if !created && valid && self.window.size == size && self.state.active() {
            if self
                .renderer
                .as_ref()
                .is_some_and(|renderer| renderer.surface_changed())
            {
                self.change(Event::Resize(true));
            }
            return;
        }
        self.window.size = size;
        if valid {
            self.layout = self.window.layout();
        }
        self.change(if created {
            Event::Window(valid)
        } else {
            Event::Resize(valid)
        });
    }

    fn input(&mut self, app: &AndroidApp) {
        let Ok(mut inputs) = app.input_events_iter() else {
            return;
        };
        while inputs.next(|event| {
            if let InputEvent::KeyEvent(key) = event
                && key.key_code() == Keycode::V
                && !self.monitor.menu
                && self.state.active()
                && self.benchmark.is_none()
            {
                if key.action() == KeyAction::Up {
                    self.cycle_camera();
                }
                return InputStatus::Handled;
            }
            if let InputEvent::KeyEvent(key) = event
                && key.key_code() == Keycode::Back
                && self.handles_back()
            {
                if key.action() == KeyAction::Up {
                    self.back();
                }
                return InputStatus::Handled;
            }
            let InputEvent::MotionEvent(event) = event else {
                return InputStatus::Unhandled;
            };
            if event.source() != Source::Touchscreen {
                return InputStatus::Unhandled;
            }
            if !self.state.active() {
                return InputStatus::Handled;
            }
            let action = match event.action() {
                MotionAction::Down | MotionAction::PointerDown => Touch::Down,
                MotionAction::Up | MotionAction::PointerUp => Touch::Up,
                MotionAction::Move => Touch::Move,
                MotionAction::Cancel => Touch::Cancel,
                _ => return InputStatus::Unhandled,
            };
            for pointer in event.pointers() {
                if !matches!(action, Touch::Move | Touch::Cancel)
                    && pointer.pointer_index() != event.pointer_index()
                {
                    continue;
                }
                self.touch(
                    action,
                    pointer.pointer_id(),
                    vec2(pointer.x(), pointer.y()),
                    Instant::now(),
                );
            }
            InputStatus::Handled
        }) {}
    }

    #[cfg(test)]
    fn tap_item(&mut self, choice: Choice, now: Instant) {
        self.monitor.context(
            self.layout,
            self.scene.mode,
            self.player.profile,
            self.player.at_rest(),
        );
        for a in self.monitor.path(choice) {
            let p = self.monitor.center(self.layout, a);
            self.touch(Touch::Down, 1, p, now);
            self.touch(Touch::Up, 1, p, now + Duration::from_millis(70));
        }
    }
    fn plays_path(&self) -> bool {
        self.scene.mode == scene::Mode::K3 && self.monitor.path_tracing().enabled
    }

    fn handles_back(&self) -> bool {
        self.monitor.menu || self.benchmark.is_some() || self.plays_path()
    }

    fn back(&mut self) {
        if !self.monitor.menu && self.plays_path() {
            self.monitor.stop_path();
            self.clear_input();
            self.last_tick = None;
            self.clock.pause();
            return;
        }
        if self.benchmark.is_some() {
            self.cancel_with("Back");
            self.enter_menu();
            return;
        }
        if self.monitor.menu && self.sample_view.take().is_some() {
            self.monitor.material_wall(false);
            return;
        }
        if self.monitor.menu && !self.monitor.back() {
            self.monitor.close();
            self.clear_input();
            self.last_tick = None;
            self.sample.restart();
        }
    }
    fn diagnostics(&mut self, app: &AndroidApp) {
        self.sample.interrupt(self.counts);
        let after = self
            .state
            .first_after_return
            .map(|n| n.to_string())
            .unwrap_or_else(|| "-".into());
        let stop = self
            .player
            .last_stop
            .map(|s| {
                format!(
                    "{:.2} m/s  {:.3} s  {:.4} m",
                    s.speed,
                    s.ticks as f32 / 60.,
                    s.distance
                )
            })
            .unwrap_or_else(|| "-".into());
        let text = format!(
            "ZombieRust 012 / {:?} / Brake {:?}\nMonitor {}\nShadows {}\nSun {} / {} deg r {:.2}\nLast stop: {}\n{:?} {}\nProcess {} / instance {} (#{})\nFirst Resume {} / pairs {}\nWindows {} / recreated {}\nPresent {} / first after {}\nUnique suboptimal {}\n{}\n{}\n{}\nTicks {} / stick {}\nPosition {:.2} {:.2} {:.2}\n{}\n{}",
            self.scene.mode,
            self.player.profile,
            self.monitor.status(),
            self.renderer
                .as_ref()
                .map_or("pending", Renderer::shadow_status),
            self.monitor.sun.azimuth(),
            self.monitor.sun.elevation(),
            self.monitor.sun.angle(),
            stop,
            self.scene.mode,
            self.sample.summary(),
            self.process,
            self.instance,
            self.in_process,
            self.state.started as u8,
            self.state.returns,
            self.state.windows,
            self.state.windows.saturating_sub(1),
            self.frames,
            after,
            self.suboptimal,
            self.counts.acquire.summary("Acquire"),
            self.counts.present.summary("Present"),
            self.counts.causes(),
            self.clock.tick,
            self.moving_ticks,
            self.player.pose.feet.x,
            self.player.pose.feet.y,
            self.player.pose.feet.z,
            self.info,
            self.error
        );
        let opt = self.monitor.options();
        let refresh = self.renderer.as_ref().and_then(Renderer::refresh);
        let target = opt.hz();
        let wsi = self
            .renderer
            .as_ref()
            .map(Renderer::wsi)
            .unwrap_or_default();
        let support = match (target, refresh) {
            (60, _)
                if self
                    .renderer
                    .as_ref()
                    .and_then(Renderer::period)
                    .and_then(adaptive::compatible_period)
                    .is_some() =>
            {
                "FIFO compatible"
            }
            (0, _) => "unlimited",
            (_, None) => "refresh unknown",
            (hz, Some(r)) if hz > r => "above refresh",
            (hz, Some(r)) if r % hz != 0 => "uneven FIFO cadence",
            _ => "FIFO compatible",
        };
        let text = format!(
            "{text}\n{wsi}\nTarget {target} / display {refresh:?} Hz / {support}\nLimiter wait {:.2} ms / work span {:.2} ms\nFrame auto {} / thermal auto {} / sensitivity {}\nQuality {}..{} / fallback {} / last {}\nTime RT2 {:.1} RT4 {:.1} RT009 {:.1} RT8 {:.1} PCSS {:.1} s",
            self.pacer.last_wait.as_secs_f64() * 1000.,
            self.pacer.last_work.as_secs_f64() * 1000.,
            opt.load,
            opt.thermal,
            opt.sensitivity + 1,
            opt.min + 1,
            opt.max + 1,
            opt.allow_pcss,
            self.adaptive.reason,
            self.adaptive.times[0].as_secs_f64(),
            self.adaptive.times[1].as_secs_f64(),
            self.adaptive.times[2].as_secs_f64(),
            self.adaptive.times[3].as_secs_f64(),
            self.adaptive.times[4].as_secs_f64()
        );
        let materials = self
            .renderer
            .as_ref()
            .map(Renderer::material_status)
            .unwrap_or_default();
        let text = format!(
            "{text}\nAtmosphere {:?}\n{}",
            self.monitor.atmosphere(),
            self.monitor.cursor_status()
        );
        let text = format!(
            "{text}\nMaterials {materials}\n{}\nSurface {:?} / HUD {:?}..{:?}",
            self.window.info.summary(),
            self.layout.screen,
            self.layout.safe_min,
            self.layout.safe_max
        );
        let refresh_ns = self.renderer.as_ref().and_then(Renderer::period);
        let compatibility = match refresh_ns {
            Some(ns) if adaptive::compatible_period(ns).is_some() => "compatible",
            Some(_) => "incompatible",
            None => "unknown",
        };
        let text = format!(
            "{text}\n60 FPS display {refresh_ns:?} ns / {compatibility} / schedule changes {}",
            self.pacer.changes
        );
        let text = if self.bench_result.is_empty() {
            text
        } else {
            format!("{}\n\n{text}", self.bench_result)
        };
        if let Some(path) = app.internal_data_path() {
            let _ = std::fs::write(path.join("vulkan.txt"), &text);
        }
        if self.failed {
            dialog::show(app, &text);
        } else {
            if !self.monitor.menu {
                self.enter_menu();
            }
            self.monitor.report(text);
        }
    }

    fn advance(&mut self, now: Instant) {
        if !self.state.active() || self.monitor.menu {
            return;
        }
        let elapsed = self
            .last_tick
            .replace(now)
            .map(|t| now.duration_since(t))
            .unwrap_or_default();
        for _ in 0..self.clock.advance(elapsed) {
            self.previous = self.player.pose;
            let settings = self.monitor.camera();
            let mut cmd = self.input.command(self.layout);
            cmd.look = settings.preset().look(cmd.look);
            if cmd.stick != Vec2::ZERO {
                self.moving_ticks += 1;
            }
            let velocity = self.player.velocity;
            let velocity_y = velocity.y;
            let was_grounded = self.player.grounded;
            self.player
                .step_with_camera(&self.level, cmd, settings.mode);
            if cmd.reset {
                self.camera = Default::default();
            } else {
                self.camera.tick(
                    self.previous,
                    velocity,
                    was_grounded,
                    &self.player,
                    settings,
                    cmd.sprint,
                );
            }
            if self.scene.mode == scene::Mode::K3 || settings.mode == camera::Mode::First {
                self.motion.step(
                    &self.level,
                    self.previous,
                    velocity_y,
                    &self.player,
                    self.monitor.movement().for_camera(settings.mode),
                    cmd.reset,
                );
            }
            if cmd.reset {
                self.particles.reset();
                self.previous = self.player.pose;
            } else if self.scene.mode == scene::Mode::K3 {
                let options = self.monitor.particles();
                let rig = if options.dust {
                    self.motion.sample(&self.level, self.player.pose, 1.)
                } else {
                    None
                };
                self.particles.tick(
                    &self.level,
                    particles::Contact {
                        before: self.previous,
                        pose: self.player.pose,
                        grounded: self.player.grounded,
                        was_grounded,
                        fall_speed: velocity_y,
                        rig,
                    },
                    self.monitor.sun,
                    self.monitor.atmosphere().coverage as f32 * 0.25,
                    options,
                );
            }
        }
    }

    fn draw(&mut self, app: &AndroidApp) -> Result<Frame, ash::vk::Result> {
        let window = app.native_window().ok_or(ash::vk::Result::NOT_READY)?;
        if window.width() <= 0 || window.height() <= 0 {
            return Err(ash::vk::Result::NOT_READY);
        }
        if self.renderer.is_none() {
            let renderer = Renderer::new(window, &mut self.info)?;
            self.player.aspect = self.layout.screen.x / self.layout.screen.y;
            self.player.camera(&self.level);
            self.renderer = Some(renderer);
        }
        let settings = self.monitor.camera();
        if self.rendered_camera != Some(settings) {
            self.camera = Default::default();
            self.rendered_camera = Some(settings);
            self.renderer.as_mut().unwrap().reset_view_history();
        }
        let live_look = self.monitor.look();
        let presentation = self.monitor.presentation(self.renderer.as_ref().unwrap());
        let look = presentation.map_or(live_look, |(_, look)| look);
        if let Some((view, _)) = presentation.filter(|(view, _)| view.capture.is_none()) {
            let state = self.renderer.as_ref().and_then(Renderer::path_state);
            self.monitor.path_status(if live_look.settings.pt.enabled {
                state
            } else {
                None
            });
            let overlay = self.monitor.vertices(
                self.layout,
                self.scene.mode,
                self.player.profile,
                self.player.at_rest(),
            );
            let renderer = self.renderer.as_mut().unwrap();
            renderer.display_menu(Some(view), overlay.len());
            renderer.measure(false);
            renderer.track_frames(false);
            renderer.trace = self.trace;
            renderer.trace.begin = timing::clock();
            return renderer.draw(
                overlay,
                &[],
                (&[], 0),
                self.scene.mode,
                0,
                glam::Mat4::IDENTITY,
                [0.; 4],
                &mut self.counts,
            );
        }
        let cubes = self
            .benchmark
            .as_ref()
            .is_some_and(benchmark::Benchmark::is_cubes);
        let showcase = self.monitor.comparison.open && self.monitor.comparison.demo;
        let inspect = cubes
            || showcase
            || self.sample_view.is_some()
            || (self.inspection.is_some() && self.benchmark.is_none());
        let now = Instant::now();
        let static_path_pose =
            look.settings.pt.enabled && self.player.at_rest() && self.benchmark.is_none();
        let alpha = if static_path_pose {
            1.
        } else {
            self.clock.alpha()
        };
        let replay = self
            .benchmark
            .as_ref()
            .and_then(|b| b.gait_sample(&self.level, now));
        let pose = if let Some((pose, _)) = replay {
            pose
        } else if let Some(test) = &self.benchmark {
            test.pose(now)
        } else if showcase {
            scene::workshop::comparison_view(&self.level, self.player.aspect)
        } else if let Some(sample) = self.sample_view {
            scene::workshop::sample_view(&self.level, self.player.aspect, sample)
        } else if let Some(steel) = self.inspection {
            scene::workshop::inspect(&self.level, self.player.aspect, steel)
        } else if static_path_pose {
            self.player.pose
        } else {
            self.previous.interpolate(self.player.pose, alpha)
        };
        let mode = self.scene.mode;
        let static_count = self.scene.static_count();
        let settings = self.monitor.camera();
        let body_view =
            !inspect && self.benchmark.is_none() && settings.mode == camera::Mode::First;

        let rig = if let Some((_, rig)) = replay {
            Some(rig)
        } else if body_view
            || (mode == scene::Mode::K3
                && !inspect
                && self.benchmark.is_none()
                && (self.monitor.movement().enabled() || self.motion.body_fading()))
        {
            self.motion.sample(&self.level, pose, alpha)
        } else {
            None
        };
        let view = if inspect || self.benchmark.is_some() {
            camera::View::from_pose(pose)
        } else {
            let mut base = pose;
            base.yaw = self.player.pose.yaw;
            base.pitch = self.player.pose.pitch;
            self.camera.sample(
                &self.level,
                &self.player,
                base,
                settings.preset().look(self.input.pending_look()),
                alpha,
                settings,
            )
        };
        let projection = view.projection(self.player.aspect);
        let first = body_view.then(|| scene::FirstBody {
            eye: view.eye,
            near: view.clearance(self.player.aspect),
            body: settings.preset().body,
            hands: settings.preset().hands,
        });
        self.scene
            .update_camera(pose, &self.input, self.layout, inspect, rig, first);
        let selected = self
            .benchmark
            .as_ref()
            .map_or(look.shadows(look.settings.shadows), |test| {
                self.monitor.effective_shadows(test.mode())
            });
        let live_settings = self.benchmark.as_ref().is_none_or(|b| b.is_replay());
        let shadows = if live_settings {
            self.adaptive.mode(
                if self.monitor.menu {
                    look.settings.options
                } else {
                    self.options()
                },
                selected,
            )
        } else {
            selected
        };
        let options = self.options();
        let reduced =
            options.load && self.adaptive.aux_reduced && selected == sun::Shadows::Adaptive;
        self.monitor
            .actual(shadows, selected, options.hz(), reduced);
        self.monitor
            .aim_view(&self.scene, view, self.benchmark.is_none());
        self.monitor.countdown(self.benchmark.as_ref().map(|b| {
            b.remaining(Instant::now())
                .as_nanos()
                .div_ceil(1_000_000_000) as u64
        }));
        let mut path = look.settings.pt;
        path.enabled &= mode == scene::Mode::K3 && self.benchmark.is_none();
        if self.monitor.menu {
            path.frozen = true;
            path.paused = false;
            if presentation.is_some_and(|(display, _)| {
                display
                    .capture
                    .is_some_and(|(slot, _)| slot == vulkan::presenter::PAUSE)
            }) {
                path.pixels = false;
            }
        }
        let surface = self.renderer.as_ref().unwrap().path_surface();
        self.monitor.path_surface(surface.width, surface.height);
        let path_status = if path.enabled {
            self.renderer.as_ref().unwrap().path_state()
        } else {
            None
        };
        self.monitor.path_status(path_status);
        let particle_options = look.settings.particles;
        let overlay = self.monitor.vertices(
            self.layout,
            mode,
            self.player.profile,
            self.player.at_rest(),
        );
        if mode == scene::Mode::K3 && particle_options.enabled() && self.benchmark.is_none() {
            self.scene.add_particles(
                self.particles.build(
                    Pose {
                        camera: view.eye,
                        ..pose
                    },
                    particle_options,
                ),
                overlay.len(),
            );
        }
        let overlay_len = overlay.len();
        self.scene.add_overlay(overlay);
        let (pbr, normals, effects) = if cubes {
            (true, true, 15)
        } else if self.monitor.menu {
            (
                look.settings.pbr,
                look.settings.normals,
                u32::from(look.settings.effects),
            )
        } else {
            self.material_selection()
        };
        let rays = if cubes {
            pipeline::rt::Options {
                power: [4, 0, 4],
                quality: 1,
            }
        } else if mode == scene::Mode::K3 && pbr && live_settings {
            if self.monitor.menu {
                look.rays()
            } else {
                self.monitor.ray_effects()
            }
        } else {
            Default::default()
        };
        if rays.enabled() || path.enabled {
            self.scene.prepare_ray_geometry(pose.feet);
        }
        let (vertices, nodes) = self.scene.data();
        let weather = look.settings.atmosphere;
        let phase = self.wind.phase(
            Instant::now(),
            weather.moving
                && !self.monitor.menu
                && (!path.enabled || !path.frozen)
                && mode == scene::Mode::K3
                && weather.enabled,
        );
        let renderer = self.renderer.as_mut().unwrap();
        renderer.atmosphere(if cubes {
            atmosphere::Atmosphere::default().control(0.125)
        } else if mode == scene::Mode::K3 {
            weather.control(phase)
        } else {
            None
        });
        renderer.reflection(if cubes {
            0
        } else if self.monitor.menu {
            look.reflection()
        } else {
            self.monitor.reflection()
        });
        renderer.ray_effects(rays);
        renderer.path_tracing(path);
        let strengths = if mode == scene::Mode::K3 && pbr && !cubes {
            if self.monitor.menu {
                look.indirect()
            } else {
                self.monitor.indirect()
            }
        } else {
            [0; 2]
        };
        renderer.indirect(strengths, &self.level, (!inspect).then_some(pose), rig);
        renderer.materials(mode == scene::Mode::K3 && pbr, normals, effects);
        renderer.lighting(shadows, if cubes { sun::Sun::default() } else { look.sun });
        renderer.temporal(options.temporal && !reduced && !self.monitor.menu);
        let checking = self.benchmark.as_ref().is_some_and(|b| b.check.is_some());
        renderer.display_menu(presentation.map(|(view, _)| view), overlay_len);
        renderer.measure(checking || presentation.is_some());
        renderer.track_frames(
            !self.monitor.menu && (checking || self.monitor.track_frames() || options.hz() == 60),
        );
        renderer.trace = self.trace;
        renderer.trace.begin = timing::clock();
        let planned = self
            .benchmark
            .as_ref()
            .and_then(|b| b.check.as_ref())
            .is_none_or(|c| c.planned());
        if planned {
            renderer.trace.desired = self.pacer.desired(self.trace.deadline, renderer.period());
        }
        let result = renderer.draw(
            vertices,
            nodes,
            self.scene.ray_geometry(),
            mode,
            static_count,
            projection,
            view.eye.extend(view.pitch).to_array(),
            &mut self.counts,
        );
        if matches!(result, Ok(Frame::Presented { .. })) {
            if let Some(error) = renderer.capture_error() {
                self.monitor.comparison.failed = Some(format!("Снимок недоступен · {error}"));
            }
            if path.enabled {
                let error = renderer.path_error();
                if self.monitor.comparison.open {
                    if error.is_some() {
                        self.monitor.comparison.failed = Some(renderer.path_status());
                    }
                } else if look == live_look {
                    let message = |error| match error {
                        ash::vk::Result::ERROR_OUT_OF_DEVICE_MEMORY
                        | ash::vk::Result::ERROR_OUT_OF_HOST_MEMORY => {
                            "Недостаточно памяти для сетки PT".into()
                        }
                        ash::vk::Result::ERROR_FEATURE_NOT_PRESENT => {
                            "Выбранная сетка PT недоступна на Vulkan".into()
                        }
                        error => format!("PT недоступен · {error}"),
                    };
                    let reason: Option<String> = error.map(message);
                    self.monitor
                        .path_candidate_result(reason.as_deref().map_or(Ok(()), Err));
                }
            }
        }
        result
    }

    fn material_selection(&self) -> (bool, bool, u32) {
        if self.benchmark.as_ref().is_some_and(|b| b.check.is_some()) {
            return (true, true, 15);
        }
        if let Some(pbr) = self.benchmark.as_ref().and_then(benchmark::Benchmark::pbr) {
            return (pbr, true, 15);
        }
        let (pbr, normals) = self.monitor.materials();
        (pbr, normals, self.monitor.effects())
    }

    fn write_report(&self, dir: &std::path::Path, name: &'static str, report: &str) {
        if let Some(writer) = &self.writer {
            if writer.send((name, report.to_owned())).is_ok() {
                return;
            }
        }
        let _ = std::fs::write(dir.join(name), report);
    }

    fn frame(&mut self, app: &AndroidApp) {
        if let Some(short) = &self.short_result {
            if let Some(dir) = app.internal_data_path() {
                self.write_report(&dir, "poco-60.txt", short);
            }
            self.short_result = None;
        }
        if std::mem::take(&mut self.save_result) {
            if let Some(key) = self.running.take() {
                self.monitor.remember(key, &self.bench_result);
                if let Some(dir) = app.internal_data_path() {
                    self.write_report(&dir, key.result_file(), &self.bench_result);
                }
            }
            if let Some(dir) = app.internal_data_path() {
                self.write_report(&dir, "shadow-test.txt", &self.bench_result);
                if self.long_result {
                    self.write_report(&dir, "poco-60-long.txt", &self.bench_result);
                } else if self.bench_result.starts_with("K3.012 build 16 / POCO") {
                    self.write_report(&dir, "poco-60.txt", &self.bench_result);
                }
            }
        }
        if !self.state.active() || self.failed {
            return;
        }
        if self.input.info && !self.open_menu && !self.window.diagnostic_ready() {
            self.window.diagnostic();
        }
        self.window.update(
            app,
            &mut self.layout,
            self.benchmark.is_none() && self.input.stick.is_none() && self.input.view.is_none(),
        );
        if let Some(dpi) = app.config().density().filter(|v| *v > 0) {
            self.layout = self.layout.density(dpi as f32 / 160.);
        }
        self.layout = self.layout.with_hud(self.monitor.hud_layout());
        if std::mem::take(&mut self.open_menu) {
            self.enter_menu();
        }
        if self.monitor.diagnostics_open() {
            self.monitor.summary(format!(
                "{} / {:?} / {} FPS\n{}\n{}",
                self.info.lines().next().unwrap_or("Vulkan"),
                self.scene.mode,
                self.options().hz(),
                self.renderer
                    .as_ref()
                    .map(Renderer::shadow_status)
                    .unwrap_or_default(),
                self.window.info.summary()
            ));
        }
        self.monitor
            .set_active_for(self.focused && !self.monitor.menu, self.benchmark.is_some());
        let now = Instant::now();
        self.pacer.sync(
            if self.monitor.menu {
                0
            } else {
                self.options().hz()
            },
            self.renderer.as_ref().and_then(Renderer::period),
        );
        if let Some(renderer) = &self.renderer {
            self.pacer.phase(renderer.actual, now, timing::clock());
        }
        if !self.pacer.remaining(now).is_zero() {
            return;
        }
        self.trace.deadline = self.pacer.deadline(now, timing::clock());
        self.work_start.get_or_insert(now);
        if self.scene.mode == scene::Mode::K3
            && self.monitor.path_tracing().enabled
            && self.monitor.path_tracing().frozen
        {
            self.last_tick = None;
            self.clock.pause();
        } else if !self.monitor.menu && self.benchmark.is_none() && self.inspection.is_none() {
            self.advance(Instant::now());
        }
        let result = self.draw(app);
        self.finish_frame(result);
        if let Some(bench) = self.benchmark.as_ref().filter(|b| b.long()) {
            if self
                .checkpoint
                .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(30))
            {
                if let Some(writer) = &self.writer {
                    let text = bench.check.as_ref().map_or_else(
                        || format!("{}\nIncomplete / checkpoint", bench.snapshot()),
                        |c| c.checkpoint(now),
                    );
                    let _ = writer.send((
                        if self.long_result {
                            "poco-60-long.txt"
                        } else {
                            "shadow-test.txt"
                        },
                        text,
                    ));
                }
                self.checkpoint = Some(now);
            }
        }
        if std::mem::take(&mut self.copy_short) {
            self.report_file = Some("poco-60.txt");
        }
        if std::mem::take(&mut self.copy_result) {
            self.monitor.report(if self.bench_result.is_empty() {
                "Сначала запустите тест".into()
            } else {
                self.bench_result.clone()
            });
        }
        if let Some(file) = self.report_file.take() {
            if file == "clipboard" {
                self.clipboard = dialog::copy(app, self.monitor.report_text());
            } else {
                let text = app
                    .internal_data_path()
                    .and_then(|dir| std::fs::read_to_string(dir.join(file)).ok())
                    .unwrap_or_else(|| "Нет сохранённого отчёта".into());
                self.monitor.report(text);
            }
        }
        if let Some(rx) = &self.clipboard
            && let Ok(done) = rx.try_recv()
        {
            if done {
                self.monitor.copied();
            }
            self.clipboard = None;
        }
        if self.window.diagnostic_ready() && std::mem::take(&mut self.input.info) {
            self.window.finish_diagnostic();
            self.diagnostics(app);
        }
    }

    fn finish_frame(&mut self, result: Result<Frame, ash::vk::Result>) {
        match result {
            Ok(Frame::Presented {
                suboptimal,
                changed,
            }) => {
                self.frames += 1;
                self.state.presented(self.frames);
                if self.focused && !self.monitor.menu {
                    let now = Instant::now();
                    self.pacer
                        .submitted(self.work_start.take().unwrap_or(now), now);
                    let opt = self.options();
                    let refresh = self.renderer.as_ref().and_then(Renderer::refresh);
                    let long = self.benchmark.as_ref().is_some_and(|b| b.long());
                    if long
                        || (self.benchmark.as_ref().is_none_or(|b| b.is_replay())
                            && self.monitor.shadows() == sun::Shadows::Adaptive)
                    {
                        self.adaptive.record(
                            now,
                            self.pacer.last_work,
                            opt,
                            refresh,
                            self.monitor.reading().thermal,
                        );
                    }
                    if let Some(test) = &mut self.benchmark {
                        test.observe(self.monitor.reading());
                        if let Some(check) = &mut test.check {
                            self.renderer.as_mut().unwrap().sample(check);
                        }
                        let status = self
                            .renderer
                            .as_ref()
                            .map_or("pending", Renderer::shadow_status);
                        let description;
                        let status = if let Some(pbr) = test.pbr() {
                            let renderer = self.renderer.as_ref().unwrap();
                            description = if pbr != renderer.pbr_active() {
                                format!("OFF / {}", renderer.material_status())
                            } else {
                                format!("{status}\n{}", renderer.material_frame())
                            };
                            &description
                        } else {
                            status
                        };
                        let actual_mode = test.mode().short();
                        let completed = if let Some(check) = &mut test.check {
                            let renderer = self.renderer.as_ref().unwrap();
                            let status = if renderer.pbr_active() && !status.starts_with("OFF") {
                                format!("{status}\n{}", renderer.material_frame())
                            } else {
                                format!("OFF / {status}")
                            };
                            check.info(self.window.info);
                            check.timeline(self.pacer.changes);
                            check.record(
                                now,
                                self.counts,
                                self.pacer.last_wait,
                                self.monitor.reading(),
                                &status,
                                actual_mode,
                                self.adaptive.reason,
                            )
                        } else {
                            test.record(now, self.counts, status)
                        };
                        if let Some(report) = completed {
                            if self.sequence && report.ends_with("Complete / normal end\n") {
                                self.short_result = Some(report);
                                self.sequence = false;
                                self.long_result = true;
                                self.checkpoint = None;
                                test.continue_long();
                                self.adaptive.reset(adaptive::Options::poco());
                                self.pacer.reset();
                                return;
                            }
                            self.bench_result = report;
                            self.save_result = true;
                            self.benchmark = None;
                            self.adaptive.reset(self.monitor.options());
                            self.enter_menu();
                            self.monitor.report(self.bench_result.clone());
                        } else if long {
                            test.change_quality(
                                self.adaptive.mode(opt, sun::Shadows::Adaptive),
                                self.adaptive.reason,
                                now,
                            );
                        }
                    } else {
                        self.sample.record(now, self.counts);
                    }
                    if self.benchmark.is_none()
                        && opt.hz() == 60
                        && !self.monitor.track_frames()
                        && self.frames % 15 == 0
                    {
                        if let Some(renderer) = self.renderer.as_mut() {
                            renderer.display_rate(Duration::from_millis(250));
                        }
                    }
                    if let Some(period) = self.monitor.present(now) {
                        let rate = if self.benchmark.as_ref().is_some_and(|b| b.check.is_some()) {
                            None
                        } else {
                            self.renderer.as_mut().and_then(|r| r.display_rate(period))
                        };
                        self.monitor.display_rate(rate);
                    }
                }
                if suboptimal {
                    self.suboptimal += 1;
                }
                if changed {
                    self.change(Event::Suboptimal);
                }
            }
            Ok(Frame::Retry) => {}
            Ok(Frame::Rebuild(event)) => self.change(event),
            Err(ash::vk::Result::ERROR_SURFACE_LOST_KHR) => self.change(Event::SurfaceLost),
            Err(ash::vk::Result::ERROR_OUT_OF_DATE_KHR) => self.change(Event::OutOfDate),
            Err(ash::vk::Result::NOT_READY) => self.change(Event::Resize(false)),
            Err(error) => {
                self.cancel_with(&format!("Vulkan {}", error.as_raw()));
                self.error = format!("Vulkan: {error} ({})", error.as_raw());
                self.renderer = None;
                self.failed = true;
                self.input.info = true;
            }
        }
    }
}

fn instance_id(app: &AndroidApp, key: &str) -> u64 {
    let Some(dir) = app.internal_data_path() else {
        return 0;
    };
    let path = dir.join(key);
    let previous = std::fs::read_to_string(&path)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    let id = previous.saturating_add(1);
    if std::fs::write(path, id.to_string()).is_ok() {
        id
    } else {
        0
    }
}

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let mut game = Game::new(&app);
    let mut done = false;
    while !done {
        // Ожидание ограничивает пустые опросы. Игровое время берётся из Instant.
        let poll_start = Instant::now();
        let remaining = game.pacer.remaining(poll_start);
        let timeout = (game.state.active() && !game.failed).then_some(if remaining.is_zero() {
            Duration::from_millis(2)
        } else {
            adaptive::timeout(remaining)
        });
        game.trace = timing::Trace {
            poll: timing::clock(),
            ..Default::default()
        };
        app.poll_events(timeout, |event| {
            game.trace.wake = timing::clock();
            game.trace.why = match event {
                PollEvent::Timeout => "timeout",
                PollEvent::Wake => "wake",
                PollEvent::Main(MainEvent::InputAvailable) => "input",
                _ => "event",
            };
            let PollEvent::Main(event) = event else {
                return;
            };
            match event {
                MainEvent::Resume { .. } => game.change(Event::Resume),
                MainEvent::Pause => game.change(Event::Pause),
                MainEvent::Stop => {
                    game.cancel_with("Stop");
                    game.change(Event::Pause);
                }
                MainEvent::InitWindow { .. } => game.window(&app, true),
                MainEvent::TerminateWindow { .. } => {
                    game.cancel_with("TerminateWindow");
                    game.change(Event::Close);
                }
                MainEvent::WindowResized { .. } => game.window(&app, false),
                MainEvent::ConfigChanged { .. } => {
                    game.window(&app, false);
                    if game.state.active() {
                        game.window.request();
                    }
                }
                MainEvent::ContentRectChanged { .. } => {}
                MainEvent::RedrawNeeded { .. } if !game.state.active() => game.window(&app, false),
                MainEvent::LostFocus => {
                    game.cancel_with("LostFocus");
                    game.pacer.reset();
                    game.adaptive.pause();
                    game.work_start = None;
                    game.focused = false;
                    game.window.suspend();
                    game.monitor.set_active(false);
                    game.sample.interrupt(game.counts);
                    game.clear_input();
                }
                MainEvent::GainedFocus => {
                    game.focused = true;
                    game.window.request();
                    if !game.monitor.menu {
                        game.sample.restart();
                    }
                }
                MainEvent::InputAvailable => game.input(&app),
                MainEvent::Destroy => {
                    game.cancel_with("Destroy");
                    game.change(Event::Close);
                    done = true;
                }
                _ => {}
            }
        });
        if !remaining.is_zero() {
            game.pacer.waited(poll_start, Instant::now());
        }
        if !done || game.save_result {
            game.frame(&app);
        }
    }
}

#[cfg(test)]
mod game_tests {
    use super::*;
    use glam::vec3;

    fn start() -> Game {
        let mut game = Game::with_ids(1, 1, 1);
        game.change(Event::Window(true));
        game.change(Event::Resume);
        game
    }

    #[test]
    fn camera_tap_switches_while_sprinting_and_keeps_stick_and_aim() {
        let mut game = start();
        let now = Instant::now();
        let stick = game.layout.safe_min + game.layout.unit * vec2(0.20, 0.62);
        let sprint = game.layout.center(input::Action::Sprint);
        game.touch(Touch::Down, 1, stick, now);
        game.touch(
            Touch::Move,
            1,
            stick - Vec2::Y * game.layout.unit * 0.20,
            now,
        );
        game.touch(Touch::Down, 2, sprint, now);
        game.advance(now);
        game.advance(now + Duration::from_millis(100));
        assert!(game.player.velocity.length() > 0.);
        game.player.pose.pitch = -1.51;
        let before = game.player.pose;
        let velocity = game.player.velocity;
        let toggle = game.layout.center(input::Action::Camera);
        let elapsed = now + Duration::from_millis(101);
        game.touch(Touch::Down, 3, toggle, elapsed);
        game.touch(Touch::Up, 3, toggle, elapsed);
        assert_eq!(game.monitor.camera().mode, camera::Mode::Third);
        assert_eq!(game.player.pose, before);
        assert_eq!(game.player.velocity, velocity);
        assert!(game.input.stick.is_some() && game.input.held(input::Action::Sprint));
        game.advance(now + Duration::from_millis(126));
        assert!(game.player.pose.feet.distance(before.feet) > 0.);
        assert_eq!(game.player.pose.pitch, before.pitch);
    }

    #[test]
    fn info_menu_uses_single_taps_and_releases_input_on_close() {
        let mut game = start();
        let now = Instant::now();
        let tap = |g: &mut Game, p: Vec2| {
            g.touch(Touch::Down, 1, p, now);
            g.touch(Touch::Up, 1, p, now + Duration::from_millis(80));
        };
        let info = game.layout.center(input::Action::Info);
        tap(&mut game, info);
        assert!(std::mem::take(&mut game.open_menu));
        game.enter_menu();
        assert!(game.monitor.menu && !game.input.info);
        game.tap_item(Choice::Setting(0), now);
        assert_eq!(game.monitor.status(), "OFF");
        game.tap_item(Choice::View, now);
        assert_eq!(game.scene.mode, scene::Mode::K2);
        game.tap_item(Choice::Brake, now);
        assert_eq!(game.player.profile, Profile::A);
        game.player.velocity.z = 1.;
        assert_eq!(game.player.profile, Profile::A);
        game.tap_item(Choice::Diagnostics, now);
        assert!(std::mem::take(&mut game.input.info));
        game.tap_item(Choice::Close, now);
        assert!(!game.monitor.menu);
        game.monitor.set_active(true);
        assert!(
            game.monitor
                .vertices(game.layout, game.scene.mode, Profile::A, false)
                .is_empty()
        );
        game.change(Event::Pause);
        game.change(Event::Resume);
        assert_eq!(game.monitor.status(), "OFF");
    }

    #[test]
    fn overlay_in_both_modes_keeps_stick_and_fits_gpu_buffer() {
        let mut game = start();
        game.monitor.set_active(true);
        let now = Instant::now();
        let point = game.layout.safe_min + vec2(32., 0.23 * game.layout.unit);
        game.touch(Touch::Down, 7, point, now);
        assert_eq!(game.input.stick.unwrap().0, 7);
        for mode in [scene::Mode::K3, scene::Mode::K2] {
            assert_eq!(game.scene.mode, mode);
            game.scene
                .update(&game.level, game.player.pose, &game.input, game.layout);
            let overlay = game.monitor.vertices(game.layout, mode, Profile::B, true);
            assert!(!overlay.is_empty());
            assert!(game.scene.add_overlay(overlay).len() <= pipeline::CAPACITY);
            game.enter_menu();
            let menu = game.monitor.vertices(game.layout, mode, Profile::B, true);
            assert!(game.scene.add_overlay(menu).len() <= pipeline::CAPACITY);
            game.monitor.close();
            game.monitor.set_active(true);
            game.toggle_view();
        }
    }

    #[test]
    fn held_stick_advances_even_during_repeated_surface_events() {
        let mut game = start();
        let now = Instant::now();
        let mark = vec3(0., 0.018, -15.);
        let first = game
            .player
            .pose
            .projection(game.player.aspect)
            .project_point3(mark);
        game.input
            .touch(game.layout, Touch::Down, 11, vec2(350., 800.));
        game.input
            .touch(game.layout, Touch::Move, 11, vec2(350., 610.));
        for n in 0..=200 {
            game.advance(now + Duration::from_millis(n * 10));
            game.finish_frame(Ok(Frame::Presented {
                suboptimal: true,
                changed: n % 2 == 0,
            }));
        }
        let last = game
            .player
            .pose
            .projection(game.player.aspect)
            .project_point3(mark);
        println!(
            "WSI frames={} suboptimal={} ticks={} stick={} feet={:?} mark={:?} -> {:?}",
            game.frames,
            game.suboptimal,
            game.clock.tick,
            game.moving_ticks,
            game.player.pose.feet,
            first,
            last
        );
        assert_eq!(game.clock.tick, 120);
        assert_eq!(game.moving_ticks, 120);
        assert_eq!(game.suboptimal, 201);
        assert!(game.player.pose.feet.z > -17. && last.y > first.y + 0.2);
        game.change(Event::Pause);
        game.advance(now + Duration::from_secs(8));
        game.change(Event::Resume);
        game.advance(now + Duration::from_secs(12));
        assert_eq!(game.clock.tick, 120);
        assert!(game.input.stick.is_none());
    }

    #[test]
    fn actions_change_pose_and_projection() {
        let mut game = start();
        let now = Instant::now();
        game.advance(now);
        let before = game.player.pose;
        let l = game.layout;
        game.input
            .touch(l, Touch::Down, 7, l.center(input::Action::Jump));
        game.input
            .touch(l, Touch::Up, 7, l.center(input::Action::Jump));
        game.advance(now + Duration::from_millis(100));
        assert!(game.player.pose.feet.y > 0.4);
        game.input
            .touch(l, Touch::Down, 9, l.center(input::Action::Crouch));
        game.input.touch(l, Touch::Down, 5, vec2(1600., 500.));
        game.input.touch(l, Touch::Move, 5, vec2(1750., 500.));
        game.advance(now + Duration::from_millis(120));
        assert!(game.player.crouched && game.player.pose.height < before.height);
        assert!(game.player.pose.yaw > 0.3);
        assert_ne!(
            before.projection(game.player.aspect),
            game.player.pose.projection(game.player.aspect)
        );
        game.input
            .touch(l, Touch::Down, 8, l.center(input::Action::Reset));
        game.advance(now + Duration::from_millis(140));
        assert_eq!(game.player.pose.feet, level::START);
    }
}

#[test]
fn diagnostics_hold_switches_only_at_rest() {
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    let pos = game.layout.center(input::Action::Info);
    let now = Instant::now();
    for (millis, expected) in [(100, Profile::B), (700, Profile::A)] {
        game.touch(Touch::Down, 9, pos, now);
        game.touch(Touch::Up, 9, pos, now + Duration::from_millis(millis));
        assert!(game.input.info);
        assert_eq!(game.player.profile, expected);
    }
    game.player.velocity.z = 1.;
    game.touch(Touch::Down, 9, pos, now);
    game.touch(Touch::Up, 9, pos, now + Duration::from_secs(1));
    assert_eq!(game.player.profile, Profile::A);
    game.clear_input();
    assert!(!game.input.info);
}

#[test]
fn surface_errors_and_suboptimal_are_counted_once() {
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    let now = Instant::now();
    for tick in 0..=200 {
        game.advance(now + Duration::from_millis(tick * 10));
        game.counts.acquire.record(Ok(true));
        game.counts.present.record(Ok(true));
        game.finish_frame(Ok(Frame::Presented {
            suboptimal: true,
            changed: false,
        }));
    }
    assert_eq!(game.suboptimal, 201);
    assert_eq!(game.frames, 201);
    assert_eq!(game.counts.rebuilds, 0);
    assert_eq!(game.clock.tick, 120);
    game.finish_frame(Ok(Frame::Rebuild(Event::OutOfDate)));
    game.finish_frame(Ok(Frame::Rebuild(Event::SurfaceLost)));
    assert!(game.state.active());
    assert_eq!(game.clock.tick, 120);
    game.change(Event::Pause);
    game.advance(now + Duration::from_secs(10));
    game.change(Event::Resume);
    game.advance(now + Duration::from_secs(15));
    assert_eq!(game.clock.tick, 120);
}

#[test]
fn swipe_changes_only_visual_mode_and_restarts_sample() {
    use scene::Mode;
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    assert_eq!(game.scene.mode, Mode::K3);
    assert_eq!(game.player.profile, Profile::B);
    let now = Instant::now();
    for i in 0..=350 {
        game.sample
            .record(now + Duration::from_millis(i * 100), game.counts);
    }
    assert!(game.sample.summary().contains("Complete"));
    let pos = game.layout.center(input::Action::Info);
    let before = game.player.pose;
    let v = game.player.velocity;
    game.touch(Touch::Down, 42, pos, now);
    game.touch(
        Touch::Move,
        42,
        pos - Vec2::X * 180.,
        now + Duration::from_millis(100),
    );
    game.touch(
        Touch::Up,
        42,
        pos - Vec2::X * 180.,
        now + Duration::from_millis(900),
    );
    assert_eq!(game.scene.mode, Mode::K2);
    assert_eq!(game.player.profile, Profile::B);
    assert_eq!(game.player.pose.feet, before.feet);
    assert_eq!(game.player.pose.camera, before.camera);
    assert_eq!(game.player.velocity, v);
    assert!(!game.sample.summary().contains("Complete"));
    game.sample
        .record(now + Duration::from_secs(40), game.counts);
    game.sample
        .record(now + Duration::from_secs(70), game.counts);
    assert!(!game.sample.summary().contains("Complete"));
    game.touch(Touch::Down, 43, pos, now);
    game.touch(
        Touch::Up,
        43,
        pos - Vec2::X * 150.,
        now + Duration::from_millis(200),
    );
    assert_eq!(game.scene.mode, Mode::K3);
    assert_eq!(game.player.profile, Profile::B);
}

#[test]
fn focus_return_keeps_visual_mode_and_braking() {
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    let mode = game.scene.mode;
    for cycle in 1..=5 {
        game.change(Event::Pause);
        assert!(game.renderer.is_none());
        game.change(Event::Close);
        game.change(Event::Resume);
        game.change(Event::Window(true));
        assert_eq!(game.state.returns, cycle);
        assert_eq!(game.scene.mode, mode);
        assert_eq!(game.player.profile, Profile::B);
    }
}

#[test]
fn materials_menu_survives_pause_and_test_cancel() {
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    game.enter_menu();
    let now = Instant::now();
    let tap = |g: &mut Game, choice| {
        g.tap_item(choice, now);
    };
    tap(&mut game, Choice::RayEnable);
    tap(&mut game, Choice::RayShadow);
    tap(&mut game, Choice::Options);
    tap(&mut game, Choice::Load);
    tap(&mut game, Choice::Target);
    tap(&mut game, Choice::Effect(1));
    tap(&mut game, Choice::Back);
    let options = game.monitor.options();
    tap(&mut game, Choice::Materials);
    tap(&mut game, Choice::Normals);
    assert_eq!(game.monitor.materials(), (false, false));
    tap(&mut game, Choice::MaterialTest);
    assert_eq!(game.material_selection(), (false, true, 15));
    assert_eq!(game.benchmark.as_ref().unwrap().pbr(), Some(false));
    assert_eq!(game.options().hz(), 0);
    assert!(!game.options().load);
    game.change(Event::Pause);
    game.change(Event::Resume);
    assert_eq!(game.monitor.materials(), (false, false));
    assert_eq!(game.material_selection(), (false, false, 14));
    assert_eq!(game.monitor.shadows(), sun::Shadows::Ray);
    assert_eq!(game.options(), options);
    assert!(game.bench_result.contains("Incomplete"));
}

#[test]
fn adaptive_menu_and_endurance_interrupt() {
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    game.enter_menu();
    let now = Instant::now();
    let tap = |g: &mut Game, choice| {
        g.tap_item(choice, now);
    };
    tap(&mut game, Choice::Options);
    for key in [
        Choice::Target,
        Choice::Priority,
        Choice::Load,
        Choice::Thermal,
        Choice::Temporal,
        Choice::Max,
        Choice::Max,
        Choice::Max,
    ] {
        tap(&mut game, key);
    }
    let saved = game.monitor.options();
    assert_eq!(saved.hz(), 30);
    assert!(saved.load && saved.thermal && saved.temporal);
    assert_eq!((saved.min, saved.max), (0, 0));
    tap(&mut game, Choice::RayEnable);
    tap(&mut game, Choice::Endurance);
    assert_eq!(game.benchmark.as_ref().unwrap().mode(), sun::Shadows::Fast);
    game.touch(Touch::Down, 1, game.layout.center(input::Action::Info), now);
    assert!(game.bench_result.contains("Incomplete") && game.save_result);
    assert_eq!(game.monitor.options(), saved);
    tap(&mut game, Choice::Options);
    tap(&mut game, Choice::Reset);
    assert_eq!(game.monitor.options(), adaptive::Options::default());
    assert_eq!(game.monitor.shadows(), sun::Shadows::Quality);
}

#[test]
fn shadow_menu_resets_sample_and_benchmark_preserves_player() {
    use crate::sun::Shadows;
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    let now = Instant::now();
    game.sample.record(now, Counts::default());
    game.enter_menu();
    assert!(game.sample.summary().contains("Incomplete"));
    let tap = |g: &mut Game, choice| {
        g.tap_item(choice, now);
    };
    let original = game.player.pose;
    assert_eq!(game.monitor.shadows(), Shadows::Quality);
    tap(&mut game, Choice::RayEnable);
    tap(&mut game, Choice::RayShadow);
    assert_eq!(game.monitor.shadows(), Shadows::Ray);
    tap(&mut game, Choice::RayShadow);
    assert_eq!(game.monitor.shadows(), Shadows::Adaptive);
    tap(&mut game, Choice::RayShadow);
    tap(&mut game, Choice::Shadows);
    assert_eq!(game.monitor.shadows(), Shadows::Off);
    assert_eq!(game.sample.summary(), "Present sample: pending");
    tap(&mut game, Choice::Azimuth);
    tap(&mut game, Choice::Elevation);
    tap(&mut game, Choice::Radius);
    assert_eq!(game.monitor.sun.angle(), 0.55);
    assert!(game.monitor.sun.low && game.monitor.sun.quarter == 1);
    assert_eq!(game.player.pose.camera, original.camera);
    tap(&mut game, Choice::Benchmark);
    assert!(game.benchmark.is_some() && !game.monitor.menu);
    game.change(Event::Pause);
    assert!(game.benchmark.is_none());
    game.change(Event::Resume);
    assert_eq!(game.player.pose.feet, original.feet);
    assert_eq!(game.monitor.shadows(), Shadows::Off);
    game.enter_menu();
    tap(&mut game, Choice::Last);
    assert!(std::mem::take(&mut game.copy_result));
    tap(&mut game, Choice::View);
    assert!(game.benchmark.is_none() && game.monitor.menu);
}

#[test]
fn workshop_and_profile_restore() {
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    let now = Instant::now();
    let tap = |g: &mut Game, key| {
        g.tap_item(key, now);
    };
    game.enter_menu();
    let original = game.player.pose;
    tap(&mut game, Choice::Workshop);
    assert_ne!(game.player.pose.feet, original.feet);
    game.enter_menu();
    tap(&mut game, Choice::Workshop);
    assert_eq!(game.player.pose.feet, original.feet);
    game.enter_menu();
    tap(&mut game, Choice::Materials);
    let saved = game.monitor.options();
    tap(&mut game, Choice::Verify);
    assert_eq!(game.options().hz(), 60);
    assert!(!game.options().thermal && !game.options().load && !game.options().temporal);
    assert_eq!(game.material_selection(), (true, true, 15));
    game.change(Event::Pause);
    assert_eq!(game.monitor.options(), saved);
    assert!(!game.monitor.materials().0);
    assert!(game.bench_result.contains("Incomplete"));
}

#[test]
fn long_profile_keeps_saved_selection() {
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    game.enter_menu();
    let now = Instant::now();
    for key in [Choice::Options, Choice::Long60] {
        game.tap_item(key, now);
    }
    assert!(game.long_result);
    assert_eq!(game.options(), adaptive::Options::poco());
    game.change(Event::Pause);
    assert_eq!(game.options(), adaptive::Options::default());
}

#[test]
fn fullscreen_events_and_inspection_return() {
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    assert_eq!(game.window.generation, 1);
    game.change(Event::Pause);
    game.change(Event::Resume);
    assert_eq!(game.window.generation, 2);
    game.change(Event::Window(true));
    assert_eq!(game.window.generation, 3);
    let now = Instant::now();
    let pose = game.player.pose;
    for key in [
        Choice::Inspect,
        Choice::Steel,
        Choice::Steel,
        Choice::Sequence,
    ] {
        game.enter_menu();
        game.tap_item(key, now);
        assert_eq!(game.player.pose, pose);
    }
    assert!(game.inspection.is_none());
    assert!(game.sequence);
    assert!(game.benchmark.as_ref().unwrap().check.is_some());
    game.cancel_with("LostFocus");
    assert!(game.bench_result.contains("LostFocus"));
    assert!(!game.sequence);
    assert_eq!(game.options(), adaptive::Options::default());
}

#[test]
fn menu_stick_pause_and_back() {
    let mut g = Game::with_ids(1, 1, 1);
    g.change(Event::Window(true));
    g.change(Event::Resume);
    let now = Instant::now();
    let stick = vec2(350., 800.);
    let info = g.layout.center(input::Action::Info);
    let before = g.player.pose;
    g.touch(Touch::Down, 1, stick, now);
    g.touch(Touch::Down, 2, info, now);
    g.touch(Touch::Up, 2, info, now + Duration::from_millis(50));
    assert!(g.open_menu);
    g.enter_menu();
    assert!(g.input.stick.is_none());
    g.touch(Touch::Move, 1, stick - Vec2::Y * 300., now);
    g.touch(Touch::Up, 1, stick, now);
    assert_eq!(g.player.pose, before);
    g.tap_item(Choice::Options, now);
    g.back();
    assert!(g.monitor.menu);
    g.back();
    assert!(!g.monitor.menu);
    assert!(g.input.stick.is_none());
    g.enter_menu();
    g.tap_item(Choice::Quick, now);
    assert!(g.benchmark.is_some());
    g.back();
    assert!(g.benchmark.is_none() && g.monitor.menu);
    g.tap_item(Choice::Quick, now);
    assert!(g.benchmark.is_some());
    g.change(Event::Pause);
    g.change(Event::Resume);
    assert!(g.benchmark.is_none() && !g.monitor.menu);
}

#[test]
fn wall_replay_launches_directly_and_keeps_current_rt_gate() {
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    game.enter_menu();
    let now = Instant::now();
    game.tap_item(Choice::RayShadow, now);
    game.tap_item(Choice::RayShadow, now);
    assert!(!game.monitor.rt_enabled());
    let saved = game.monitor.options();
    game.tap_item(Choice::WallReplay, now);
    let benchmark = game.benchmark.as_ref().unwrap();
    assert!(benchmark.is_walls());
    assert_eq!(benchmark.mode(), sun::Shadows::Quality);
    assert_eq!(benchmark.pose(now), game.player.pose);
    assert_eq!(game.options(), saved);
    assert!(!game.monitor.menu);
    game.touch(Touch::Down, 1, game.layout.center(input::Action::Info), now);
    assert!(game.bench_result.contains(wall_replay::ID));
    assert!(game.bench_result.contains("Incomplete"));
}

#[test]
fn gait_replay_starts_from_tests_and_preserves_live_player() {
    let now = Instant::now();
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    let pose = game.player.pose;
    let settings = game.monitor.movement();
    game.enter_menu();
    game.tap_item(Choice::GaitReplay, now);
    let playback = game.benchmark.as_ref().unwrap();
    assert!(playback.is_replay());
    assert!(playback.gait_sample(&game.level, now).is_some());
    assert_eq!(pose, game.player.pose);
    game.touch(Touch::Down, 1, game.layout.center(input::Action::Info), now);
    assert!(game.bench_result.contains(gait_replay::ID));
    assert_eq!(settings, game.monitor.movement());
    assert_eq!(pose, game.player.pose);
}

#[test]
fn cube_replay_switches_to_fixed_route_without_changing_live_settings() {
    let now = Instant::now();
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    let saved = game.monitor.ray_effects();
    let position = game.player.pose.feet;
    game.enter_menu();
    game.tap_item(Choice::GiReplay, now);
    let b = game.benchmark.as_ref().unwrap();
    assert!(b.is_cubes());
    assert_eq!(b.mode(), sun::Shadows::Eco);
    assert_eq!(game.player.pose.feet, position);
    assert_eq!(game.monitor.ray_effects(), saved);
}

#[test]
fn path_tracing_requires_confirmation_and_back_preserves_hybrid() {
    let now = Instant::now();
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    assert!(!game.handles_back());
    game.enter_menu();
    assert!(game.handles_back());
    game.tap_item(Choice::RayEnable, now);
    assert!(game.monitor.rt_enabled());
    let saved = (
        game.monitor.shadows(),
        game.monitor.ray_effects(),
        game.monitor.materials(),
    );
    game.tap_item(Choice::PtOn, now);
    assert!(game.monitor.path_tracing().enabled);
    game.tap_item(Choice::PtFreeze, now);
    assert!(game.monitor.path_tracing().frozen);
    game.tap_item(Choice::PtAccumulate, now);
    game.tap_item(Choice::PtDenoise, now);
    assert!(game.monitor.path_tracing().accumulate);
    assert!(game.monitor.path_tracing().denoise);
    game.tap_item(Choice::PtReset, now);
    assert_eq!(game.monitor.path_tracing().reset, 1);
    game.tap_item(Choice::Close, now);
    assert!(
        game.handles_back(),
        "Клавиша Назад доставляется логике PT из игры"
    );
    let view = game.monitor.camera();
    game.back();
    assert_eq!(view, game.monitor.camera());
    assert!(!game.handles_back());
    assert!(!game.monitor.path_tracing().enabled && !game.monitor.path_tracing().frozen);
    assert_eq!(
        saved,
        (
            game.monitor.shadows(),
            game.monitor.ray_effects(),
            game.monitor.materials()
        )
    );
}

#[test]
fn variant_pause_keeps_scene_and_path_mode_across_surface_changes() {
    let mut game = Game::with_ids(1, 1, 1);
    game.change(Event::Window(true));
    game.change(Event::Resume);
    let now = Instant::now();
    game.monitor.select_method(monitor::RenderMethod::Hybrid);
    game.monitor.select_method(monitor::RenderMethod::Path);
    game.monitor.path_candidate_result(Ok(()));
    game.enter_menu();
    let before = game.player.pose;
    let tick = game.clock.tick;
    game.advance(now + Duration::from_secs(2));
    assert_eq!(before, game.player.pose);
    assert_eq!(tick, game.clock.tick);
    game.change(Event::Pause);
    assert!(game.monitor.menu);
    game.change(Event::Resume);
    assert!(game.monitor.menu && game.monitor.path_tracing().enabled);
    game.monitor.close();
    game.back();
    assert!(game.monitor.rt_enabled() && !game.monitor.path_tracing().enabled);
}
