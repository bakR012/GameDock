//! Per-process ETW capture. Rendering and collection have independent lifetimes.
use super::*;
use std::sync::{Arc, Mutex, atomic::AtomicBool};
use windows_sys::{
    Win32::System::{Diagnostics::Etw::*, Performance::*},
    core::GUID,
};
const DXGKRNL: GUID = GUID::from_u128(0x802ec45a_1e99_4b83_9920_87c98277ba9d);
const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
const D3D9: GUID = GUID::from_u128(0x783aca0a_790e_4d7f_8451_aa850511c6b9);
#[derive(Default)]
struct Samples {
    pending: Vec<(u64, u64)>,
    streams: Vec<(u64, std::collections::VecDeque<i64>)>,
    freq: i64,
}
impl Samples {
    fn add(&mut self, key: u64, t: i64) {
        let i = match self.streams.iter().position(|s| s.0 == key) {
            Some(i) => i,
            None => {
                if self.streams.len() == 8 {
                    let i = self
                        .streams
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, s)| s.1.back().copied())
                        .unwrap()
                        .0;
                    self.streams.swap_remove(i);
                }
                self.streams.push((key, Default::default()));
                self.streams.len() - 1
            }
        };
        let q = &mut self.streams[i].1;
        if let Some(&last) = q.back() {
            if t <= last {
                return;
            }
            if t - last > self.freq {
                q.clear()
            }
        }
        while q.len() >= 1024 || (q.len() > 1 && t - q[0] > self.freq * 3 / 4) {
            q.pop_front();
        }
        q.push_back(t);
    }
    fn rate(&self, now: i64) -> Option<f64> {
        let newest = self
            .streams
            .iter()
            .filter(|s| s.1.len() > 1)
            .filter_map(|s| s.1.back())
            .max()?;
        let s = &self
            .streams
            .iter()
            .filter(|s| {
                s.1.len() > 1
                    && s.1
                        .back()
                        .is_some_and(|t| now - t < self.freq * 3 / 4 && newest - t < self.freq / 5)
            })
            .max_by_key(|s| s.1.len())?
            .1;
        Some((s.len() - 1) as f64 * self.freq as f64 / (s.back()? - s[0]) as f64)
    }
    fn record(&mut self, id: u16, tid: u32, width: usize, data: &[u8], stamp: i64) {
        let thread = (tid as u64) * 2 + u64::from(id <= 2);
        let previous = self
            .pending
            .iter()
            .position(|p| p.0 == thread)
            .map(|i| self.pending.swap_remove(i).1);
        if matches!(id, 1 | 42 | 55) {
            if data.len() < width + 4
                || self.pending.len() >= 128
                || data[width] & if id == 1 { 4 } else { 1 } != 0
            {
                return;
            }
            let mut key = [0; 8];
            key[..width].copy_from_slice(&data[..width]);
            self.pending.push((thread, u64::from_le_bytes(key)));
        } else if matches!(id, 2 | 43 | 56)
            && data.starts_with(&[0; 4])
            && let Some(chain) = previous
        {
            self.add(chain, stamp)
        }
    }
}
struct Collector {
    pid: u32,
    api: Samples,
    kernel: Samples,
}
impl Collector {
    fn new(pid: u32, freq: i64) -> Self {
        let samples = || Samples {
            freq,
            ..Default::default()
        };
        Self {
            pid,
            api: samples(),
            kernel: samples(),
        }
    }
    fn rate(&self, now: i64) -> Option<f64> {
        self.api.rate(now).or_else(|| self.kernel.rate(now))
    }
    // Some drivers emit both Present and PresentHistory (or the detailed variant).
    // Partition by event ID so two descriptions of one present never add together.
    fn kernel_event(&mut self, pid: u32, id: u16, t: i64) {
        if self.pid == pid && matches!(id, 0xab | 0xb8 | 0xd7) {
            self.kernel.add(id as u64, t);
        }
    }
}
unsafe extern "system" fn capture(raw: *mut EVENT_RECORD) {
    unsafe {
        let rec = &*raw;
        let h = &rec.EventHeader;
        let id = h.EventDescriptor.Id;
        if rec.UserContext.is_null()
            || !matches!(id, 1 | 2 | 42 | 43 | 55 | 56 | 0xab | 0xb8 | 0xd7)
        {
            return;
        }
        let state = &*rec.UserContext.cast::<Mutex<Collector>>();
        if let Ok(mut s) = state.lock()
            && s.pid == h.ProcessId
        {
            if h.ProviderId.data1 == DXGKRNL.data1 {
                s.kernel_event(h.ProcessId, id, h.TimeStamp);
                return;
            }
            if rec.UserData.is_null()
                || !(h.ProviderId.data1 == DXGI.data1 && matches!(id, 42 | 43 | 55 | 56)
                    || h.ProviderId.data1 == D3D9.data1 && matches!(id, 1 | 2))
            {
                return;
            }
            let data =
                std::slice::from_raw_parts(rec.UserData as *const u8, rec.UserDataLength as usize);
            s.api.record(
                id,
                h.ThreadId,
                if h.Flags & 0x20 != 0 { 4 } else { 8 },
                data,
                h.TimeStamp,
            )
        }
    }
}
#[repr(C)]
struct Config {
    props: EVENT_TRACE_PROPERTIES,
    name: [u16; 128],
}
fn props() -> Config {
    let mut c: Config = unsafe { zeroed() };
    let p = &mut c.props;
    p.Wnode.BufferSize = size_of::<Config>() as u32;
    p.Wnode.ClientContext = 1;
    p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    p.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    p.BufferSize = 16;
    p.MinimumBuffers = 3;
    p.MaximumBuffers = 12;
    p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING;
    p.FlushTimer = 1;
    c
}
fn enable(session: CONTROLTRACE_HANDLE, provider: GUID, pid: u32, ids: &[u16]) -> u32 {
    let mut flags = [0u16; 6];
    flags[0] = 1;
    flags[1] = ids.len() as u16;
    flags[2..2 + ids.len()].copy_from_slice(ids);
    let mut f = [
        EVENT_FILTER_DESCRIPTOR {
            Ptr: (&pid as *const u32) as u64,
            Size: 4,
            Type: EVENT_FILTER_TYPE_PID,
        },
        EVENT_FILTER_DESCRIPTOR {
            Ptr: flags.as_ptr() as u64,
            Size: 4 + 2 * ids.len() as u32,
            Type: EVENT_FILTER_TYPE_EVENT_ID,
        },
    ];
    let mut opt = ENABLE_TRACE_PARAMETERS {
        Version: 2,
        EnableFilterDesc: f.as_mut_ptr(),
        FilterDescCount: 2,
        ..Default::default()
    };
    unsafe {
        let keywords = if provider.data1 == DXGKRNL.data1 {
            0x08000000
        } else {
            0
        };
        let rc = EnableTraceEx2(session, &provider, 1, 5, keywords, 0, 0, &opt);
        if rc == ERROR_INVALID_PARAMETER {
            opt.FilterDescCount = 1;
            return EnableTraceEx2(session, &provider, 1, 5, keywords, 0, 0, &opt);
        }
        rc
    }
}
struct Trace(CONTROLTRACE_HANDLE);
impl Drop for Trace {
    fn drop(&mut self) {
        unsafe {
            ControlTraceW(self.0, null(), &mut props().props, EVENT_TRACE_CONTROL_STOP);
        }
    }
}
// Exercise the same session, real-time consumer and providers as capture.
// No event processing or permission changes during the probe.
pub fn probe() -> Result<(), u32> {
    run(
        std::process::id(),
        &AtomicBool::new(true),
        &counter::Sample::default(),
    )
}
pub fn run(pid: u32, stop: &AtomicBool, slot: &counter::Sample) -> Result<(), u32> {
    unsafe {
        let mut name = wide(&format!(
            "GameDock.{}.{}.{}",
            std::process::id(),
            pid,
            GetCurrentThreadId()
        ));
        let mut handle = CONTROLTRACE_HANDLE::default();
        let mut config = props();
        let rc = StartTraceW(&mut handle, name.as_ptr(), &mut config.props);
        if rc != 0 {
            return Err(rc);
        }
        let session = Trace(handle);
        let mut freq = 0;
        QueryPerformanceFrequency(&mut freq);
        let state = Arc::new(Mutex::new(Collector::new(pid, freq)));
        let mut log = EVENT_TRACE_LOGFILEW {
            LoggerName: name.as_mut_ptr(),
            Context: Arc::as_ptr(&state) as *mut _,
            ..Default::default()
        };
        log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME
            | PROCESS_TRACE_MODE_EVENT_RECORD
            | PROCESS_TRACE_MODE_RAW_TIMESTAMP;
        log.Anonymous2.EventRecordCallback = Some(capture);
        let c = OpenTraceW(&mut log);
        if c.Value == u64::MAX {
            return Err(GetLastError());
        }
        let a = enable(handle, DXGI, pid, &[42, 43, 55, 56]);
        let b = enable(handle, D3D9, pid, &[1, 2]);
        let kernel = enable(handle, DXGKRNL, pid, &[0xab, 0xb8, 0xd7]);
        if a != 0 && b != 0 && kernel != 0 {
            CloseTrace(c);
            return Err(if [a, b, kernel].contains(&ERROR_ACCESS_DENIED) {
                ERROR_ACCESS_DENIED
            } else {
                a
            });
        }
        if stop.load(Ordering::Acquire) {
            CloseTrace(c);
            return Ok(());
        }
        let worker = thread::spawn(move || ProcessTrace(&c, 1, null(), null()));
        while !stop.load(Ordering::Acquire) && !worker.is_finished() {
            thread::sleep(Duration::from_millis(220));
            ControlTraceW(
                handle,
                null(),
                &mut props().props,
                EVENT_TRACE_CONTROL_FLUSH,
            );
            let mut now = 0;
            QueryPerformanceCounter(&mut now);
            if let Some(rate) = state.lock().unwrap().rate(now) {
                counter::report(slot, rate)
            } else {
                *slot.lock().unwrap() = None;
            }
        }
        drop(session);
        CloseTrace(c);
        let _ = worker.join();
        drop(state);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a Windows runner with graphics event access and the WARP workload"]
    fn live_flip() {
        use std::os::windows::process::CommandExt;
        let mut child = std::process::Command::new(env::var_os("GAMEDOCK_FRAME_TEST").unwrap())
            .creation_flags(0x08000000)
            .spawn()
            .unwrap();
        let pid = child.id();
        let stop = Arc::new(AtomicBool::new(false));
        let slot = counter::Sample::default();
        let flag = stop.clone();
        let copy = slot.clone();
        let capture = thread::spawn(move || run(pid, &flag, &copy));
        let start = Instant::now();
        let mut hits = 0;
        let mut readings = vec![];
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() > Duration::from_secs(15) {
                let _ = child.kill();
                break;
            }
            thread::sleep(Duration::from_millis(250));
            if let Some((at, fps)) = *slot.lock().unwrap()
                && at.elapsed() < Duration::from_millis(400)
            {
                readings.push(fps.round() as u32);
                if (fps - 30.).abs() <= 3. {
                    hits += 1;
                }
            }
        }
        stop.store(true, Ordering::Release);
        let result = capture.join().unwrap();
        let status = child.wait().unwrap();
        println!("DXGI WARP flip, 30 FPS cap, ETW {result:?}, samples {readings:?}");
        assert!(status.success() && result.is_ok() && hits >= 5);
    }
    #[test]
    fn kernel_fallback_filters_pid_and_never_sums_duplicate_events() {
        let mut s = Collector::new(10, 12000);
        for i in 0..=120 {
            s.kernel_event(11, 0xab, i * 100);
            s.kernel_event(10, 0xac, i * 100);
        }
        assert_eq!(s.rate(12000), None);
        for i in 0..=60 {
            for id in [0xab, 0xb8, 0xd7] {
                s.kernel_event(10, id, i * 200);
            }
        }
        assert_eq!(s.rate(12000), Some(60.));
        for i in 0..=30 {
            s.api.add(8, i * 400)
        }
        assert_eq!(s.rate(12000), Some(30.));
        assert_eq!(s.rate(24000), None);
    }
    #[test]
    fn frame_rate_and_chain_switch() {
        let mut s = Samples {
            freq: 12000,
            ..Default::default()
        };
        for i in 1..=120 {
            s.add(5, i * 100);
            if i % 2 == 0 {
                s.add(6, i * 100)
            }
        }
        assert_eq!(s.rate(12000), Some(120.));
        for i in 1..=15 {
            s.add(9, 12000 + i * 400)
        }
        assert_eq!(s.rate(18000), Some(30.));
        assert_eq!(s.rate(27000), None);
        assert_eq!(s.rate(42000), None);
        s.add(9, 47000);
        assert_eq!(s.rate(47000), None)
    }
    #[test]
    fn measured_rates_track_only_fresh_events() {
        for fps in [4, 5, 6, 24, 30, 60, 120, 144, 240, 360] {
            let mut samples = Samples {
                freq: 720000,
                ..Default::default()
            };
            for frame in 0..=fps * 3 {
                let t = frame * samples.freq / fps;
                samples.record(42, 2, 8, &[0; 12], t);
                samples.record(43, 2, 8, &[0; 4], t);
            }
            let end = samples.freq * 3;
            assert!((samples.rate(end).unwrap() - fps as f64).abs() < 0.01);
            assert_eq!(samples.rate(end + samples.freq), None);
        }
    }
    #[test]
    fn rejects_failed_test_presents() {
        let mut s = Samples {
            freq: 1000,
            ..Default::default()
        };
        s.record(42, 4, 8, &[1; 12], 50);
        s.record(43, 4, 8, &[0; 4], 80);
        assert!(s.streams.is_empty());
        for t in [100, 110] {
            s.record(42, 4, 8, &[0; 12], t);
            s.record(43, 4, 8, &[0; 4], t);
        }
        assert_eq!(s.rate(112), Some(100.))
    }
}
