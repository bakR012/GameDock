//! Prepare one optional monitor while FPS is enabled.
//! No metrics are collected until the usual providers lack a reading.
use super::*;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
#[cfg(feature = "frameview")]
unsafe extern "C" {
    fn gd_frames_open() -> bool;
    fn gd_frames_resume() -> bool;
    fn gd_frames_pause();
    fn gd_frames_read(pid: u32, age_ms: *mut u64) -> f64;
    fn gd_frames_close();
}
static SDK: Mutex<()> = Mutex::new(());
pub static AVAILABLE: AtomicBool = AtomicBool::new(false);
const FRESH: Duration = Duration::from_secs(1);
type Reading = (u32, Instant, u32);
type Target = (u32, Instant);

#[cfg(not(feature = "frameview"))]
#[path = "frame_monitor.rs"]
mod monitor;
#[cfg(not(feature = "frameview"))]
use monitor::Session;
pub fn finish() {
    for _ in 0..35 {
        if SDK.try_lock().is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(feature = "frameview")]
struct Session;
#[cfg(feature = "frameview")]
impl Session {
    fn open() -> Option<Self> {
        let session = Self;
        unsafe { gd_frames_open() }.then_some(session)
    }
    fn poll(&mut self, pid: u32, _cancelled: &AtomicBool) -> Option<(f64, u64)> {
        if pid == 0 {
            unsafe { gd_frames_pause() };
            return Some((0., 0));
        }
        if !unsafe { gd_frames_resume() } {
            return None;
        }
        let mut age = u64::MAX;
        let fps = unsafe { gd_frames_read(pid, &mut age) };
        Some((fps, age))
    }
}
#[cfg(feature = "frameview")]
impl Drop for Session {
    fn drop(&mut self) {
        AVAILABLE.store(false, Ordering::Release);
        unsafe { gd_frames_close() };
    }
}

fn wait_for_target(rx: &mpsc::Receiver<Target>, target: &mut Target, delay: Duration) -> bool {
    match rx.recv_timeout(delay) {
        Ok(v) => *target = rx.try_iter().last().unwrap_or(v),
        Err(mpsc::RecvTimeoutError::Disconnected) => return false,
        Err(mpsc::RecvTimeoutError::Timeout) => {}
    }
    true
}

// The worker alone owns the SDK and is never joined from a UI event.
fn worker(rx: mpsc::Receiver<Target>, out: Arc<Mutex<Option<Reading>>>, cancelled: &AtomicBool) {
    let mut target = (0, Instant::now());
    let mut failures = 0_u32;
    loop {
        let Ok(_guard) = SDK.lock() else { return };
        if cancelled.load(Ordering::Acquire) {
            return;
        }
        match rx.try_recv() {
            Ok(v) => target = rx.try_iter().last().unwrap_or(v),
            Err(mpsc::TryRecvError::Disconnected) => return,
            Err(mpsc::TryRecvError::Empty) => {}
        }
        if let Some(mut session) = Session::open() {
            loop {
                if target.0 == 0 {
                    if session.poll(0, cancelled).is_none() {
                        break;
                    }
                    failures = 0;
                    AVAILABLE.store(false, Ordering::Release);
                    let Ok(v) = rx.recv() else { return };
                    target = rx.try_iter().last().unwrap_or(v);
                    continue;
                }
                let Some((rate, age)) = session.poll(target.0, cancelled) else {
                    break;
                };
                {
                    failures = 0;
                    let mut last = out.lock().unwrap();
                    let age = Duration::from_millis(age);
                    if rate.is_finite()
                        && (1.0..100000.0).contains(&rate)
                        && age < FRESH
                        && let Some(at) = Instant::now().checked_sub(age)
                        && at >= target.1
                    {
                        *last = Some((target.0, at, rate.round() as u32));
                    }
                    AVAILABLE.store(current(*last, target).is_some(), Ordering::Release);
                }
                if !wait_for_target(&rx, &mut target, Duration::from_millis(250)) {
                    return;
                }
            }
        }
        AVAILABLE.store(false, Ordering::Release);
        drop(_guard);
        if cancelled.load(Ordering::Acquire) {
            return;
        }
        // A cold service can miss its first connection. Retry promptly once,
        // then stop launching idle clients and back off during active games.
        failures = failures.saturating_add(1);
        // Time spent idle counts toward the retry delay.
        let until = Instant::now() + Duration::from_secs(if failures == 1 { 1 } else { 30 });
        if failures > 1 && target.0 == 0 {
            let Ok(v) = rx.recv() else { return };
            target = rx.try_iter().last().unwrap_or(v);
        }
        while Instant::now() < until {
            if !wait_for_target(
                &rx,
                &mut target,
                until.saturating_duration_since(Instant::now()),
            ) {
                return;
            }
        }
    }
}

fn current(last: Option<Reading>, (pid, since): Target) -> Option<u32> {
    last.filter(|&(id, at, _)| pid != 0 && id == pid && at >= since && at.elapsed() < FRESH)
        .map(|(_, _, rate)| rate)
}
pub struct Reader {
    tx: mpsc::Sender<Target>,
    cancelled: Arc<AtomicBool>,
    value: Arc<Mutex<Option<Reading>>>,
    target: Target,
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}
impl Reader {
    pub fn start() -> Option<Self> {
        #[cfg(not(feature = "frameview"))]
        {
            option_env!("GAMEDOCK_FRAMES_HASH")?;
            let runtime = Path::new(
                r"C:\Program Files\NVIDIA Corporation\FrameViewSDK\SDK\Public_Release\FvSDK_x64.dll",
            );
            if !runtime.is_file() {
                return None;
            }
        }
        let (tx, rx) = mpsc::channel();
        let value = Arc::new(Mutex::new(None));
        let out = value.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        thread::Builder::new()
            .name("GameDock frames".into())
            .spawn(move || {
                worker(rx, out, &stop);
                AVAILABLE.store(false, Ordering::Release);
            })
            .ok()?;
        Some(Self {
            tx,
            cancelled,
            value,
            target: (0, Instant::now()),
        })
    }
    pub fn read(&mut self, pid: u32) -> Option<u32> {
        if pid != self.target.0 {
            self.target = (pid, Instant::now());
            *self.value.lock().unwrap() = None;
            AVAILABLE.store(false, Ordering::Release);
            self.tx.send(self.target).ok()?;
        }
        current(*self.value.lock().unwrap(), self.target)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_prior_windows_even_when_same_pid_returns() {
        let now = Instant::now();
        let old = now - Duration::from_millis(50);
        assert_eq!(current(Some((7, old, 90)), (7, now)), None);
        assert_eq!(current(Some((7, now, 90)), (8, old)), None);
        assert_eq!(current(Some((7, now, 90)), (0, old)), None);
        assert_eq!(current(Some((7, now, 90)), (7, old)), Some(90));
        assert_eq!(current(Some((7, now - FRESH, 90)), (7, now - FRESH)), None);
    }
}
