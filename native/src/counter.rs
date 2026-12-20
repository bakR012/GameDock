use super::*;
use std::{
    sync::{Arc, Mutex, atomic::AtomicBool},
    thread,
    time::{Duration, Instant},
};
pub(super) type Sample = Arc<Mutex<Option<(Instant, f64)>>>;
pub(super) fn report(slot: &Sample, value: f64) {
    if value.is_finite() && value > 0. && value < 100000. {
        *slot.lock().unwrap() = Some((Instant::now(), value));
    }
}
fn stopped(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Acquire)
}

static ACTIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
struct Running;
impl Drop for Running {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::AcqRel);
    }
}
pub fn finish() {
    for _ in 0..80 {
        if ACTIVE.load(Ordering::Acquire) == 0 {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
}
pub const RATE: u32 = WM_APP + 88;
pub fn meter(owner: u32) {
    unsafe {
        let mut window = null_mut();
        let class = wide("GameDock.Host.14");
        let wait = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | 0x100000, 0, owner);
        if wait.is_null() {
            return;
        }
        loop {
            window = FindWindowExW(null_mut(), window, class.as_ptr(), null());
            if window.is_null() {
                return;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(window, &mut pid);
            if pid == owner {
                break;
            }
        }
        if !matches!((process_path(window),env::current_exe()),(Some(a),Ok(b)) if a==b) {
            return;
        }
        let lock = CreateMutexW(
            null(),
            0,
            wide(&format!(r"Local\GameDock.Meter.141.{owner}")).as_ptr(),
        );
        if lock.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let mut target = 0;
        let mut cap: Option<Capture> = None;
        while WaitForSingleObject(wait, 220) == WAIT_TIMEOUT
            && IsWindow(window) != 0
            && preference("FpsEnabled", false)
        {
            let mut pid = 0;
            GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
            if pid != target {
                cap = None;
                target = pid;
            } else if pid > 0 && pid != owner && cap.is_none() {
                cap = Some(Capture::new(pid));
            }
            let fps = cap.as_ref().and_then(Capture::rate).unwrap_or_default();
            PostMessageW(window, RATE, pid as usize, fps as isize);
        }
        drop(cap);
        finish();
        CloseHandle(wait);
        CloseHandle(lock);
    }
}
pub fn sample() {
    let mut d = Desktop::default();
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open("desktop-fps.csv")
        .unwrap();
    let token = Arc::new(AtomicBool::new(false));
    let s = token.clone();
    let test = thread::spawn(move || trace::run(std::process::id(), &s, &Arc::default()));
    for _ in 0..16 {
        let r = d.read();
        writeln!(f, "{}", label(None, r)).unwrap();
        thread::sleep(Duration::from_millis(250));
    }
    token.store(true, Ordering::Release);
    writeln!(f, "capture={:?}", test.join()).unwrap();
}

struct Capture {
    stop: Arc<AtomicBool>,
    value: Sample,
}
impl Capture {
    fn new(pid: u32) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let value: Sample = Arc::default();
        let s = stop.clone();
        let v = value.clone();
        ACTIVE.fetch_add(1, Ordering::AcqRel);
        thread::spawn(move || {
            let _active = Running;
            let mut retries = 0;
            while !stopped(&s) {
                match trace::run(pid, &s, &v) {
                    Err(ERROR_ACCESS_DENIED) => break,
                    _ => (),
                }
                retries = (retries + 1).min(5);
                for _ in 0..(1 << retries) {
                    if stopped(&s) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(250));
                }
            }
        });
        Self { stop, value }
    }
    fn rate(&self) -> Option<u32> {
        let reading = *self.value.lock().unwrap();
        reading
            .filter(|(t, _)| t.elapsed() < Duration::from_millis(900))
            .map(|(_, v)| v.round().max(1.) as u32)
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn title(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

// Count completed compositor work, never refresh ticks or a configured display rate.
#[derive(Default)]
struct Desktop {
    anchor: Option<(Instant, u64)>,
    value: Option<u32>,
}
impl Desktop {
    fn push(&mut self, now: Instant, count: u64) -> Option<u32> {
        if let Some((then, old)) = self.anchor {
            let secs = now.duration_since(then).as_secs_f64();
            if secs < 0.60 {
                return self.value;
            }
            self.value = count
                .checked_sub(old)
                .filter(|_| secs < 3.)
                .map(|n| (n as f64 / secs).round() as u32);
        }
        self.anchor = Some((now, count));
        self.value
    }
    fn read(&mut self) -> Option<u32> {
        use windows_sys::Win32::Graphics::Dwm::*;
        let mut t = DWM_TIMING_INFO {
            cbSize: size_of::<DWM_TIMING_INFO>() as u32,
            ..Default::default()
        };
        if unsafe { DwmGetCompositionTimingInfo(null_mut(), &mut t) } < 0 {
            self.anchor = None;
            self.value = None;
            return None;
        }
        self.push(Instant::now(), t.cFrame)
    }
}
fn label(render: Option<u32>, desktop: Option<u32>) -> String {
    render
        .or(desktop)
        .map_or_else(|| "–".to_string(), |v| v.to_string())
}

thread_local! {static LABEL:RefCell<(Vec<u16>,bool)>=const{RefCell::new((Vec::new(),false))};}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CLOSE => 0,
            WM_NCHITTEST => HTTRANSPARENT as isize,
            WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                let mut rc = RECT::default();
                GetClientRect(h, &mut rc);
                let bg = CreateSolidBrush(0x010101);
                FillRect(dc, &rc, bg);
                DeleteObject(bg);
                SetBkMode(dc, TRANSPARENT as i32);
                let font = CreateFontW(
                    -((rc.bottom * 7) / 13),
                    0,
                    0,
                    0,
                    600,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    4,
                    0,
                    wide("Segoe UI Variable Text").as_ptr(),
                );
                let old = SelectObject(dc, font);
                LABEL.with_borrow(|(text, right)| {
                    let style =
                        DT_SINGLELINE | DT_VCENTER | if *right { DT_RIGHT } else { DT_LEFT };
                    rc.left += 2;
                    rc.right -= 2;
                    for (dx, dy, color) in [(1, 1, 0), (-1, 0, 0), (0, 0, 0xffffff)] {
                        let mut bounds = RECT {
                            left: rc.left + dx,
                            right: rc.right + dx,
                            top: rc.top + dy,
                            bottom: rc.bottom + dy,
                        };
                        SetTextColor(dc, color);
                        DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut bounds, style);
                    }
                });
                SelectObject(dc, old);
                DeleteObject(font);
                EndPaint(h, &ps);
                0
            }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}
fn above(window: HWND, other: HWND) -> bool {
    let mut h = other;
    for _ in 0..128 {
        h = unsafe { GetWindow(h, GW_HWNDPREV) };
        if h == window {
            return true;
        }
        if h.is_null() {
            break;
        }
    }
    false
}
#[derive(Default)]
pub struct Counter {
    window: HWND,
    active: HWND,
    name: String,
    pid: u32,
    path: Option<PathBuf>,
    desktop: Desktop,
    capture: Option<Capture>,
    pub external: Option<(Instant, u32, u32)>,
    target: u32,
    start: Option<Instant>,
    last: String,
    right: bool,
    game: bool,
}
impl Counter {
    pub fn reset_display(&mut self) {
        self.desktop = Desktop::default();
        self.active = null_mut();
    }
    fn hide(&mut self) {
        if !self.window.is_null() && unsafe { IsWindowVisible(self.window) } != 0 {
            unsafe {
                ShowWindow(self.window, SW_HIDE);
            }
        }
    }
    fn create(&mut self) {
        if !self.window.is_null() && unsafe { IsWindow(self.window) } != 0 {
            return;
        }
        self.last.clear();
        unsafe {
            let name = wide("GameDock.Counter.14");
            let module = GetModuleHandleW(null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: module,
                lpszClassName: name.as_ptr(),
                ..Default::default()
            };
            RegisterClassW(&wc);
            self.window = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW,
                name.as_ptr(),
                wide("GameDock FPS").as_ptr(),
                WS_POPUP,
                -12000,
                -12000,
                80,
                26,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            SetLayeredWindowAttributes(self.window, 0x010101, 255, LWA_COLORKEY);
        }
    }
    fn show(&mut self, active: HWND, area: RECT, right: bool, text: String) {
        self.create();
        let h = self.window;
        if h.is_null() {
            return;
        }
        unsafe {
            let dpi = GetDpiForWindow(h).clamp(96, 384) as i32;
            let width = 84 * dpi / 96;
            let height = 26 * dpi / 96;
            let x = if right {
                area.right - width - 10
            } else {
                area.left + 10
            };
            let y = area.top + 7;
            let mut rect = RECT::default();
            GetWindowRect(h, &mut rect);
            let redraw = self.last != text || self.right != right;
            if redraw {
                self.right = right;
                LABEL.with_borrow_mut(|t| *t = (text.encode_utf16().collect(), right));
                self.last = text;
            }
            if rect.left != x
                || rect.top != y
                || rect.right - x != width
                || IsWindowVisible(h) == 0
                || !above(h, active)
            {
                SetWindowPos(
                    h,
                    HWND_TOPMOST,
                    x,
                    y,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
                );
            }
            if redraw {
                InvalidateRect(h, null(), 0);
            }
        }
    }
    pub fn tick(&mut self, games: &[Game], enabled: bool, right: bool) -> bool {
        if !enabled {
            self.hide();
            self.capture = None;
            self.target = 0;
            self.desktop = Desktop::default();
        }
        let h = unsafe { GetForegroundWindow() };
        // Alt+Tab can report a transient NULL. Keep the last HUD and timer.
        if h.is_null() || h == self.window {
            return self.game;
        }
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(h, &mut pid);
        }
        let changed = pid != self.pid || h != self.active;
        if changed {
            self.pid = pid;
            self.active = h;
            self.path = process_path(h);
            self.name = self
                .path
                .as_ref()
                .and_then(|x| x.file_name())
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            self.game = self
                .path
                .as_ref()
                .is_some_and(|path| library::known_game(path, games))
                || self.name.ends_with("-win64-shipping.exe");
            if self.path.is_none() {
                let mut class = [0u16; 80];
                let n = unsafe { GetClassNameW(h, class.as_mut_ptr(), class.len() as i32) };
                self.game = String::from_utf16_lossy(&class[..n.max(0) as usize])
                    == "RiotWindowClass"
                    && matches!(
                        title(h).as_str(),
                        "League of Legends (TM) Client" | "League of Legends"
                    );
            }
        }
        let monitor = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) } == 0 {
            return self.game;
        }
        let area = info.monitorInfo.rcMonitor;
        if matches!(self.name.as_str(), "java.exe" | "javaw.exe") {
            self.game = title(h).starts_with("Minecraft");
        }
        let game = self.game;

        if !enabled {
            return game;
        }
        let target = if pid == std::process::id() || self.name == "explorer.exe" {
            0
        } else {
            pid
        };
        if self.target != target {
            self.capture = None;
            self.target = target;
            self.start = Some(Instant::now());
        }
        let helper = self
            .external
            .filter(|(t, _, _)| t.elapsed() < Duration::from_secs(1));
        if helper.is_some() {
            self.capture = None;
        } else if target != 0
            && self.capture.is_none()
            && self
                .start
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(170))
        {
            self.capture = Some(Capture::new(target));
        }
        let measured = helper
            .filter(|(_, p, v)| *p == target && target != 0 && *v > 0)
            .map(|x| x.2)
            .or_else(|| self.capture.as_ref().and_then(Capture::rate));
        let rate = label(measured, self.desktop.read());
        self.show(h, area, right, rate);
        game
    }
    pub fn test_hud(&mut self, host: HWND) -> bool {
        let area = RECT {
            left: -12000,
            top: -12000,
            right: -10400,
            bottom: -11000,
        };
        let before = unsafe { GetForegroundWindow() };
        self.show(host, area, false, label(None, Some(59)));
        let h = self.window;
        let mut rc = RECT::default();
        unsafe {
            if h.is_null()
                || IsWindowVisible(h) == 0
                || GetWindowRect(h, &mut rc) == 0
                || rc.left != area.left + 10
            {
                return false;
            }
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            if ex & (WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW)
                != WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW
            {
                return false;
            }
            self.hide();
            if IsWindowVisible(h) != 0 {
                return false;
            }
            for value in [9, 120, 1000, 60, 144, 99] {
                self.show(host, area, true, label(Some(value), None));
                GetWindowRect(h, &mut rc);
                UpdateWindow(h);
                if rc.right != area.right - 10 || IsWindowVisible(h) == 0 || self.window != h {
                    return false;
                }
            }
            self.hide();
            before == GetForegroundWindow()
        }
    }
}
impl Drop for Counter {
    fn drop(&mut self) {
        if !self.window.is_null() {
            unsafe {
                DestroyWindow(self.window);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_frames_only() {
        let mut d = Desktop::default();
        let now = Instant::now();
        assert_eq!(d.push(now, 55), None);
        assert_eq!(d.push(now + Duration::from_secs(1), 115), Some(60));
        assert_eq!(d.push(now + Duration::from_secs(2), 115), Some(0));
        assert_eq!(d.push(now + Duration::from_secs(3), 1), None);
        assert_eq!(label(Some(87), Some(60)), "87");
        assert_eq!(label(None, Some(23)), "23");
    }
    #[test]
    fn reject_invalid_readings() {
        let s: Sample = Arc::default();
        for v in [0., -1., f64::INFINITY, f64::NAN] {
            report(&s, v)
        }
        assert!(s.lock().unwrap().is_none());
    }
}
