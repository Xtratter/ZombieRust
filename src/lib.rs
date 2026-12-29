mod dialog;
mod input;
mod level;
mod metrics;
mod pipeline;
#[cfg(test)]
mod replay;
mod scene;
mod sim;
mod state;
mod vulkan;

use android_activity::{
    AndroidApp, InputStatus, MainEvent, PollEvent,
    input::{InputEvent, MotionAction, Source},
};
use glam::{Vec2, vec2};
use input::{Input, Layout, Touch};
use level::Level;
use metrics::Sample;
use scene::Scene;
use sim::{Clock, Player, Pose};
use state::{Event, State};
use std::time::{Duration, Instant};
use vulkan::{Frame, Renderer};

struct Game {
    state: State,
    level: Level,
    scene: Scene,
    player: Player,
    previous: Pose,
    input: Input,
    layout: Layout,
    renderer: Option<Renderer>,
    info: String,
    error: String,
    clock: Clock,
    last_tick: Option<Instant>,
    sample: Sample,
    frames: u64,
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
        let level = Level::new();
        let scene = Scene::new(&level);
        let player = Player::new(&level, 20. / 9.);
        Self {
            state: State::default(),
            previous: player.pose,
            level,
            scene,
            player,
            input: Input::default(),
            layout: Layout::new(vec2(2400., 1080.), Vec2::ZERO, Vec2::ZERO),
            renderer: None,
            info: String::new(),
            error: String::new(),
            clock: Clock::default(),
            last_tick: None,
            sample: Sample::default(),
            frames: 0,
            instance,
            process,
            in_process,
            failed: false,
        }
    }

    fn change(&mut self, event: Event) {
        self.state.update(event);
        self.renderer = None;
        self.clock.pause();
        self.last_tick = None;
        self.previous = self.player.pose;
        self.sample.reset();
        self.failed = false;
        if !self.state.active() {
            self.input.clear();
        }
    }

    fn window(&mut self, app: &AndroidApp, created: bool) {
        let size = app
            .native_window()
            .map(|w| vec2(w.width() as f32, w.height() as f32))
            .unwrap_or_default();
        let valid = size.min_element() > 0.;
        if valid {
            let r = app.content_rect();
            self.layout = Layout::new(
                size,
                vec2(r.left as f32, r.top as f32),
                vec2(r.right as f32, r.bottom as f32),
            );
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
                self.input.touch(
                    self.layout,
                    action,
                    pointer.pointer_id(),
                    vec2(pointer.x(), pointer.y()),
                );
            }
            InputStatus::Handled
        }) {}
    }

    fn diagnostics(&self, app: &AndroidApp) {
        let after = self
            .state
            .first_after_return
            .map(|n| n.to_string())
            .unwrap_or_else(|| "-".into());
        let text = format!(
            "ZombieRust K2\nProcess {} / instance {} (#{})\nFirst Resume {} / pairs {}\nWindows {} / recreated {}\nPresent OK {} / first after {}\n{}\n{}\n{}",
            self.process,
            self.instance,
            self.in_process,
            self.state.started as u8,
            self.state.returns,
            self.state.windows,
            self.state.windows.saturating_sub(1),
            self.frames,
            after,
            self.sample.summary(),
            self.info,
            self.error
        );
        if let Some(path) = app.internal_data_path() {
            let _ = std::fs::write(path.join("vulkan.txt"), &text);
        }
        dialog::show(app, &text);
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
            self.previous = self.player.pose;
            self.renderer = Some(renderer);
        }
        let now = Instant::now();
        let elapsed = self
            .last_tick
            .replace(now)
            .map(|t| now.duration_since(t))
            .unwrap_or_default();
        for _ in 0..self.clock.advance(elapsed) {
            self.previous = self.player.pose;
            let cmd = self.input.command(self.layout);
            self.player.step(&self.level, cmd);
            if cmd.reset {
                self.previous = self.player.pose;
            }
        }
        let pose = self
            .previous
            .interpolate(self.player.pose, self.clock.alpha());
        let vertices = self.scene.update(pose, &self.input, self.layout);
        self.renderer
            .as_mut()
            .unwrap()
            .draw(vertices, pose.projection(self.player.aspect))
    }

    fn frame(&mut self, app: &AndroidApp) {
        if !self.state.active() || self.failed {
            return;
        }
        match self.draw(app) {
            Ok(Frame::Presented) => {
                self.frames += 1;
                self.state.presented(self.frames);
                self.sample.record(Instant::now());
            }
            Ok(Frame::Retry) => {}
            Ok(Frame::Rebuild(event)) => self.change(event),
            Err(ash::vk::Result::ERROR_SURFACE_LOST_KHR) => self.change(Event::SurfaceLost),
            Err(ash::vk::Result::ERROR_OUT_OF_DATE_KHR) => self.change(Event::OutOfDate),
            Err(ash::vk::Result::NOT_READY) => self.change(Event::Resize(false)),
            Err(error) => {
                self.error = format!("Vulkan: {error} ({})", error.as_raw());
                self.renderer = None;
                self.failed = true;
                self.input.info = true;
            }
        }
        if std::mem::take(&mut self.input.info) {
            self.diagnostics(app);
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
        let timeout = (game.state.active() && !game.failed).then_some(Duration::from_millis(2));
        app.poll_events(timeout, |event| {
            let PollEvent::Main(event) = event else {
                return;
            };
            match event {
                MainEvent::Resume { .. } => game.change(Event::Resume),
                MainEvent::Pause | MainEvent::Stop => game.change(Event::Pause),
                MainEvent::InitWindow { .. } => game.window(&app, true),
                MainEvent::TerminateWindow { .. } => game.change(Event::Close),
                MainEvent::WindowResized { .. }
                | MainEvent::ConfigChanged { .. }
                | MainEvent::ContentRectChanged { .. } => game.window(&app, false),
                MainEvent::RedrawNeeded { .. } if !game.state.active() => game.window(&app, false),
                MainEvent::LostFocus => game.input.clear(),
                MainEvent::InputAvailable => game.input(&app),
                MainEvent::Destroy => {
                    game.change(Event::Close);
                    done = true;
                }
                _ => {}
            }
        });
        if !done {
            game.frame(&app);
        }
    }
}
