use super::{GROUP, Options, vk};
use std::time::{Duration, Instant};

const TRACE_GROUPS: u32 = 192;
const RESOLVE_GROUPS: u32 = 256;
const MOTION_PREVIEW: Duration = Duration::from_millis(250);

pub(super) fn groups(extent: vk::Extent2D) -> u32 {
    extent.width.div_ceil(GROUP) * extent.height.div_ceil(GROUP)
}

fn preview_extent(full: vk::Extent2D, budget: u32) -> vk::Extent2D {
    for div in 16..=full.width.max(full.height).max(16) {
        let size = vk::Extent2D {
            width: full.width.div_ceil(div),
            height: full.height.div_ceil(div),
        };
        if groups(size) <= budget {
            return size;
        }
    }
    unreachable!("одна рабочая группа помещается в бюджет")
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
    scene: Option<u64>,
    signature: u64,
    changed: Option<Instant>,
    reset: u32,
    job: Option<Job>,
    resolved: Option<bool>,
}

#[derive(Clone, Copy)]
pub(super) struct Published {
    pub extent: vk::Extent2D,
    pub slot: u32,
    pub spp: u32,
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
        }
    }

    pub fn progress(self) -> (&'static str, u32) {
        let total = groups(self.extent);
        match self.job {
            Some(Job::Trace { next, .. }) => ("Трассировка", next * 100 / total),
            Some(Job::Resolve { next, .. }) => ("Вывод", next * 100 / total),
            None if self.published.is_some() => ("Готово", 100),
            None => ("Ожидание", 0),
        }
    }

    pub fn plan(
        &mut self,
        scene: u64,
        signature: u64,
        options: Options,
        full: vk::Extent2D,
        now: Instant,
    ) -> Plan {
        if self.scene != Some(scene) {
            self.changed = self.scene.map(|_| now);
            self.scene = Some(scene);
            self.published = None;
        }
        let requested = options.extent(full);
        let budget = TRACE_GROUPS / options.spp();
        let moving = !options.frozen
            && self
                .changed
                .is_some_and(|t| now.saturating_duration_since(t) < MOTION_PREVIEW);
        let extent = if moving && groups(requested) > budget {
            preview_extent(full, budget)
        } else {
            requested
        };
        if self.signature != signature || self.extent != extent {
            if self.reset != options.reset {
                self.published = None;
            }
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
        if self.job.is_none() {
            if self.spp > 0 && self.resolved != Some(options.denoise) {
                self.job = Some(Job::Resolve {
                    next: 0,
                    denoise: options.denoise,
                });
                self.started = Some(now);
            } else if !options.accumulate || self.spp < options.cap() {
                if !options.accumulate {
                    self.spp = 0;
                }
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
    let mut h = History::default();
    let a = h.plan(1, 1, options, full, start);
    assert_eq!(a.trace.unwrap().0.first, 0);
    assert!(a.resolve.is_none() && h.published.is_none());
    let b = h.plan(2, 2, options, full, start + Duration::from_millis(5));
    assert_eq!(b.trace.unwrap().0.first, 0);
    let preview = h.published.unwrap();
    assert_eq!(
        (preview.extent.width, preview.extent.height, preview.spp),
        (150, 68, 1)
    );
    let c = h.plan(2, 2, options, full, start + Duration::from_millis(260));
    assert_eq!(c.trace.unwrap().0.first, 0);
    assert!(h.extent == full);
    assert_eq!(h.spp, 0);
    assert!(h.published.unwrap().extent == preview.extent);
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
        let plan = h.plan(1, 1, options, full, now);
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
        h.plan(1, 1, options, full, now);
    }
    options.denoise = true;
    let plan = h.plan(1, 1, options, full, now);
    assert!(plan.trace.is_none());
    assert!(plan.resolve.unwrap().1);
    options.denoise = false;
    let plan = h.plan(1, 1, options, full, now);
    assert!(plan.trace.is_none());
    assert_eq!(plan.resolve.unwrap().0.first, 0);
}
