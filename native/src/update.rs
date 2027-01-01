//! GitHub releases. Never accept a download URL or command from release notes.
use super::*;
use sha2::{Digest, Sha256};
use std::sync::atomic::AtomicBool;
use windows_sys::Win32::Networking::WinHttp::*;
struct Internet(HANDLE);
impl Drop for Internet {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
pub(crate) fn get(host: &str, path: &str, limit: usize) -> Option<Vec<u8>> {
    fetch(host, path, limit).ok()
}
fn fetch(host: &str, path: &str, limit: usize) -> Result<Vec<u8>, Failure> {
    unsafe {
        let s = Internet(WinHttpOpen(
            wide("GameDock/1.16.2").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ));
        if s.0.is_null() || WinHttpSetTimeouts(s.0, 6000, 8000, 12000, 20000) == 0 {
            return Err(Failure::Connection);
        }
        let c = Internet(WinHttpConnect(s.0, wide(host).as_ptr(), 443, 0));
        if c.0.is_null() {
            return Err(Failure::Connection);
        }
        let r = Internet(WinHttpOpenRequest(
            c.0,
            wide("GET").as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        if r.0.is_null()
            || WinHttpSendRequest(r.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(r.0, null_mut()) == 0
        {
            return Err(Failure::Connection);
        }
        let mut status = 0u32;
        if WinHttpQueryHeaders(
            r.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut 4,
            null_mut(),
        ) == 0
        {
            return Err(Failure::Connection);
        }
        match status {
            200 => {}
            403 | 429 => return Err(Failure::Busy),
            _ => return Err(Failure::Connection),
        }
        let mut b = [0; 16384];
        let mut out = Vec::new();
        loop {
            let mut count = 0;
            if WinHttpReadData(r.0, b.as_mut_ptr().cast(), b.len() as u32, &mut count) == 0 {
                return Err(Failure::Connection);
            }
            if out.len() + count as usize > limit {
                return Err(Failure::Invalid);
            }
            if count == 0 {
                return Ok(out);
            }
            out.extend_from_slice(&b[..count as usize]);
        }
    }
}
fn version(v: &str) -> Option<[u32; 3]> {
    let mut a = v.split('.');
    let mut values = [0; 3];
    for val in &mut values {
        let n = a.next()?;
        *val = n.parse().ok()?;
        if val.to_string() != n {
            return None;
        }
    }
    a.next().is_none().then_some(values)
}
struct Build {
    tag: String,
    path: String,
    len: usize,
    hash: String,
}
fn latest() -> Result<Build, Failure> {
    parse_release(&fetch(
        "api.github.com",
        "/repos/bakR012/GameDock/releases/latest",
        1_000_000,
    )?)
    .ok_or(Failure::Invalid)
}
fn parse_release(bytes: &[u8]) -> Option<Build> {
    let meta: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    if meta.get("prerelease")?.as_bool()? || meta.get("draft")?.as_bool()? {
        return None;
    }
    let tag = meta.get("tag_name")?.as_str()?.strip_prefix('v')?;
    version(tag)?;
    let name = format!("GameDock-Setup-{tag}.exe");
    let file = meta
        .get("assets")?
        .as_array()?
        .iter()
        .find(|a| a["name"] == name)?;
    let path = format!("/bakR012/GameDock/releases/download/v{tag}/{name}");
    let len = usize::try_from(file.get("size")?.as_u64()?).ok()?;
    if !(50000..=32_000_000).contains(&len)
        || file.get("browser_download_url")?.as_str()? != format!("https://github.com{path}")
    {
        return None;
    }
    let hash = file.get("digest")?.as_str()?.strip_prefix("sha256:")?;
    if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(Build {
        tag: tag.into(),
        path,
        len,
        hash: hash.into(),
    })
}
pub fn check() -> bool {
    latest().is_ok()
}
// Signed distributions pin the publisher at compile time. No key material is embedded.
fn trusted_setup(path: &Path) -> bool {
    let Some(pin) = option_env!("GAMEDOCK_SIGNER") else {
        return true;
    };
    if pin.len() != 40 || !pin.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    system_ps().and_then(|mut cmd|cmd.env("GD_SETUP_FILE",path).env("GD_SETUP_PIN",pin)
        .arg(r#"$ErrorActionPreference='Stop';$s=Get-AuthenticodeSignature -LiteralPath $env:GD_SETUP_FILE;if($s.Status -ne 'Valid' -or $s.SignerCertificate.Thumbprint -ne $env:GD_SETUP_PIN -or !$s.TimeStamperCertificate){exit 1};exit 0"#)
        .status().ok()).is_some_and(|s|s.success())
}
fn apply(b: Build) -> Option<()> {
    let dir = PathBuf::from(reg_string(r"Software\GameDock\Installation", "Path")?);
    if !dir.is_absolute() || env::current_exe().ok()? != dir.join("GameDock.exe") {
        return None;
    }
    let exe = get("github.com", &b.path, b.len)?;
    if exe.len() != b.len || format!("{:x}", Sha256::digest(&exe)) != b.hash {
        return None;
    }
    unsafe {
        let mut id = zeroed();
        if CoCreateGuid(&mut id) < 0 {
            return None;
        }
        let token =
            std::slice::from_raw_parts((&id as *const windows_sys::core::GUID).cast::<u8>(), 16)
                .iter()
                .map(|x| format!("{x:02x}"))
                .collect::<String>();
        let p = dir.join(format!("GameDock-Update-{token}.exe"));
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&p)
            .ok()?;
        f.write_all(&exe).ok()?;
        f.sync_all().ok()?;
        drop(f);
        use std::os::windows::fs::OpenOptionsExt;
        let guard = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&p)
            .ok()?;
        if std::fs::read(&p).ok()? != exe || !trusted_setup(&p) {
            drop(guard);
            let _ = std::fs::remove_file(&p);
            return None;
        }
        let mut birth = FILETIME::default();
        if GetProcessTimes(
            GetCurrentProcess(),
            &mut birth,
            &mut zeroed(),
            &mut zeroed(),
            &mut zeroed(),
        ) == 0
        {
            return None;
        }
        let ticks = 504911232000000000u64
            + ((birth.dwHighDateTime as u64) << 32)
            + birth.dwLowDateTime as u64;
        let ready = CreateEventW(
            null(),
            1,
            0,
            wide(&format!(r"Local\GameDock.Update.{token}.prepared")).as_ptr(),
        );
        if ready.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return None;
        }
        let success = std::process::Command::new(&p)
            .current_dir(dir)
            .args([
                "--update",
                &std::process::id().to_string(),
                &ticks.to_string(),
                &token,
            ])
            .spawn()
            .is_ok();
        drop(guard);
        let success = success && WaitForSingleObject(ready, 18000) == WAIT_OBJECT_0;
        CloseHandle(ready);
        if !success {
            let _ = std::fs::remove_file(&p);
            return None;
        }
        post(EXIT);
        Some(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Connection,
    Busy,
    Invalid,
    Install,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Current,
    Available(String),
    Applying(String),
    Failed(Failure),
}

#[derive(Clone, Copy)]
enum Request {
    Scheduled,
    Manual,
    Install,
}

#[derive(Default)]
struct Updater {
    state: State,
    in_flight: bool,
    next_auto: Option<Instant>,
    failures: u8,
}

impl Updater {
    // A manual click can join the background fetch. Only one worker owns the response.
    fn begin(&mut self, request: Request, now: Instant) -> bool {
        if matches!(self.state, State::Applying(_)) {
            return false;
        }
        match request {
            Request::Scheduled => {
                if self.next_auto.is_some_and(|due| now < due) {
                    return false;
                }
            }
            Request::Manual => self.state = State::Checking,
            Request::Install => {
                let State::Available(tag) = &self.state else {
                    return false;
                };
                self.state = State::Applying(tag.clone());
            }
        }
        !std::mem::replace(&mut self.in_flight, true)
    }

    fn complete(&mut self, result: Result<Build, Failure>, started: Instant) -> Option<Build> {
        self.in_flight = false;
        let minutes = match &result {
            Ok(_) => {
                self.failures = 0;
                30
            }
            Err(reason) => {
                self.failures = (self.failures + 1).min(5);
                if *reason == Failure::Busy {
                    60
                } else {
                    (5u64 << (self.failures - 1)).min(60)
                }
            }
        };
        self.next_auto = Some(started + Duration::from_secs(minutes * 60));

        let manual = matches!(self.state, State::Checking);
        let installing = matches!(self.state, State::Applying(_));
        match result {
            Ok(b) if version(&b.tag) > version(env!("CARGO_PKG_VERSION")) => {
                // Never silently switch the installer to a different release.
                if matches!(&self.state, State::Applying(tag) if *tag == b.tag) {
                    return Some(b);
                }
                self.state = State::Available(b.tag);
            }
            Ok(_) => {
                self.state = if manual || installing {
                    State::Current
                } else {
                    State::Idle
                }
            }
            Err(reason) if manual || installing => self.state = State::Failed(reason),
            Err(_) => {} // Retain a known update across an offline background check.
        }
        None
    }
}

static UPDATER: std::sync::LazyLock<std::sync::Mutex<Updater>> =
    std::sync::LazyLock::new(Default::default);
pub fn status() -> State {
    UPDATER.lock().unwrap().state.clone()
}
pub fn notify() -> bool {
    if let State::Available(tag) = status() {
        return preference("CheckUpdatesAtStartup", true)
            && reg_string(bridge::PREFS, "DeferredUpdate").as_deref() != Some(tag.as_str());
    }
    false
}
pub const APP_ID: &str = "bakR012.GameDock";
static ALERTING: AtomicBool = AtomicBool::new(false);
static PENDING: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
pub fn blocked() -> bool {
    system_value(
        r"Software\Microsoft\Windows\CurrentVersion\PushNotifications",
        "ToastEnabled",
        1,
    ) == 0
        || system_value(
            &format!(r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{APP_ID}"),
            "Enabled",
            1,
        ) == 0
}
fn balloon(tag: &str) -> bool {
    unsafe {
        let mut d: NOTIFYICONDATAW = zeroed();
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = dock();
        d.uID = 1;
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
        for (v, c) in d
            .szInfoTitle
            .iter_mut()
            .zip(format!("GameDock {tag}").encode_utf16())
        {
            *v = c;
        }
        let msg = if preference("English", false) {
            "Update available. Open About to update."
        } else {
            "يتوفر تحديث جديد. افتح «عن التطبيق» للتحديث."
        };
        for (v, c) in d.szInfo.iter_mut().zip(msg.encode_utf16()) {
            *v = c;
        }
        Shell_NotifyIconW(NIM_MODIFY, &d) != 0
    }
}
fn notification(
    tag: &str,
    en: bool,
    test: bool,
) -> windows::core::Result<windows::UI::Notifications::ToastNotification> {
    use windows::{
        Data::Xml::Dom::XmlDocument, UI::Notifications::ToastNotification, core::HSTRING,
    };
    let (title, body) = match (test, en) {
        (true, true) => ("GameDock", "Test notification received."),
        (true, false) => ("GameDock", "وصل إشعار التجربة بنجاح."),
        (false, true) => ("New version available", "Open GameDock → About to update."),
        (false, false) => ("إصدار جديد متاح", "افتح GameDock ثم «عن التطبيق» للتحديث."),
    };
    let doc = XmlDocument::new()?;
    let (action, label) = if test {
        (String::new(), String::new())
    } else {
        version(tag).ok_or_else(windows::core::Error::empty)?;
        (
            format!(
                " activationType=\"protocol\" launch=\"https://github.com/bakR012/GameDock/releases/tag/v{tag}\""
            ),
            format!("<text>GameDock {tag}</text>"),
        )
    };
    doc.LoadXml(&HSTRING::from(format!("<toast{action}><visual><binding template=\"ToastGeneric\"><text>{title}</text>{label}<text>{body}</text></binding></visual></toast>")))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    toast.SetTag(&HSTRING::from(if test { "test" } else { "update" }))?;
    Ok(toast)
}
fn deliver(tag: &str, test: bool) -> windows::core::Result<u32> {
    use windows::{
        UI::Notifications::{NotificationSetting, ToastNotificationManager as Manager},
        core::HSTRING,
    };
    let id = HSTRING::from(APP_ID);
    let sender = Manager::CreateToastNotifierWithId(&id)?;
    if sender
        .Setting()
        .is_ok_and(|s| s != NotificationSetting::Enabled)
    {
        return Ok(3);
    }
    let toast = notification(tag, preference("English", false), test)?;
    sender.Show(&toast)?;
    // Windows may accept a toast without putting it in Notification Center.
    for delay in [450, 1100] {
        thread::sleep(Duration::from_millis(delay));
        let Ok(history) = Manager::History().and_then(|h| h.GetHistoryWithId(&id)) else {
            break;
        };
        for item in history {
            if item.Tag().ok() == toast.Tag().ok()
                && (test
                    || item
                        .Content()?
                        .GetXml()?
                        .to_string()
                        .contains(&format!("GameDock {tag}")))
            {
                return Ok(2);
            }
        }
    }
    Ok(4)
}
#[link(name = "runtimeobject")]
unsafe extern "system" {
    fn RoInitialize(kind: u32) -> i32;
    fn RoUninitialize();
}
fn dispatch(tag: String) {
    if blocked() || ALERTING.swap(true, Ordering::AcqRel) {
        return;
    }
    thread::spawn(move || {
        let result = unsafe {
            if RoInitialize(1) >= 0 {
                let r = deliver(&tag, false).unwrap_or_else(|e| {
                    bridge::set("LastNotificationError", e.code().0 as u32);
                    5
                });
                RoUninitialize();
                r
            } else {
                5
            }
        };
        if result == 2 {
            bridge::string("LastToastVersion", &tag)
        } else if result == 5 && still_wanted(&tag) {
            // NIM_MODIFY cannot send a balloon when no tray icon exists.
            // Leave TrayAccess untouched and hand off to the UI thread.
            if preference("TrayAccess", false) && balloon(&tag) {
                bridge::string("LastToastVersion", &tag)
            } else {
                *PENDING.lock().unwrap() = Some(tag);
                post(TRIGGER);
            }
        } else if result == 4 {
            // One retry on the next check at most, even across restarts.
            if reg_string(bridge::PREFS, "ToastAttempt").as_deref() == Some(&tag) {
                bridge::string("ToastRetryUsed", &tag)
            } else {
                bridge::string("ToastAttempt", &tag)
            }
        }
        ALERTING.store(false, Ordering::Release)
    });
}
fn still_wanted(tag: &str) -> bool {
    matches!(status(), State::Available(v) if v == tag)
        && notify()
        && !blocked()
        && reg_string(bridge::PREFS, "LastToastVersion").as_deref() != Some(tag)
}
pub fn announce() {
    if let State::Available(tag) = status()
        && version(&tag).is_some()
        && notify()
        && PENDING.lock().unwrap().as_deref() != Some(&tag)
        && !["LastToastVersion", "ToastRetryUsed"]
            .iter()
            .any(|k| reg_string(bridge::PREFS, k).as_deref() == Some(&tag))
    {
        dispatch(tag)
    }
}
// A brief dock-side notice for unpackaged Windows sessions where WinRT fails.
// It has no taskbar button, never takes focus and never initiates a download.
#[derive(Default)]
pub struct Notice {
    window: HWND,
}
impl Notice {
    pub fn clear(&mut self) {
        if !self.window.is_null() {
            unsafe {
                DestroyWindow(self.window);
            }
            self.window = null_mut();
        }
    }
    pub fn refresh(&mut self, host: HWND, eligible: bool, game: bool, en: bool) {
        if !self.window.is_null() {
            if game
                || unsafe { IsWindowVisible(self.window) == 0 }
                || !notify()
                || blocked()
                || !matches!(status(), State::Available(v) if v == window_title(self.window))
            {
                self.clear()
            } else {
                return;
            }
        }
        if game || !eligible || unsafe { IsWindowVisible(host) == 0 } {
            return;
        }
        let Some(tag) = PENDING.lock().unwrap().clone() else {
            return;
        };
        if still_wanted(&tag) {
            let mut bounds = RECT::default();
            let mut m = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let rect = unsafe {
                if GetWindowRect(host, &mut bounds) == 0
                    || GetMonitorInfoW(MonitorFromWindow(host, MONITOR_DEFAULTTONEAREST), &mut m)
                        == 0
                {
                    return;
                }
                notice_rect(bounds, m.rcWork, GetDpiForWindow(host) as i32)
            };
            self.window = create_notice(&tag, en, rect);
            if self.window.is_null() {
                return;
            }
            bridge::string("LastToastVersion", &tag);
        }
        // A display change can temporarily invalidate the host. Keep pending
        // notices until shown or cancelled, without discarding a newer one.
        let mut pending = PENDING.lock().unwrap();
        if pending.as_deref() == Some(&tag) {
            *pending = None;
        }
    }
}
impl Drop for Notice {
    fn drop(&mut self) {
        self.clear()
    }
}
fn notice_rect(dock: RECT, work: RECT, dpi: i32) -> RECT {
    let px = |v: i32| (v * dpi.clamp(96, 384) + 48) / 96;
    let w = px(326).min(work.right - work.left);
    let h = px(76).min(work.bottom - work.top);
    let gap = px(10);
    let (x, y) = if dock.bottom - dock.top > dock.right - dock.left {
        let x = if dock.right + gap + w <= work.right {
            dock.right + gap
        } else {
            dock.left - gap - w
        };
        (x, (dock.top + dock.bottom - h) / 2)
    } else {
        let y = if dock.top - gap - h >= work.top {
            dock.top - gap - h
        } else {
            dock.bottom + gap
        };
        ((dock.left + dock.right - w) / 2, y)
    };
    let left = x.clamp(work.left, work.right - w);
    let top = y.clamp(work.top, work.bottom - h);
    RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}
fn create_notice(tag: &str, en: bool, rect: RECT) -> HWND {
    unsafe {
        let class = wide("GameDock.UpdateNotice");
        let instance = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(notice_proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: class.as_ptr(),
            ..Default::default()
        });
        let w = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_TOPMOST
                | if en { 0 } else { WS_EX_RTLREADING },
            class.as_ptr(),
            wide(tag).as_ptr(),
            WS_POPUP,
            rect.left,
            rect.top,
            w,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return h;
        }
        let corner = height / 3;
        let r = CreateRoundRectRgn(0, 0, w + 1, height + 1, corner, corner);
        if !r.is_null() && SetWindowRgn(h, r, 0) == 0 {
            DeleteObject(r);
        }
        if SetTimer(h, 1, 10000, None) == 0 {
            DestroyWindow(h);
            return null_mut();
        }
        ShowWindow(h, SW_SHOWNOACTIVATE);
        UpdateWindow(h);
        h
    }
}
unsafe extern "system" fn notice_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let mut area = RECT::default();
        GetClientRect(h, &mut area);
        let en = GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_RTLREADING == 0;
        let px = |v: i32| (v * area.bottom + 38) / 76;
        let edge = if en { area.right - px(42) } else { px(42) };
        match msg {
            WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                dialog_style::fill(dc, area, 0, 0x20242b);
                SetBkMode(dc, TRANSPARENT as i32);
                let text = |s: &str, mut rect: RECT, size, weight, ink, flags| {
                    let font = CreateFontW(
                        -px(size),
                        0,
                        0,
                        0,
                        weight,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET as u32,
                        0,
                        0,
                        CLEARTYPE_QUALITY as u32,
                        0,
                        wide("Segoe UI").as_ptr(),
                    );
                    let prev = SelectObject(dc, font);
                    SetTextColor(dc, ink);
                    DrawTextW(
                        dc,
                        wide(s).as_ptr(),
                        -1,
                        &mut rect,
                        DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS | flags,
                    );
                    SelectObject(dc, prev);
                    DeleteObject(font);
                };
                let close = if en {
                    RECT { left: edge, ..area }
                } else {
                    RECT {
                        right: edge,
                        ..area
                    }
                };
                text("×", close, 21, 400, 0x00ddd6ce, DT_CENTER);
                let body = RECT {
                    left: if en { px(17) } else { edge },
                    right: if en { edge } else { area.right - px(17) },
                    ..area
                };
                let flags = if en {
                    DT_LEFT
                } else {
                    DT_RIGHT | DT_RTLREADING
                };
                text(
                    &format!("GameDock  {}", window_title(h)),
                    RECT {
                        top: px(9),
                        bottom: px(35),
                        ..body
                    },
                    16,
                    600,
                    0x00fcda99,
                    if en { DT_LEFT } else { DT_RIGHT },
                );
                text(
                    if en {
                        "Update available · Open About"
                    } else {
                        "يتوفر تحديث جديد · افتح «عن التطبيق»"
                    },
                    RECT {
                        top: px(34),
                        bottom: px(65),
                        ..body
                    },
                    14,
                    400,
                    0x00f8f4f1,
                    flags,
                );
                EndPaint(h, &ps);
                0
            }
            WM_LBUTTONUP | WM_CLOSE | WM_TIMER => {
                KillTimer(h, 1);
                ShowWindow(h, SW_HIDE);
                let x = l as i16 as i32;
                if msg == WM_LBUTTONUP && (if en { x < edge } else { x >= edge }) {
                    post(OPEN_ABOUT);
                }
                post(TRIGGER);
                0
            }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}
// Exercise WinRT on a dedicated STA outside the parallel GDI test harness.
// Do not register an app ID or dispatch test notifications to the user.
pub fn check_toasts() -> bool {
    unsafe {
        if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return false;
        }
        let ok = [(true, "New version available"), (false, "إصدار جديد متاح")]
            .into_iter()
            .all(|(en, expected)| {
                notification(env!("CARGO_PKG_VERSION"), en, false)
                    .and_then(|n| n.Content())
                    .and_then(|c| c.GetXml())
                    .is_ok_and(|xml| {
                        let s = xml.to_string();
                        s.contains(expected)
                            && s.contains(env!("CARGO_PKG_VERSION"))
                            && s.contains("activationType")
                            && notification("", en, true)
                                .is_ok_and(|t| t.Tag().is_ok_and(|v| v == "test"))
                    })
            });
        CoUninitialize();
        ok
    }
}
pub fn later() {
    if let State::Available(tag) = status() {
        bridge::string("DeferredUpdate", &tag);
        post(NEW_VERSION)
    }
}
fn request(kind: Request) {
    let started = Instant::now();
    let start = UPDATER.lock().unwrap().begin(kind, started);
    if !matches!(kind, Request::Scheduled) {
        panel::changed();
    }
    if !start {
        return;
    }
    thread::spawn(move || {
        let result = latest();
        let installer = UPDATER.lock().unwrap().complete(result, started);
        if let Some(build) = installer {
            if apply(build).is_some() {
                return;
            }
            UPDATER.lock().unwrap().state = State::Failed(Failure::Install);
        }
        panel::changed();
        post(NEW_VERSION);
    });
}
pub fn install() {
    request(Request::Install)
}
pub fn auto() {
    if !preference("CheckUpdatesAtStartup", true) {
        return;
    }
    static REGISTERED: AtomicBool = AtomicBool::new(false);
    if !REGISTERED.load(Ordering::Acquire)
        && let Ok((key, _)) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .create_subkey(format!(r"Software\Classes\AppUserModelId\{APP_ID}"))
        && key.set_value("ShowInSettings", &1u32).is_ok()
        && key.set_value("DisplayName", &"GameDock").is_ok()
    {
        REGISTERED.store(true, Ordering::Release);
    }
    request(Request::Scheduled)
}
pub fn manual() {
    request(Request::Manual)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn newer(patch: u32) -> Build {
        let [major, minor, current] = version(env!("CARGO_PKG_VERSION")).unwrap();
        Build {
            tag: format!("{major}.{minor}.{}", current + patch),
            path: String::new(),
            len: 0,
            hash: String::new(),
        }
    }

    #[test]
    fn manual_click_joins_scheduled_check_and_gets_result() {
        let mut u = Updater::default();
        let now = Instant::now();
        assert!(u.begin(Request::Scheduled, now));
        assert!(!u.begin(Request::Manual, now));
        assert_eq!(u.state, State::Checking);
        assert!(!u.begin(Request::Scheduled, now));
        assert!(u.complete(Ok(newer(0)), now).is_none());
        assert_eq!(u.state, State::Current);
        assert!(!u.begin(Request::Scheduled, now + Duration::from_secs(1799)));
        assert!(u.begin(Request::Scheduled, now + Duration::from_secs(1800)));
    }

    #[test]
    fn offline_checks_back_off_and_manual_success_resets_delay() {
        let mut u = Updater::default();
        let mut now = Instant::now();
        for minutes in [5, 10, 20, 40, 60, 60] {
            assert!(u.begin(Request::Scheduled, now));
            u.complete(Err(Failure::Connection), now);
            assert_eq!(u.state, State::Idle);
            now += Duration::from_secs(minutes * 60);
            assert_eq!(u.next_auto, Some(now));
        }
        assert!(u.begin(Request::Manual, now));
        u.complete(Err(Failure::Busy), now);
        assert_eq!(u.state, State::Failed(Failure::Busy));
        assert!(!u.begin(Request::Scheduled, now + Duration::from_secs(3599)));
        assert!(u.begin(Request::Manual, now));
        u.complete(Ok(newer(1)), now);
        assert_eq!(u.failures, 0);
        assert_eq!(u.state, State::Available(newer(1).tag));
    }

    #[test]
    fn automatic_failure_keeps_known_release_and_install_needs_exact_consent() {
        let mut u = Updater {
            state: State::Available(newer(1).tag),
            ..Default::default()
        };
        let now = Instant::now();
        assert!(u.begin(Request::Scheduled, now));
        u.complete(Err(Failure::Connection), now);
        assert_eq!(u.state, State::Available(newer(1).tag));
        assert!(u.begin(Request::Scheduled, now + Duration::from_secs(300)));
        assert!(!u.begin(Request::Install, now));
        assert!(!u.begin(Request::Manual, now));
        assert!(u.complete(Ok(newer(2)), now).is_none());
        assert_eq!(u.state, State::Available(newer(2).tag));
        assert!(u.begin(Request::Install, now));
        assert_eq!(u.complete(Ok(newer(2)), now).unwrap().tag, newer(2).tag);
        assert!(!u.begin(Request::Manual, now));
    }

    #[test]
    fn a_check_alone_never_starts_an_install() {
        let mut u = Updater::default();
        let now = Instant::now();
        for request in [Request::Manual, Request::Scheduled] {
            assert!(u.begin(request, now + Duration::from_secs(1800)));
            assert!(u.complete(Ok(newer(1)), now).is_none());
            assert_eq!(u.state, State::Available(newer(1).tag));
        }
        assert!(u.begin(Request::Install, now));
        assert!(u.complete(Err(Failure::Invalid), now).is_none());
        assert_eq!(u.state, State::Failed(Failure::Invalid));
    }

    #[test]
    fn automatic_check_requires_stable_release_and_matching_installer() {
        let mut next = version(env!("CARGO_PKG_VERSION")).unwrap();
        next[2] += 1;
        let tag = format!("{}.{}.{}", next[0], next[1], next[2]);
        let name = format!("GameDock-Setup-{tag}.exe");
        let release = serde_json::json!({
            "tag_name": format!("v{tag}"), "draft": false, "prerelease": false,
            "assets": [{
                "name": name, "size": 100000,
                "digest": format!("sha256:{}", "a".repeat(64)),
                "browser_download_url": format!("https://github.com/bakR012/GameDock/releases/download/v{tag}/{name}")
            }]
        });
        let parsed = parse_release(release.to_string().as_bytes()).unwrap();
        assert_eq!(parsed.tag, tag);
        assert!(version(&parsed.tag) > version(env!("CARGO_PKG_VERSION")));
        for flag in ["draft", "prerelease"] {
            let mut invalid = release.clone();
            invalid[flag] = true.into();
            assert!(parse_release(invalid.to_string().as_bytes()).is_none());
        }
        for field in ["name", "size", "digest", "browser_download_url"] {
            let mut invalid = release.clone();
            invalid["assets"][0][field] = "wrong".into();
            assert!(parse_release(invalid.to_string().as_bytes()).is_none());
        }
    }
    #[test]
    fn notice_stays_inside_work_area_on_every_edge() {
        let work = RECT {
            left: -1920,
            right: 0,
            top: -220,
            bottom: 820,
        };
        for dpi in [96, 144, 192, 288] {
            for [left, top, right, bottom] in [
                [-1900, -220, -1200, -150],
                [-900, 750, -200, 820],
                [-1920, -100, -1850, 600],
                [-70, 20, 0, 720],
            ] {
                let r = notice_rect(
                    RECT {
                        left,
                        top,
                        right,
                        bottom,
                    },
                    work,
                    dpi,
                );
                assert!(r.left >= work.left && r.right <= work.right);
                assert!(r.top >= work.top && r.bottom <= work.bottom);
                assert!(r.bottom <= top || r.top >= bottom || r.right <= left || r.left >= right);
            }
        }
    }
    #[test]
    fn fallback_is_a_non_activating_tool_window_and_expires() {
        unsafe {
            for en in [false, true] {
                let h = create_notice(
                    "1.16.2",
                    en,
                    RECT {
                        left: -12000,
                        top: -12000,
                        right: -11674,
                        bottom: -11924,
                    },
                );
                assert!(!h.is_null());
                assert_ne!(IsWindowVisible(h), 0);
                let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                assert_eq!(ex & WS_EX_APPWINDOW, 0);
                assert_ne!(ex & WS_EX_TOOLWINDOW, 0);
                assert_ne!(ex & WS_EX_NOACTIVATE, 0);
                assert_eq!(ex & WS_EX_RTLREADING == 0, en);
                assert_ne!(GetForegroundWindow(), h);
                assert_eq!(
                    SendMessageW(h, WM_MOUSEACTIVATE, 0, 0),
                    MA_NOACTIVATE as isize
                );
                SendMessageW(h, WM_TIMER, 1, 0);
                assert_eq!(IsWindowVisible(h), 0);
                DestroyWindow(h);
            }
        }
    }
    #[test]
    fn strict_version() {
        for v in [
            "1.2",
            "1.2.3.4",
            "1.2.3/xx",
            "1.2.03",
            "1.2.3-beta",
            "v1.2.3",
        ] {
            assert_eq!(version(v), None)
        }
        assert!(version("1.16.2") > version("1.15.7"));
    }
}
