//! Optional local NVIDIA fallback. Only one session may own the vendor SDK.
//! The UI never waits for the service. Do not persist other processes' samples.
use super::*;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
unsafe extern "C" {
    fn gd_frames_open() -> bool;
    fn gd_frames_read(pid: u32) -> f64;
    fn gd_frames_close();
}
static SDK: Mutex<()> = Mutex::new(());
pub static AVAILABLE: AtomicBool = AtomicBool::new(false);
pub struct Reader {
    tx: mpsc::Sender<u32>,
    value: Arc<Mutex<Option<(u32, Instant, u32)>>>,
    pid: u32,
}
impl Reader {
    pub fn start(pid: u32) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        let value = Arc::new(Mutex::new(None));
        let out = value.clone();
        thread::Builder::new()
            .name("GameDock frames".into())
            .spawn(move || {
                let mut current = pid;
                loop {
                    let guard = loop {
                        match SDK.try_lock() {
                            Ok(g) => break g,
                            Err(std::sync::TryLockError::Poisoned(_)) => return,
                            Err(std::sync::TryLockError::WouldBlock) => {
                                match rx.recv_timeout(Duration::from_millis(100)) {
                                    Ok(0) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                                    Ok(id) => current = id,
                                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                                }
                            }
                        }
                    };
                    if let Ok(last) = rx.try_recv() {
                        current = last;
                    }
                    if current == 0 {
                        return;
                    }
                    // SAFETY: the SDK handle is owned exclusively by this thread under SDK.
                    let open = unsafe { gd_frames_open() };
                    if open {
                        loop {
                            let rate = unsafe { gd_frames_read(current) };
                            if rate.is_finite() && (1.0..100000.0).contains(&rate) {
                                *out.lock().unwrap() =
                                    Some((current, Instant::now(), rate.round() as u32));
                                AVAILABLE.store(true, Ordering::Release);
                            }
                            match rx.recv_timeout(Duration::from_millis(250)) {
                                Ok(0) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                                Ok(id) => {
                                    current = rx.try_iter().last().unwrap_or(id);
                                    if current == 0 {
                                        break;
                                    }
                                }
                                Err(mpsc::RecvTimeoutError::Timeout) => {}
                            }
                        }
                    }
                    AVAILABLE.store(false, Ordering::Release);
                    unsafe { gd_frames_close() };
                    drop(guard);
                    if open {
                        return;
                    }
                    let until = Instant::now() + Duration::from_secs(20);
                    while Instant::now() < until {
                        match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                            Ok(0) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                            Ok(id) => current = id,
                            Err(mpsc::RecvTimeoutError::Timeout) => break,
                        }
                    }
                }
            })
            .ok()?;
        Some(Self { tx, value, pid })
    }
    pub fn read(&mut self, pid: u32) -> Option<u32> {
        if pid != self.pid {
            *self.value.lock().unwrap() = None;
            self.tx.send(pid).ok()?;
            self.pid = pid;
        }
        self.value
            .lock()
            .unwrap()
            .filter(|(id, at, _)| *id == pid && at.elapsed() < Duration::from_millis(1250))
            .map(|(_, _, rate)| rate)
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.tx.send(0);
    }
}
