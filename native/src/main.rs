#![windows_subsystem = "windows"]
mod artwork;
mod bar;

mod bridge;
mod brightness;
mod counter;
mod dialog_style;
mod frameview;
mod grant_public;
mod issuer;
mod language;
mod library;
mod license;
mod license_net;
mod metrics;
mod panel;
mod performance_access;
mod steam;
mod themes;
mod trace;
mod update;
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{Storage::FileSystem::*, UI::Input::KeyboardAndMouse::*};

use library::{Game, PAGE};
use std::{
    cell::RefCell,
    env,
    fs::OpenOptions,
    io::Write,
    mem::{size_of, zeroed},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::atomic::{AtomicPtr, Ordering},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{Com::*, LibraryLoader::*, ProcessStatus::*, Registry::*, Threading::*},
    UI::{Accessibility::*, HiDpi::*, Shell::*, WindowsAndMessaging::*},
};

const TRAY: u32 = WM_APP + 1;
// Every display hosts a non-activating tool window for the lifetime of the dock.
// Never promote a dock to an app window when restoring older settings.
const DOCK_EX_STYLE: u32 = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
const FOCUS: u32 = WM_APP + 2;
const EVENT: u32 = WM_APP + 3;
const OPEN: usize = 100;
const EXIT: usize = 101;
const RESTART: usize = 102;
const MENU: usize = 103;
const RESCAN: usize = 105;
const REFIT: usize = 107;
const PREV: usize = 108;
const NEXT: usize = 109;
static EXPIRY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static DOCK: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn dock() -> HWND {
    DOCK.load(Ordering::Relaxed)
}
fn post(id: usize) {
    unsafe {
        PostMessageW(dock(), EVENT, id, 0);
    }
}
fn reg_string(sub: &str, val: &str) -> Option<String> {
    let mut data = [0u16; 2048];
    let mut bytes = size_of_val(&data) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(sub).as_ptr(),
            wide(val).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    (rc == 0 && bytes >= 2).then(|| String::from_utf16_lossy(&data[..(bytes as usize / 2) - 1]))
}
fn system_value(sub: &str, name: &str, default: u32) -> u32 {
    let mut d = default;
    let mut n = 4;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(sub).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut d as *mut u32).cast(),
            &mut n,
        )
    };
    if rc == 0 { d } else { default }
}
fn setting(name: &str, default: u32) -> u32 {
    system_value(r"Software\GameDock", name, default)
}
fn preference(name: &str, default: bool) -> bool {
    setting(name, u32::from(default)) != 0
}
fn process_path(window: HWND) -> Option<PathBuf> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if pid == 0 || pid == GetCurrentProcessId() {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut data = [0u16; 4096];
        let mut len = data.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, data.as_mut_ptr(), &mut len);
        CloseHandle(h);
        (ok != 0).then(|| PathBuf::from(String::from_utf16_lossy(&data[..len as usize])))
    }
}

// Game Mode only needs to know whether the foreground window belongs to a game.
// Cache the decision, not a history of foreground windows or their titles.
#[derive(Default)]
struct GameFocus {
    window: HWND,
    pid: u32,
    frame_host: bool,
    java: bool,
    profile: String,
    shell: bool,
    game: bool,
}
fn window_title(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}
impl GameFocus {
    // Packaged games can render in a child window owned by a different
    // process. Keep placement tied to the top-level window.
    fn render_pid(&self) -> u32 {
        if self.frame_host {
            unsafe {
                let child = FindWindowExW(
                    self.window,
                    null_mut(),
                    wide("Windows.UI.Core.CoreWindow").as_ptr(),
                    null(),
                );
                let mut render = 0;
                if !child.is_null()
                    && GetWindowThreadProcessId(child, &mut render) != 0
                    && render != 0
                    && render != std::process::id()
                {
                    return render;
                }
            }
        }
        self.pid
    }
    fn playing(&mut self, games: &[Game]) -> bool {
        let h = unsafe { GetForegroundWindow() };
        if h.is_null() {
            return self.game;
        }
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(h, &mut pid);
        }
        if self.window != h || self.pid != pid {
            self.window = h;
            self.pid = pid;
            self.java = false;
            self.profile.clear();
            self.shell = false;
            self.frame_host = false;
            self.game = if let Some(path) = process_path(h) {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                self.profile = counter::position::for_path(&path, &name);
                self.frame_host = name == "applicationframehost.exe";
                self.shell = matches!(
                    name.as_str(),
                    "explorer.exe" | "shellexperiencehost.exe" | "dwm.exe"
                );
                self.java = matches!(name.as_str(), "java.exe" | "javaw.exe");
                library::known_game(&path, games)
                    || name.ends_with("-win64-shipping.exe")
                    || self.profile == "aion2.exe"
            } else {
                let mut class = [0u16; 80];
                let n = unsafe { GetClassNameW(h, class.as_mut_ptr(), class.len() as i32) };
                String::from_utf16_lossy(&class[..n.max(0) as usize]) == "RiotWindowClass"
                    && matches!(
                        window_title(h).as_str(),
                        "League of Legends (TM) Client" | "League of Legends"
                    )
            };
        }
        if self.java {
            self.game = window_title(h).starts_with("Minecraft");
            if self.game && self.profile != "minecraft-java" {
                self.profile = "minecraft-java".into()
            }
            if !self.game && self.profile == "minecraft-java" {
                self.profile.clear()
            }
        } else if self.game && self.profile.is_empty() {
            self.profile = "league of legends.exe".into();
        }
        self.game
    }
}
struct Icon(HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DestroyIcon(self.0);
            }
        }
    }
}
fn icon(path: &str) -> Option<Icon> {
    unsafe {
        let mut info: SHFILEINFOW = zeroed();
        let n = SHGetFileInfoW(
            wide(path).as_ptr(),
            0,
            &mut info,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_LARGEICON,
        );
        if n != 0 && matches!(bridge::ext(Path::new(path)).as_str(), "lnk" | "url") {
            // The generic document image is not the tile artwork of a missing application.
            let mut generic: SHFILEINFOW = zeroed();
            if SHGetFileInfoW(
                wide("GameDockIcon.gdunknown").as_ptr(),
                FILE_ATTRIBUTE_NORMAL,
                &mut generic,
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_SYSICONINDEX | SHGFI_USEFILEATTRIBUTES,
            ) != 0
                && info.iIcon == generic.iIcon
            {
                return None;
            }
        }
        if n != 0 {
            info.hIcon = windows_sys::Win32::UI::Controls::ImageList_GetIcon(n as _, info.iIcon, 0);
        }
        if n == 0 || info.hIcon.is_null() {
            None
        } else {
            Some(Icon(info.hIcon))
        }
    }
}
unsafe extern "system" fn focus_event(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    unsafe {
        PostMessageW(dock(), FOCUS, 0, 0);
    }
}
fn tray(brand: HICON, action: u32) -> bool {
    unsafe {
        let mut data: NOTIFYICONDATAW = zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = dock();
        data.hIcon = brand;
        data.uID = 1;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = TRAY;
        let en = preference("English", false);
        let tip = wide(if update::notify() {
            if en {
                "GameDock — Update available"
            } else {
                "GameDock — تحديث متاح"
            }
        } else if en {
            "GameDock — Settings"
        } else {
            "GameDock — الإعدادات"
        });
        data.szTip[..tip.len()].copy_from_slice(&tip);
        Shell_NotifyIconW(action, &data) != 0
    }
}
fn menu(en: bool) {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(
            menu,
            MF_STRING,
            RESTART,
            wide(if en {
                "Restart GameDock"
            } else {
                "إعادة تشغيل GameDock"
            })
            .as_ptr(),
        );
        AppendMenuW(
            menu,
            MF_STRING,
            EXIT,
            wide(if en {
                "Exit GameDock"
            } else {
                "خروج من GameDock"
            })
            .as_ptr(),
        );
        SetForegroundWindow(dock());
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            0,
            dock(),
            null(),
        );
        DestroyMenu(menu);
        if cmd > 0 {
            post(cmd as usize)
        }
        PostMessageW(dock(), WM_NULL, 0, 0);
    }
}
fn hidden(mode: bool, known: bool, same_screen: bool) -> bool {
    mode && known && same_screen
}
fn bytes() -> Option<PROCESS_MEMORY_COUNTERS_EX2> {
    unsafe {
        let mut info: PROCESS_MEMORY_COUNTERS_EX2 = zeroed();
        info.cb = size_of_val(&info) as u32;
        if GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&mut info as *mut PROCESS_MEMORY_COUNTERS_EX2).cast(),
            info.cb,
        ) == 0
        {
            return None;
        }
        Some(info)
    }
}

const DOWN: usize = 200;
const UP: usize = 201;
const ALT: usize = 202;
const HOVER: usize = 203;
const LEAVE: usize = 204;
const DROP: usize = 205;
const CANCEL_DRAG: usize = 206;

const LOADED: usize = 207;

const TRIGGER: usize = 209;
const TIMER: usize = 210;

unsafe extern "system" fn window_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let action = match msg {
            WM_MOUSEMOVE => HOVER,
            0x02a3 => LEAVE,
            WM_LBUTTONDOWN => {
                SetCapture(h);
                // A non-activating tool window may stop receiving mouse messages
                // outside its bounds. Poll only for the lifetime of this press.
                SetTimer(h, 61, 16, None);
                DOWN
            }
            WM_TIMER if w == 61 => {
                let mut pt = POINT::default();
                if GetCapture() != h
                    || GetCursorPos(&mut pt) == 0
                    || ScreenToClient(h, &mut pt) == 0
                {
                    KillTimer(h, 61);
                    if GetCapture() == h {
                        ReleaseCapture();
                    }
                    return 0;
                }
                let coord = (pt.x as u16 as usize | ((pt.y as u16 as usize) << 16)) as isize;
                let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
                    VK_RBUTTON
                } else {
                    VK_LBUTTON
                };
                if GetAsyncKeyState(button as i32) >= 0 {
                    KillTimer(h, 61);
                    PostMessageW(h, EVENT, UP, coord);
                    ReleaseCapture();
                } else {
                    let mut r = RECT::default();
                    GetClientRect(h, &mut r);
                    if PtInRect(&r, pt) == 0 {
                        PostMessageW(h, EVENT, HOVER, coord);
                    }
                }
                return 0;
            }
            WM_LBUTTONUP => {
                KillTimer(h, 61);
                // Releasing capture synchronously sends WM_CAPTURECHANGED.
                // Queue the completed drop before the cancellation signal.
                PostMessageW(h, EVENT, UP, l);
                ReleaseCapture();
                return 0;
            }
            WM_CAPTURECHANGED => {
                KillTimer(h, 61);
                CANCEL_DRAG
            }
            WM_CANCELMODE => {
                if GetCapture() == h {
                    ReleaseCapture();
                }
                CANCEL_DRAG
            }
            WM_RBUTTONUP => ALT,
            WM_MOUSEWHEEL => {
                if (w as i32 >> 16) < 0 {
                    NEXT
                } else {
                    PREV
                }
            }
            WM_DROPFILES => DROP,
            WM_CLOSE => EXIT,
            WM_POWERBROADCAST if matches!(w, 7 | 18) => {
                if h == dock() {
                    brightness::resume();
                }
                return 1;
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED | WM_THEMECHANGED => {
                if h == dock() && msg == WM_DISPLAYCHANGE {
                    brightness::resume();
                }
                REFIT
            }
            TRAY => match l as u32 {
                NIN_BALLOONUSERCLICK => OPEN_ABOUT,
                WM_LBUTTONUP => OPEN,
                WM_RBUTTONUP => MENU,
                _ => return 0,
            },
            _ => return DefWindowProcW(h, msg, w, l),
        };
        PostMessageW(
            h,
            EVENT,
            action,
            if action == DROP {
                w as isize
            } else if action == NEXT || action == PREV {
                (w as i32 >> 16) as isize
            } else {
                l
            },
        );
        0
    }
}
fn watch(paths: &[String]) -> Vec<HANDLE> {
    paths
        .iter()
        .filter_map(|s| {
            let handle = unsafe {
                FindFirstChangeNotificationW(
                    wide(s).as_ptr(),
                    0,
                    FILE_NOTIFY_CHANGE_FILE_NAME
                        | FILE_NOTIFY_CHANGE_DIR_NAME
                        | FILE_NOTIFY_CHANGE_LAST_WRITE,
                )
            };
            (handle != INVALID_HANDLE_VALUE && !handle.is_null()).then_some(handle)
        })
        .take(60)
        .collect()
}
fn clear_watch(handles: &mut Vec<HANDLE>) {
    for handle in handles.drain(..) {
        unsafe {
            FindCloseChangeNotification(handle);
        }
    }
}
fn benchmark(bar: &mut bar::Bar, library: &bridge::Library, check: bool) {
    bar.fit(library, true);
    unsafe {
        ShowWindow(dock(), SW_SHOWNOACTIVATE);
    }
    let mut report = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open("native-metrics.csv")
        .expect("fresh benchmark folder");
    writeln!(
        report,
        "state,second,residentPrivateBytes,privateBytes,workingSetBytes,pageFaults"
    )
    .unwrap();
    let period = if check { 1 } else { 20 };
    let mut meter = counter::Counter::default();
    for second in 1..=3 * period {
        let phase = (second - 1) / period;
        let state = ["standard", "performance", "hidden"][phase];
        if phase == 1 {
            meter.bench_sensors();
        }
        if second == 2 * period + 1 {
            meter = counter::Counter::default();
            unsafe {
                ShowWindow(dock(), SW_HIDE);
            }
        }
        let until = Instant::now() + Duration::from_millis(if check { 80 } else { 1000 });
        while Instant::now() < until {
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        let i = bytes().unwrap();
        writeln!(
            report,
            "{state},{second},{},{},{},{}",
            i.PrivateWorkingSetSize, i.PrivateUsage, i.WorkingSetSize, i.PageFaultCount
        )
        .unwrap();
    }
}
const APPLY: usize = 300;
const RELOAD: usize = 301;
const NEW_VERSION: usize = 302;
const OPEN_ABOUT: usize = WM_APP as usize + 800;
const HUD_CONFIG: usize = 303;
const HUD_READING: usize = 304;
const SNAP_DOCK: usize = 305;
fn file_drop(handle: HDROP) {
    unsafe {
        let mut failed = false;
        for i in 0..DragQueryFileW(handle, u32::MAX, null_mut(), 0).min(100) {
            let n = DragQueryFileW(handle, i, null_mut(), 0);
            let mut b = vec![0u16; n as usize + 1];
            DragQueryFileW(handle, i, b.as_mut_ptr(), n + 1);
            let p = PathBuf::from(String::from_utf16_lossy(&b[..n as usize]));
            if p.extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("gdtheme"))
            {
                if let Some(id) = themes::import(&p) {
                    bridge::set("DockScene", id);
                    post(APPLY);
                } else {
                    panel::alert(dock(), "This theme is damaged or unsigned.")
                }
            } else {
                failed |= bridge::pin(&p).is_err();
            }
        }
        DragFinish(handle);
        if failed {
            panel::alert(
                dock(),
                if preference("English", false) {
                    "Some items could not be added. The originals are unchanged."
                } else {
                    "تعذّرت إضافة بعض العناصر. الملفات الأصلية لم تتغير."
                },
            )
        }
        post(RESCAN);
    }
}
#[derive(Clone)]
pub struct Screen {
    pub name: String,
    pub area: RECT,
    pub bounds: RECT,
    pub primary: bool,
}
pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, ctx: LPARAM) -> i32 {
        unsafe {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(m, &mut info.monitorInfo) != 0 {
                let name = String::from_utf16_lossy(
                    &info.szDevice[..info.szDevice.iter().position(|c| *c == 0).unwrap_or(32)],
                );
                (*(ctx as *mut Vec<Screen>)).push(Screen {
                    name,
                    area: info.monitorInfo.rcWork,
                    bounds: info.monitorInfo.rcMonitor,
                    primary: info.monitorInfo.dwFlags & 1 != 0,
                });
            }
            1
        }
    }
    let mut out: Vec<Screen> = vec![];
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(add),
            (&mut out as *mut Vec<Screen>) as isize,
        );
    }
    out.sort_by_key(|s| !s.primary);
    out
}
fn present(bars: &[bar::Bar], mode: bool, game: bool) -> bool {
    unsafe {
        let mut visible = false;
        for b in bars {
            let same = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST)
                == MonitorFromWindow(b.hwnd, MONITOR_DEFAULTTONEAREST);
            let hide =
                hidden(mode, game, same) || counter::position::MOVING_DOCK.load(Ordering::Acquire);
            visible |= !hide;
            if hide == (IsWindowVisible(b.hwnd) != 0) {
                ShowWindow(b.hwnd, if hide { SW_HIDE } else { SW_SHOWNOACTIVATE });
            }
        }
        visible
    }
}
fn place(bars: &mut Vec<bar::Bar>, data: &bridge::Library, probe: bool) {
    let mut list = screens();
    let choice = reg_string(bridge::PREFS, "Display").unwrap_or_default();
    if choice != "all" || probe {
        if let Some(i) = list.iter().position(|s| s.name == choice) {
            list.swap(0, i);
        }
        list.truncate(1);
    }
    if probe && let Some(first) = list.first().cloned() {
        // Exercise a secondary dock offscreen even on a single-monitor test host.
        list.push(first);
    }
    let (skin, ends) = themes::owned(setting("DockScene", 0)).unwrap_or_default();
    let skin = std::rc::Rc::new(skin);
    EXPIRY.store(ends, Ordering::Relaxed);
    unsafe {
        if !dock().is_null() {
            if ends == 0 {
                KillTimer(dock(), 52);
            } else {
                SetTimer(dock(), 52, 15000, None);
            }
        }
    }
    unsafe {
        while bars.len() > list.len().max(1) {
            if let Some(b) = bars.pop() {
                DestroyWindow(b.hwnd);
            }
        }
        for (i, m) in list.iter().enumerate() {
            if i >= bars.len() {
                let hwnd = CreateWindowExW(
                    DOCK_EX_STYLE,
                    wide("GameDock.Host.14").as_ptr(),
                    wide("GameDock").as_ptr(),
                    WS_POPUP,
                    -12000,
                    -12000,
                    100,
                    48,
                    null_mut(),
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                );
                if hwnd.is_null() {
                    break;
                }
                DragAcceptFiles(hwnd, 1);
                let mut b = bar::Bar::default();
                b.hwnd = hwnd;
                bars.push(b);
            }
            bars[i].area = Some(m.area);
            bars[i].bounds = m.bounds;
        }
        for b in bars.iter_mut() {
            b.skin = skin.clone();
            b.fit(data, probe);
        }
        if !probe {
            sync_rustyfiles(bars);
        }
    }
}
// Discover late starts on existing focus and layout events. Only a running
// RustyFiles dock needs a timer for auto-hide and size changes.
fn sync_rustyfiles(bars: &mut [bar::Bar]) {
    unsafe {
        if bar::Bar::refresh_bottom(bars) {
            SetTimer(dock(), 53, 1000, None);
        } else {
            KillTimer(dock(), 53);
        }
    }
}
fn over_desktop(pt: POINT) -> bool {
    unsafe {
        let root = GetAncestor(WindowFromPoint(pt), GA_ROOT);
        if root.is_null() {
            return false;
        }
        if root == GetShellWindow()
            || !FindWindowExW(root, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null()).is_null()
        {
            return true;
        }
        let mut buf = [0u16; 64];
        let n = GetClassNameW(root, buf.as_mut_ptr(), 64);
        matches!(
            String::from_utf16_lossy(&buf[..n as usize]).as_str(),
            "Progman" | "WorkerW"
        )
    }
}
fn return_shortcut(hwnd: HWND, data: &bridge::Library, index: usize, screen: POINT, en: bool) {
    let Some(entry) = data.games.get(index) else {
        return;
    };
    if bridge::restore_to_desktop(entry, screen).is_ok() {
        data.hide(index);
        post(RELOAD);
    } else {
        panel::alert(
            hwnd,
            if en {
                "Could not create a desktop shortcut. The item is still on the dock."
            } else {
                "تعذّر إنشاء اختصار على سطح المكتب. بقي العنصر على الشريط."
            },
        );
    }
}

fn item_menu(window: HWND, data: &bridge::Library, index: usize, en: bool) {
    let e = &data.games[index];
    let automatic = preference("AutomaticGames", true);
    let pin = e.id.starts_with("pin:");
    let ext = bridge::ext(Path::new(&e.target));
    unsafe {
        let mut at = POINT::default();
        GetCursorPos(&mut at);
        let m = CreatePopupMenu();
        if m.is_null() {
            return;
        }
        let add = |id, a: &str, b: &str| {
            AppendMenuW(m, MF_STRING, id, wide(if en { a } else { b }).as_ptr());
        };
        if e.minecraft() {
            add(1, "Minecraft settings", "إعدادات Minecraft")
        } else {
            if (pin || !automatic || e.conflict.is_some()) && matches!(ext.as_str(), "lnk" | "url")
            {
                add(2, "Repair shortcut…", "إصلاح الاختصار…")
            }
            if !pin && (automatic || matches!(ext.as_str(), "exe" | "lnk" | "url")) {
                add(3, "Find game icon", "البحث عن أيقونة اللعبة");
                if artwork::override_on(e) {
                    add(4, "Use local icon", "استخدام الأيقونة المحلية")
                }
            }
            if automatic {
                add(5, "Add app or file…", "إضافة تطبيق أو ملف…")
            }
        }
        if e.conflict.is_none() {
            add(7, "Return to desktop", "إرجاع إلى سطح المكتب");
        }
        add(6, "Remove from dock", "إزالة من الشريط");
        SetForegroundWindow(window);
        let cmd = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | if en { 0 } else { TPM_LAYOUTRTL },
            at.x,
            at.y,
            0,
            window,
            null(),
        );
        DestroyMenu(m);
        match cmd {
            1 => panel::open(5),
            2 => repair(window, e, en),
            7 => return_shortcut(window, data, index, at, en),
            3 => {
                let game = e.clone();
                thread::spawn(move || {
                    if artwork::refresh(&game, true) {
                        post(RESCAN)
                    } else {
                        panel::alert(
                            null_mut(),
                            if en {
                                "No matching game icon was available. Try again later."
                            } else {
                                "ما لقينا صورة مطابقة الآن. جرّب لاحقًا."
                            },
                        )
                    }
                });
            }
            4 => {
                artwork::set_override(e, false);
                post(RESCAN)
            }
            5 => panel::pick_items(window),
            6 => {
                data.hide(index);
                post(RESCAN)
            }
            _ => {}
        }
    }
}
fn repair(h: HWND, e: &bridge::Entry, en: bool) {
    if let Some(p) = panel::choose(h, false) {
        if bridge::repair(Path::new(&e.target), &p).is_err() {
            panel::alert(
                h,
                if en {
                    "Could not repair the shortcut. For an Internet shortcut, select another .url file."
                } else {
                    "تعذّر إصلاح الاختصار. لاختصار إنترنت اختر ملف ‎.url آخر."
                },
            )
        } else {
            post(RELOAD)
        }
    }
}
fn acknowledge(token: &str) {
    if token.len() != 32 || !token.bytes().all(|c| c.is_ascii_hexdigit()) {
        return;
    }
    unsafe {
        let key = wide(&format!(r"Local\GameDock.Update.{token}.loaded"));
        let handle = OpenEventW(EVENT_MODIFY_STATE, 0, key.as_ptr());
        if !handle.is_null() {
            SetEvent(handle);
            CloseHandle(handle);
        }
    }
}
fn signal_scan(tx: &mpsc::Sender<std::io::Result<bridge::Library>>) {
    let sender = tx.clone();
    thread::spawn(move || {
        let _ = sender.send(bridge::Library::load());
        post(LOADED);
    });
}
fn system_ps() -> Option<std::process::Command> {
    use std::os::windows::process::CommandExt;
    let mut buf = [0u16; 512];
    let n = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    let dir = PathBuf::from(String::from_utf16(&buf[..n]).ok()?);
    let mut cmd = std::process::Command::new(dir.join(r"WindowsPowerShell\v1.0\powershell.exe"));
    cmd.current_dir(dir).creation_flags(0x08000000).args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
    ]);
    Some(cmd)
}
mod startup {
    use super::bridge::{Entry, Library};
    use sha2::{Digest, Sha256};
    use std::{
        fs,
        io::{self, Read, Write},
    };
    pub type Key = [u8; 32];
    const SIZE: usize = 32 + 4096;
    const LIMIT: usize = 24;
    pub fn key(e: &Entry) -> Key {
        let mut h = Sha256::new();
        for s in [&e.id, &e.name, &e.target, &e.args, &e.proof, &e.app_id] {
            h.update((s.len() as u64).to_le_bytes());
            h.update(s.as_bytes());
        }
        h.finalize().into()
    }
    pub fn resolve(entries: &[Entry], wanted: Key) -> Option<&Entry> {
        entries
            .iter()
            .find(|e| e.conflict.is_none() && key(e) == wanted)
    }
    // Pixels only. A click must resolve against the live library before it can launch.
    fn encode(entries: &[Entry]) -> Vec<u8> {
        let mut buf = Vec::with_capacity(32 + SIZE * entries.len().min(LIMIT));
        for e in entries.iter().take(LIMIT) {
            buf.extend(key(e));
            if e.image.len() == 4096 {
                buf.extend_from_slice(&e.image)
            } else {
                let mut pix = super::bridge::initial(&e.name);
                pix.resize(4096, 0);
                buf.extend(pix);
            }
        }
        buf.extend(Sha256::digest(&buf));
        buf
    }
    fn decode(bytes: &[u8]) -> Option<(Library, Vec<Key>)> {
        let (body, sum) = bytes.split_at_checked(bytes.len().checked_sub(32)?)?;
        if body.is_empty()
            || body.len() > LIMIT * SIZE
            || !body.len().is_multiple_of(SIZE)
            || &Sha256::digest(body)[..] != sum
        {
            return None;
        }
        let mut data = Library::default();
        let mut keys = vec![];
        for record in body.as_chunks::<SIZE>().0 {
            keys.push(record[..32].try_into().ok()?);
            data.games.push(Entry {
                image: record[32..].to_vec(),
                ..Default::default()
            });
        }
        Some((data, keys))
    }
    fn read() -> Option<Vec<u8>> {
        let root = super::bridge::root();
        if !root.is_absolute() {
            return None;
        }
        let mut bytes = vec![];
        fs::File::open(root.join("dock-preview-v1.bin"))
            .ok()?
            .take((SIZE * LIMIT + 33) as u64)
            .read_to_end(&mut bytes)
            .ok()?;
        Some(bytes)
    }
    pub fn load(probe: bool) -> Option<(Library, Vec<Key>)> {
        if probe {
            return decode(&encode(&vec![
                Entry {
                    image: vec![255; 4096],
                    ..Default::default()
                };
                12
            ]));
        }
        decode(&read()?)
    }
    pub fn save(entries: &[Entry]) -> io::Result<()> {
        let root = super::bridge::root();
        if !root.is_absolute() {
            return Ok(());
        }
        let path = root.join("dock-preview-v1.bin");
        if entries.is_empty() {
            return fs::remove_file(path);
        }
        let bytes = encode(entries);
        if read().as_ref() == Some(&bytes) {
            return Ok(());
        }
        fs::create_dir_all(&root)?;
        let tmp = root.join(format!("dock-preview-{}.tmp", std::process::id()));
        let mut f = fs::File::create_new(&tmp)?;
        let result = f.write_all(&bytes);
        drop(f);
        let result = result.and_then(|_| fs::rename(&tmp, path));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
    #[test]
    fn preview_never_supplies_launch_commands() {
        let mut e = Entry {
            target: "old.exe".into(),
            image: vec![123; 4096],
            ..Default::default()
        };
        let mut bytes = encode(&vec![e.clone(); 30]);
        let (data, keys) = decode(&bytes).unwrap();
        assert_eq!(keys.len(), LIMIT);
        assert!(data.games[0].target.is_empty());
        assert_eq!(data.games[0].image, e.image);
        assert!(resolve(&[Entry::default(), e.clone()], keys[0]).is_some());
        e.conflict = Some("duplicate".into());
        assert!(resolve(&[e.clone()], keys[0]).is_none());
        e.conflict = None;
        e.args = "different".into();
        assert!(resolve(&[e], keys[0]).is_none());
        bytes[0] ^= 1;
        assert!(decode(&bytes).is_none());
        assert!(decode(&bytes[..20]).is_none());
    }
}

fn main() {
    let started = Instant::now();
    // Delay-loaded Windows components must never be resolved from the working directory.
    if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) } == 0 {
        std::process::exit(29);
    }
    let args: Vec<_> = env::args().collect();
    let arg = args.get(1).map_or("", String::as_str);
    if arg == performance_access::ARG && args.len() == 2 {
        std::process::exit(performance_access::grant());
    }
    // No elevation or membership changes. Probe event access for this process only.
    if arg == "--check-frame-access" {
        let result = trace::probe();
        std::process::exit(result.err().unwrap_or(0) as i32);
    }
    if arg == "--check-performance" {
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        std::process::exit(if counter::check() { 0 } else { 35 })
    }
    if arg == "--check-notifications" {
        std::process::exit(if update::check_toasts() { 0 } else { 36 })
    }
    if arg == "--check-update" {
        std::process::exit(if update::check() { 0 } else { 18 })
    }
    if arg == "--test-pack" {
        let ok = args.get(2).is_some_and(|s| {
            themes::self_check(
                Path::new(s),
                args.get(3).and_then(|v| v.parse().ok()).unwrap_or_default(),
            )
        });
        std::process::exit(if ok { 0 } else { 14 })
    }
    if arg == "--test-activation" {
        std::process::exit(if license::check() { 0 } else { 24 })
    }
    if arg == "--test-panel" {
        panel::check();
        return;
    }
    let bench = matches!(arg, "--bench" | "--check" | "--bench-local");
    let probe = arg == "--check-host";
    let path = env::current_exe().expect("executable");
    unsafe {
        let key = wide(if bench || probe {
            r"Local\GameDock.Test.14"
        } else {
            r"Local\GameDock.FolderDock.1"
        });
        let mutex = CreateMutexW(null(), 0, key.as_ptr());
        if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            if arg == "--settings" {
                let host = FindWindowW(wide("GameDock.Host.14").as_ptr(), null());
                if !host.is_null() {
                    PostMessageW(host, EVENT, OPEN, 0);
                }
            }
            std::process::exit(1)
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        if !probe && !bench {
            let choice = language::current();
            if choice.first_run {
                bridge::set("English", u32::from(choice.english));
            }
            counter::position::migrate_dock();
            SetCurrentProcessExplicitAppUserModelID(wide(update::APP_ID).as_ptr());
        }
        let module = GetModuleHandleW(null());
        let class = wide("GameDock.Host.14");
        // MAKEINTRESOURCEW(1) is an integer resource ID, not a dereferenceable pointer.
        let custom = LoadIconW(module, std::ptr::without_provenance(1));
        let brand = if custom.is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            custom
        };
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: module,
            hIcon: brand,
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            std::process::exit(3)
        }
        let h = CreateWindowExW(
            DOCK_EX_STYLE,
            class.as_ptr(),
            wide("GameDock").as_ptr(),
            WS_POPUP,
            -12000,
            -12000,
            640,
            58,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if h.is_null() {
            std::process::exit(4)
        }
        DOCK.store(h, Ordering::Relaxed);
        let mut bar = bar::Bar::default();
        if bench {
            let mut data = bridge::Library::default();
            if arg == "--bench-local" {
                data = bridge::Library::load().expect("local snapshot");
            } else {
                for i in 0..PAGE {
                    data.games.push(bridge::Entry {
                        name: format!("Sample {i}"),
                        image: vec![255; 4096],
                        ..Default::default()
                    });
                }
            }
            benchmark(&mut bar, &data, arg == "--check");
            return;
        }
        let taskbar = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(focus_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        DragAcceptFiles(h, 1);
        let mut data = bridge::Library::default();
        let mut mode = !probe && preference("GameMode", true);
        let mut en = preference("English", false);
        let mut focus = GameFocus::default();
        let mut performance = counter::Counter::default();

        let mut watching = vec![];
        let mut ready = false;
        let mut active_tray = false;
        let mut notice = update::Notice::default();
        let mut pressed: Option<(i32, usize, POINT)> = None;
        let mut dragging = false;
        let mut dirty = false;
        let mut pending = true;
        let mut restart = false;
        let mut game = false;

        let mut bars = vec![bar];
        let mut updating = arg == "--update-ready";
        let (tx, rx) = mpsc::channel();
        // Poll only if Windows cannot provide foreground change notifications.
        if hook.is_null() {
            SetTimer(h, 1, 1500, None);
        }
        let mut animating = 0u32;
        // Resetting a Win32 timer for every pointer event can starve the next frame.
        let mut motion_clock = false;
        let start_motion = |active: &mut bool| {
            if !*active {
                *active = SetTimer(h, 8, 15, None) != 0;
            }
        };
        let mut orbit_x = 0;
        if probe {
            SetTimer(h, 6, 30000, None);
        } else {
            SetTimer(h, 4, 12000, None);
            if arg == "--settings" {
                post(OPEN)
            }
            if arg == "--update-failed" {
                panel::alert(
                    h,
                    if en {
                        "The update failed. The previous version was restored."
                    } else {
                        "تعذّر التحديث. تمت استعادة الإصدار السابق."
                    },
                )
            }
        }
        let mut check = false;
        signal_scan(&tx);
        let mut keys = Vec::new();
        let mut early_down = None;
        let mut queued = None;
        if let Some((preview, ids)) = startup::load(probe) {
            keys = ids;
            place(&mut bars, &preview, probe);
            for b in &bars {
                ShowWindow(b.hwnd, SW_SHOWNOACTIVATE);
            }
        }
        let first_paint = started.elapsed();
        if probe {
            if keys.len() != 12 || IsWindowVisible(h) == 0 {
                std::process::exit(27);
            }
        } else {
            brightness::start();
            performance.configure(h);
        }
        'events: loop {
            let index = MsgWaitForMultipleObjectsEx(
                watching.len() as u32,
                watching.as_ptr(),
                INFINITE,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
            if index == WAIT_FAILED {
                clear_watch(&mut watching)
            }
            if (index as usize) < watching.len() {
                if FindNextChangeNotification(watching[index as usize]) == 0 {
                    clear_watch(&mut watching)
                }
                SetTimer(h, 2, 850, None);
            }
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                let action = match msg.message {
                    WM_QUIT => break 'events,
                    WM_TIMER if msg.hwnd == h => match msg.wParam {
                        1 => TIMER,
                        53 => {
                            if !dragging
                                && pressed.is_none()
                                && !counter::position::MOVING_DOCK.load(Ordering::Acquire)
                                && bars.iter().any(|b| IsWindowVisible(b.hwnd) != 0)
                            {
                                sync_rustyfiles(&mut bars);
                            }
                            continue;
                        }
                        13 => {
                            focus.playing(&data.matches);
                            performance.tick(&focus);
                            continue;
                        }
                        52 => {
                            let end = EXPIRY.load(Ordering::Relaxed);
                            if end == 0 || license_net::now() < end {
                                continue;
                            }
                            KillTimer(h, 52);
                            panel::changed();
                            APPLY
                        }
                        2 => {
                            KillTimer(h, 2);
                            RESCAN
                        }
                        3 => {
                            for b in &mut bars {
                                if IsWindowVisible(b.hwnd) != 0 {
                                    if b.orbital() {
                                        if !motion_clock {
                                            b.orbit_step(&data);
                                        }
                                        continue;
                                    }
                                    b.step_reef();
                                    b.paint(&data)
                                }
                            }
                            continue;
                        }
                        8 => {
                            let mut running = false;
                            if dragging && GetAsyncKeyState(VK_ESCAPE as i32) < 0 {
                                pressed = None;
                                dragging = false;
                                for bar in &mut bars {
                                    bar.release_icon();
                                    bar.drag(None);
                                }
                                ReleaseCapture();
                            }
                            for bar in &mut bars {
                                if !bar.orbital() || IsWindowVisible(bar.hwnd) != 0 {
                                    running |= bar.tick(&data)
                                }
                            }
                            if !running && !dragging {
                                KillTimer(h, 8);
                                motion_clock = false;
                            }
                            continue;
                        }
                        4 => {
                            SetTimer(h, 4, 300000, None);
                            check = true;
                            TRIGGER
                        }
                        5 if probe => {
                            if !ready || IsWindowVisible(h) == 0 {
                                std::process::exit(10)
                            }
                            place(&mut bars, &data, true);
                            if bars.len() != 2 || bars[0].hwnd == bars[1].hwnd {
                                std::process::exit(25)
                            }
                            for bar in &bars {
                                ShowWindow(bar.hwnd, SW_HIDE);
                                ShowWindow(bar.hwnd, SW_SHOWNOACTIVATE);
                                let ex = GetWindowLongW(bar.hwnd, GWL_EXSTYLE) as u32;
                                if IsWindowVisible(bar.hwnd) == 0
                                    || ex & WS_EX_APPWINDOW != 0
                                    || ex & DOCK_EX_STYLE != DOCK_EX_STYLE
                                {
                                    std::process::exit(26)
                                }
                            }
                            break 'events;
                        }
                        6 if probe => std::process::exit(9),
                        61 => {
                            DispatchMessageW(&msg);
                            continue;
                        }
                        _ => continue,
                    },

                    EVENT => msg.wParam,
                    FOCUS if msg.hwnd == h => {
                        if !probe
                            && !dragging
                            && pressed.is_none()
                            && !counter::position::MOVING_DOCK.load(Ordering::Acquire)
                        {
                            sync_rustyfiles(&mut bars);
                        }
                        TRIGGER
                    }
                    x if x == taskbar && msg.hwnd == h => {
                        if active_tray {
                            tray(brand, NIM_ADD);
                        }
                        continue;
                    }
                    _ => {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                        continue;
                    }
                };
                let p = POINT {
                    x: msg.lParam as i16 as i32,
                    y: (msg.lParam >> 16) as i16 as i32,
                };
                let bar_idx = bars.iter().position(|b| b.hwnd == msg.hwnd).unwrap_or(0);
                let b = &mut bars[bar_idx];
                let at = b.hit(p);
                let item = b.first + at.max(0) as usize;
                if !ready && !keys.is_empty() {
                    match action {
                        DOWN => {
                            early_down = Some((msg.hwnd, at, item, p));
                            continue;
                        }
                        UP => {
                            if let Some((hwnd, start, from, point)) = early_down.take()
                                && hwnd == msg.hwnd
                                && start == at
                                && from == item
                                && point.x.abs_diff(p.x) < 6
                                && point.y.abs_diff(p.y) < 6
                            {
                                if at == -1 {
                                    panel::open(if b.orbital() { 3 } else { 0 })
                                } else if at >= 0
                                    && let Some(key) = keys.get(item)
                                {
                                    queued = Some((*key, Instant::now()));
                                }
                            }
                            continue;
                        }
                        CANCEL_DRAG => {
                            early_down = None;
                            continue;
                        }
                        NEXT | PREV | HOVER | LEAVE | ALT => continue,
                        _ => {}
                    }
                }
                match action {
                    TIMER | TRIGGER => {}
                    RESCAN | RELOAD => {
                        if pending || (game && ready && action == RESCAN) {
                            dirty = true;
                            continue;
                        }
                        dirty = false;
                        pending = true;
                        signal_scan(&tx);
                    }
                    LOADED => {
                        pending = false;
                        if let Ok(Ok(mut new)) = rx.try_recv() {
                            // A new scan can invalidate the source index.
                            pressed = None;
                            dragging = false;
                            new.update = data.update;
                            data = new;
                            early_down = None;
                            keys.clear();
                            focus = GameFocus::default();
                            game = focus.playing(&data.matches);
                            place(&mut bars, &data, probe);
                            present(&bars, mode, game);
                            if probe {
                                use std::io::Write;
                                let loaded = started.elapsed();
                                if let Ok(mut f) = std::fs::File::create_new("startup-timing.txt") {
                                    let _ = writeln!(
                                        f,
                                        "preview_us={} library_us={}",
                                        first_paint.as_micros(),
                                        loaded.as_micros()
                                    );
                                }
                            } else {
                                if let Some((key, when)) = queued.take()
                                    && when.elapsed() < Duration::from_secs(3)
                                    && let Some(entry) = startup::resolve(&data.games, key)
                                {
                                    bridge::launch(h, entry);
                                }
                                let _ = startup::save(&data.games);
                            }
                            counter::position::sync(&data);
                            if !probe && !game {
                                artwork::fill_missing(&data.games);
                            }
                            panel::changed();
                            ready = true;
                            clear_watch(&mut watching);
                            watching = watch(&data.watch);
                            if probe {
                                SetTimer(h, 5, 600, None);
                            }
                        } else if !ready {
                            std::process::exit(11)
                        }
                    }
                    HUD_CONFIG | HUD_READING => {
                        if !probe {
                            if action == HUD_CONFIG {
                                performance.configure(h);
                                focus.playing(&data.matches);
                            }
                            performance.tick(&focus);
                        }
                        continue;
                    }
                    SNAP_DOCK => {
                        counter::position::send_snapshot(&bars[0], &data, ready);
                    }
                    APPLY | REFIT => {
                        pressed = None;
                        dragging = false;
                        if !probe && action == REFIT {
                            performance.reset_display();
                        }
                        mode = !probe && preference("GameMode", true);
                        en = preference("English", false);
                        if active_tray {
                            tray(brand, NIM_MODIFY);
                        }
                        focus = GameFocus::default();
                        if ready {
                            place(&mut bars, &data, probe)
                        }
                    }
                    NEW_VERSION => {
                        data.update = update::notify();
                        if data.update {
                            update::announce()
                        }
                        if active_tray {
                            tray(brand, NIM_MODIFY);
                        }
                        for b in &bars {
                            b.paint(&data);
                        }
                    }
                    CANCEL_DRAG => {
                        if pressed.take().is_some() {
                            b.release_icon();
                            dragging = false;
                            b.drag(None);
                            b.hover_at(-2);
                            b.paint(&data);
                            start_motion(&mut motion_clock);
                        }
                        continue;
                    }
                    HOVER | LEAVE => {
                        if action == HOVER {
                            if data.update && !dragging && pressed.is_none() && b.hover == -2 {
                                notice.refresh(b.hwnd, true, game, en);
                            }
                            let mut tr = TRACKMOUSEEVENT {
                                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: msg.hwnd,
                                dwHoverTime: 0,
                            };
                            TrackMouseEvent(&mut tr);
                        }
                        if let Some((start, _, origin)) = pressed
                            && start < 0
                            && action == HOVER
                            && b.orbital()
                            && (dragging || (p.x - origin.x).abs() >= GetSystemMetrics(SM_CXDRAG))
                        {
                            dragging = true;
                            b.spin_orbit(p.x - orbit_x);
                            orbit_x = p.x;
                            SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
                            start_motion(&mut motion_clock);
                            continue;
                        }
                        if let Some((s, idx, origin)) = pressed
                            && s >= 0
                            && idx < data.games.len()
                            && action == HOVER
                            && (dragging
                                || (p.x - origin.x).abs() >= GetSystemMetrics(SM_CXDRAG)
                                || (p.y - origin.y).abs() >= GetSystemMetrics(SM_CYDRAG))
                        {
                            dragging = true;
                            b.drag_at(p, data.games.len());
                            SetCursor(LoadCursorW(null_mut(), IDC_SIZEALL));
                            start_motion(&mut motion_clock);
                        }
                        b.cursor_at((action == HOVER && !dragging).then_some(p));
                        if dragging {
                            b.release_icon();
                        }
                        let hover = if action == HOVER && !dragging { at } else { -2 };
                        if hover != b.hover && ready {
                            b.hover_at(hover);
                            if b.anim {
                                start_motion(&mut motion_clock);
                            } else {
                                b.paint(&data);
                            }
                        }
                        continue;
                    }
                    NEXT | PREV => {
                        b.scroll(&data, msg.lParam as i32);
                        start_motion(&mut motion_clock);
                        continue;
                    }
                    DOWN => {
                        dragging = false;
                        orbit_x = p.x;
                        b.push_icon(at);
                        if at >= 0 && !b.orbital() {
                            b.paint(&data);
                        }
                        pressed = Some((at, item, p));
                        continue;
                    }
                    UP => {
                        b.release_icon();
                        if let Some((start, from, origin)) = pressed.take() {
                            // Fast drags can cross the window without a single WM_MOUSEMOVE.
                            dragging |= start >= 0
                                && !b.drop_inside(p)
                                && ((p.x - origin.x).abs() >= GetSystemMetrics(SM_CXDRAG)
                                    || (p.y - origin.y).abs() >= GetSystemMetrics(SM_CYDRAG));
                            b.drag(None);
                            start_motion(&mut motion_clock);
                            if dragging && start < 0 && b.orbital() {
                                dragging = false;
                                b.align_orbit();
                                continue;
                            }
                            if dragging && start >= 0 {
                                dragging = false;
                                if GetAsyncKeyState(VK_ESCAPE as i32) < 0 {
                                    continue;
                                }
                                if b.drop_inside(p) {
                                    let gap = b.gap(p, data.games.len());
                                    let target = gap.saturating_sub((gap > from) as usize);
                                    if target != from {
                                        data.reorder(from, target);
                                        if !probe {
                                            let _ = startup::save(&data.games);
                                        }
                                        counter::position::sync(&data);
                                        for bar in &mut bars {
                                            bar.reordered(&data);
                                        }
                                    }
                                } else {
                                    let mut screen = p;
                                    if ClientToScreen(msg.hwnd, &mut screen) != 0
                                        && let Some(entry) = data.games.get(from)
                                    {
                                        // Replacement desktops do not necessarily expose Explorer's window classes.
                                        // Confirm an ambiguous drop rather than silently losing the user's item.
                                        let confirmed = over_desktop(screen) || {
                                            let question = if en {
                                                format!("Return {} to the desktop?", entry.name)
                                            } else {
                                                format!("إرجاع {} إلى سطح المكتب؟", entry.name)
                                            };
                                            MessageBoxW(
                                                h,
                                                wide(&question).as_ptr(),
                                                wide("GameDock").as_ptr(),
                                                MB_YESNO | MB_DEFBUTTON2,
                                            ) == IDYES
                                        };
                                        if confirmed {
                                            return_shortcut(h, &data, from, screen, en);
                                        }
                                    }
                                }
                            } else if start == at && at >= -1 {
                                if at >= 0 && data.games.is_empty() {
                                    if preference("AutomaticGames", true) {
                                        panel::pick_items(h)
                                    } else if let Some(folder) = bridge::folder() {
                                        panel::url(&bridge::path(&folder))
                                    } else {
                                        panel::open(1)
                                    }
                                } else if at == -1 {
                                    panel::open(if b.orbital() { 3 } else { 0 })
                                } else if let Some(entry) = data.games.get(item)
                                    && let Some(other) = entry.conflict.as_ref()
                                {
                                    let request = if en {
                                        format!(
                                            "{} points to the same launcher entry as {}. Choose a replacement shortcut?",
                                            entry.name, other
                                        )
                                    } else {
                                        format!(
                                            "اختصار {} يشغّل {}. هل تريد تحديد الاختصار الصحيح؟",
                                            entry.name, other
                                        )
                                    };
                                    if MessageBoxW(
                                        h,
                                        wide(&request).as_ptr(),
                                        wide("GameDock").as_ptr(),
                                        MB_YESNO,
                                    ) == IDYES
                                    {
                                        repair(h, entry, en)
                                    }
                                } else if let Some(entry) = data.games.get(item)
                                    && !bridge::launch(msg.hwnd, entry)
                                {
                                    if (!preference("AutomaticGames", true)
                                        || entry.id.starts_with("pin:"))
                                        && matches!(
                                            bridge::ext(Path::new(&entry.target)).as_str(),
                                            "lnk" | "url"
                                        )
                                        && MessageBoxW(
                                            h,
                                            wide(if en {
                                                "Cannot launch this shortcut. Repair it?"
                                            } else {
                                                "تعذّر تشغيل الاختصار. هل تريد إصلاحه؟"
                                            })
                                            .as_ptr(),
                                            wide("GameDock").as_ptr(),
                                            MB_YESNO,
                                        ) == IDYES
                                    {
                                        repair(h, entry, en)
                                    } else {
                                        panel::alert(
                                            h,
                                            if en {
                                                "Unable to launch. Check the game location."
                                            } else {
                                                "تعذر التشغيل. تحقق من موقع اللعبة."
                                            },
                                        )
                                    }
                                }
                            } else if start >= 0 && at >= 0 && !b.orbital() {
                                data.reorder(from, item);
                                if !probe {
                                    let _ = startup::save(&data.games);
                                }
                                counter::position::sync(&data);
                                for bar in &mut bars {
                                    bar.reordered(&data);
                                }
                            }
                        }
                    }
                    DROP => {
                        file_drop(msg.lParam as HDROP);
                        continue;
                    }
                    ALT => {
                        if at >= 0 && item < data.games.len() {
                            item_menu(msg.hwnd, &data, item, en)
                        } else if b.orbital() && at == -1 {
                            panel::open(3)
                        } else {
                            menu(en)
                        }
                    }
                    OPEN_ABOUT => panel::open(4),
                    OPEN => panel::open(0),
                    MENU => menu(en),
                    EXIT | RESTART => {
                        restart = action == RESTART;
                        break 'events;
                    }
                    _ => continue,
                }
                let was_playing = game;
                game = focus.playing(&data.matches);
                performance.tick(&focus);
                artwork::PAUSED.store(game, Ordering::Relaxed);
                if was_playing && !game && !probe && ready {
                    artwork::fill_missing(&data.games)
                }
                if ready {
                    let visible = present(&bars, mode, game);
                    notice.refresh(h, visible && focus.shell, game, en);
                    if active_tray != bars[0].tray {
                        if bars[0].tray {
                            active_tray = tray(brand, NIM_ADD);
                        } else {
                            tray(brand, NIM_DELETE);
                            active_tray = false;
                        }
                    }
                    let animate = if game || !visible {
                        0
                    } else if bars[0].idle_orbit() {
                        32
                    } else if matches!(*bars[0].skin, themes::Skin::Aqua(_))
                        && preference("ReefMotion", true)
                        && bar::animations()
                    {
                        40
                    } else {
                        0
                    };
                    if animate != animating {
                        animating = animate;
                        if animate > 0 {
                            SetTimer(h, 3, animate, None);
                        } else {
                            KillTimer(h, 3);
                        }
                    }
                    if check {
                        check = false;
                        if !probe {
                            update::auto();
                        }
                    }
                    if updating && let Some(token) = args.get(2) {
                        acknowledge(token);
                        updating = false;
                    }
                }
                if !game && dirty && !pending {
                    dirty = false;
                    SetTimer(h, 2, 600, None);
                }
            }
        }
        clear_watch(&mut watching);
        if !hook.is_null() {
            UnhookWinEvent(hook);
        }
        if active_tray {
            tray(brand, NIM_DELETE);
        }
        drop(notice);
        drop(performance);
        if !probe {
            brightness::stop();
        }
        counter::finish();
        for b in bars {
            DestroyWindow(b.hwnd);
        }
        if com {
            CoUninitialize();
        }
        CloseHandle(mutex);
        if restart {
            let _ = std::process::Command::new(path).spawn();
        }
    }
}
#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn focus_policy() {
        assert!(hidden(true, true, true));
        assert!(!hidden(true, true, false));
        assert!(!hidden(false, true, true));
        assert!(!hidden(true, false, true));
    }
    #[test]
    fn resident_memory_available() {
        assert!(bytes().unwrap().PrivateWorkingSetSize > 0)
    }
    #[test]
    fn icons_are_released() {
        let path = env::current_exe().unwrap();
        let text = path.to_string_lossy();
        for _ in 0..30 {
            let i = icon(&text);
            assert!(i.is_some());
            drop(i);
        }
    }
}
