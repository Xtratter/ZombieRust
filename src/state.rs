#[derive(Default)]
pub struct State {
    resumed: bool,
    window: bool,
    sized: bool,
    pub dirty: bool,
    pub color: usize,
}

#[derive(Clone, Copy)]
pub enum Event {
    Resume,
    Pause,
    Window(bool),
    Resize(bool),
    Close,
    Down,
    Hold,
    OutOfDate,
    Suboptimal,
    SurfaceLost,
}

impl State {
    pub fn active(&self) -> bool {
        self.resumed && self.window && self.sized
    }

    // true означает, что старую поверхность нужно освободить.
    pub fn update(&mut self, event: Event) -> bool {
        use Event::*;
        match event {
            Resume => self.resumed = true,
            Pause => self.resumed = false,
            Window(sized) => {
                self.window = true;
                self.sized = sized;
            }
            Resize(sized) => self.sized = sized,
            Close => self.window = false,
            Down if self.active() => {
                self.color = (self.color + 1) % 3;
                self.dirty = true;
                return false;
            }
            Down | Hold => return false,
            OutOfDate | Suboptimal | SurfaceLost => {}
        }
        self.dirty = self.active();
        true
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
        assert!(state.dirty);
        assert!(state.update(Close));
        assert!(!state.active() && !state.dirty);
        state.update(Window(true));
        assert!(state.active() && state.dirty);
    }

    #[test]
    fn paused_window_keeps_color() {
        let mut state = active();
        state.update(Down);
        assert!(state.update(Pause));
        state.update(Down);
        assert!(!state.active() && !state.dirty);
        state.update(Resume);
        assert!(state.dirty);
        assert_eq!(state.color, 1);
    }

    #[test]
    fn zero_size_waits_for_resize() {
        let mut state = active();
        state.update(Resize(false));
        assert!(!state.active() && !state.dirty);
        state.update(Resize(true));
        assert!(state.active() && state.dirty);
    }

    #[test]
    fn swapchain_recovery() {
        let mut state = active();
        for event in [OutOfDate, Suboptimal, SurfaceLost] {
            state.dirty = false;
            assert!(state.update(event));
            assert!(state.dirty);
        }
        state.update(Pause);
        state.update(SurfaceLost);
        assert!(!state.dirty);
    }

    #[test]
    fn three_taps_with_hold() {
        let mut state = active();
        assert_eq!(state.color, 0);
        for expected in [1, 2, 0] {
            state.update(Down);
            for _ in 0..10 {
                state.update(Hold);
            }
            assert_eq!(state.color, expected);
        }
    }

    #[test]
    fn five_returns() {
        let mut state = active();
        for cycle in 1..=5 {
            state.update(Pause);
            state.update(Close);
            state.update(Resume);
            assert!(!state.active());
            state.update(Window(true));
            assert!(state.dirty);
            state.update(Down);
            assert_eq!(state.color, cycle % 3);
        }
    }
}
