use std::collections::VecDeque;
use std::fmt::Write;

// CLOCK_MONOTONIC соответствует домену actualPresentTime на Android.
// Instant используется только для локальных интервалов и ожидания.
pub fn clock() -> u64 {
    #[repr(C)]
    struct Timespec {
        seconds: i64,
        nanos: i64,
    }
    unsafe extern "C" {
        fn clock_gettime(clock: i32, ts: *mut Timespec) -> i32;
    }
    let mut ts = Timespec {
        seconds: 0,
        nanos: 0,
    };
    if unsafe { clock_gettime(1, &mut ts) } != 0 {
        return 0;
    }
    ts.seconds as u64 * 1_000_000_000 + ts.nanos as u64
}

#[derive(Default, Clone, Copy)]
pub struct Trace {
    pub id: u32,
    pub deadline: u64,
    pub poll: u64,
    pub wake: u64,
    pub why: &'static str,
    pub begin: u64,
    pub acquire: u64,
    pub submit: u64,
    pub present: u64,
    pub desired: u64,
    pub actual: u64,
    pub interval: u64,
    pub period: u64,
}

#[derive(Default)]
pub struct Ring {
    frames: VecDeque<Trace>,
    pub delayed: u32,
}

impl Ring {
    pub fn push(&mut self, frame: Trace) {
        if self.frames.len() == 96 {
            self.frames.pop_front();
        }
        self.frames.push_back(frame);
    }

    pub fn stamp(&mut self, id: u32, time: u64) {
        if let Some(index) = self.frames.iter().rposition(|f| f.id == id) {
            self.frames[index].actual = time;
            for j in index..=(index + 1).min(self.frames.len() - 1) {
                if j > 0
                    && self.frames[j - 1].id + 1 == self.frames[j].id
                    && self.frames[j - 1].actual != 0
                {
                    self.frames[j].interval = self.frames[j]
                        .actual
                        .saturating_sub(self.frames[j - 1].actual);
                }
            }
        } else {
            self.delayed += 1;
        }
    }

    pub fn write(&self, report: &mut String) {
        let _ = writeln!(
            report,
            "Trace CLOCK_MONOTONIC ns, last {} frames / late outside ring {}\nid due poll wake why begin acquire submit present desired actual interval T",
            self.frames.len(),
            self.delayed
        );
        for f in &self.frames {
            let _ = writeln!(
                report,
                "{} {} {} {} {} {} {} {} {} {} {} {} {}",
                f.id,
                f.deadline,
                f.poll,
                f.wake,
                f.why,
                f.begin,
                f.acquire,
                f.submit,
                f.present,
                f.desired,
                f.actual,
                f.interval,
                f.period
            );
        }
    }
}

#[test]
fn ring_late_and_reordered() {
    let mut ring = Ring::default();
    for id in 1..=120 {
        ring.push(Trace {
            id,
            ..Default::default()
        });
    }
    assert_eq!(ring.frames.len(), 96);
    ring.stamp(119, 300);
    ring.stamp(118, 200);
    ring.stamp(120, 400);
    assert_eq!(ring.frames[94].interval, 100);
    assert_eq!(ring.frames[95].interval, 100);
    assert_eq!(ring.frames[93].interval, 0);
    assert!(clock() > 0);
}
