//! Opt-in Minecraft Java borderless toggle. No key polling, driver or game files.
use super::*;
pub const KEY: i32 = 0x4744;
const TRIM: u32 = WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU;

fn owner(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h, &mut pid);
    }
    pid
}
fn matches_game(h: HWND, pid: u32) -> bool {
    if h.is_null() || pid == 0 || owner(h) != pid || unsafe { GetForegroundWindow() } != h {
        return false;
    }
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(h, class.as_mut_ptr(), 64) };
    matches!(
        String::from_utf16_lossy(&class[..n.max(0) as usize]).as_str(),
        "GLFW30" | "LWJGL"
    ) && window_title(h).starts_with("Minecraft")
}
struct Saved {
    h: HWND,
    pid: u32,
    style: u32,
    placement: WINDOWPLACEMENT,
}
impl Saved {
    fn valid(&self) -> bool {
        self.pid != 0 && owner(self.h) == self.pid
    }
    fn enter(h: HWND, area: RECT) -> Option<Self> {
        unsafe {
            let mut placement = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            let style = GetWindowLongW(h, GWL_STYLE) as u32;
            if style & WS_CAPTION == 0
                || style & WS_CHILD != 0
                || GetWindowPlacement(h, &mut placement) == 0
                || IsIconic(h) != 0
            {
                return None;
            }
            let saved = Self {
                h,
                pid: owner(h),
                style,
                placement,
            };
            if !saved.valid() {
                return None;
            }
            if IsZoomed(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            let current = GetWindowLongW(h, GWL_STYLE) as u32;
            if SetWindowLongW(h, GWL_STYLE, ((current & !TRIM) | WS_POPUP) as i32) == 0 {
                SetWindowPlacement(h, &placement);
                return None;
            }
            if SetWindowPos(
                h,
                null_mut(),
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED,
            ) == 0
            {
                saved.restore();
                return None;
            }
            Some(saved)
        }
    }
    fn restore(self) {
        if !self.valid() {
            return;
        }
        unsafe {
            let now = GetWindowLongW(self.h, GWL_STYLE) as u32;
            let bits = TRIM | WS_POPUP;
            SetWindowLongW(
                self.h,
                GWL_STYLE,
                ((now & !bits) | (self.style & bits)) as i32,
            );
            SetWindowPlacement(self.h, &self.placement);
            SetWindowPos(
                self.h,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED,
            );
        }
    }
}
#[derive(Default)]
pub struct Toggle {
    registered: HWND,
    pid: u32,
    saved: Option<Saved>,
}
impl Toggle {
    fn release(&mut self) {
        if !self.registered.is_null() {
            unsafe {
                UnregisterHotKey(dock(), KEY);
            }
            self.registered = null_mut();
            self.pid = 0;
        }
    }
    pub fn update(&mut self, focus: &GameFocus, enabled: bool) {
        if !enabled {
            self.release();
            if let Some(saved) = self.saved.take() {
                saved.restore()
            }
            return;
        }
        if self.saved.as_ref().is_some_and(|s| !s.valid()) {
            self.saved = None;
        }
        let h = focus.window;
        let owns = self
            .saved
            .as_ref()
            .is_some_and(|s| s.h == h && s.pid == focus.pid);
        // Leave native F11 alone until the game returns to a decorated window.
        let supported = focus.java
            && focus.game
            && matches_game(h, focus.pid)
            && (owns || unsafe { GetWindowLongW(h, GWL_STYLE) as u32 } & WS_CAPTION != 0);
        if !supported || self.registered != h || self.pid != focus.pid {
            self.release();
        }
        if supported
            && self.registered.is_null()
            && unsafe { RegisterHotKey(dock(), KEY, MOD_NOREPEAT, VK_F11 as u32) } != 0
        {
            self.registered = h;
            self.pid = focus.pid;
        }
    }
    pub fn toggle(&mut self) {
        let h = self.registered;
        if !matches_game(h, self.pid) {
            self.release();
            return;
        }
        if let Some(saved) = self.saved.take() {
            let same = saved.h == h && saved.pid == self.pid;
            saved.restore();
            if same {
                return;
            }
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) }
            != 0
        {
            self.saved = Saved::enter(h, info.rcMonitor);
        }
    }
}
impl Drop for Toggle {
    fn drop(&mut self) {
        self.release();
        if let Some(saved) = self.saved.take() {
            saved.restore()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_window_restores_frame_and_position() {
        unsafe {
            let before = GetForegroundWindow();
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                wide("STATIC").as_ptr(),
                wide("GameDock test").as_ptr(),
                WS_OVERLAPPEDWINDOW,
                -9000,
                -9000,
                480,
                320,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!h.is_null());
            let style = GetWindowLongW(h, GWL_STYLE);
            let mut a = RECT::default();
            GetWindowRect(h, &mut a);
            let saved = Saved::enter(
                h,
                RECT {
                    left: -9300,
                    top: -9100,
                    right: -8000,
                    bottom: -8500,
                },
            )
            .unwrap();
            assert_eq!(GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION, 0);
            let mut b = RECT::default();
            GetWindowRect(h, &mut b);
            assert_eq!((b.right - b.left, b.bottom - b.top), (1300, 600));
            saved.restore();
            assert_eq!(
                GetWindowLongW(h, GWL_STYLE) as u32 & TRIM,
                style as u32 & TRIM
            );
            GetWindowRect(h, &mut b);
            DestroyWindow(h);
            assert_eq!(
                (b.right - b.left, b.bottom - b.top),
                (a.right - a.left, a.bottom - a.top)
            );
            assert_eq!(GetForegroundWindow(), before);
        }
    }
}
