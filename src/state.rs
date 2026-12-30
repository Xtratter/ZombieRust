#[derive(Default)]
pub struct State {
    resumed: bool,
    window: bool,
    sized: bool,
    pub started: bool,
    pub returns: u32,
    pub windows: u32,
    pub first_after_return: Option<u64>,
    awaiting_frame: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Resume,
    Pause,
    Window(bool),
    Resize(bool),
    Close,
    OutOfDate,
    Suboptimal,
    SurfaceLost,
}

impl State {
    pub fn active(&self) -> bool {
        self.resumed && self.window && self.sized
    }

    pub fn update(&mut self, event: Event) {
        use Event::*;
        match event {
            Resume if !self.resumed => {
                if self.started {
                    self.returns += 1;
                    self.first_after_return = None;
                    self.awaiting_frame = true;
                }
                self.started = true;
                self.resumed = true;
            }
            Resume => {}
            Pause => self.resumed = false,
            Window(sized) => {
                self.windows += 1;
                self.window = true;
                self.sized = sized;
            }
            Resize(sized) => self.sized = sized,
            Close => self.window = false,
            OutOfDate | Suboptimal | SurfaceLost => {}
        }
    }

    pub fn presented(&mut self, frame: u64) {
        if self.awaiting_frame && self.active() {
            self.first_after_return = Some(frame);
            self.awaiting_frame = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Event::*, State};

    fn active() -> State {
        let mut state = State::default();
        state.update(Window(true));
        state.update(Resume);
        state
    }

    #[test]
    fn window_order_and_close() {
        let mut state = State::default();
        state.update(Resume);
        assert!(!state.active());
        state.update(Window(true));
        assert!(state.active());
        state.update(Close);
        assert!(!state.active());
        state.update(Window(true));
        assert!(state.active());
        assert_eq!(state.windows, 2);
        assert_eq!(state.returns, 0);
    }

    #[test]
    fn paused_window_keeps_game() {
        let mut state = active();
        state.update(Pause);
        state.update(Pause);
        assert!(!state.active());
        state.update(Resume);
        state.update(Resume);
        assert!(state.active());
        assert_eq!(state.returns, 1);
        assert_eq!(state.windows, 1);
    }

    #[test]
    fn zero_size_waits_for_resize() {
        let mut state = active();
        state.update(Resize(false));
        assert!(!state.active());
        state.update(Resize(true));
        assert!(state.active());
    }

    #[test]
    fn swapchain_recovery() {
        let mut state = active();
        for event in [OutOfDate, Suboptimal, SurfaceLost] {
            state.update(event);
            assert!(state.active());
        }
        state.update(Pause);
        state.update(SurfaceLost);
        assert!(!state.active());
    }

    #[test]
    fn five_returns() {
        let mut state = active();
        state.presented(1);
        assert_eq!(state.first_after_return, None);
        for cycle in 1..=5 {
            state.update(Pause);
            state.update(Close);
            state.update(Resume);
            assert!(!state.active());
            state.update(Window(true));
            assert!(state.active());
            assert_eq!(state.first_after_return, None);
            state.presented(cycle * 10);
            state.presented(cycle * 10 + 1);
            assert_eq!(state.first_after_return, Some(cycle * 10));
        }
        assert_eq!(state.returns, 5);
        assert_eq!(state.windows, 6);
    }
}
