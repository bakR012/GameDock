//! Aggregate system readings. This module receives no window handles or application names.
use super::*;
use std::sync::{Arc, Mutex};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

pub const FPS: u32 = 1;
pub const CPU: u32 = 2;
pub const GPU: u32 = 4;
pub const TEMP: u32 = 8;
pub const VRAM: u32 = 16;
pub const RAM: u32 = 32;
pub const ALL: u32 = 63;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Values {
    pub cpu: Option<u32>,
    pub gpu: Option<u32>,
    pub temp: Option<u32>,
    pub vram: Option<u32>,
    pub ram: Option<u32>,
}
fn percent(used: u64, total: u64) -> Option<u32> {
    (total > 0 && used <= total).then(|| ((used as f64 / total as f64) * 100.).round() as u32)
}
fn times() -> Option<(u64, u64)> {
    let mut a = FILETIME::default();
    let mut b = a;
    let mut c = a;
    if unsafe { GetSystemTimes(&mut a, &mut b, &mut c) } == 0 {
        return None;
    }
    let ticks = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    Some((ticks(a), ticks(b) + ticks(c)))
}
fn load(before: (u64, u64), after: (u64, u64)) -> Option<u32> {
    // Kernel time includes idle time.
    let total = after.1.checked_sub(before.1)?;
    percent(total.checked_sub(after.0.checked_sub(before.0)?)?, total)
}
// WDDM system counters for the primary display adapter. Keep the vendor runtime
// out of the dock. Query only fields selected in General > Performance.
#[repr(C)]
struct AdapterInfo {
    handle: u32,
    kind: u32,
    data: *mut std::ffi::c_void,
    size: u32,
}
#[repr(C)]
#[derive(Default)]
struct Performance {
    index: u32,
    pad: u32,
    memory_clock: u64,
    memory_max: u64,
    memory_oc: u64,
    bandwidth: u64,
    pcie: u64,
    fan: u32,
    power: u32,
    tenths_c: u32,
    override_state: u32,
}
const _: () = {
    assert!(size_of::<Performance>() == 64);
    assert!(std::mem::offset_of!(Performance, tenths_c) == 56);
    assert!(size_of::<AdapterInfo>() == 24);
};
#[link(name = "gdi32")]
unsafe extern "system" {
    fn D3DKMTQueryAdapterInfo(info: *mut AdapterInfo) -> i32;
}
struct Graphics {
    handle: u32,
    luid: LUID,
    engines: Vec<Option<u64>>,
    segments: u32,
    stamp: Option<Instant>,
}
impl Drop for Graphics {
    fn drop(&mut self) {
        counter::close(self.handle)
    }
}
fn usage(
    previous: &mut [Option<u64>],
    current: impl Iterator<Item = Option<u64>>,
    elapsed: u64,
) -> Option<u32> {
    // Windows reports engine run time in 100 ns ticks. Engines can operate
    // simultaneously, so use the busiest engine rather than adding percentages.
    let mut peak = None;
    for (last, next) in previous.iter_mut().zip(current) {
        if let (Some(a), Some(b)) = (*last, next)
            && let Some(diff) = b.checked_sub(a)
            && elapsed > 0
        {
            peak = peak.max(percent(diff.min(elapsed), elapsed));
        }
        *last = next;
    }
    peak
}
impl Graphics {
    fn open() -> Option<Self> {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe {
            GetMonitorInfoW(
                MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY),
                &mut info.monitorInfo,
            )
        } == 0
        {
            return None;
        }
        let (luid, _, handle) = counter::open(&info.szDevice)?;
        let mut card = Self {
            handle,
            luid,
            engines: Vec::new(),
            segments: 0,
            stamp: None,
        };
        let sizes = counter::query(luid, 0, 0)?;
        card.segments = (sizes[0] as u32).min(64);
        card.engines
            .resize(((sizes[0] >> 32) as usize).min(128), None);
        Some(card)
    }
    fn read(&mut self, mask: u32, v: &mut Values) {
        if mask & GPU != 0 {
            let now = Instant::now();
            let ticks = self
                .stamp
                .replace(now)
                .map_or(0, |last| (now.duration_since(last).as_nanos() / 100) as u64);
            let current = (0..self.engines.len())
                .map(|i| counter::query(self.luid, 5, i as u32).map(|node| node[0]));
            v.gpu = usage(&mut self.engines, current, ticks);
        }
        if mask & TEMP != 0 {
            let mut data = Performance::default();
            // KMTQAITYPE_ADAPTERPERFDATA, temperature expressed in deci-Celsius.
            let mut info = AdapterInfo {
                handle: self.handle,
                kind: 62,
                data: (&mut data as *mut Performance).cast(),
                size: size_of::<Performance>() as u32,
            };
            if unsafe { D3DKMTQueryAdapterInfo(&mut info) } >= 0
                && (1..=1800).contains(&data.tenths_c)
            {
                v.temp = Some((data.tenths_c + 5) / 10)
            }
        }
        if mask & VRAM != 0 {
            let mut limit = 0u64;
            let mut used = 0u64;
            for i in 0..self.segments {
                let Some(s) = counter::query(self.luid, 3, i) else {
                    return;
                };
                // SegmentInformation.Aperture at byte 40 identifies shared RAM.
                if s[5] as u32 != 0 || s[0] == 0 || s[0] == u64::MAX {
                    continue;
                }
                limit = limit.saturating_add(s[0]);
                used = used.saturating_add(s[2]);
            }
            v.vram = percent(used, limit);
        }
    }
}
pub struct Reader {
    commands: mpsc::Sender<u32>,
    slot: Arc<Mutex<Option<(Instant, Values)>>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Reader {
    pub fn start(mask: u32) -> Option<Self> {
        if mask & !FPS == 0 {
            return None;
        }
        let (tx, rx) = mpsc::channel();
        let slot = Arc::new(Mutex::new(None));
        let output = slot.clone();
        let worker = thread::Builder::new()
            .name("GameDock metrics".into())
            .spawn(move || {
                let mut before = None;
                let mut mask = mask;
                let mut prime = true;
                let mut card = None;
                let mut last_attempt = None::<Instant>;
                loop {
                    let mut next = Values::default();
                    if mask & CPU != 0 {
                        let after = times();
                        next.cpu = before.zip(after).and_then(|(a, b)| load(a, b));
                        before = after;
                    }
                    if mask & RAM != 0 {
                        let mut mem = MEMORYSTATUSEX {
                            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
                            ..Default::default()
                        };
                        if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
                            next.ram = Some(mem.dwMemoryLoad.min(100))
                        }
                    }
                    let wants_gpu = mask & (GPU | TEMP | VRAM) != 0;
                    if wants_gpu
                        && card.is_none()
                        && last_attempt.is_none_or(|t| t.elapsed().as_secs() >= 60)
                    {
                        last_attempt = Some(Instant::now());
                        card = Graphics::open();
                    }
                    if let Some(g) = &mut card {
                        g.read(mask, &mut next);
                        if next.gpu.is_none()
                            && next.temp.is_none()
                            && next.vram.is_none()
                            && last_attempt.is_some_and(|t| t.elapsed().as_secs() > 5)
                        {
                            card = None
                        }
                    }
                    *output.lock().unwrap() = Some((Instant::now(), next));
                    // Notify the dock as soon as a sample is ready instead of
                    // making the settings UI wait for a second timer tick.
                    if !dock().is_null() {
                        post(HUD_READING);
                    }
                    let delay = if prime && mask & (CPU | GPU) != 0 {
                        Duration::from_millis(100)
                    } else {
                        Duration::from_secs(1)
                    };
                    prime = false;
                    match rx.recv_timeout(delay) {
                        Ok(new_mask) => {
                            let last = rx.try_iter().last().unwrap_or(new_mask);
                            if last == 0 {
                                break;
                            }
                            prime = last & !mask & (CPU | GPU) != 0;
                            if last & CPU == 0 {
                                before = None;
                            }
                            if last & (GPU | TEMP | VRAM) == 0 {
                                card = None;
                                last_attempt = None;
                            }
                            if mask & GPU != 0
                                && last & GPU == 0
                                && let Some(g) = &mut card
                            {
                                g.stamp = None;
                                g.engines.fill(None);
                            }
                            mask = last;
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .ok()?;
        Some(Self {
            commands: tx,
            slot,
            worker: Some(worker),
        })
    }
    pub fn configure(slot: &mut Option<Self>, mask: u32) {
        if mask & !FPS == 0 {
            *slot = None
        } else if !slot.as_ref().is_some_and(|r| r.commands.send(mask).is_ok()) {
            *slot = Self::start(mask);
        }
    }
    pub fn latest(&self) -> Values {
        self.slot
            .lock()
            .unwrap()
            .filter(|(t, _)| t.elapsed() < Duration::from_secs(3))
            .map(|(_, v)| v)
            .unwrap_or_default()
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.commands.send(0);
        if let Some(handle) = self.worker.take()
            && handle.is_finished()
        {
            let _ = handle.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changing_fields_reuses_one_reader_and_fps_only_stops_it() {
        let mut r = Reader::start(RAM);
        let slot = r.as_ref().unwrap().slot.clone();
        Reader::configure(&mut r, CPU | RAM);
        assert!(Arc::ptr_eq(&slot, &r.as_ref().unwrap().slot));
        Reader::configure(&mut r, FPS);
        assert!(r.is_none());
    }
    #[test]
    fn engines_are_parallel_and_resets_are_rejected() {
        let mut previous = [Some(100), Some(200)];
        assert_eq!(
            usage(&mut previous, [Some(140), Some(275)].into_iter(), 100),
            Some(75)
        );
        assert_eq!(usage(&mut previous, [None, Some(1)].into_iter(), 100), None);
        assert_eq!(
            usage(&mut previous, [Some(15), Some(2)].into_iter(), 0),
            None
        );
    }
    #[test]
    fn cpu_excludes_idle_and_rejects_resets() {
        assert_eq!(load((50, 100), (70, 200)), Some(80));
        assert_eq!(load((50, 100), (50, 100)), None);
        assert_eq!(load((60, 300), (50, 100)), None);
        assert_eq!(percent(15, 10), None);
        assert_eq!(percent(1, 0), None);
        assert!(Reader::start(FPS).is_none());
    }
}
