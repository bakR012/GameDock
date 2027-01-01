//! Keep bottom grid placements clear of visible RustyFiles dock islands.
use super::*;
use counter::position::DockPosition;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};

fn pixels(dip: i32, dpi: i32) -> i32 {
    (dip * dpi + 48) / 96
}

fn adjusted_y(
    origin: POINT,
    size: (i32, i32),
    bounds: RECT,
    work: RECT,
    dpi: i32,
    islands: &[RECT],
) -> i32 {
    let (w, h) = size;
    let gap = pixels(10, dpi);
    let mut y = origin.y;
    for r in islands {
        let height = r.bottom - r.top;
        if r.bottom > bounds.bottom + pixels(2, dpi)
            || r.bottom < bounds.bottom - pixels(32, dpi)
            || height < pixels(18, dpi)
            || height > pixels(160, dpi)
            || r.right - r.left < height
            || r.left >= bounds.right
            || r.right <= bounds.left
            || r.left >= origin.x + w
            || r.right <= origin.x
        {
            continue;
        }
        // Start from the unadjusted work-area position every time. Windows may
        // already have reserved some or all of the dock's height.
        y = y.min(r.top - gap - h);
    }
    y.max(work.top)
}

fn visible_rect(hwnd: HWND) -> Option<RECT> {
    unsafe {
        let mut rect = RECT::default();
        let mut cloaked = 0u32;
        if GetWindowRect(hwnd, &mut rect) == 0
            || (DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                (&mut cloaked as *mut u32).cast(),
                4,
            ) >= 0
                && cloaked != 0)
        {
            return None;
        }
        // The actual glass is smaller than its popup (transparent icon headroom).
        let region = CreateRectRgn(0, 0, 0, 0);
        if !region.is_null() {
            let mut clip = RECT::default();
            let kind = GetWindowRgn(hwnd, region);
            if kind > NULLREGION {
                GetRgnBox(region, &mut clip);
                OffsetRect(&mut clip, rect.left, rect.top);
                let window = rect;
                IntersectRect(&mut rect, &clip, &window);
            }
            DeleteObject(region);
            if kind == NULLREGION {
                return None;
            }
        }
        (rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
    }
}

fn islands() -> (bool, Vec<RECT>) {
    let mut out = Vec::new();
    let mut running = false;
    let class = wide("GPUI::Window");
    let mut hwnd = null_mut();
    unsafe {
        // Search only GPUI top-level windows. Bound the walk if a window
        // changes z-order during enumeration.
        for _ in 0..128 {
            hwnd = FindWindowExW(null_mut(), hwnd, class.as_ptr(), null());
            if hwnd.is_null() {
                break;
            }
            let flags = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & flags != flags {
                continue;
            }
            if process_path(hwnd).is_some_and(|p| {
                p.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("rustyfiles.exe"))
            }) {
                running = true;
                if IsWindowVisible(hwnd) != 0
                    && IsIconic(hwnd) == 0
                    && let Some(rect) = visible_rect(hwnd)
                {
                    out.push(rect);
                }
            }
        }
    }
    (running, out)
}
impl Bar {
    pub(super) fn track_bottom(&mut self, pos: DockPosition, p: POINT, offscreen: bool) {
        self.bottom_origin = (!offscreen && matches!(pos, DockPosition::Grid(6..=8))).then_some(p);
    }

    pub fn refresh_bottom(bars: &mut [Self]) -> bool {
        if !bars.iter().any(|b| b.bottom_origin.is_some()) {
            return false;
        }
        let (running, docks) = islands();
        for b in bars {
            let (Some(origin), Some(area)) = (b.bottom_origin, b.area) else {
                continue;
            };
            unsafe {
                if docks.is_empty() && !b.bottom_shifted {
                    continue;
                }
                let dpi = (GetDpiForWindow(b.hwnd) as i32).max(96);
                let y = adjusted_y(origin, (b.width, b.height), b.bounds, area, dpi, &docks);
                if y == origin.y && !b.bottom_shifted {
                    continue;
                }
                let mut current = RECT::default();
                if GetWindowRect(b.hwnd, &mut current) != 0 && current.top != y {
                    if SetWindowPos(
                        b.hwnd,
                        null_mut(),
                        origin.x,
                        y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                    ) != 0
                    {
                        b.bottom_shifted = y != origin.y;
                    }
                } else if current.top == y {
                    b.bottom_shifted = y != origin.y;
                }
            }
        }
        running
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
    #[test]
    fn partial_reservation_and_restore() {
        let monitor = rect(0, 0, 1920, 1080);
        let dock = rect(800, 1016, 1120, 1076);
        for bottom in [1080, 1032, 1016, 980] {
            let work = rect(0, 0, 1920, bottom);
            let p = DockPosition::Grid(7).point(work, 480, 59, 8);
            let at = |d: &[RECT]| adjusted_y(p, (480, 59), monitor, work, 96, d);
            assert_eq!(at(&[dock]), p.y.min(947));
            assert_eq!(at(&[]), p.y);
            assert_eq!(at(&[dock, dock]), at(&[dock]));
        }
    }
    #[test]
    fn separate_displays_corners_and_scaling() {
        let m = rect(-1920, 0, 0, 1080);
        let p = DockPosition::Grid(6).point(m, 520, 88, 12);
        let at = |d: &[RECT]| adjusted_y(p, (520, 88), m, m, 144, d);
        assert_eq!(
            at(&[
                rect(0, 980, 600, 1070),
                rect(-1200, 980, -720, 1070),
                rect(-1920, 0, -1400, 70),
                rect(-1920, 980, -1640, 990),
                rect(-1920, 200, -1840, 1076)
            ]),
            p.y
        );
        assert_eq!(at(&[rect(-1920, 980, -1600, 1074)]), 877);
        assert_eq!(at(&[rect(-1920, 1000, -1600, 1074)]), 897);
    }
    #[test]
    fn only_bottom_presets_follow_the_dock() {
        let mut b = Bar::default();
        for i in 0..9 {
            b.track_bottom(DockPosition::Grid(i), POINT::default(), false);
            assert_eq!(b.bottom_origin.is_some(), i >= 6);
        }
        b.track_bottom(
            DockPosition::Free(50000, 100000, 3),
            POINT::default(),
            false,
        );
        assert!(b.bottom_origin.is_none());
        b.track_bottom(DockPosition::Grid(7), POINT::default(), true);
        assert!(b.bottom_origin.is_none());
    }
    #[test]
    fn glass_excludes_transparent_icon_headroom() {
        unsafe {
            let h = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                wide("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                -10000,
                -10000,
                340,
                98,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!h.is_null());
            let mut outer = RECT::default();
            assert_ne!(GetWindowRect(h, &mut outer), 0);
            let region = CreateRectRgn(40, 34, 300, 94);
            assert_ne!(SetWindowRgn(h, region, 0), 0);
            let glass = visible_rect(h).unwrap();
            DestroyWindow(h);
            assert_eq!((glass.left - outer.left, glass.top - outer.top), (40, 34));
            assert_eq!(
                (glass.right - glass.left, glass.bottom - glass.top),
                (260, 60)
            );
        }
    }
}
