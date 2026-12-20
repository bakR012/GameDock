use super::*;
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::{
    io::Read,
    process::{Child, Stdio},
    sync::{Arc, Mutex, atomic::AtomicBool},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::{Pipes::PeekNamedPipe, Services::*};
type Sample = Arc<Mutex<Option<(Instant, f64)>>>;
fn report(slot: &Sample, value: f64) {
    if value.is_finite() && value > 0. && value < 100000. {
        *slot.lock().unwrap() = Some((Instant::now(), value));
    }
}
fn stopped(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Acquire)
}
fn service() -> bool {
    unsafe {
        let manager = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return false;
        }
        let service = OpenServiceW(
            manager,
            wide("GameDockFrameMeter").as_ptr(),
            SERVICE_START | SERVICE_QUERY_STATUS,
        );
        CloseServiceHandle(manager);
        if service.is_null() {
            return false;
        }
        let ok = StartServiceW(service, 0, null()) != 0
            || GetLastError() == ERROR_SERVICE_ALREADY_RUNNING;
        CloseServiceHandle(service);
        ok
    }
}
fn pipe(pid: u32, stop: &AtomicBool, slot: &Sample) -> std::io::Result<()> {
    read_channel(r"\\.\pipe\GameDockFrameMeter.v1", pid, stop, slot)
}
fn read_channel(path: &str, pid: u32, stop: &AtomicBool, slot: &Sample) -> std::io::Result<()> {
    use std::io::ErrorKind;
    let start = Instant::now();
    let mut file = loop {
        if stopped(stop) {
            return Ok(());
        }
        // Request identification only. The service validates the renderer's Windows session.
        // ReadWrite on the server ACL does not grant creation of additional pipe instances.
        match OpenOptions::new()
            .access_mode(FILE_READ_DATA | FILE_WRITE_DATA | SYNCHRONIZE)
            .security_qos_flags(0x10000)
            .open(path)
        {
            Ok(f) => break f,
            Err(e) if start.elapsed() > Duration::from_secs(4) => return Err(e),
            _ => thread::sleep(Duration::from_millis(100)),
        }
    };
    file.write_all(&pid.to_le_bytes())?;
    let mut last = Instant::now();
    while !stopped(stop) {
        let mut n = 0;
        if unsafe {
            PeekNamedPipe(
                file.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                &mut n,
                null_mut(),
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error());
        }
        if n >= 8 {
            let mut b = [0; 8];
            file.read_exact(&mut b)?;
            report(slot, f64::from_le_bytes(b));
            last = Instant::now();
        } else if last.elapsed() > Duration::from_secs(6) {
            return Err(ErrorKind::TimedOut.into());
        } else {
            thread::sleep(Duration::from_millis(120));
        }
    }
    Ok(())
}
fn direct(pid: u32, stop: &AtomicBool, slot: &Sample) -> bool {
    let Ok(mut child) = bridge::helper()
        .args(["--frames", &pid.to_string()])
        .stdout(Stdio::piped())
        .stdin(Stdio::piped())
        .spawn()
    else {
        return false;
    };
    let mut out = child.stdout.take().unwrap();
    let sample = slot.clone();
    let reader = thread::spawn(move || {
        let mut b = [0; 8];
        while out.read_exact(&mut b).is_ok() {
            report(&sample, f64::from_le_bytes(b));
        }
    });
    while !stopped(stop) && !reader.is_finished() {
        thread::sleep(Duration::from_millis(150));
    }
    drop(child.stdin.take());
    let deadline = Instant::now() + Duration::from_secs(3);
    while matches!(child.try_wait(), Ok(None)) {
        if Instant::now() >= deadline {
            let _ = child.kill();
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let denied = child.wait().is_ok_and(|s| s.code() == Some(5));
    let _ = reader.join();
    denied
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
        thread::spawn(move || {
            let mut retries = 0;
            while !stopped(&s) {
                if service() {
                    let _ = pipe(pid, &s, &v);
                } else if direct(pid, &s, &v) {
                    break;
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

fn player(name: &str) -> bool {
    matches!(
        name,
        "vlc.exe"
            | "mpv.exe"
            | "mpc-hc.exe"
            | "mpc-hc64.exe"
            | "mpc-be.exe"
            | "mpc-be64.exe"
            | "potplayermini64.exe"
            | "potplayermini.exe"
            | "wmplayer.exe"
            | "microsoft.media.player.exe"
            | "video.ui.exe"
            | "smplayer.exe"
            | "netflix.exe"
    )
}
fn browser(name: &str) -> bool {
    matches!(
        name,
        "chrome.exe"
            | "msedge.exe"
            | "firefox.exe"
            | "opera.exe"
            | "brave.exe"
            | "vivaldi.exe"
            | "arc.exe"
            | "zen.exe"
            | "waterfox.exe"
    )
}
fn covers(a: RECT, b: RECT) -> bool {
    a.right > a.left
        && a.bottom > a.top
        && a.left.abs_diff(b.left) <= 2
        && a.top.abs_diff(b.top) <= 2
        && a.right.abs_diff(b.right) <= 2
        && a.bottom.abs_diff(b.bottom) <= 2
}
fn fullscreen(h: HWND, m: RECT) -> bool {
    unsafe {
        let mut rc = RECT::default();
        let mut at = POINT::default();
        if IsIconic(h) != 0 || GetClientRect(h, &mut rc) == 0 || ClientToScreen(h, &mut at) == 0 {
            return false;
        }
        rc.left = at.x;
        rc.right += at.x;
        rc.top = at.y;
        rc.bottom += at.y;
        covers(rc, m)
    }
}
#[derive(Default)]
struct Video {
    key: Option<(usize, String)>,
    process: Option<(Child, Instant)>,
    confirmed: bool,
    since: Option<Instant>,
    tries: u8,
    last_input: u32,
}
impl Video {
    fn clear(&mut self) {
        if let Some((mut child, _)) = self.process.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.key = None;
        self.confirmed = false;
        self.tries = 0;
        self.since = None;
        self.last_input = 0;
    }
    fn hidden(&mut self, h: HWND, name: &str, full: bool, game: bool) -> bool {
        if game || !full || !browser(name) {
            if self.key.is_some() {
                self.clear()
            }
            return !game && full && player(name);
        }
        // A site's title alone never suppresses the counter (e.g. F11 on YouTube).
        let title = title(h);
        // F11 and a player's own fullscreen mode may have the same title and geometry.
        let mut input = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        unsafe {
            GetLastInputInfo(&mut input);
        }
        if self
            .key
            .as_ref()
            .is_none_or(|(id, t)| *id != h as usize || t != &title)
        {
            self.clear();
            self.key = Some((h as usize, title));
            self.since = Some(Instant::now());
            self.last_input = input.dwTime;
        } else if self.process.is_none()
            && self.last_input != input.dwTime
            && self
                .since
                .is_some_and(|s| s.elapsed() > Duration::from_secs(8))
        {
            // Only a timestamp is inspected. Re-check after interaction, never poll a playing movie.
            self.since = Some(Instant::now());
            self.tries = 0;
            self.last_input = input.dwTime;
        }
        if let Some((child, started)) = self.process.as_mut() {
            if let Ok(Some(exit)) = child.try_wait() {
                self.confirmed = exit.code() == Some(10);
                self.process = None;
            } else if started.elapsed() > Duration::from_secs(3) {
                let _ = child.kill();
                let _ = child.wait();
                self.process = None;
            }
        }
        if (!self.confirmed || self.tries == 0)
            && self.process.is_none()
            && self.tries < 2
            && self.since.is_some_and(|t| {
                t.elapsed() > Duration::from_millis(if self.tries == 0 { 220 } else { 2200 })
            })
        {
            self.tries += 1;
            if let Ok(child) = bridge::helper()
                .args(["--player", &(h as isize).to_string()])
                .spawn()
            {
                self.process = Some((child, Instant::now()));
            }
        }
        self.confirmed
    }
}
impl Drop for Video {
    fn drop(&mut self) {
        self.clear();
    }
}
fn title(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}
fn refresh(m: &MONITORINFOEXW) -> u32 {
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    if unsafe { EnumDisplaySettingsW(m.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) } != 0
        && mode.dmDisplayFrequency > 1
    {
        return mode.dmDisplayFrequency;
    }
    0
}
fn label(game: bool, reading: Option<u32>, hz: u32) -> String {
    if game {
        reading.map_or_else(|| "–".into(), |v| v.to_string())
    } else if hz > 1 {
        format!("{hz} Hz")
    } else {
        "–".into()
    }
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
                    -((rc.bottom * 3) / 5),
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
                    wide("Segoe UI").as_ptr(),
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
    hz: u32,
    display: usize,
    capture: Option<Capture>,
    target: u32,
    start: Option<Instant>,
    video: Video,
    last: String,
    right: bool,
    game: bool,
}
impl Counter {
    pub fn reset_display(&mut self) {
        self.display = 0;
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
            self.game = !browser(&self.name)
                && !player(&self.name)
                && (self
                    .path
                    .as_ref()
                    .is_some_and(|path| library::known_game(path, games))
                    || self.name.ends_with("-win64-shipping.exe"));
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
        let target = if game && enabled { pid } else { 0 };
        if self.target != target {
            self.capture = None;
            self.target = target;
            self.start = Some(Instant::now());
        }
        if !enabled {
            self.hide();
            self.video.clear();
            return game;
        }
        if target != 0
            && self.capture.is_none()
            && self
                .start
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(180))
        {
            self.capture = Some(Capture::new(target));
        }
        let full = (browser(&self.name) || player(&self.name)) && fullscreen(h, area);
        if self.video.hidden(h, &self.name, full, game) {
            self.hide();
            return game;
        }
        if self.display != monitor as usize {
            self.display = monitor as usize;
            self.hz = refresh(&info);
        }
        self.show(
            h,
            area,
            right,
            label(game, self.capture.as_ref().and_then(Capture::rate), self.hz),
        );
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
        self.show(host, area, false, label(false, None, 240));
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
                self.show(host, area, true, label(true, Some(value), 240));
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
    fn rates_are_never_interchanged() {
        assert_eq!(label(false, None, 240), "240 Hz");
        assert_eq!(label(false, Some(2), 144), "144 Hz");
        assert_eq!(label(true, Some(87), 240), "87");
        assert_eq!(label(true, None, 240), "–");
    }
    #[test]
    fn screen_geometry() {
        let m = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        assert!(covers(m, m));
        assert!(!covers(RECT { top: 32, ..m }, m));
        assert!(covers(RECT { right: -1, ..m }, m));
    }
    #[test]
    fn players_and_browsers_are_distinct() {
        assert!(player("mpv.exe"));
        assert!(browser("msedge.exe"));
        assert!(!player("chrome.exe"));
        assert!(!browser("game.exe"));
    }
    #[test]
    fn real_pipe_handles_fragmented_samples_and_disconnect() {
        use std::os::windows::io::FromRawHandle;
        use windows_sys::Win32::System::Pipes::*;
        let path = format!(r"\\.\pipe\GameDock.Test.{}", std::process::id());
        let handle = unsafe {
            CreateNamedPipeW(
                wide(&path).as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                256,
                256,
                5000,
                null(),
            )
        };
        assert_ne!(handle, INVALID_HANDLE_VALUE);
        let mut server = unsafe { std::fs::File::from_raw_handle(handle) };
        let slot: Sample = Arc::default();
        let received = slot.clone();
        let reader =
            thread::spawn(move || read_channel(&path, 42, &AtomicBool::new(false), &received));
        unsafe {
            assert!(
                ConnectNamedPipe(handle, null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED
            );
        }
        let mut request = [0u8; 4];
        server.read_exact(&mut request).unwrap();
        assert_eq!(u32::from_le_bytes(request), 42);
        let sample = 119.95f64.to_le_bytes();
        server.write_all(&sample[..3]).unwrap();
        thread::sleep(Duration::from_millis(140));
        assert!(slot.lock().unwrap().is_none());
        server.write_all(&sample[3..]).unwrap();
        for _ in 0..40 {
            if slot.lock().unwrap().is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        drop(server);
        assert!(reader.join().unwrap().is_err());
        let cap = Capture {
            stop: Arc::default(),
            value: slot,
        };
        assert_eq!(cap.rate(), Some(120));
        *cap.value.lock().unwrap() = Some((Instant::now() - Duration::from_secs(2), 120.));
        assert_eq!(cap.rate(), None);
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
