#[cfg(target_os = "android")]
mod dialog;
mod input;
mod level;
#[cfg(test)]
mod replay;
mod sim;
#[cfg(target_os = "android")]
mod state;
#[cfg(target_os = "android")]
mod vulkan;

#[cfg(target_os = "android")]
use android_activity::{
    AndroidApp, InputStatus, MainEvent, PollEvent,
    input::{InputEvent, MotionAction, Source},
};
#[cfg(target_os = "android")]
use state::{Event, State};
#[cfg(target_os = "android")]
use std::time::Duration;
#[cfg(target_os = "android")]
use vulkan::{Frame, Renderer};

#[cfg(target_os = "android")]
#[derive(Default)]
struct Game {
    state: State,
    renderer: Option<Renderer>,
    info: String,
    frames: u64,
    resumes: u32,
    last_error: String,
    show_info: bool,
}

#[cfg(target_os = "android")]
impl Game {
    fn change(&mut self, event: Event) {
        if self.state.update(event) {
            self.renderer = None;
        }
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
            match event.action() {
                MotionAction::Down => self.change(Event::Down),
                MotionAction::PointerDown if self.state.active() => self.show_info = true,
                _ => self.change(Event::Hold),
            }
            InputStatus::Handled
        }) {}
    }

    fn diagnostics(&self, app: &AndroidApp) {
        let text = format!(
            "ZombieRust K1\n{}\nFrames: {}  Resumes: {}\n{}",
            self.info, self.frames, self.resumes, self.last_error
        );
        if let Some(path) = app.internal_data_path() {
            let _ = std::fs::write(path.join("vulkan.txt"), &text);
        }
        if self.show_info {
            dialog::show(app, &text);
        }
    }

    fn draw(&mut self, app: &AndroidApp) -> Result<Frame, ash::vk::Result> {
        let window = app.native_window().ok_or(ash::vk::Result::NOT_READY)?;
        if window.width() <= 0 || window.height() <= 0 {
            return Err(ash::vk::Result::NOT_READY);
        }
        if self.renderer.is_none() {
            self.renderer = Some(Renderer::new(window, &mut self.info)?);
        }
        self.renderer.as_mut().unwrap().draw(self.state.color)
    }

    fn update(&mut self, app: &AndroidApp) {
        if self.state.dirty {
            match self.draw(app) {
                Ok(Frame::Presented) => {
                    self.frames += 1;
                    self.state.dirty = false;
                }
                Ok(Frame::Retry) => return,
                Ok(Frame::Rebuild(event)) => self.change(event),
                Err(ash::vk::Result::ERROR_SURFACE_LOST_KHR) => self.change(Event::SurfaceLost),
                Err(ash::vk::Result::ERROR_OUT_OF_DATE_KHR) => self.change(Event::OutOfDate),
                Err(ash::vk::Result::NOT_READY) => self.change(Event::Resize(false)),
                Err(error) => {
                    self.last_error = format!("Vulkan error: {} ({})", error, error.as_raw());
                    self.renderer = None;
                    self.state.dirty = false;
                    self.show_info = true;
                }
            }
        } else if !self.show_info {
            return;
        }
        self.diagnostics(app);
        self.show_info = false;
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let mut game = Game::default();
    let mut done = false;
    while !done {
        // При простое ждём событие. Повтор acquire ограничен таймером,
        // поэтому пауза и закрытие окна обрабатываются без ожидания кадра.
        let timeout = game.state.dirty.then_some(Duration::from_millis(16));
        app.poll_events(timeout, |event| {
            let PollEvent::Main(event) = event else {
                return;
            };
            let sized = || {
                app.native_window()
                    .is_some_and(|w| w.width() > 0 && w.height() > 0)
            };
            match event {
                MainEvent::Resume { .. } => {
                    game.resumes += 1;
                    game.change(Event::Resume);
                    if app.native_window().is_some() {
                        game.change(Event::Window(sized()));
                    }
                }
                MainEvent::Pause | MainEvent::Stop => game.change(Event::Pause),
                MainEvent::InitWindow { .. } => game.change(Event::Window(sized())),
                MainEvent::TerminateWindow { .. } => game.change(Event::Close),
                MainEvent::WindowResized { .. }
                | MainEvent::ConfigChanged { .. }
                | MainEvent::ContentRectChanged { .. } => game.change(Event::Resize(sized())),
                MainEvent::RedrawNeeded { .. } => {
                    if game.state.active() {
                        game.state.dirty = true;
                        game.update(&app);
                    } else if sized() {
                        game.change(Event::Resize(true));
                    }
                }
                MainEvent::InputAvailable => game.input(&app),
                MainEvent::Destroy => {
                    game.change(Event::Close);
                    done = true;
                }
                _ => {}
            }
        });
        if !done {
            game.update(&app);
        }
    }
}
