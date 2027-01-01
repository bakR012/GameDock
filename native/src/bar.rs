use super::*;
#[path = "orbit.rs"]
pub(crate) mod orbit;
#[path = "rustyfiles.rs"]
mod rustyfiles;
use windows_sys::Win32::UI::Controls::*;

#[derive(Default)]
pub struct Bar {
    pub hwnd: HWND,
    pub area: Option<RECT>,
    pub bounds: RECT,
    bottom_origin: Option<POINT>,
    bottom_shifted: bool,
    pub skin: std::rc::Rc<themes::Skin>,

    dpi: i32,
    colour: Paint,
    pub(super) anim: bool,
    motion: bool,
    tank: Tank,
    orbit: Option<Box<orbit::Live>>,
    selected: usize,
    offset: f64,
    target: f64,
    scroll_last: Option<Instant>,
    snap_at: Option<Instant>,
    cursor: Option<POINT>,
    pushed: Option<usize>,
    press: f32,
    release: Option<Instant>,
    lift: [f32; 24],
    old_lift: [f32; 24],
    menu_lift: f32,
    old_menu_lift: f32,
    lift_start: Option<Instant>,
    gap: Option<usize>,
    pointer: Option<POINT>,
    edge_scroll: Option<(i32, Instant)>,
    marks: [f32; 24],
    old_marks: [f32; 24],
    mark_start: Option<Instant>,

    pub options: [u32; 6],
    pub first: usize,
    pub count: usize,
    pub tray: bool,
    pub hover: i32,
    pub edge: u32,
    step: i32,
    access: i32,
    width: i32,
    height: i32,
    tooltip: HWND,
    names: Vec<Vec<u16>>,
}
fn rgba(rgb: u32, a: u32) -> u32 {
    let chan = |n: u32| ((((rgb >> n) & 255) * a) / 255) << n;
    a << 24 | chan(0) | chan(8) | chan(16)
}
pub fn over(fg: u32, bg: u32) -> u32 {
    let a = 255 - (fg >> 24);
    let scale = |n: u32| (((bg >> n) & 255) * a / 255) << n;
    fg.wrapping_add(scale(0) | scale(8) | scale(16) | scale(24))
}
struct Canvas {
    pixels: Vec<u32>,
    w: i32,
    h: i32,
}
impl Canvas {
    fn box_at(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        for j in y.max(0)..(y + h).min(self.h) {
            let dy = (r - 1 - (j - y).min(y + h - 1 - j)).max(0);
            for i in x.max(0)..(x + w).min(self.w) {
                let dx = (r - 1 - (i - x).min(x + w - 1 - i)).max(0);
                let pixel = &mut self.pixels[(j * self.w + i) as usize];
                let a = if dx * dx + dy * dy <= (r - 1) * (r - 1) {
                    c
                } else {
                    let t = (r as f32 - ((dx * dx + dy * dy) as f32).sqrt()).clamp(0., 1.);
                    if t == 0. {
                        continue;
                    }
                    let mul = |n: u32| ((((c >> n) & 255) as f32 * t) as u32) << n;
                    mul(0) | mul(8) | mul(16) | mul(24)
                };
                *pixel = over(a, *pixel);
            }
        }
    }
    fn image(&mut self, raw: &[u8], x: i32, y: i32, d: i32) {
        if raw.len() != 4096 {
            return;
        }
        for j in 0..d {
            for i in 0..d {
                if !(0..self.w).contains(&(x + i)) || !(0..self.h).contains(&(y + j)) {
                    continue;
                }
                let sample = if d == 32 {
                    let offset = ((j * 32 + i) * 4) as usize;
                    u32::from_le_bytes(raw[offset..offset + 4].try_into().unwrap())
                } else {
                    let scale = 32. / d as f32;
                    orbit::sample(
                        raw,
                        (i as f32 + 0.5) * scale - 0.5,
                        (j as f32 + 0.5) * scale - 0.5,
                    )
                };
                let dest = &mut self.pixels[((y + j) * self.w + x + i) as usize];
                *dest = over(sample, *dest);
            }
        }
    }
    fn upload(&self, window: HWND) {
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: self.w,
                    biHeight: -self.h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return;
            }
            let mut p = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut p, null_mut(), 0);
            if !bmp.is_null() {
                std::ptr::copy_nonoverlapping(self.pixels.as_ptr(), p.cast(), self.pixels.len());
                let old = SelectObject(dc, bmp);
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                UpdateLayeredWindow(
                    window,
                    null_mut(),
                    null(),
                    &SIZE {
                        cx: self.w,
                        cy: self.h,
                    },
                    dc,
                    &POINT::default(),
                    0,
                    &blend,
                    ULW_ALPHA,
                );
                SelectObject(dc, old);
                DeleteObject(bmp);
            }
            DeleteDC(dc);
        }
    }
}
// The old signed metal and accent swatches are the source material for both
// the small catalog previews and the live tiles. Build two stamps once per draw.
// Keep the retail stamp and the catalogue thumbnail under the same light.
// All detailing is in the source pixel grid, before DPI scaling.
pub(crate) fn polish_stamp(pixel: u32, x: i32, y: i32, finish: usize, on: bool) -> u32 {
    if pixel >> 24 != 255 {
        return pixel;
    }
    let dx = x.min(43 - x);
    let dy = y.min(43 - y);
    let edge = dx.min(dy);
    let highlight = [0xd5edff, 0xffd0a4, 0xd7c5ff][finish];
    let shade = [0x101d2d, 0x241615, 0x161126][finish];
    let gloss = |rgb, amount| 0xff000000 | panel::mix(pixel, rgb, amount);
    if edge == 0 || dx + dy <= 4 {
        return gloss(shade, 42);
    }
    // A pair of brushed corner rivets, a bevel and a reflected band.
    if dx == 5 && dy == 5 {
        return gloss(highlight, if on { 78 } else { 56 });
    }
    if edge <= 3 {
        let streak = (x * 2 + y - 32).abs();
        if streak < 6 && (y < 4 || x < 4) {
            return gloss(highlight, if on { 48 } else { 33 });
        }
        if y > 38 && (17..=25).contains(&x) {
            return pixel;
        }
        return if x + y < 43 {
            gloss(highlight, 10)
        } else {
            gloss(shade, 14)
        };
    }
    if edge == 4 || edge == 5 {
        return if on {
            gloss(highlight, 10)
        } else {
            gloss(shade, 18)
        };
    }
    let band = x + 2 * y;
    let grain = match finish {
        0 => u32::from(y % 4 == 0) * 2,
        1 => u32::from((x + 3 * y) % 7 < 2) * 2,
        _ => u32::from((26..36).contains(&band) || (41..45).contains(&band)) * 4,
    };
    gloss(highlight, grain + if band < 48 { 3 } else { 0 })
}
fn forge_tile(cols: &[u32; 15], finish: usize, accent: usize, on: bool) -> [u32; 44 * 44] {
    let tint = |a, b, k| 0xff000000 | panel::mix(a, b, k);
    let m = finish * 2;
    let core = tint(cols[m], cols[m + 1], 52);
    let edge = tint(cols[m + 6], cols[m + 7], 36);
    let jewel = tint(
        cols[12 + accent],
        [0xe0eeff, 0x41edc4, 0xc3a1ff][accent],
        56,
    );
    let alloy = tint(
        tint(core, edge, 50),
        [0x768da7, 0xb47546, 0x635878][finish],
        44,
    );
    let frame = tint(alloy, jewel, if on { 70 } else { 6 });
    let lit = tint(frame, 0xffffff, if on { 44 } else { 26 });
    let shadow = tint(alloy, 0x090c14, 69);
    let glint = tint(jewel, 0xffffff, 58);
    let mut out = [0; 44 * 44];
    for y in 0..44i32 {
        let dy = y.min(43 - y);
        let inside = tint(0x080c14, alloy, (16 + y / 3) as u32);
        for x in 0..44i32 {
            let dx = x.min(43 - x);
            let d = dx.min(dy);
            let z = dx + dy;
            let bright = x + y < 43;
            let p = if z < 4 {
                0
            } else if d == 0 || z == 4 {
                0xff090b11
            } else if z == 5 || d == 1 {
                if bright {
                    lit
                } else if on {
                    jewel
                } else {
                    shadow
                }
            } else if d == 2 || z == 6 {
                if bright {
                    frame
                } else {
                    tint(frame, shadow, 36)
                }
            } else if d == 3 || z < 9 {
                if on { tint(jewel, shadow, 35) } else { shadow }
            } else if dx == 5 && dy == 5 {
                lit
            } else if d == 4 {
                if bright { 0xff0e1018 } else { frame }
            } else if d == 5 && on {
                tint(inside, jewel, 20)
            } else if y < 10 && x + y < 29 {
                tint(inside, lit, 7)
            } else {
                inside
            };
            let notch = (x - 21).abs() + (y - 40).abs();
            let pixel = if notch <= 3 {
                match (on, notch) {
                    (_, 3) => 0xff0c101a,
                    (true, 0 | 1) => glint,
                    (true, _) => jewel,
                    (false, 0) => jewel,
                    _ => tint(jewel, shadow, 53),
                }
            } else if on && dy == 2 && (6..=11).contains(&dx) {
                glint
            } else {
                p
            };
            out[(y * 44 + x) as usize] = polish_stamp(pixel, x, y, finish, on);
        }
    }
    out
}

pub(crate) fn size_percent(size: u32) -> i32 {
    [72, 86, 100, 114, 128][size.min(4) as usize]
}
fn dock_dpi(dpi: i32, size: u32) -> i32 {
    let pct = size_percent(size);
    (dpi.clamp(96, 288) * pct + 50) / 100
}

impl Bar {
    fn vertical(&self) -> bool {
        matches!(self.edge, 0 | 2)
    }
    fn forge(&self) -> bool {
        matches!(*self.skin, themes::Skin::Forge(_))
    }
    fn dim(&self, x: i32) -> i32 {
        (x * self.dpi.max(69) + 48).div_euclid(96)
    }
    fn pad(&self) -> i32 {
        self.dim(if self.forge() {
            1
        } else if self.vertical() {
            5
        } else {
            7
        })
    }
    fn center(&self, i: i32) -> (i32, i32) {
        let axis = self.pad()
            + if i < 0 {
                self.dim(17)
            } else {
                self.access + self.step * i + self.step / 2
            };
        if self.vertical() {
            (self.width / 2, axis)
        } else {
            (axis, self.height / 2)
        }
    }
    fn along(&self, point: POINT) -> i32 {
        if self.vertical() { point.y } else { point.x }
    }
    fn shift(&self) -> i32 {
        self.first as i32 * self.step - self.offset.round() as i32
    }
    pub fn inside(&self, p: POINT) -> bool {
        (0..self.width).contains(&p.x) && (0..self.height).contains(&p.y)
    }
    pub fn hit(&self, point: POINT) -> i32 {
        if point.x < 0
            || point.y < 0
            || point.x >= self.width
            || point.y >= self.height
            || self.step == 0
        {
            return -2;
        }
        if let Some(o) = &self.orbit {
            return o.hit(point);
        }
        let pos = self.along(point) - self.pad() - self.access;
        if pos < 0 {
            return if self.tray { -2 } else { -1 };
        }
        if pos >= self.count as i32 * self.step {
            return -2;
        }
        let i = (pos - self.shift()).div_euclid(self.step);
        if i < 0 || i >= self.count as i32 {
            return -2;
        }
        i
    }
    pub fn drop_inside(&self, p: POINT) -> bool {
        if !self.inside(p) {
            return false;
        }
        let Some(orbit) = &self.orbit else {
            return true;
        };
        let (pixels, width, _) = orbit.frame();
        // The transparent corners of the orbital canvas belong to the desktop.
        self.hit(p) >= -1
            || pixels
                .get((p.y * width + p.x) as usize)
                .is_some_and(|c| c >> 24 > 8)
    }

    pub fn reordered(&mut self, data: &bridge::Library) {
        self.drag(None);
        self.cursor_at(None);
        self.hover_at(-2);
        self.pushed = None;
        self.release = None;
        self.press = 0.;
        if self.orbital() {
            self.orbit_step(data);
        } else {
            unsafe {
                SendMessageW(self.tooltip, TTM_POP, 0, 0);
            }
            self.tooltips(data);
            self.paint(data);
        }
    }

    pub fn gap(&self, p: POINT, n: usize) -> usize {
        if let Some(o) = &self.orbit {
            return o.gap(p).min(n);
        }
        let idx =
            (self.along(p) - self.access - self.pad() + self.offset.round() as i32 + self.step / 2)
                .div_euclid(self.step.max(1));
        idx.clamp(0, n as i32) as usize
    }
    fn scroll_direction(&self, p: POINT, n: usize) -> i32 {
        let axis = self.along(p) - self.pad() - self.access;
        let end = self.count as i32 * self.step;
        let zone = self.step / 3;
        if axis < zone && self.target > 0. {
            -1
        } else if axis >= end - zone
            && self.target < (n.saturating_sub(self.count) as i32 * self.step) as f64
        {
            1
        } else {
            0
        }
    }
    pub fn drag_at(&mut self, p: POINT, n: usize) {
        if !self.drop_inside(p) {
            self.drag(None);
            return;
        }
        self.pointer = Some(p);
        if self.orbital() {
            self.gap = Some(self.gap(p, n));
            return;
        }
        let dir = self.scroll_direction(p, n);
        if dir == 0 {
            self.edge_scroll = None
        } else if self.edge_scroll.is_none_or(|(old, _)| old != dir) {
            self.edge_scroll = Some((dir, Instant::now() + Duration::from_millis(350)));
        }
        self.drag(Some(self.gap(p, n)));
    }
    pub fn drag(&mut self, to: Option<usize>) {
        if to.is_none() {
            self.pointer = None;
            self.edge_scroll = None
        }
        if self.gap != to {
            self.gap = to;
            self.mark_start = Some(Instant::now());
            self.old_marks = self.marks;
        }
    }
    pub fn cursor_at(&mut self, p: Option<POINT>) {
        self.cursor = p;
    }
    pub fn push_icon(&mut self, slot: i32) {
        if self.orbital() || slot < 0 || !self.anim {
            return;
        }
        self.pushed = Some(self.first + slot as usize);
        self.press = 1.;
        self.release = None;
    }
    pub fn release_icon(&mut self) {
        if self.pushed.is_some() && self.release.is_none() {
            self.release = Some(Instant::now())
        }
    }
    pub fn hover_at(&mut self, i: i32) {
        self.hover = i;
        if self.orbital() {
            return;
        }
        if i >= 0 {
            self.selected = self.first + i as usize
        }
        if self.anim {
            self.lift_start = Some(Instant::now());
            self.old_menu_lift = self.menu_lift;
            self.old_lift = self.lift
        }
    }
    fn layout(&mut self, n: usize, visible: usize, along: i32) {
        self.access = if self.tray { 0 } else { self.dim(42) };
        let vertical = self.vertical();
        let forge = self.forge();
        let tile_h = if forge { 52 } else { 49 };
        self.step = self.dim(if vertical { tile_h } else { 52 });
        let room =
            ((along - self.dim(if self.tray { 30 } else { 76 })) / self.step).max(1) as usize;
        self.count = room.min(n.max(1).min(visible.clamp(1, 24)));
        self.first = self.first.min(n.saturating_sub(self.count));
        self.offset = (self.first as i32 * self.step) as f64;
        self.target = self.offset;
        self.scroll_last = None;
        self.snap_at = None;
        self.cursor = None;
        self.pushed = None;
        self.release = None;
        self.press = 0.;
        self.hover = -2;
        self.selected = self.first;
        self.lift = [0.; 24];
        self.menu_lift = 0.;
        self.pointer = None;
        self.edge_scroll = None;
        self.marks = [0.; 24];
        self.gap = None;
        self.lift_start = None;
        self.mark_start = None;
        let len = self.count as i32 * self.step + self.access + 2 * self.pad();
        let cross = if forge {
            self.step + 2 * self.pad()
        } else {
            self.dim(if vertical { 66 } else { 59 })
        };
        (self.width, self.height) = if vertical { (cross, len) } else { (len, cross) };
    }
    pub fn step_reef(&mut self) {
        let k = self.dpi.max(69) as f64 / 96.;
        let w = self.width as f64 / k;
        let h = self.height as f64 / k;
        self.tank.advance(
            w,
            h,
            fish_count(w, h, self.options[2]),
            self.options[0] == 0,
        );
    }
    pub fn scroll(&mut self, data: &bridge::Library, delta: i32) {
        if let Some(o) = &mut self.orbit {
            o.spin(-(delta as f64) / 120.);
            return;
        }
        if self.step <= 0 {
            return;
        }
        let step = self.step as f64;
        let max = data.games.len().saturating_sub(self.count) as f64 * step;
        self.target = (self.target - step * delta as f64 / 120.).clamp(0., max);
        let now = Instant::now();
        self.snap_at = ((self.target / step).fract().abs() > 0.0001)
            .then_some(now + Duration::from_millis(90));
        if self.offset != self.target || self.snap_at.is_some() {
            self.scroll_last.get_or_insert(now);
            if !self.anim {
                self.tick(data);
            }
        }
    }
    fn snap_wheel(&mut self, now: Instant) {
        if self.snap_at.is_some_and(|t| now >= t) {
            let step = self.step.max(1) as f64;
            self.target = (self.target / step).round() * step;
            self.snap_at = None;
        }
    }
    pub fn tick(&mut self, data: &bridge::Library) -> bool {
        if self.orbital() {
            return self.orbit_step(data);
        }
        let now = Instant::now();
        let mut draw = false;
        if let Some((dir, next)) = self.edge_scroll
            && now >= next
            && let Some(p) = self.pointer
        {
            if self.scroll_direction(p, data.games.len()) == dir {
                let max = data.games.len().saturating_sub(self.count) as i32 * self.step;
                self.target = (self.target + f64::from(dir * self.step)).clamp(0., max as f64);
                self.scroll_last.get_or_insert(now);
                self.edge_scroll = Some((dir, now + Duration::from_millis(165)));
            } else {
                self.edge_scroll = None
            }
        }
        if let Some(start) = self.release {
            let t = (now.duration_since(start).as_secs_f32() / 0.165).min(1.);
            self.press = (1. - t).powi(3);
            if t >= 1. {
                self.release = None;
                self.pushed = None;
            }
            draw = true;
        }
        if let Some(prev) = self.scroll_last {
            self.snap_wheel(now);
            let elapsed = now.duration_since(prev).as_secs_f64();
            self.offset += (self.target - self.offset) * (1. - (-28. * elapsed).exp());
            if !self.anim || (self.offset - self.target).abs() < 0.4 {
                self.offset = self.target;
                self.scroll_last = self.snap_at.map(|_| now)
            } else {
                self.scroll_last = Some(now)
            }
            self.first = (self.offset / self.step as f64).floor() as usize;
            self.first = self.first.min(data.games.len().saturating_sub(self.count));
            if let Some(p) = self.pointer {
                self.drag(Some(self.gap(p, data.games.len())));
            }
            if let Some(p) = self.cursor
                && self.pointer.is_none()
            {
                let slot = self.hit(p);
                if slot != self.hover {
                    self.hover_at(slot)
                }
                if slot >= 0 {
                    self.selected = self.first + slot as usize;
                }
            }
            if self.scroll_last.is_none() {
                self.tooltips(data)
            }
            draw = true;
        }
        if let Some(start) = self.lift_start {
            let p = (now.duration_since(start).as_secs_f32() / 0.155).min(1.);
            let menu_target = if self.hover == -1 { 1. } else { 0. };
            self.menu_lift = menu_target + (self.old_menu_lift - menu_target) * (1. - p).powi(3);
            for i in 0..self.count {
                let e = match (self.hover, self.hover.abs_diff(i as i32)) {
                    (0.., 0) => 3.,
                    (0.., 1) => 0.72,
                    _ => 0.,
                };
                self.lift[i] = e + (self.old_lift[i] - e) * (1. - p).powi(3);
            }
            if p >= 1. {
                self.lift_start = None
            }
            draw = true;
        }
        if let Some(start) = self.mark_start {
            let p = if self.anim {
                (now.duration_since(start).as_secs_f32() / 0.09).min(1.)
            } else {
                1.
            };
            for i in 0..self.count {
                let j = self.first + i;
                let e = if self.gap == Some(j) {
                    4.
                } else if self.gap == Some(j + 1) {
                    -4.
                } else {
                    0.
                };
                self.marks[i] = e + (self.old_marks[i] - e) * (1. - p).powi(3)
            }
            if p >= 1. {
                self.mark_start = None
            }
            draw = true;
        }
        if draw {
            self.paint(data)
        }
        self.lift_start.is_some()
            || self.scroll_last.is_some()
            || self.mark_start.is_some()
            || self.release.is_some()
            || self.pointer.is_some()
    }

    fn placement_flags(&self) -> u32 {
        // Leave an already visible dock above the desktop shell during a refit.
        // Re-pinning to HWND_BOTTOM can bury it beneath a replacement desktop.
        let keep = unsafe {
            IsWindowVisible(self.hwnd) != 0
                && (GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0)
                    == preference("AlwaysOnTop", false)
        };
        SWP_NOACTIVATE | if keep { SWP_NOZORDER } else { 0 }
    }
    pub fn fit(&mut self, data: &bridge::Library, offscreen: bool) {
        self.bottom_origin = None;
        self.bottom_shifted = false;
        unsafe {
            if self.hwnd.is_null() {
                self.hwnd = dock();
            }
            self.options = [
                setting("ReefHabitat", 0).min(1),
                setting("ReefPalette", 0).min(2),
                setting("ReefDensity", 2).clamp(1, 3),
                setting("ReefBubbles", 1),
                setting("ForgeMetal", 0).min(2),
                setting("ForgePalette", 0).min(2),
            ];
            self.tray = !offscreen && preference("TrayAccess", false);
            let pos = counter::position::DockPosition::load();
            self.edge = pos.edge();
            let mut area = RECT::default();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
            if let Some(rect) = self.area {
                area = rect;
            }

            self.dpi = dock_dpi(GetDpiForWindow(self.hwnd) as i32, setting("DockSize", 2));
            self.anim = animations();
            if let themes::Skin::Orbit(pack) = self.skin.as_ref() {
                return self.fit_orbit(data, area, *pack, offscreen);
            }
            self.orbit = None;
            self.motion = self.anim && preference("ReefMotion", true);
            self.colour = paint_for(setting("Theme", 3), panel::accent());
            let along = if self.vertical() {
                area.bottom - area.top
            } else {
                area.right - area.left
            };
            self.layout(
                data.games.len(),
                setting("VisibleCount", 12) as usize,
                along,
            );

            let POINT { x, y } = pos.point(area, self.width, self.height, self.dim(8));
            self.track_bottom(pos, POINT { x, y }, offscreen);
            SetWindowPos(
                self.hwnd,
                if preference("AlwaysOnTop", false) {
                    HWND_TOPMOST
                } else {
                    HWND_BOTTOM
                },
                if offscreen { -12000 } else { x },
                if offscreen { -12000 } else { y },
                self.width,
                self.height,
                self.placement_flags(),
            );
            self.paint(data);
            self.tooltips(data);
        }
    }
    fn tooltips(&mut self, data: &bridge::Library) {
        unsafe {
            if self.tooltip.is_null() {
                self.tooltip = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                    TOOLTIPS_CLASSW,
                    null(),
                    WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
                    0,
                    0,
                    0,
                    0,
                    self.hwnd,
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                );
                SendMessageW(self.tooltip, TTM_SETDELAYTIME, TTDT_INITIAL as usize, 220);
            }
            let mut t = TTTOOLINFOW {
                cbSize: size_of::<TTTOOLINFOW>() as u32,
                hwnd: self.hwnd,
                uFlags: TTF_SUBCLASS,
                ..Default::default()
            };
            for i in 0..self.names.len() {
                t.uId = i + 1;
                SendMessageW(self.tooltip, TTM_DELTOOLW, 0, &t as *const _ as isize);
            }
            self.names.clear();
            for (i, entry) in data
                .games
                .iter()
                .skip(self.first)
                .take(self.count)
                .enumerate()
            {
                let (x, y) = self.center(i as i32);
                let s = self.step / 2;
                self.names.push(wide(&entry.name));
                t.uId = i + 1;
                t.lpszText = self.names[i].as_mut_ptr();
                t.rect = RECT {
                    left: x - s,
                    right: x + s,
                    top: y - s,
                    bottom: y + s,
                };
                SendMessageW(self.tooltip, TTM_ADDTOOLW, 0, &t as *const _ as isize);
            }
        }
    }

    pub fn paint(&self, data: &bridge::Library) {
        if self.width <= 0 || self.height <= 0 {
            return;
        }
        if let Some(o) = &self.orbit {
            return o.show(self.hwnd);
        }
        self.render(data).upload(self.hwnd);
    }
    pub fn snapshot(&self, data: &bridge::Library) -> counter::position::DockImage {
        let (pixels, w, h) = if let Some(orbit) = &self.orbit {
            let (buf, w, h) = orbit.frame();
            (buf.to_vec(), w, h)
        } else {
            let c = self.render(data);
            (c.pixels, c.w, c.h)
        };
        let mut rect = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut rect);
        }
        counter::position::DockImage {
            pixels,
            w,
            h,
            rect,
            dpi: unsafe { GetDpiForWindow(self.hwnd) }.max(96) as i32,
        }
    }
    fn render(&self, data: &bridge::Library) -> Canvas {
        let (w, h) = (self.width, self.height);
        let mut c = Canvas {
            w,
            h,
            pixels: vec![0; (w * h) as usize],
        };
        let ink = 0xffffffff;
        let forge = self.forge();
        let scale = self.dpi.max(69) as f64 / 96.;
        let width = w as f64 / scale;
        let height = h as f64 / scale;
        let border = self.dim(1);
        let radius = self.dim(18);
        if !forge {
            for y in 0..h {
                for x in 0..w {
                    c.pixels[(y * w + x) as usize] =
                        self.colour.surface(x, y, w, h, self.vertical());
                }
            }
        }
        let mut reef = None;
        if let themes::Skin::Aqua(img) = self.skin.as_ref() {
            let r = Reef {
                img,
                scale,
                w: width,
                h: height,
                n: fish_count(width, height, self.options[2]),
                hab: self.options[0] as i32,
                pal: self.options[1] as i32,
                bubbles: self.options[3] == 1,
                tank: &self.tank,
                motion: self.motion,
            };
            r.draw(&mut c, false);
            reef = Some(r);
        }
        if !self.tray {
            let (x, y) = self.center(-1);
            // Only the menu needs an invisible pointer target in the open area.
            if forge {
                let (mw, mh) = if self.vertical() {
                    (w - 2 * border, self.access)
                } else {
                    (self.access, h - 2 * border)
                };
                c.box_at(border, border, mw, mh, 0, 0x01000000);
            }
            let menu = if self.anim {
                self.menu_lift
            } else {
                (self.hover == -1) as u8 as f32
            };
            if menu > 0. {
                let (a, b) = if self.vertical() { (52, 33) } else { (33, 49) };
                c.box_at(
                    x - self.dim(a) / 2,
                    y - self.dim(b) / 2,
                    self.dim(a),
                    self.dim(b),
                    self.dim(11),
                    rgba(0xffffff, (menu * 50.).round() as u32),
                );
            }
            for i in -1..=1 {
                c.box_at(
                    x + self.dim(i * (6 + (menu * 2.).round() as i32) - 2),
                    y - self.dim(4),
                    self.dim(4),
                    self.dim(4),
                    self.dim(2),
                    ink,
                )
            }
            if data.update {
                c.box_at(
                    x + self.dim(6),
                    y - self.dim(10),
                    self.dim(6),
                    self.dim(6),
                    self.dim(3),
                    0xff40e0d0,
                )
            }
            let pos = self.pad() + self.dim(35);
            if self.vertical() {
                c.box_at(
                    x - self.dim(12),
                    pos,
                    self.dim(24),
                    border,
                    0,
                    rgba(0xdddddd, 96),
                )
            } else {
                c.box_at(
                    pos,
                    y - self.dim(12),
                    border,
                    self.dim(24),
                    0,
                    rgba(0xdddddd, 96),
                )
            }
        }
        let mut strip = Canvas {
            w,
            h,
            pixels: vec![0; (w * h) as usize],
        };
        let tiles =
            if let themes::Skin::Forge(cols) = self.skin.as_ref() {
                Some([false, true].map(|on| {
                    forge_tile(cols, self.options[4] as usize, self.options[5] as usize, on)
                }))
            } else {
                None
            };
        let cell = self.dim(52);
        let high = if forge { cell } else { self.dim(49) };
        for i in 0..(self.count as i32 + (self.shift() != 0) as i32) {
            let item = self.first + i as usize;
            let (mut x, mut y) = self.center(i);
            let pos = i as usize;
            let shift = self.shift()
                + self.dim(self.marks.get(pos).copied().unwrap_or_default().round() as i32);
            if self.vertical() {
                y += shift
            } else {
                x += shift
            }
            let (a, b) = (x - cell / 2, y - high / 2);
            if let Some(stamps) = &tiles {
                let index = usize::from(self.selected == item && item < data.games.len());
                let stamp = &stamps[index];
                for row in 0..cell {
                    let py = b + row;
                    if !(0..h).contains(&py) {
                        continue;
                    }
                    for col in 0..cell {
                        let px = a + col;
                        if (0..w).contains(&px) {
                            strip.pixels[(py * w + px) as usize] =
                                stamp[((row * 44 / cell) * 44 + col * 44 / cell) as usize];
                        }
                    }
                }
            }
            let lift = self.lift.get(pos).copied().unwrap_or_default();
            let glow = if self.anim {
                lift / 3.
            } else {
                (i == self.hover) as u8 as f32
            };
            let pressure = if self.pushed == Some(item) {
                self.press
            } else {
                0.
            };
            let emphasis = ((glow - 0.24) / 0.76).clamp(0., 1.);
            if !forge && emphasis > 0. {
                let pad = self.dim(3 + (pressure * 2.).round() as i32);
                strip.box_at(
                    a + pad,
                    b + pad,
                    cell - 2 * pad,
                    high - 2 * pad,
                    self.dim(12),
                    rgba(0xffffff, (emphasis * 40.).round() as u32),
                );
                // The indicator follows the outside edge regardless of dock orientation.
                let len = self.dim((emphasis * 15.).round() as i32);
                let thick = self.dim(2).max(1);
                let side = if self.edge < 2 { -1 } else { 1 };
                let (ix, iy, iw, ih) = if self.vertical() {
                    (
                        x + side * (cell / 2 - self.dim(6)) - thick / 2,
                        y - len / 2,
                        thick,
                        len,
                    )
                } else {
                    (
                        x - len / 2,
                        y + side * (high / 2 - self.dim(6)) - thick / 2,
                        len,
                        thick,
                    )
                };
                strip.box_at(
                    ix,
                    iy,
                    iw,
                    ih,
                    thick / 2,
                    rgba(0xc0e1ff, (emphasis * 210.) as u32),
                );
            }
            let size = 32.
                + if self.anim {
                    4. * glow - 5. * pressure
                } else {
                    0.
                };
            let d = (size * self.dpi.max(69) as f32 / 96.).round() as i32;
            let rise = (lift * (1. - pressure) * self.dpi.max(69) as f32 / 96.).round() as i32
                * if self.edge < 2 { 1 } else { -1 };
            if self.vertical() {
                x += rise
            } else {
                y += rise
            }
            if let Some(e) = data.games.get(item) {
                if e.image.len() == 4096 {
                    strip.image(&e.image, x - d / 2, y - d / 2, d)
                } else {
                    let init = bridge::initial(&e.name);
                    strip.image(&init, x - d / 2, y - d / 2, d)
                }
            } else if item == 0 && data.games.is_empty() {
                strip.box_at(
                    x - self.dim(7),
                    y - border,
                    self.dim(14),
                    2 * border,
                    1,
                    ink,
                );
                strip.box_at(
                    x - border,
                    y - self.dim(7),
                    2 * border,
                    self.dim(14),
                    1,
                    ink,
                );
            }
        }
        let start = self.pad() + self.access;
        let span = self.count as i32 * self.step;
        let fade = (span * 35 / 1000).clamp(1, self.dim(8));
        let near = self.offset > 0.5;
        let far = self.offset + 0.5
            < (data.games.len().saturating_sub(self.count) as i32 * self.step) as f64;
        for j in 0..h {
            for i in 0..w {
                let idx = (j * w + i) as usize;
                let pos = if self.vertical() { j } else { i } - start;
                if strip.pixels[idx] != 0 && (0..span).contains(&pos) {
                    if forge {
                        c.pixels[idx] = strip.pixels[idx];
                        continue;
                    }
                    let blend = if near && pos < fade {
                        pos * 255 / fade
                    } else if far && pos > span - fade {
                        (span - pos) * 255 / fade
                    } else {
                        255
                    };
                    c.pixels[idx] = over(alpha(strip.pixels[idx], blend as u32), c.pixels[idx])
                }
            }
        }
        if let Some(gap) = self.gap {
            let pos =
                start + ((gap as i32 * self.step) - self.offset.round() as i32).clamp(0, span);
            let half = self.dim(14);
            let r = self.dim(2).max(1);
            if self.vertical() {
                c.box_at(w / 2 - half, pos - r, 2 * half, 2 * r, r, 0xff7ad5ff)
            } else {
                c.box_at(pos - r, h / 2 - half, 2 * r, 2 * half, r, 0xff7ad5ff)
            }
        }
        // Pixel Forge is made of independent stamps, with no shared dock rim.
        if forge {
            return c;
        }
        if let Some(reef) = reef {
            reef.draw(&mut c, true)
        }
        finish_dock(
            &mut c.pixels,
            w,
            h,
            radius,
            border,
            self.colour,
            matches!(*self.skin, themes::Skin::Snow),
        );
        c
    }
}

// Compose the rim, snow and silhouette in that order, for both the live dock
// and all preview sizes. Nothing may paint outside the final coverage mask.
pub(super) fn finish_dock(
    pixels: &mut [u32],
    w: i32,
    h: i32,
    radius: i32,
    border: i32,
    paint: Paint,
    snow: bool,
) {
    let corner = |x: i32, y: i32, r: i32| {
        let dx = (r - x - 1).max(0);
        let dy = (r - y - 1).max(0);
        if dx + dy == 0 {
            255
        } else {
            ((r as f32 - ((dx * dx + dy * dy) as f32).sqrt()).clamp(0., 1.) * 255.) as u32
        }
    };
    for y in 0..h {
        for x in 0..w {
            let dx = x.min(w - 1 - x);
            let dy = y.min(h - 1 - y);
            if dx >= radius.max(border) && dy >= radius.max(border) {
                continue;
            }
            let idx = (y * w + x) as usize;

            let rim = if dx < border || dy < border {
                255
            } else {
                255 - corner(dx - border, dy - border, (radius - border).max(0))
            };
            let pixel = if rim > 0 {
                over(alpha(paint.edge(x, y, w, h), rim), pixels[idx])
            } else {
                pixels[idx]
            };
            pixels[idx] = pixel;
        }
    }

    if snow {
        frost(pixels, w, h, radius);
    }
    for y in 0..radius.min((h + 1) / 2) {
        for x in 0..radius.min((w + 1) / 2) {
            let cover = corner(x, y, radius);
            if cover == 255 {
                break;
            }
            for j in [y, h - 1 - y] {
                for i in [x, w - 1 - x] {
                    let idx = (j * w + i) as usize;
                    pixels[idx] = alpha(pixels[idx], cover);
                }
            }
        }
    }
}

// Adapted from https://github.com/gelenmedya/rustyfiles/blob/main/crates/rf-app/src/seasonal.rs
// MIT notice embedded via GameDock/About-assets.txt.
type SnowEdge = Vec<(f32, f32)>;
fn snow_outline(w: f32, h: f32, radius: f32) -> Option<(SnowEdge, SnowEdge)> {
    if w < 24.0 || h < 12.0 {
        return None;
    }
    let r = radius.clamp(0.0, (w.min(h) / 2.0).max(0.0));
    // the depth at its fullest: about a tenth of the glass's height, never more than 5.5 px (a 48 px island carries ~4 px)
    let depth = (h * 0.09).clamp(2.5, 5.5);
    let centre = w / 2.0;
    let mut top: Vec<(f32, f32)> = Vec::new();
    let mut inward: Vec<(f32, f32)> = Vec::new();
    // The left corner from 205 degrees (a little down its side: snow slides off a steeper slope) to the top (270), the straight top, and
    // the right corner from 270 to 335. Angles in screen terms: y grows downwards.
    let corner =
        |cx_: f32, a0: f32, a1: f32, top: &mut Vec<(f32, f32)>, inward: &mut Vec<(f32, f32)>| {
            let steps = ((a1 - a0).abs() * r / 2.0).ceil().max(2.0) as usize;
            for k in 0..=steps {
                let a = (a0 + (a1 - a0) * k as f32 / steps as f32).to_radians();
                top.push((cx_ + r * a.cos(), r + r * a.sin()));
                inward.push((-a.cos(), -a.sin()));
            }
        };
    if r > 0.5 {
        corner(r, 205.0, 270.0, &mut top, &mut inward);
    }
    let (x0, x1) = (r, w - r);
    let mut x = x0;
    while x < x1 {
        top.push((x, 0.0));
        inward.push((0.0, 1.0));
        x += 2.0;
    }
    top.push((x1, 0.0));
    inward.push((0.0, 1.0));
    if r > 0.5 {
        corner(w - r, 270.0, 335.0, &mut top, &mut inward);
    }
    // how deep the snow is along its length: lumps measured from the centre (so a widening island keeps its pattern), a few drips, and
    // thinning out over the last stretch at both ends
    let first = top.first().map_or(0.0, |p| p.0);
    let last = top.last().map_or(w, |p| p.0);
    let span = (last - first).max(1.0);
    let bottom = top
        .iter()
        .zip(&inward)
        .map(|(&(x, y), &(nx, ny))| {
            let d = x - centre;
            let lumps = 0.78 + 0.16 * (d * 0.11 + 0.7).sin() + 0.10 * (d * 0.27 + 2.1).sin();
            let drips = drip(d);
            let u = ((x - first) / span).clamp(0.0, 1.0);
            let ends = smoothstep((u / 0.16).min((1.0 - u) / 0.16).clamp(0.0, 1.0));
            let t = (depth * lumps + drips) * ends;
            (x + nx * t, y + ny * t)
        })
        .collect();
    Some((top, bottom))
}
fn drip(d: f32) -> f32 {
    const AT: [f32; 8] = [-118.0, -71.0, -34.0, 9.0, 47.0, 96.0, 141.0, 190.0];
    const DEEP: [f32; 8] = [1.6, 2.4, 1.1, 1.9, 2.2, 1.3, 2.0, 1.5];
    AT.iter()
        .zip(DEEP)
        .map(|(&c, deep)| deep * (-((d - c) / 3.2).powi(2)).exp())
        .sum()
}

#[cfg(any(windows, test))]
fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

// Rasterise Rusty Files' two paths into our premultiplied layered window.
fn frost(pixels: &mut [u32], w: i32, h: i32, radius: i32) {
    let scale = (radius as f32 / 18.).max(0.5);
    let Some((top, bottom)) = snow_outline(w as f32 / scale, h as f32 / scale, 18.) else {
        return;
    };
    let at = |line: &[(f32, f32)], i: &mut usize, x: f32| {
        while *i + 2 < line.len() && line[*i + 1].0 <= x {
            *i += 1;
        }
        let (a, b) = line[*i];
        let (c, d) = line[*i + 1];
        b + (d - b) * ((x - a) / (c - a).max(1e-6)).clamp(0., 1.)
    };
    let (mut i, mut j) = (0, 0);
    for x in 0..w {
        let u = (x as f32 + 0.5) / scale;
        if u < top[0].0 || u > top.last().unwrap().0 {
            continue;
        }
        let a = at(&top, &mut i, u);
        let b = at(&bottom, &mut j, u);
        let depth = b - a;
        if depth <= 0. {
            continue;
        }
        let shade = b + 1.3;
        for y in (a * scale).floor() as i32..h.min((shade * scale).ceil() as i32) {
            let coverage = |end: f32, opacity: f32| {
                ((end * scale).min(y as f32 + 1.) - (a * scale).max(y as f32)).clamp(0., 1.)
                    * opacity
            };
            let p = &mut pixels[(y * w + x) as usize];
            *p = over(rgba(0xb6c7d8, coverage(shade, 82.) as u32), *p);
            *p = over(rgba(0xfafcfc, coverage(b, 230.) as u32), *p);
            if depth > 1.6 {
                *p = over(rgba(0xffffff, coverage(a + 0.8, 217.) as u32), *p);
            }
        }
    }
}

#[test]
fn clear_shows_the_wallpaper_and_keeps_a_soft_rim_in_both_orientations() {
    let paint = paint_for(0, 0xff0000);
    for (w, h) in [(400, 60), (60, 400)] {
        let mut pixels = Vec::new();
        for y in 0..h {
            for x in 0..w {
                pixels.push(paint.surface(x, y, w, h, h > w));
            }
        }
        finish_dock(&mut pixels, w, h, 18, 1, paint, false);
        let center = pixels[(h / 2 * w + w / 2) as usize];
        assert!((50..=96).contains(&(center >> 24)));
        assert_eq!(pixels[0], 0);
        assert!(pixels[(w / 2) as usize] >> 24 > center >> 24);
        assert_ne!(over(center, 0xff880000), over(center, 0xff008844));
        assert_eq!(
            center,
            paint_for(0, 0x0000ff).surface(w / 2, h / 2, w, h, h > w)
        );
    }
    assert_ne!(paint_for(3, 0x0088ff).a, paint_for(3, 0x88ff00).a);
}
#[test]
fn snow_is_white_and_leaves_the_icon_area_clear() {
    let mut pixels = vec![0xff111111; 360 * 60];
    finish_dock(&mut pixels, 360, 60, 18, 1, Paint::default(), true);
    for x in 18..342 {
        if (68..292).contains(&x) {
            let c = pixels[x];
            assert!([0, 8, 16].into_iter().all(|s| (c >> s) & 255 >= 240));
        }
        assert_eq!(pixels[12 * 360 + x], 0xff111111);
    }
    assert!(pixels[18] & 255 < pixels[180] & 255);
}
#[test]
fn snow_follows_the_same_silhouette_at_different_scales() {
    for r in [13, 16, 18, 23, 27, 36, 54, 69] {
        for (w, h) in [(23 * r, 4 * r), (4 * r, 17 * r)] {
            let mut standard = vec![0xc0120f0a; (w * h) as usize];
            let mut snow = standard.clone();
            finish_dock(
                &mut standard,
                w,
                h,
                r,
                (r + 9) / 18,
                Paint {
                    rim: 0x40242220,
                    ..Default::default()
                },
                false,
            );
            finish_dock(
                &mut snow,
                w,
                h,
                r,
                (r + 9) / 18,
                Paint {
                    rim: 0x40242220,
                    ..Default::default()
                },
                true,
            );
            for (i, (&a, &b)) in standard.iter().zip(&snow).enumerate() {
                let x = i as i32 % w;
                if a == 0 || x.min(w - 1 - x) < r / 12 || i as i32 / w >= r {
                    assert_eq!(a, b, "stray snow at {x} index {i} r={r}");
                }
                for shift in [0, 8, 16] {
                    assert!((b >> shift) & 255 <= b >> 24);
                }
            }
            for x in w / 5..w - w / 5 {
                assert!((0..r).any(|y| snow[(y * w + x) as usize] & 255 > 180));
            }
        }
    }
}

pub fn animations() -> bool {
    let mut on = 1i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut on as *mut i32).cast(),
            0,
        );
    }
    on != 0
}
fn fish_count(w: f64, h: f64, density: u32) -> i32 {
    (density.clamp(1, 3) as i32 * 2).min((w.max(h) as i32 / 40).max(1))
}

// Slow down at the glass. Reflect the path before a fin leaves the tank.
pub(crate) fn swim(phase: f64, start_left: bool) -> (f64, bool, i32) {
    let leg = phase.floor() as i32;
    let left = start_left ^ (leg % 2 == 1);
    let u = phase.fract();
    let turn = |s: f64| s * s * (20. - 100. * s);
    let u = if u < 0.1 {
        turn(u)
    } else if u > 0.9 {
        1. - turn(1. - u)
    } else {
        u
    };
    (if left { 1. - u } else { u }, left, leg)
}

pub(crate) fn bubbles(w: f64, h: f64, sc: f64, time: f64, mut put: impl FnMut(i32, i32, u32)) {
    for i in 0..16.min(2 + w.max(h) as i32 / 54) {
        let seed = i as f64;
        let phase = (time * (9 + i % 4 * 2) as f64 / (h + 6.) + seed * 0.371 + 0.17).fract();
        let wave = (0.11 + seed * 0.388).fract();
        let x = ((6. + (w - 12.) * wave + 2. * (phase * 8. + seed).sin()) * sc).round() as i32;
        let y = ((h - 3. - (h - 6.) * phase) * sc).round() as i32;
        let r = ((1.2 + 0.72 * (i % 3) as f64) * sc).round().max(1.) as i32;
        let inner = (r - (sc.round() as i32).max(1)).max(0);
        let fade = ease(phase.min(1. - phase) * 10.);
        let rim = rgba(0x91deeb, (fade * 126.) as u32);
        let glint = rgba(0xf5ffff, (fade * 210.) as u32);
        for dy in -r..=r {
            for dx in -r..=r {
                let dist = dx * dx + dy * dy;
                if dist > inner * inner && dist <= r * r + r / 2 {
                    put(x + dx, y + dy, if dx <= 0 && dy < 0 { glint } else { rim });
                }
            }
        }
    }
}

fn alpha(c: u32, a: u32) -> u32 {
    if a == 255 {
        return c;
    }
    let f = |i: u32| ((c >> i & 255) * a / 255) << i;
    f(0) | f(8) | f(16) | f(24)
}
fn ease(z: f64) -> f64 {
    let t = z.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
#[derive(Clone, Copy, Default)]
struct Fish {
    x: f64,
    y: f64,
    lap: i32,
    species: i32,
    left: bool,
}
#[derive(Default)]
struct Tank {
    time: f64,
    last: Option<Instant>,
    next: f64,
    eye: bool,
    x: f64,
    y: f64,
    right: bool,
    start: Option<f64>,
    target: Option<(i32, i32)>,
    eaten: [i32; 6],
    seed: u32,
}
impl Tank {
    fn random(&mut self) -> u32 {
        if self.seed == 0 {
            self.seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos()
        }
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        self.seed
    }
    fn locate(&self, w: f64, h: f64, n: i32, i: i32, t: f64, motion: bool) -> Fish {
        let starts_left = i % 2 == 1;
        let fraction = (i as f64 + 0.5) / n as f64;
        let initial = if h > w && !motion {
            0.5
        } else if starts_left {
            1. - fraction
        } else {
            fraction
        };
        let span = (w - 52.).max(0.);
        let duration = (span / (17. + (i * 7 % 5) as f64)).max(6.5 + i as f64 * 0.6);
        let phase = initial + if motion { t / duration } else { 0. };
        let (u, left, lap) = swim(phase, starts_left);
        let x = w / 2. + span * (u - 0.5);
        let lane = if h > w || n == 1 {
            fraction
        } else if starts_left {
            0.94
        } else {
            0.06
        };
        let mut y = h / 2. + (h - 40.).max(0.) * (lane - 0.5);
        if motion {
            y += 1.9 * (1.55 * t + (i * 2) as f64).sin() + 1.2 * (0.63 * t + i as f64).sin()
        }
        // A turn must not swap the sprite. Replace a fish only after it was eaten.
        let species = (i + self.eaten[i as usize] * 3) % 8;
        Fish {
            x,
            y,
            lap,
            species,
            left,
        }
    }
    fn advance(&mut self, w: f64, h: f64, count: i32, ocean: bool) {
        let now = Instant::now();
        self.time += self
            .last
            .map_or(0., |t| now.duration_since(t).as_secs_f64().min(0.2));
        self.last = Some(now);
        if self.next == 0. {
            self.next = 240. + (self.random() % 301) as f64
        }
        if !ocean {
            self.start = None;
            self.eaten = [0; 6];
            return;
        }
        if let Some(t) = self.start {
            let d = self.time - t;
            if d >= 5.
                && let Some((i, lap)) = self.target
            {
                self.eaten[i as usize] = lap + 1
            }
            if d >= if self.eye { 2.24 } else { 10.5 } {
                self.start = None;
            }
        }
        if self.start.is_some() || self.time < self.next {
            return;
        }
        self.next = self.time + 240. + (self.random() % 301) as f64;
        self.eye = self.random().is_multiple_of(4);
        self.start = Some(self.time);
        self.x = w / 2.;
        self.y = h / 2.;
        self.right = true;
        self.target = None;
        if self.eye {
            return;
        }
        let mut best = f64::MAX;
        for i in 0..count {
            let f = self.locate(w, h, count, i, self.time + 5., true);
            if f.x < 6. || f.x > w - 6. || f.lap < self.eaten[i as usize] {
                continue;
            }
            let score = (f.x - w / 2.).abs()
                + (self.random() % 1000) as f64 * w / 10000.
                + if f.left == (f.x < w / 2.) {
                    w * 0.12
                } else {
                    0.
                };
            if score < best {
                best = score;
                self.x = f.x;
                self.y = f.y.max(27.);
                self.right = f.x > w * 0.6 || f.x > w * 0.4 && f.left;
                self.target = Some((i, f.lap))
            }
        }
    }
}
#[test]
fn aquarium_preview_uses_the_docks_horizontal_atlas_rows() {
    let mut img = themes::Image {
        w: 768,
        h: 1072,
        pixels: vec![0; 768 * 1072],
    };
    for row in 0..6 {
        let colour = 0xff112200 + row;
        let y = 688 + 64 * row as usize;
        img.pixels[y * 768..(y + 64) * 768].fill(colour);
        for (w, h) in [(224, 47), (480, 60), (560, 76)] {
            let pixels = aquarium_preview(&img, w, h, row / 3, row % 3, (2, true, false), 0.);
            assert!(pixels.iter().all(|&p| p == colour));
        }
    }
}
pub(super) fn aquarium_preview(
    img: &themes::Image,
    w: i32,
    h: i32,
    hab: u32,
    pal: u32,
    options: (u32, bool, bool),
    time: f64,
) -> Vec<u32> {
    let (density, motion, bubbles) = options;
    let scale = h as f64 / 60.;
    let width = w as f64 / scale;
    let tank = Tank {
        time,
        ..Default::default()
    };
    let reef = Reef {
        img,
        scale,
        w: width,
        h: 60.,
        n: fish_count(width, 60., density),
        hab: hab as i32,
        pal: pal as i32,
        bubbles,
        tank: &tank,
        motion,
    };
    let mut c = Canvas {
        w,
        h,
        pixels: vec![0; (w * h) as usize],
    };
    reef.draw(&mut c, false);
    reef.draw(&mut c, true);
    c.pixels
}
struct Reef<'a> {
    img: &'a themes::Image,
    scale: f64,
    w: f64,
    h: f64,
    n: i32,
    hab: i32,
    pal: i32,
    bubbles: bool,
    tank: &'a Tank,
    motion: bool,
}
impl Reef<'_> {
    fn draw(&self, c: &mut Canvas, front: bool) {
        let (w, h, tank) = (self.w, self.h, self.tank);
        let time = if self.motion { tank.time } else { 0. };
        let d = if self.motion {
            tank.start.map(|s| time - s)
        } else {
            None
        };
        let (cw, ch) = (c.w, c.h);
        let sc = self.scale;
        let row = self.hab * 3 + self.pal;
        let px = |n: f64| (n * sc).round() as i32;
        let blit = |c: &mut Canvas,
                    x: f64,
                    y: f64,
                    sx: i32,
                    sy: i32,
                    sw: i32,
                    sh: i32,
                    flip: bool,
                    opacity: u32| {
            let left = px(x - sw as f64 / 2.);
            let top = px(y - sh as f64 / 2.);
            let ww = px(sw as f64);
            let hh = px(sh as f64);
            for j in top.max(0)..(top + hh).min(ch) {
                for i in left.max(0)..(left + ww).min(cw) {
                    let a = (i - left) * sw / ww;
                    let col = self.img.at(
                        sx + if flip { sw - 1 - a } else { a },
                        sy + (j - top) * sh / hh,
                    );
                    let idx = (j * cw + i) as usize;
                    c.pixels[idx] = over(alpha(col, opacity), c.pixels[idx])
                }
            }
        };
        if !front {
            let cap = 128.min(h as i32 / 2);
            for j in 0..ch {
                let y = (j as f64 / sc) as i32;
                let yy = if y < cap {
                    y
                } else if y >= h as i32 - cap {
                    (512 - h as i32 + y).min(511)
                } else {
                    128 + (y - cap) % 256
                };
                for x in 0..cw {
                    let p = if h <= 80. {
                        self.img
                            .at((x as f64 / sc) as i32 % 768, 688 + 64 * row + j * 64 / ch)
                    } else {
                        self.img.at(384 + 64 * row + x * 64 / cw, yy)
                    };
                    let i = (j * cw + x) as usize;
                    c.pixels[i] = over(p, c.pixels[i])
                }
            }
            if tank.eye
                && let Some(t) = d
            {
                let frame = if t < 0.15 {
                    (t / 0.05) as i32
                } else if t < 0.82 {
                    3
                } else if t < 0.89 {
                    4
                } else if t < 1.96 {
                    5
                } else if t < 2.13 {
                    6
                } else if t < 2.19 {
                    7
                } else {
                    0
                };
                let a = (255. * (t / 0.09).min((2.24 - t) / 0.08).clamp(0., 1.)) as u32;
                c.box_at(0, 0, cw, ch, 0, rgba(0x081832, a * 69 / 255));
                blit(
                    c,
                    tank.x + 4.,
                    tank.y,
                    frame % 4 * 192,
                    592 + frame / 4 * 48,
                    192,
                    48,
                    false,
                    a,
                );
            }
            if self.bubbles {
                bubbles(w, h, sc, time, |x, y, col| {
                    if (0..cw).contains(&x) && (0..ch).contains(&y) {
                        let idx = (y * cw + x) as usize;
                        c.pixels[idx] = over(col, c.pixels[idx]);
                    }
                });
            }
        }
        for i in 0..self.n {
            let f = tank.locate(w, h, self.n, i, time, self.motion);
            if (i % 3 == 1) != front || self.motion && f.lap < tank.eaten[i as usize] {
                continue;
            }
            let y = if let Some(t) = d
                && tank.target == Some((i, f.lap))
            {
                f.y + (tank.y - f.y) * ease((t - 3.9) / 1.1)
            } else {
                f.y
            };
            let sx = ((time * (9. + i as f64 * 0.55) + (3 * i) as f64) as i32 % 8) * 48;
            blit(
                c,
                f.x,
                y,
                sx,
                (self.hab * 8 + f.species) * 32,
                48,
                32,
                f.left,
                255,
            )
        }
        if front
            && !tank.eye
            && let Some(t) = d
        {
            let contact = if tank.right { tank.x } else { w - tank.x };
            let strike = contact - 33.;
            let approach = strike - 84f64.min(contact * 0.39);
            let centre = if tank.target.is_none() {
                -50. + (w + 100.) * t / 10.5
            } else if t < 4.46 {
                -50. + (approach + 50.) * t / 4.46
            } else if t < 5. {
                approach + (strike - approach) * ease((t - 4.46) / 0.54)
            } else {
                strike + (w + 50. - strike) * (t - 5.) / 5.5
            };
            let dive = ease((t - 3.5) / 1.5) * (1. - ease((t - 5.) / 1.7));
            let cruise = h / 2. + (t * 1.6).sin() * 2.;
            let depth = if h > w {
                tank.y - 7. + 2. * (t * 1.6).sin()
            } else {
                cruise + (tank.y - 7. - cruise) * dive
            };
            let beat = (t * 8. + ease((t - 4.1) / 1.4) * 9.) as i32 % 8;
            let jaw = tank.target.is_some() && (4.72..5.06).contains(&t);
            blit(
                c,
                if tank.right { centre } else { w - centre },
                depth,
                beat * 96,
                512 + 40 * jaw as i32,
                96,
                40,
                !tank.right,
                255,
            );
            if tank.target.is_some() && (5.0..6.0).contains(&t) {
                let age = t - 5.;
                for i in 0..16 {
                    let reach = (1. - (-age * 4.).exp()) * (6 + i % 6 * 3) as f64;
                    let angle = i as f64 * 2.4;
                    c.box_at(
                        px(tank.x + reach * angle.cos()),
                        px(tank.y + reach * 0.6 * angle.sin() - age * 7.),
                        px((1 + i % 3) as f64),
                        px((1 + i % 2) as f64),
                        0,
                        rgba(
                            if i % 4 == 0 {
                                0xb6ffff
                            } else if i % 2 == 0 {
                                0xef4555
                            } else {
                                0xa32949
                            },
                            (255. * (1. - ease(age))) as u32,
                        ),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod parity {
    use super::*;
    #[test]
    fn original_metrics_and_clipping() {
        for dpi in [96, 120, 144, 192] {
            for edge in 0..4 {
                for tray in [false, true] {
                    let mut b = Bar {
                        dpi,
                        edge,
                        tray,
                        ..Default::default()
                    };
                    b.layout(19, 8, 1920);
                    if dpi == 96 {
                        let add = if tray { 0 } else { 42 };
                        assert_eq!(
                            (b.width, b.height),
                            if b.vertical() {
                                (66, 402 + add)
                            } else {
                                (430 + add, 59)
                            }
                        );
                    }
                    for i in 0..8 {
                        let (x, y) = b.center(i);
                        assert_eq!(b.hit(POINT { x, y }), i);
                    }
                    b.skin = std::rc::Rc::new(themes::Skin::Forge([0xff000000; 15]));
                    b.layout(14, 9, 1920);
                    assert_eq!(b.count, 9);
                    if dpi == 96 {
                        assert_eq!(b.width.max(b.height), if tray { 470 } else { 512 });
                        assert_eq!(b.width.min(b.height), 54);
                    }
                }
            }
        }
    }

    #[test]
    fn forge_leaves_the_outer_frame_clear() {
        for dpi in [96, 120, 144, 192] {
            for size in 0..5 {
                for edge in 0..4 {
                    for tray in [false, true] {
                        let mut b = Bar {
                            dpi: dock_dpi(dpi, size),
                            edge,
                            tray,
                            skin: std::rc::Rc::new(themes::Skin::Forge([0xff817d99; 15])),
                            ..Default::default()
                        };
                        b.colour.rim = 0x60606060;
                        b.layout(4, 4, 1920);
                        let c = b.render(&bridge::Library::default());
                        let (w, h) = (c.w as usize, c.h as usize);
                        for row in c.pixels.chunks_exact(w) {
                            assert_eq!((row[0], row[w - 1]), (0, 0));
                        }
                        assert!(
                            c.pixels[..w]
                                .iter()
                                .chain(&c.pixels[w * (h - 1)..])
                                .all(|&x| x == 0)
                        );
                        let (x, y) = b.center(0);
                        assert_eq!(c.pixels[y as usize * w + x as usize] >> 24, 255);
                    }
                }
            }
        }
    }
    #[test]
    fn orbit_drag_ignores_transparent_edges_and_releases_the_next_click() {
        let data = bridge::Library {
            games: vec![bridge::Entry::default(); 6],
            ..Default::default()
        };
        let mut live = orbit::Live::new(orbit::Style::default(), 6, 568, None);
        live.step(&data, None, false, false);
        let (_, width, height) = live.frame();
        let mut b = Bar {
            width,
            height,
            step: 1,
            orbit: Some(Box::new(live)),
            ..Default::default()
        };
        let outside = POINT {
            x: 0,
            y: height - 1,
        };
        assert!(!b.drop_inside(outside));
        let icon = (0..height)
            .find_map(|y| (0..width).map(|x| POINT { x, y }).find(|&p| b.hit(p) >= 0))
            .unwrap();
        b.drag_at(icon, 6);
        assert!(b.pointer.is_some() && b.gap.is_some());
        b.drag_at(outside, 6);
        b.reordered(&data);
        assert!(b.pointer.is_none() && b.gap.is_none() && b.pushed.is_none());
        assert!(b.hit(icon) >= 0)
    }
    #[test]
    fn drag_edges_across_rotations_dpi_and_cancel() {
        for edge in 0..4 {
            for dpi in [96, 144, 192] {
                let mut b = Bar {
                    edge,
                    dpi,
                    ..Default::default()
                };
                b.layout(18, 6, 4096);
                let pt = |axis: i32| {
                    if matches!(edge, 0 | 2) {
                        POINT { x: 12, y: axis }
                    } else {
                        POINT { x: axis, y: 12 }
                    }
                };
                let first = b.pad() + b.access;
                let end = first + 6 * b.step;
                b.drag_at(pt(first + 1), 18);
                assert_eq!(b.gap, Some(0));
                assert!(b.edge_scroll.is_none());
                b.drag_at(pt(end - 1), 18);
                assert_eq!(b.gap, Some(6));
                assert_eq!(b.edge_scroll.unwrap().0, 1);
                b.target = f64::from(b.step * 12);
                b.offset = b.target;
                b.drag_at(pt(end - 1), 18);
                assert_eq!(b.gap, Some(18));
                assert!(b.edge_scroll.is_none());
                b.drag_at(pt(first + 1), 18);
                assert_eq!(b.edge_scroll.unwrap().0, -1);
                b.drag_at(pt(-1), 18);
                assert!(b.pointer.is_none() && b.gap.is_none() && b.edge_scroll.is_none());
            }
        }
    }
    #[test]
    fn scaled_hits_match_all_scenes() {
        for dpi in [96, 120, 144, 192] {
            for edge in 0..4 {
                for theme in 0..3 {
                    let mut prior = (0, 0);
                    for size in 0..5 {
                        let mut dock = Bar {
                            dpi: dock_dpi(dpi, size),
                            edge,
                            skin: std::rc::Rc::new(match theme {
                                1 => themes::Skin::Aqua(themes::Image::default()),
                                2 => themes::Skin::Forge([0xff929293; 15]),
                                _ => themes::Skin::Standard,
                            }),
                            ..Default::default()
                        };
                        dock.layout(25, 12, 4096);
                        assert!(dock.width > prior.0 && dock.height > prior.1);
                        prior = (dock.width, dock.height);
                        assert_eq!(dock.count, 12);
                        for slot in 0..12 {
                            let (x, y) = dock.center(slot);
                            assert_eq!(dock.hit(POINT { x, y }), slot);
                        }
                        dock.layout(30, 24, 800);
                        assert!(dock.width.max(dock.height) <= 800);
                        dock.layout(30, 1, 800);
                        assert_eq!(dock.count, 1);
                        let (x, y) = dock.center(0);
                        assert_eq!(dock.hit(POINT { x, y }), 0);
                    }
                }
            }
        }
    }
    #[test]
    fn fish_turn_inside_both_dock_orientations() {
        let tank = Tank::default();
        for (w, h) in [(430., 59.), (66., 430.), (82., 59.), (66., 79.)] {
            for i in 0..6 {
                let mut last = tank.locate(w, h, 6, i, 0., true);
                for j in 1..1320 {
                    let f = tank.locate(w, h, 6, i, j as f64 / 25., true);
                    assert!(f.x >= 24. && f.x <= w - 24. && f.y >= 16. && f.y <= h - 16.);
                    assert!((last.x - f.x).abs() < 1.25);
                    assert_eq!(last.species, f.species);
                    last = f;
                }
            }
        }
    }
    #[test]
    fn stamp_polish_preserves_transparency_and_separates_materials() {
        for f in 0..3 {
            for on in [false, true] {
                assert_eq!(polish_stamp(0, 0, 0, f, on), 0);
                assert_eq!(polish_stamp(0x41200809, 43, 43, f, on), 0x41200809);
            }
        }
        let rim = |f| polish_stamp(0xff586070, 5, 5, f, true);
        assert_ne!(rim(0), rim(1));
        assert_ne!(rim(1), rim(2));
    }
    #[test]
    fn precision_wheel_finishes_on_whole_icons() {
        let mut b = Bar {
            dpi: 96,
            anim: true,
            ..Default::default()
        };
        b.layout(9, 4, 1920);
        let data = bridge::Library {
            games: vec![bridge::Entry::default(); 9],
            ..Default::default()
        };
        b.scroll(&data, -35);
        b.scroll(&data, -55);
        assert!(b.snap_at.is_some());
        b.snap_wheel(Instant::now() + Duration::from_secs(1));
        assert_eq!(b.target, b.step as f64);
        b.scroll(&data, -2400);
        assert_eq!(b.target, (b.step * 5) as f64);
        b.scroll(&data, 2400);
        assert_eq!(b.target, 0.);
    }
    #[test]
    fn animation_limits() {
        let mut tank = Tank {
            seed: 1234,
            next: 0.001,
            time: 1.,
            ..Default::default()
        };
        tank.advance(430., 59., 4, true);
        assert!(tank.start.is_some());
        assert!(tank.next >= 241. && tank.next <= 541.2);
        for t in 0..2400 {
            for i in 0..6 {
                let fish = tank.locate(430., 59., 6, i, t as f64 / 25., true);
                assert!((0..8).contains(&fish.species));
                assert!((11.0..46.0).contains(&fish.y));
            }
        }
        tank.advance(430., 59., 4, false);
        assert!(tank.start.is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coordinates() {
        for edge in 0..4 {
            let bar = Bar {
                edge,
                width: 260,
                height: 260,
                step: 52,
                count: 4,
                access: 39,
                ..Default::default()
            };
            for i in -1..4 {
                let (x, y) = bar.center(i);
                assert_eq!(bar.hit(POINT { x, y }), i);
            }
        }
    }
    #[test]
    fn alpha() {
        assert_eq!(over(0, 0xff112233), 0xff112233);
        assert_eq!(over(0xffabcdef, 0xff998866), 0xffabcdef);
    }
}

#[derive(Clone, Copy, Default)]
pub struct Paint {
    pub a: u32,
    pub b: u32,
    pub rim: u32,
    clear: bool,
}
pub fn component(i: u32, k: u32) -> (String, u32, u32) {
    let key = format!(
        "Color{}{}",
        i + 1,
        ["Hue", "Saturation", "Brightness"][k as usize]
    );
    let max = if k == 0 { 360 } else { 100 };
    let fallback = if k == 2 {
        if i == 0 { 92 } else { 52 }
    } else {
        0
    };
    let v = setting(&key, fallback).min(max);
    (key, v, max)
}
fn custom(i: u32) -> u32 {
    let h = component(i, 0).1 as f32 / 60.;
    let s = component(i, 1).1 as f32 / 100.;
    let v = component(i, 2).1 as f32 / 100.;
    let c = v * s;
    let x = c * (1. - (h % 2. - 1.).abs());
    let (r, g, b) = match h as u32 % 6 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    let chan = |a: f32| ((a + v - c) * 255.).round() as u32;
    rgba(chan(r) << 16 | chan(g) << 8 | chan(b), 224)
}
pub fn paint_for(mode: u32, tint: u32) -> Paint {
    let (a, rim) = match mode {
        0 => (rgba(0x0d0e16, 69), rgba(0xffffff, 38)),
        1 => (rgba(0x141414, 240), rgba(0x666666, 100)),
        2 => (custom(0), rgba(0xeeeeee, 128)),
        // Keep the dark backing stable. Windows supplies only the accent.
        _ => (
            rgba(panel::mix(0x242426, tint, 10), 244),
            rgba(panel::mix(0xcbcbd0, tint, 12), 50),
        ),
    };
    Paint {
        a,
        clear: mode == 0,
        b: if mode == 2 && preference("Gradient", true) {
            custom(1)
        } else {
            a
        },
        rim,
    }
}
impl Paint {
    // Use the layered window's native alpha, so the wallpaper shows through
    // without polling or copying the desktop. The lip catches light diagonally.
    pub(super) fn surface(&self, x: i32, y: i32, w: i32, h: i32, vertical: bool) -> u32 {
        if !self.clear {
            return if vertical {
                self.at(y, h - 1)
            } else {
                self.at(x, w - 1)
            };
        }
        let d = if vertical { x * 100 / w } else { y * 100 / h };
        let shade = 5 + (d - 45).max(0) * 10 / 55;
        let glass = over(rgba(0x020207, shade as u32), self.a);
        over(rgba(0xffffff, ((32 - d).max(0) * 10 / 32) as u32), glass)
    }
    fn edge(&self, x: i32, y: i32, w: i32, h: i32) -> u32 {
        if !self.clear {
            return self.rim;
        }
        let u = x as f32 / w.max(1) as f32;
        let v = y as f32 / h.max(1) as f32;
        let glint = (1. - ((u + v) * 0.5 - 0.5).abs() * 2.).clamp(0., 1.);
        let roll = (1. - glint).powi(3);
        let top = (1. - v).powi(8) * (1. - u);
        rgba(0xffffff, (23. + 85. * roll + 28. * top) as u32)
    }
    pub fn at(&self, n: i32, max: i32) -> u32 {
        if self.a == self.b {
            return self.a;
        }
        let f = |s| {
            (((self.a >> s & 255u32) * (max - n) as u32 + (self.b >> s & 255u32) * n as u32)
                / max.max(1) as u32)
                << s
        };
        f(0) | f(8) | f(16) | f(24)
    }
}
