#![windows_subsystem = "windows"]
mod bar;
mod bridge;
mod counter;
mod library;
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
fn full_mode() -> bool {
    setting("Theme", 3) != 3
        || setting("DockScene", 0) != 0
        || preference("ShowInSwitcher", false)
        || reg_string(r"Software\GameDock", "Display").is_some_and(|s| s != "primary")
        || preference("ClassicDock", false)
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

#[cfg(test)]
struct Icon(HICON);
#[cfg(test)]
impl Drop for Icon {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DestroyIcon(self.0);
            }
        }
    }
}
#[cfg(test)]
fn icon(path: &str) -> Option<Icon> {
    unsafe {
        let mut info: SHFILEINFOW = zeroed();
        let n = SHGetFileInfoW(
            wide(path).as_ptr(),
            0,
            &mut info,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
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
        let tip = wide("GameDock");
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

const LOADED: usize = 207;
const CHECK: usize = 208;
const TRIGGER: usize = 209;
const TIMER: usize = 210;

unsafe extern "system" fn window_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let action = match msg {
            WM_MOUSEMOVE => HOVER,
            0x02a3 => LEAVE,
            WM_LBUTTONDOWN => {
                SetCapture(h);
                DOWN
            }
            WM_LBUTTONUP => {
                ReleaseCapture();
                UP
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
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED | WM_THEMECHANGED => REFIT,
            TRAY => match l as u32 {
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
            if action == DROP { w as isize } else { l },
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
    let mut counter = counter::Counter::default();
    if !counter.test_hud(dock()) {
        std::process::exit(6)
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
    for second in 1..=if check { 3 } else { 60 } {
        let phase = (second - 1) / if check { 1 } else { 20 };
        let state = ["standard", "counter", "hidden"][phase];
        if phase == 1 {
            counter.test_hud(dock());
        }
        if phase == 2 {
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
fn command(input: Vec<u8>, op: &'static str) {
    thread::spawn(move || {
        if let Ok(mut child) = bridge::action(&[op], &input) {
            let _ = child.wait();
        }
        if op != "--launch" {
            post(RESCAN);
        }
    });
}
fn poll_update() {
    thread::spawn(|| {
        if bridge::helper()
            .arg("--update-check")
            .status()
            .is_ok_and(|s| s.code() == Some(8))
        {
            post(CHECK)
        }
    });
}
fn file_drop(handle: HDROP, gap: usize) {
    unsafe {
        let count = DragQueryFileW(handle, u32::MAX, null_mut(), 0);
        if count > 0 && count <= 100 {
            let mut bytes = (gap as u32).to_le_bytes().to_vec();
            bytes.extend(count.to_le_bytes());
            for i in 0..count {
                let n = DragQueryFileW(handle, i, null_mut(), 0);
                let mut buf = vec![0u16; n as usize + 1];
                DragQueryFileW(handle, i, buf.as_mut_ptr(), n + 1);
                bridge::field(&mut bytes, &String::from_utf16_lossy(&buf[..n as usize]));
            }
            command(bytes, "--drop");
        }
        DragFinish(handle);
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
fn main() {
    let args: Vec<_> = env::args().collect();
    let arg = args.get(1).map_or("", String::as_str);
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
            std::process::exit(1)
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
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
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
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
        if !path.with_file_name("GameDock.Desktop.exe").is_file() {
            MessageBoxW(
                null_mut(),
                wide("GameDock.Desktop.exe is missing. Please reinstall GameDock.").as_ptr(),
                wide("GameDock").as_ptr(),
                MB_ICONERROR,
            );
            std::process::exit(7)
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
        let mut enabled = !probe && preference("FpsEnabled", false);
        let mut right = setting("FpsCorner", 0) == 1;
        let mut mode = !probe && preference("GameMode", true);
        let mut en = preference("English", false);
        let mut counter = counter::Counter::default();
        let mut watching = vec![];
        let mut ready = false;
        let mut active_tray = false;
        let mut pressed = None;
        let mut dirty = false;
        let mut pending = false;
        let mut restart = false;
        let mut game = false;
        let mut handing: Option<std::process::Child> = None;
        let mut compatibility = false;
        let mut update = arg == "--update-ready";
        let mut check = !probe;
        let (tx, rx) = mpsc::channel();
        let mut timer_ms = 0;
        let mut loaded = false;
        let mut manage = if arg == "--update-failed" {
            Some("--update-failed")
        } else if arg == "--settings" {
            Some("--panel")
        } else {
            None
        };
        let mut input = vec![];
        SetTimer(h, 4, 86400000, None);
        if probe {
            SetTimer(h, 6, 30000, None);
        }
        post(RESCAN);
        'event: loop {
            let interval = if enabled {
                250
            } else if handing.is_some() {
                400
            } else if hook.is_null() {
                1500
            } else {
                0
            };
            if interval != timer_ms {
                KillTimer(h, 1);
                if interval != 0 {
                    SetTimer(h, 1, interval, None);
                }
                timer_ms = interval;
            }
            let index = MsgWaitForMultipleObjectsEx(
                watching.len() as u32,
                watching.as_ptr(),
                INFINITE,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
            if index == WAIT_FAILED {
                clear_watch(&mut watching);
            }
            if (index as usize) < watching.len() {
                if FindNextChangeNotification(watching[index as usize]) == 0 {
                    clear_watch(&mut watching);
                }
                SetTimer(h, 2, 750, None);
            }
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                let action = match msg.message {
                    WM_QUIT => break 'event,
                    WM_TIMER if msg.hwnd == h => match msg.wParam {
                        6 if probe => std::process::exit(9),
                        5 if probe => {
                            let mut rc = RECT::default();
                            if !loaded
                                || !ready
                                || IsWindowVisible(h) == 0
                                || GetWindowRect(h, &mut rc) == 0
                                || rc.left >= 0
                                || rc.right <= rc.left
                                || !counter.test_hud(h)
                            {
                                std::process::exit(10);
                            }
                            break 'event;
                        }
                        1 => TIMER,
                        2 => {
                            KillTimer(h, 2);
                            RESCAN
                        }
                        4 => {
                            check = true;
                            TRIGGER
                        }
                        _ => continue,
                    },
                    EVENT if msg.hwnd == h => msg.wParam,
                    FOCUS if msg.hwnd == h => TRIGGER,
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
                let at = bar.hit(p);
                let item = bar.first + at.max(0) as usize;
                match action {
                    TIMER | TRIGGER => {
                        if let Some(child) = handing.as_mut() {
                            enabled = preference("FpsEnabled", false);
                            right = setting("FpsCorner", 0) == 1;
                            if let Ok(Some(status)) = child.try_wait() {
                                match status.code() {
                                    Some(14) => break 'event,
                                    Some(15) => {
                                        restart = true;
                                        break 'event;
                                    }
                                    _ if compatibility => break 'event,
                                    _ => (),
                                }
                                handing = None;
                                en = preference("English", false);
                                mode = preference("GameMode", true);
                                bar.fit(&data, false);
                                post(RESCAN);
                            }
                        }
                    }
                    RESCAN => {
                        if pending || handing.is_some() || (game && loaded) {
                            dirty = true;
                            continue;
                        }
                        dirty = false;
                        pending = true;
                        signal_scan(&tx);
                    }
                    LOADED => {
                        pending = false;
                        match rx.try_recv() {
                            Ok(Ok(new)) => {
                                data = new;
                                loaded = true;
                                counter.reset_display();
                                if handing.is_none() {
                                    clear_watch(&mut watching);
                                    watching = watch(&data.watch);
                                    bar.fit(&data, probe);
                                    ready = true;
                                    if probe {
                                        SetTimer(h, 5, 600, None);
                                    } else if full_mode() || data.games.len() > 256 {
                                        manage = Some("--full");
                                    }
                                }
                            }
                            _ => {
                                if probe {
                                    std::process::exit(11);
                                }
                                if !loaded {
                                    manage = Some("--full")
                                }
                            }
                        }
                    }
                    CHECK => {
                        data.update = true;
                        if ready {
                            bar.paint(&data);
                        }
                    }
                    REFIT => {
                        counter.reset_display();
                        if ready {
                            bar.fit(&data, probe)
                        }
                    }
                    HOVER | LEAVE => {
                        if action == HOVER {
                            let mut track = TRACKMOUSEEVENT {
                                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: h,
                                dwHoverTime: 0,
                            };
                            TrackMouseEvent(&mut track);
                        }
                        let hover = if action == HOVER { at } else { -2 };
                        if hover != bar.hover && ready {
                            bar.hover = hover;
                            bar.paint(&data);
                        }
                        continue;
                    }
                    NEXT | PREV => {
                        bar.scroll(&data, action == NEXT);
                        continue;
                    }
                    DOWN => {
                        pressed = Some(at);
                        continue;
                    }
                    UP => {
                        let Some(start) = pressed.take() else {
                            continue;
                        };
                        if start == at && (at < 0 || data.games.is_empty()) {
                            manage = Some("--panel");
                        } else if start == at {
                            if let Some(g) = data.games.get(item)
                                && !bridge::launch(h, g)
                            {
                                let mut b = vec![];
                                bridge::field(&mut b, &g.id);
                                command(b, "--launch");
                            }
                        } else if start >= 0
                            && at >= 0
                            && let Some(g) = data.games.get(bar.first + start as usize)
                        {
                            let mut b = vec![];
                            bridge::field(&mut b, &g.id);
                            b.extend(((item + usize::from(at > start)) as u32).to_le_bytes());
                            command(b, "--move");
                        }
                    }
                    DROP => {
                        file_drop(msg.lParam as HDROP, data.games.len());
                        continue;
                    }
                    ALT => {
                        if at >= 0
                            && let Some(g) = data.games.get(item)
                        {
                            input.clear();
                            bridge::field(&mut input, &g.id);
                            manage = Some("--context")
                        } else {
                            menu(en);
                        }
                    }
                    OPEN => manage = Some("--panel"),
                    MENU => menu(en),
                    EXIT | RESTART => {
                        restart = action == RESTART;
                        break 'event;
                    }
                    _ => continue,
                }
                if let Some(op) = manage.take()
                    && handing.is_none()
                {
                    if active_tray {
                        tray(brand, NIM_DELETE);
                        active_tray = false;
                    }
                    let mut cmd = vec![op];
                    if op == "--update-failed"
                        && let Some(token) = args.get(2)
                    {
                        cmd.push(token);
                    }
                    match bridge::action(&cmd, &input) {
                        Ok(child) => {
                            compatibility = op == "--full";
                            AllowSetForegroundWindow(child.id());
                            handing = Some(child);
                            ready = false;
                            clear_watch(&mut watching);
                            ShowWindow(h, SW_HIDE);
                        }
                        Err(_) => {
                            if !loaded {
                                std::process::exit(8)
                            }
                        }
                    }
                    input.clear();
                }
                game = counter.tick(&data.matches, enabled, right);
                if ready {
                    let same = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST)
                        == MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
                    let hide = hidden(mode, game, same);
                    if hide == (IsWindowVisible(h) != 0) {
                        ShowWindow(h, if hide { SW_HIDE } else { SW_SHOWNOACTIVATE });
                    }
                    if bar.tray && !active_tray {
                        active_tray = tray(brand, NIM_ADD);
                    }
                    if check && !game {
                        check = false;
                        poll_update();
                    }
                }
                if !game && dirty && !pending && handing.is_none() {
                    dirty = false;
                    SetTimer(h, 2, 600, None);
                }
                if update
                    && loaded
                    && let Some(token) = args.get(2)
                {
                    acknowledge(token);
                    update = false;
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
        drop(counter);
        DestroyWindow(h);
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
