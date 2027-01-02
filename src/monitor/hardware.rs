use android_activity::ndk_sys as ndk;
use std::{
    ffi::c_void,
    fs,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

pub const CPU: u16 = 1 << 3;
pub const CPU_TEMP: u16 = 1 << 4;
pub const GPU: u16 = 1 << 5;
pub const GPU_TEMP: u16 = 1 << 6;
pub const RAM: u16 = 1 << 7;
pub const THERMAL: u16 = 1 << 8;
pub const HARDWARE: u16 = CPU | CPU_TEMP | GPU | GPU_TEMP | RAM | THERMAL;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Reading {
    pub cpu: Option<f64>,
    pub cpu_temp: Option<f64>,
    pub gpu: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub ram: Option<f64>,
    pub thermal: Option<&'static str>,
}

unsafe extern "C" {
    fn AThermal_acquireManager() -> *mut c_void;
    fn AThermal_getCurrentThermalStatus(manager: *mut c_void) -> i32;
    fn AThermal_releaseManager(manager: *mut c_void);
}

struct Thermal(*mut c_void);

impl Thermal {
    fn new() -> Option<Self> {
        // NDK API 30. Менеджер остаётся на потоке сбора до завершения работы.
        let manager = unsafe { AThermal_acquireManager() };
        (!manager.is_null()).then(|| Self(manager))
    }

    fn status(&self) -> Option<&'static str> {
        let code = unsafe { AThermal_getCurrentThermalStatus(self.0) };
        thermal_label(code)
    }
}

impl Drop for Thermal {
    fn drop(&mut self) {
        unsafe { AThermal_releaseManager(self.0) };
    }
}

fn thermal_label(code: i32) -> Option<&'static str> {
    [
        "NONE",
        "LIGHT",
        "MODERATE",
        "SEVERE",
        "CRITICAL",
        "EMERGENCY",
        "SHUTDOWN",
    ]
    .get(code as usize)
    .copied()
}

pub(crate) fn cpu_clock() -> Option<(Instant, Duration, u32)> {
    let mut time = ndk::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // CLOCK_PROCESS_CPUTIME_ID суммирует время всех потоков процесса.
    let result = unsafe { ndk::clock_gettime(ndk::CLOCK_PROCESS_CPUTIME_ID as i32, &mut time) };
    let cores = unsafe { ndk::sysconf(ndk::_SC_NPROCESSORS_ONLN as i32) };
    if result != 0 || cores <= 0 || time.tv_sec < 0 || !(0..1_000_000_000).contains(&time.tv_nsec) {
        return None;
    }
    Some((
        Instant::now(),
        Duration::new(time.tv_sec as u64, time.tv_nsec as u32),
        cores as u32,
    ))
}

pub(crate) fn cpu_share(
    old: (Instant, Duration, u32),
    new: (Instant, Duration, u32),
) -> Option<f64> {
    if old.2 != new.2 || new.2 == 0 {
        return None;
    }
    let wall = new.0.checked_duration_since(old.0)?.as_secs_f64();
    let used = new.1.checked_sub(old.1)?.as_secs_f64();
    let value = 100. * used / (wall * new.2 as f64);
    (0.0..=100.0).contains(&value).then_some(value)
}

fn gpu_share(raw: &str) -> Option<f64> {
    let mut fields = raw.split_whitespace();
    let busy = fields.next()?.parse::<u64>().ok()?;
    let total = fields.next()?.parse::<u64>().ok()?;
    if fields.next().is_some() || total == 0 || busy > total {
        return None;
    }
    Some(100. * busy as f64 / total as f64)
}

pub(crate) fn rss(raw: &str) -> Option<f64> {
    let mut tokens = raw
        .lines()
        .find_map(|s| s.strip_prefix("VmRSS:"))?
        .split_whitespace();
    let kib = tokens.next()?.parse::<u64>().ok()?;
    if tokens.next()? != "kB" || kib == 0 || tokens.next().is_some() {
        return None;
    }
    Some(kib as f64 * 1024. / 1_000_000.)
}

fn temperature(raw: &str) -> Option<f64> {
    let mc = raw.trim().parse::<i32>().ok()?;
    (-40000..=150000).contains(&mc).then_some(mc as f64 / 1000.)
}

fn sensor_kind(name: &str) -> Option<u16> {
    let name = name.trim();
    if !name.ends_with("-usr") {
        return None;
    }
    if name.starts_with("cpu-") {
        Some(CPU_TEMP)
    } else if name.starts_with("gpuss-") {
        Some(GPU_TEMP)
    } else {
        None
    }
}

fn sensors(mask: u16) -> Vec<(u16, std::path::PathBuf)> {
    let mut result = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
        for entry in entries.flatten() {
            if !entry
                .file_name()
                .to_string_lossy()
                .starts_with("thermal_zone")
            {
                continue;
            }
            if let Ok(name) = fs::read_to_string(entry.path().join("type")) {
                if let Some(kind) = sensor_kind(&name).filter(|kind| mask & kind != 0) {
                    result.push((kind, entry.path().join("temp")));
                }
            }
        }
    }
    result
}

struct Sources {
    mask: u16,
    sensors: Vec<(u16, std::path::PathBuf)>,
    previous: Option<(Instant, Duration, u32)>,
    thermal: Option<Thermal>,
}

impl Sources {
    fn new(mask: u16) -> Self {
        Self {
            mask,
            sensors: if mask & (CPU_TEMP | GPU_TEMP) != 0 {
                sensors(mask)
            } else {
                Vec::new()
            },
            previous: None,
            thermal: if mask & THERMAL != 0 {
                Thermal::new()
            } else {
                None
            },
        }
    }

    fn read(&mut self) -> Reading {
        let mut result = Reading::default();
        if self.mask & CPU != 0 {
            let time = cpu_clock();
            result.cpu = self
                .previous
                .zip(time)
                .and_then(|(old, new)| cpu_share(old, new));
            self.previous = time;
        }
        if self.mask & GPU != 0 {
            result.gpu = fs::read_to_string("/sys/class/kgsl/kgsl-3d0/gpubusy")
                .ok()
                .and_then(|s| gpu_share(&s));
        }
        if self.mask & RAM != 0 {
            result.ram = fs::read_to_string("/proc/self/status")
                .ok()
                .and_then(|s| rss(&s));
        }
        for (kind, path) in &self.sensors {
            if let Some(value) = fs::read_to_string(path).ok().and_then(|s| temperature(&s)) {
                let slot = if *kind == CPU_TEMP {
                    &mut result.cpu_temp
                } else {
                    &mut result.gpu_temp
                };
                *slot = Some(slot.map_or(value, |previous| previous.max(value)));
            }
        }
        result.thermal = self.thermal.as_ref().and_then(Thermal::status);
        result
    }
}

pub struct Worker {
    // При закрытии отправителя recv_timeout просыпается. Никакого join в игровом потоке.
    _stop: mpsc::Sender<()>,
    latest: Arc<Mutex<Reading>>,
}

impl Worker {
    pub fn start(mask: u16) -> Option<Self> {
        if mask & HARDWARE == 0 {
            return None;
        }
        let (stop, rx) = mpsc::channel();
        let latest = Arc::new(Mutex::new(Reading::default()));
        let output = latest.clone();
        std::thread::Builder::new()
            .name("zr-sensors".into())
            .spawn(move || {
                let mut sources = Sources::new(mask);
                loop {
                    let data = sources.read();
                    if let Ok(mut slot) = output.lock() {
                        *slot = data;
                    }
                    if !matches!(
                        rx.recv_timeout(Duration::from_secs(1)),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            _stop: stop,
            latest,
        })
    }

    pub fn read(&self) -> Option<Reading> {
        self.latest.try_lock().ok().map(|r| *r)
    }
}

#[test]
fn unavailable_or_invalid_sources() {
    assert_eq!(Reading::default(), Sources::new(0).read());
    assert_eq!(sensor_kind("battery"), None);
    assert_eq!(sensor_kind("cpu-1-3-usr"), Some(CPU_TEMP));
    assert_eq!(sensor_kind("gpuss-0-usr"), Some(GPU_TEMP));
    assert_eq!(sensor_kind("gpuss-0-step"), None);
    for value in ["", "NaN", "-999999", "999999", "invalid"] {
        assert_eq!(temperature(value), None);
    }
    assert_eq!(temperature("51200\n"), Some(51.2));
    assert_eq!(thermal_label(-1), None);
    assert_eq!(thermal_label(7), None);
    assert_eq!(thermal_label(3), Some("SEVERE"));
    assert_eq!(rss("VmRSS: 1000 kB\n"), Some(1.024));
    assert_eq!(rss("VmRSS: 999 MB"), None);
    assert_eq!(rss("VmHWM: 999 kB"), None);
    for value in ["", "1 0", "3 2", "7", "NaN 20", "1 2 3", "-1 5"] {
        assert_eq!(gpu_share(value), None);
    }
    assert_eq!(gpu_share("12 48"), Some(25.));
}

#[test]
fn normalized_process_cpu() {
    let now = Instant::now();
    let first = (now, Duration::ZERO, 8);
    let next = (now + Duration::from_secs(1), Duration::from_secs(2), 8);
    assert_eq!(cpu_share(first, next), Some(25.));
    assert_eq!(cpu_share(first, first), None);
    assert_eq!(cpu_share(first, (next.0, next.1, 4)), None);
    assert_eq!(cpu_share(first, (next.0, Duration::from_secs(9), 8)), None);
}

#[test]
fn local_access_probe() {
    let mut sources = Sources::new(CPU | RAM | CPU_TEMP | GPU_TEMP | GPU);
    let first = sources.read();
    std::thread::sleep(Duration::from_millis(100));
    let second = sources.read();
    let thermal = Thermal::new().and_then(|manager| manager.status());
    println!(
        "Termux thermal {thermal:?} cores {:?}",
        cpu_clock().map(|sample| sample.2)
    );
    println!(
        "Termux CPU {:?} RSS {:?} CPU temp {:?} GPU temp {:?} GPU {:?}",
        second.cpu, first.ram, second.cpu_temp, second.gpu_temp, second.gpu
    );
    assert!(second.cpu.is_some() && first.ram.is_some());
}
