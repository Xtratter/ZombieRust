use super::{GROUP, Options, vk};
use std::time::{Duration, Instant};

const TRACE_GROUPS: u32 = 192;
const RESOLVE_GROUPS: u32 = 256;
pub(super) fn groups(extent: vk::Extent2D) -> u32 {
    extent.width.div_ceil(GROUP) * extent.height.div_ceil(GROUP)
}

#[derive(Clone, Copy)]
pub(super) struct MotionSample {
    pub eye: glam::Vec3,
    pub forward: glam::Vec3,
    pub right: glam::Vec3,
}

#[derive(Default)]
pub(super) struct Motion {
    anchor: Option<MotionSample>,
    last_move: Option<Instant>,
}

impl Motion {
    pub fn preview(&mut self, value: MotionSample, options: Options, now: Instant) -> bool {
        if options.frozen || !options.preview.enabled {
            self.anchor = Some(value);
            self.last_move = None;
            return false;
        }
        let anchor = *self.anchor.get_or_insert(value);
        // Порог от опорной позы, а не от предыдущего кадра. Медленный поворот
        // учитывается после суммарного сдвига, микроколебания таймер не продлевают.
        let moved = anchor.eye.distance_squared(value.eye) >= 0.012_f32.powi(2)
            || anchor.forward.distance_squared(value.forward) >= 0.0035_f32.powi(2)
            || anchor.right.distance_squared(value.right) >= 0.0035_f32.powi(2);
        if moved {
            self.anchor = Some(value);
            self.last_move = Some(now);
        }
        self.last_move.is_some_and(|last| {
            !options.preview.auto
                || moved
                || now.saturating_duration_since(last) < options.preview.delay()
        })
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct History {
    pub extent: vk::Extent2D,
    pub spp: u32,
    pub serial: u32,
    pub passes: [u32; 2],
    pub published: Option<Published>,
    pub started: Option<Instant>,
    pub finished: Option<Duration>,
    pending: Option<Instant>,
    pub last_publish: Option<Instant>,
    pub interval: Option<Duration>,
    pub signature: u64,
    reset: u32,
    job: Option<Job>,
    resolved: Option<bool>,
}

#[derive(Clone, Copy)]
pub(super) struct Published {
    pub extent: vk::Extent2D,
    pub slot: u32,
    pub spp: u32,
    pub preview: bool,
    pub signature: u64,
}

#[derive(Clone, Copy, Debug)]
enum Job {
    Trace { next: u32, count: u32 },
    Resolve { next: u32, denoise: bool },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Batch {
    pub first: u32,
    pub groups: u32,
}

#[derive(Default, Debug)]
pub(super) struct Plan {
    pub trace: Option<(Batch, u32, u32)>,
    pub resolve: Option<(Batch, bool, u32)>,
}

impl History {
    pub fn acknowledge(&mut self, now: Instant) {
        if let Some(started) = self.pending.take() {
            self.finished = Some(now.saturating_duration_since(started));
            self.interval = self
                .last_publish
                .map(|last| now.saturating_duration_since(last));
            self.last_publish = Some(now);
        }
    }

    pub fn filter_ready(self, desired: bool) -> bool {
        self.resolved == Some(desired)
    }

    pub fn busy(self) -> bool {
        self.job.is_some()
    }

    pub fn interrupt(&mut self) {
        self.job = None;
        self.resolved = None;
        self.spp = 0;
        self.started = None;
    }

    pub fn progress(self) -> u32 {
        let total = groups(self.extent).max(1);
        match self.job {
            Some(Job::Trace { next, .. }) => next * 80 / total,
            Some(Job::Resolve { next, .. }) => 80 + next * 20 / total,
            None if self.spp > 0 && self.published.is_some() => 100,
            None => 0,
        }
    }

    pub fn plan(
        &mut self,
        signature: u64,
        options: Options,
        full: vk::Extent2D,
        preview: bool,
        now: Instant,
    ) -> Plan {
        let extent = options.extent(full);
        let budget = TRACE_GROUPS / options.spp();
        if self.reset != options.reset {
            self.published = None;
            self.last_publish = None;
            self.interval = None;
        }
        if self.signature != signature || self.extent != extent {
            self.reset = options.reset;
            self.signature = signature;
            self.extent = extent;
            self.job = None;
            self.resolved = None;
            self.spp = 0;
            self.started = None;
            self.finished = None;
            self.pending = None;
        }
        let mut plan = Plan::default();
        let total = groups(extent);
        if options.paused {
            return plan;
        }
        if self.job.is_none() {
            if self.spp > 0 && self.resolved != Some(options.denoise) {
                self.job = Some(Job::Resolve {
                    next: 0,
                    denoise: options.denoise,
                });
                self.started = Some(now);
            } else if self.spp == 0 || (options.accumulate && self.spp < options.cap()) {
                if self.spp == 0 {
                    self.serial = self.serial.wrapping_add(1) & 0x00ff_ffff;
                }
                let count = if options.accumulate {
                    options.spp().min(options.cap() - self.spp)
                } else {
                    options.spp()
                };
                self.job = Some(Job::Trace { next: 0, count });
                self.started = Some(now);
            }
        }
        if let Some(Job::Trace { next, count }) = self.job {
            let size = (total - next).min(budget);
            plan.trace = Some((
                Batch {
                    first: next,
                    groups: size,
                },
                self.spp,
                count,
            ));
            if next + size < total {
                self.job = Some(Job::Trace {
                    next: next + size,
                    count,
                });
            } else {
                self.spp += count;
                self.passes[0] += 1;
                self.resolved = None;
                self.job = Some(Job::Resolve {
                    next: 0,
                    denoise: options.denoise,
                });
            }
            // На тяжёлых сетках последний участок и вывод идут в разных кадрах.
            if total > budget {
                return plan;
            }
        }
        if let Some(Job::Resolve { next, denoise }) = self.job {
            let next = if denoise == options.denoise { next } else { 0 };
            let size = (total - next).min(RESOLVE_GROUPS);
            let slot = self.published.map_or(0, |p| 1 - p.slot);
            plan.resolve = Some((
                Batch {
                    first: next,
                    groups: size,
                },
                options.denoise,
                slot,
            ));
            if next + size < total {
                self.job = Some(Job::Resolve {
                    next: next + size,
                    denoise: options.denoise,
                });
            } else {
                self.passes[1] += u32::from(options.denoise);
                self.resolved = Some(options.denoise);
                self.job = None;
                self.published = Some(Published {
                    extent,
                    slot,
                    spp: self.spp,
                    preview,
                    signature,
                });
                self.pending = self.started.take();
            }
        }
        plan
    }
}

#[test]
fn view_change_discards_partial_work_and_returns_to_selected_grid() {
    let full = vk::Extent2D {
        width: 2400,
        height: 1080,
    };
    let start = Instant::now();
    let options = Options {
        resolution: 9,
        accumulate: true,
        ..Default::default()
    };
    let mut motion = Motion::default();
    let mut sample = MotionSample {
        eye: glam::Vec3::ZERO,
        forward: glam::Vec3::Z,
        right: glam::Vec3::X,
    };
    let mut h = History::default();
    let mode = motion.preview(sample, options, start);
    let a = h.plan(1, options.work(mode, 9), full, mode, start);
    assert_eq!(a.trace.unwrap().0.first, 0);
    assert!(a.resolve.is_none() && h.published.is_none());
    sample.eye.x = 0.12;
    let moving = start + Duration::from_millis(5);
    let mode = motion.preview(sample, options, moving);
    assert!(mode);
    let b = h.plan(2, options.work(mode, 9), full, mode, moving);
    assert_eq!(b.trace.unwrap().0.first, 0);
    let preview = h.published.unwrap();
    assert_eq!(
        (preview.extent.width, preview.extent.height, preview.spp),
        (150, 68, 1)
    );
    assert!(preview.preview);
    sample.eye.x += 0.00001;
    let settled = start + Duration::from_millis(260);
    let mode = motion.preview(sample, options, settled);
    assert!(!mode);
    let c = h.plan(3, options.work(mode, 9), full, mode, settled);
    assert_eq!(c.trace.unwrap().0.first, 0);
    assert!(h.extent == full);
    assert_eq!(h.spp, 0);
    assert!(h.published.unwrap().extent == preview.extent);
}

#[test]
fn preview_can_be_disabled_or_held_and_uses_its_own_spp() {
    let full = vk::Extent2D {
        width: 2400,
        height: 1080,
    };
    let start = Instant::now();
    let mut sample = MotionSample {
        eye: glam::Vec3::ZERO,
        forward: glam::Vec3::Z,
        right: glam::Vec3::X,
    };
    let mut options = Options {
        resolution: 9,
        ..Default::default()
    };
    options.preview.resolution = 4;
    options.preview.samples = 2;
    options.preview.auto = false;
    let mut motion = Motion::default();
    assert!(!motion.preview(sample, options, start));
    sample.eye.z += 0.1;
    assert!(motion.preview(sample, options, start + Duration::from_millis(5)));
    assert!(motion.preview(sample, options, start + Duration::from_secs(5)));
    let work = options.work(true, 9);
    assert_eq!(work.spp(), 4);
    let extent = work.extent(full);
    assert_eq!((extent.width, extent.height), (600, 270));
    options.frozen = true;
    assert!(!motion.preview(sample, options, start + Duration::from_secs(5)));
    options.frozen = false;
    options.preview.enabled = false;
    sample.eye.z += 1.;
    let mode = motion.preview(sample, options, start + Duration::from_secs(6));
    assert!(!mode);
    assert!(options.work(mode, 9).extent(full) == full);
}

#[test]
fn static_non_accumulating_snapshot_finishes_and_pause_is_resumable() {
    let full = vk::Extent2D {
        width: 1200,
        height: 540,
    };
    let now = Instant::now();
    let mut h = History::default();
    let mut options = Options::default();
    let a = h.plan(1, options, full, false, now);
    assert!(a.trace.is_some() && a.resolve.is_some());
    assert_eq!(h.progress(), 100);
    assert!(!h.busy());
    assert!(h.plan(1, options, full, false, now).trace.is_none());
    options.paused = true;
    assert!(h.plan(2, options, full, false, now).trace.is_none());
    options.paused = false;
    assert!(h.plan(2, options, full, false, now).trace.is_some());
}

#[test]
fn plans_cover_every_group_once_and_switch_filter_without_tracing() {
    let full = vk::Extent2D {
        width: 421,
        height: 203,
    };
    let mut h = History::default();
    let now = Instant::now();
    let mut options = Options {
        resolution: 9,
        accumulate: true,
        ..Default::default()
    };
    let total = groups(full);
    let mut traced = 0;
    let mut resolved = 0;
    while h.published.is_none() {
        let plan = h.plan(1, options, full, false, now);
        if let Some((batch, prior, count)) = plan.trace {
            assert_eq!((batch.first, prior, count), (traced, 0, 1));
            traced += batch.groups;
        }
        if let Some((batch, denoise, _)) = plan.resolve {
            assert_eq!(batch.first, resolved);
            assert!(!denoise);
            assert_eq!(traced, total);
            resolved += batch.groups;
        }
    }
    assert_eq!((traced, resolved), (total, total));
    while h.published.unwrap().spp < options.cap() {
        h.plan(1, options, full, false, now);
    }
    options.denoise = true;
    let plan = h.plan(1, options, full, false, now);
    assert!(plan.trace.is_none());
    assert!(plan.resolve.unwrap().1);
    options.denoise = false;
    let plan = h.plan(1, options, full, false, now);
    assert!(plan.trace.is_none());
    assert_eq!(plan.resolve.unwrap().0.first, 0);
}
