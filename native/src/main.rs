#![windows_subsystem = "windows"]
mod library;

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
const TOGGLE: usize = 104;
const RESCAN: usize = 105;
const SETTINGS_CLOSE: usize = 106;
const REFIT: usize = 107;
const PREV: usize = 108;
const NEXT: usize = 109;
const TILE: usize = 120;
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
fn preference(name: &str, default: bool) -> bool {
    let mut d = default as u32;
    let mut n = 4;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide("Software\\GameDock").as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut d as *mut u32).cast(),
            &mut n,
        )
    };
    if rc == 0 { d != 0 } else { default }
}
fn games() -> Vec<Game> {
    library::scan(reg_string("Software\\Valve\\Steam", "SteamPath").map(PathBuf::from))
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
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if n == 0 || info.hIcon.is_null() {
            None
        } else {
            Some(Icon(info.hIcon))
        }
    }
}
struct Surface {
    icons: Vec<Option<Icon>>,
    slot: i32,
    brand: HICON,
}
thread_local! {static SURFACE: RefCell<Surface>=const{RefCell::new(Surface{icons:Vec::new(),slot:48,brand:null_mut()})};}
fn reload_icons(entries: &[Game], first: usize, benchmark: bool) {
    let steam = reg_string("Software\\Valve\\Steam", "SteamExe");
    let icons: Vec<_> = entries
        .iter()
        .skip(first)
        .take(PAGE)
        .map(|g| {
            if benchmark {
                return icon(&g.target);
            }
            if g.target.starts_with("steam://") {
                library::steam_icon_source(g)
                    .and_then(|p| icon(p.to_str()?))
                    .or_else(|| steam.as_deref().and_then(icon))
            } else {
                icon(&g.target)
            }
        })
        .collect();
    SURFACE.with_borrow_mut(|s| s.icons = icons);
}

fn layout(benchmark: bool) {
    unsafe {
        let mut area: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
        let slot = (GetDpiForWindow(dock()).max(96) as i32 / 2).min(96);
        let width = SURFACE.with_borrow_mut(|s| {
            s.slot = slot;
            (s.icons.len() as i32 + 1) * slot + 12
        });
        let height = slot + 10;
        let x = if benchmark {
            -12000
        } else {
            (area.left + area.right - width) / 2
        };
        let y = if benchmark {
            -12000
        } else {
            area.bottom - height - 8
        };
        SetWindowPos(
            dock(),
            null_mut(),
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, 28, 28);
        if SetWindowRgn(dock(), region, 1) == 0 {
            DeleteObject(region);
        }
        InvalidateRect(dock(), null(), 1);
    }
}
fn paint(hwnd: HWND) {
    unsafe {
        let mut ps: PAINTSTRUCT = zeroed();
        let dc = BeginPaint(hwnd, &mut ps);
        SURFACE.with_borrow(|s| {
            let brush = CreateSolidBrush(0x302922);
            FillRect(dc, &ps.rcPaint, brush);
            DeleteObject(brush);
            let size = s.slot * 2 / 3;
            for (i, ic) in s.icons.iter().enumerate() {
                let x = 6 + s.slot * i as i32 + (s.slot - size) / 2;
                DrawIconEx(
                    dc,
                    x,
                    5 + (s.slot - size) / 2,
                    ic.as_ref().map_or(s.brand, |v| v.0),
                    size,
                    size,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
            }
            let x = 6 + s.slot * s.icons.len() as i32;
            let pen = CreateSolidBrush(0x705648);
            FillRect(
                dc,
                &RECT {
                    left: x + 1,
                    right: x + 2,
                    top: 12,
                    bottom: s.slot - 2,
                },
                pen,
            );
            DeleteObject(pen);
            let ink = CreateSolidBrush(0xf9dac3);
            for j in -1..=1 {
                let cx = x + s.slot / 2 + j * s.slot / 6;
                FillRect(
                    dc,
                    &RECT {
                        left: cx - 2,
                        right: cx + 2,
                        top: s.slot / 2 + 3,
                        bottom: s.slot / 2 + 7,
                    },
                    ink,
                );
            }
            DeleteObject(ink);
        });
        EndPaint(hwnd, &ps);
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
// All launches and window creation run in the outer event loop, outside reentrant callbacks.
unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT if hwnd == dock() => paint(hwnd),
            WM_LBUTTONUP if hwnd == dock() => {
                let x = (l as i16) as i32 - 6;
                if x >= 0 {
                    SURFACE.with_borrow(|s| {
                        let i = (x / s.slot) as usize;
                        post(if i < s.icons.len() { TILE + i } else { OPEN })
                    });
                }
            }
            WM_RBUTTONUP if hwnd == dock() => post(MENU),
            WM_MOUSEWHEEL if hwnd == dock() => post(if (w as i32 >> 16) < 0 { NEXT } else { PREV }),
            WM_COMMAND => post(w & 0xffff),
            WM_CLOSE => post(if hwnd == dock() { EXIT } else { SETTINGS_CLOSE }),
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED if hwnd == dock() => post(REFIT),
            TRAY => match l as u32 {
                WM_LBUTTONUP => post(OPEN),
                WM_RBUTTONUP => post(MENU),
                _ => (),
            },
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        0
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
        let tip = wide("GameDock  ·  Rust preview");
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
fn game_text(en: bool, enabled: bool) -> &'static str {
    match (en, enabled) {
        (true, true) => "Game mode  ·  On",
        (true, false) => "Game mode  ·  Off",
        (false, true) => "وضع اللعب  ·  مفعّل",
        (false, false) => "وضع اللعب  ·  متوقف",
    }
}
fn settings(class: &[u16], en: bool, mode: bool, n: usize) -> HWND {
    unsafe {
        let module = GetModuleHandleW(null());
        let ex = if en { 0 } else { WS_EX_LAYOUTRTL };
        let h = CreateWindowExW(
            ex,
            class.as_ptr(),
            wide(if en {
                "GameDock settings  ·  Rust preview"
            } else {
                "إعدادات GameDock  ·  معاينة Rust"
            })
            .as_ptr(),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            505,
            250,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if h.is_null() {
            return h;
        }
        let subtitle = if en {
            format!("{n} games    ·    Steam and local shortcuts")
        } else {
            format!("{n} لعبة    ·    Steam والاختصارات المحلية")
        };
        let font = GetStockObject(DEFAULT_GUI_FONT);
        for (caption, id, x, y, width) in [
            ("GameDock    /    1.14.0 alpha", 0, 20, 22, 240),
            (
                if en {
                    "Exit GameDock"
                } else {
                    "خروج من GameDock"
                },
                EXIT,
                305,
                12,
                160,
            ),
            (&subtitle, 0, 20, 75, 440),
            (game_text(en, mode), TOGGLE, 20, 130, 200),
            (
                if en {
                    "Refresh library"
                } else {
                    "تحديث المكتبة"
                },
                RESCAN,
                236,
                130,
                225,
            ),
        ] {
            let control = CreateWindowExW(
                0,
                wide(if id == 0 { "STATIC" } else { "BUTTON" }).as_ptr(),
                wide(caption).as_ptr(),
                WS_CHILD | WS_VISIBLE | if id == 0 { 0 } else { WS_TABSTOP },
                x,
                y,
                width,
                38,
                h,
                id as HMENU,
                module,
                null(),
            );
            SendMessageW(control, WM_SETFONT, font as usize, 1);
        }
        h
    }
}
fn hidden(mode: bool, known: bool, same_screen: bool) -> bool {
    mode && known && same_screen
}
fn game_focus(mode: bool, entries: &[Game]) -> bool {
    unsafe {
        let active = GetForegroundWindow();
        let same = MonitorFromWindow(active, MONITOR_DEFAULTTONEAREST)
            == MonitorFromWindow(dock(), MONITOR_DEFAULTTONEAREST);
        hidden(
            mode,
            mode && same
                && process_path(active).is_some_and(|path| library::known_game(&path, entries)),
            same,
        )
    }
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

fn main() {
    let bench = env::args().any(|x| x == "--bench");
    let mut report = if bench {
        let Ok(mut f) = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open("native-metrics.csv")
        else {
            std::process::exit(2)
        };
        writeln!(
            f,
            "state,second,residentPrivateBytes,privateBytes,workingSetBytes,pageFaults"
        )
        .unwrap();
        Some(f)
    } else {
        None
    };
    let mut mode = preference("GameMode", true);
    let en = preference("English", false);
    let mut restart = false;
    unsafe {
        let mutex = CreateMutexW(
            null(),
            0,
            wide(if bench {
                "Local\\GameDockNativeBench"
            } else {
                "Local\\GameDockNativePreview"
            })
            .as_ptr(),
        );
        if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let module = GetModuleHandleW(null());
        let class = wide("GameDockNativePreview");
        let path = env::current_exe().unwrap_or_default();
        let logo = path.with_file_name("GameDock-White.ico");
        let custom = LoadImageW(
            null_mut(),
            wide(&logo.to_string_lossy()).as_ptr(),
            IMAGE_ICON,
            32,
            32,
            LR_LOADFROMFILE,
        );
        let brand = if custom.is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            custom
        };
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: module,
            hIcon: brand,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            ..zeroed()
        };
        if RegisterClassW(&wc) == 0 {
            std::process::exit(3)
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            wide("GameDock Rust").as_ptr(),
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
        if hwnd.is_null() {
            std::process::exit(4)
        }
        DOCK.store(hwnd, Ordering::Relaxed);
        SURFACE.with_borrow_mut(|s| s.brand = brand);
        let mut entries = if bench {
            (0..PAGE)
                .map(|i| Game {
                    name: format!("Sample {i}"),
                    target: path.to_string_lossy().into_owned(),
                    directory: None,
                })
                .collect()
        } else {
            games()
        };
        let mut first = 0;
        reload_icons(&entries, first, bench);
        layout(bench);
        let mut dialog: HWND = null_mut();
        let taskbar = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        let mut hook = null_mut();
        if bench {
            if SetTimer(hwnd, 1, 1000, None) == 0 {
                std::process::exit(5)
            }
        } else {
            tray(brand, NIM_ADD);
            hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                null_mut(),
                Some(focus_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
        }
        let mut dim = !bench && game_focus(mode, &entries);
        if !dim {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        let mut seconds = 0;
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_TIMER && msg.hwnd == hwnd && bench {
                seconds += 1;
                let state = if seconds <= 20 {
                    "standard"
                } else if seconds <= 40 {
                    "settings"
                } else {
                    "hidden"
                };
                if let Some(info) = bytes()
                    && let Some(out) = report.as_mut()
                {
                    writeln!(
                        out,
                        "{state},{seconds},{},{},{},{}",
                        info.PrivateWorkingSetSize,
                        info.PrivateUsage,
                        info.WorkingSetSize,
                        info.PageFaultCount
                    )
                    .unwrap()
                }
                if seconds == 20 {
                    dialog = settings(&class, en, true, entries.len());
                    if dialog.is_null() {
                        std::process::exit(6)
                    }
                    SetWindowPos(
                        dialog,
                        null_mut(),
                        -12000,
                        -12000,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                    ShowWindow(dialog, SW_SHOWNOACTIVATE);
                } else if seconds == 40 {
                    DestroyWindow(dialog);
                    dialog = null_mut();
                    ShowWindow(hwnd, SW_HIDE);
                } else if seconds == 60 {
                    break;
                }
                continue;
            }
            if msg.message == taskbar && !bench && msg.hwnd == hwnd {
                tray(brand, NIM_ADD);
                continue;
            }
            if msg.message == FOCUS && !bench && msg.hwnd == hwnd {
                let now = game_focus(mode, &entries);
                if now != dim {
                    dim = now;
                    ShowWindow(hwnd, if dim { SW_HIDE } else { SW_SHOWNOACTIVATE });
                }
                continue;
            }
            if msg.message == EVENT && msg.hwnd == hwnd {
                if bench {
                    continue;
                }
                match msg.wParam {
                    OPEN => {
                        if dialog.is_null() {
                            dialog = settings(&class, en, mode, entries.len())
                        }
                        if !dialog.is_null() {
                            ShowWindow(dialog, SW_RESTORE);
                            SetForegroundWindow(dialog);
                        }
                    }
                    MENU => menu(en),
                    RESTART | EXIT => {
                        restart = msg.wParam == RESTART;
                        break;
                    }
                    SETTINGS_CLOSE => {
                        if !dialog.is_null() {
                            DestroyWindow(dialog);
                            dialog = null_mut();
                        }
                    }
                    TOGGLE => {
                        mode = !mode;
                        SetDlgItemTextW(dialog, TOGGLE as i32, wide(game_text(en, mode)).as_ptr());
                        PostMessageW(hwnd, FOCUS, 0, 0);
                    }
                    REFIT => layout(false),
                    RESCAN | NEXT | PREV => {
                        let old = first;
                        if msg.wParam == RESCAN {
                            entries = games();
                            first = 0;
                            if !dialog.is_null() {
                                DestroyWindow(dialog);
                                dialog = null_mut();
                                post(OPEN);
                            }
                        } else {
                            first = library::offset(first, entries.len(), msg.wParam == NEXT);
                        }
                        if old != first || msg.wParam == RESCAN {
                            reload_icons(&entries, first, false);
                            layout(false);
                        }
                    }
                    id if (TILE..TILE + PAGE).contains(&id) => {
                        if let Some(game) = entries.get(first + id - TILE) {
                            let working = Path::new(&game.target)
                                .parent()
                                .filter(|p| p.is_absolute())
                                .map(|p| wide(&p.to_string_lossy()));
                            let result = ShellExecuteW(
                                hwnd,
                                wide("open").as_ptr(),
                                wide(&game.target).as_ptr(),
                                null(),
                                working.as_ref().map_or(null(), |d| d.as_ptr()),
                                SW_SHOWNORMAL,
                            );
                            if result as usize <= 32 {
                                MessageBoxW(
                                    hwnd,
                                    wide(&game.name).as_ptr(),
                                    wide(if en {
                                        "Could not launch"
                                    } else {
                                        "تعذّر التشغيل"
                                    })
                                    .as_ptr(),
                                    MB_ICONERROR,
                                );
                            }
                        }
                    }
                    _ => (),
                }
                continue;
            }
            if !dialog.is_null() && msg.message == WM_KEYDOWN && msg.wParam == 27 {
                post(SETTINGS_CLOSE);
                continue;
            }
            if !dialog.is_null() && IsDialogMessageW(dialog, &msg) != 0 {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !hook.is_null() {
            UnhookWinEvent(hook);
        }
        if bench {
            KillTimer(hwnd, 1);
        } else {
            tray(brand, NIM_DELETE);
        }
        if !dialog.is_null() {
            DestroyWindow(dialog);
        }
        DestroyWindow(hwnd);
        SURFACE.with_borrow_mut(|s| s.icons.clear());
        UnregisterClassW(class.as_ptr(), module);
        if !custom.is_null() {
            DestroyIcon(custom);
        }
        DOCK.store(null_mut(), Ordering::Relaxed);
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
