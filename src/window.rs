use crate::{
    dialog::{self, WindowInfo},
    input::Layout,
};
use android_activity::{AndroidApp, WindowManagerFlags};
use glam::{Vec2, vec2};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Window {
    pub info: WindowInfo,
    pending: Option<mpsc::Receiver<WindowInfo>>,
    apply: bool,
    next: Option<Instant>,
    attempts: u8,
    pub size: Vec2,
    pub generation: u32,
    diagnostic: bool,
}

impl Window {
    pub fn request(&mut self) {
        self.generation += 1;
        self.diagnostic = false;
        self.apply = true;
        self.next = None;
        self.attempts = 0;
        self.pending = None;
        self.info = WindowInfo::default();
    }

    pub fn suspend(&mut self) {
        self.diagnostic = false;
        self.apply = false;
        self.pending = None;
        self.next = None;
    }

    fn action(&mut self, now: Instant) -> Option<bool> {
        if self.pending.is_some() || self.next.is_some_and(|t| now < t) {
            return None;
        }
        if self.apply {
            self.apply = false;
            self.next = None;
            self.attempts += 1;
            return Some(true);
        }
        if self.next.take().is_some() {
            return Some(false);
        }
        None
    }

    fn observe(&mut self, info: WindowInfo, now: Instant) {
        self.info = info;
        if !info.ready && self.attempts > 0 && self.attempts < 3 {
            self.apply = true;
            self.next = Some(now + Duration::from_millis(100));
        } else if self.attempts > 0 {
            // Один контрольный опрос после анимации. Никакого повторного hide.
            self.next = Some(now + Duration::from_millis(350));
            self.attempts = 0;
        }
    }

    pub fn update(&mut self, app: &AndroidApp, layout: &mut Layout, allow_layout: bool) {
        let now = Instant::now();
        if let Some(info) = self.pending.as_ref().and_then(|r| match r.try_recv() {
            Ok(info) => Some(info),
            Err(mpsc::TryRecvError::Disconnected) => Some(WindowInfo::default()),
            Err(mpsc::TryRecvError::Empty) => None,
        }) {
            self.pending = None;
            self.observe(info, now);
        }
        if allow_layout && self.size.min_element() > 0. {
            *layout = self.layout();
        }
        if let Some(apply) = self.action(now) {
            // Только вне callback poll_events, где AndroidApp удерживает read lock.
            if apply {
                app.set_window_flags(
                    WindowManagerFlags::KEEP_SCREEN_ON,
                    WindowManagerFlags::empty(),
                );
            }
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            dialog::window(app, apply, tx);
        }
    }

    pub fn layout(&self) -> Layout {
        let [l, t, r, b] = self.info.safe.unwrap_or_default();
        Layout::new(
            self.size,
            vec2(l as f32, t as f32),
            self.size - vec2(r as f32, b as f32),
        )
    }

    pub fn diagnostic_ready(&self) -> bool {
        self.diagnostic && self.pending.is_none() && !self.apply && self.next.is_none()
    }
    pub fn finish_diagnostic(&mut self) {
        self.diagnostic = false;
    }
    pub fn diagnostic(&mut self) {
        if self.diagnostic {
            return;
        }
        self.diagnostic = true;
        if !self.apply && self.pending.is_none() {
            self.next = Some(Instant::now());
        }
    }
}

#[test]
fn lifecycle_and_bounded_retry() {
    let mut w = Window::default();
    let now = Instant::now();
    for _ in 0..4 {
        w.request();
        assert_eq!(w.action(now), Some(true));
        w.observe(
            WindowInfo {
                ready: true,
                keep: Some(true),
                ..Default::default()
            },
            now,
        );
        assert_eq!(w.action(now), None);
        assert_eq!(w.action(now + Duration::from_secs(1)), Some(false));
        assert_eq!(w.action(now + Duration::from_secs(2)), None);
        w.suspend();
        assert_eq!(w.action(now), None);
    }
    w.request();
    for i in 0..3 {
        let t = now + Duration::from_secs(i);
        assert_eq!(w.action(t), Some(true));
        w.observe(WindowInfo::default(), t);
    }
    assert_eq!(w.action(now + Duration::from_secs(4)), Some(false));
    assert_eq!(w.action(now + Duration::from_secs(5)), None);
}

#[test]
fn both_landscape_cutouts_and_gesture_edges() {
    let mut w = Window {
        size: vec2(2400., 1080.),
        ..Default::default()
    };
    for safe in [[180, 65, 110, 80], [110, 65, 180, 80]] {
        w.info.safe = Some(safe);
        let layout = w.layout();
        for button in crate::input::BUTTONS {
            let pos = layout.center(button);
            let radius = layout.radius(button);
            assert!((pos - radius).cmpge(layout.safe_min).all());
            assert!((pos + radius).cmple(layout.safe_max).all());
        }
        let before = w.layout();
        w.info.status = Some(true);
        w.info.navigation = Some(true);
        assert_eq!(w.layout().safe_min, before.safe_min);
        assert_eq!(w.layout().safe_max, before.safe_max);
    }
}
