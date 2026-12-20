use super::*;
use windows_sys::Win32::UI::Controls::*;

#[derive(Default)]
pub struct Bar {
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
    light: bool,
}
fn rgba(rgb: u32, a: u32) -> u32 {
    let chan = |n: u32| ((((rgb >> n) & 255) * a) / 255) << n;
    a << 24 | chan(0) | chan(8) | chan(16)
}
fn over(fg: u32, bg: u32) -> u32 {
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
                let offset = ((j * 32 / d * 32 + i * 32 / d) * 4) as usize;
                if !(0..self.w).contains(&(x + i)) || !(0..self.h).contains(&(y + j)) {
                    continue;
                }
                let dest = &mut self.pixels[((y + j) * self.w + x + i) as usize];
                *dest = over(
                    u32::from_le_bytes(raw[offset..offset + 4].try_into().unwrap()),
                    *dest,
                );
            }
        }
    }
    fn upload(&self) {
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
                    dock(),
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
impl Bar {
    fn vertical(&self) -> bool {
        matches!(self.edge, 0 | 2)
    }
    fn center(&self, i: i32) -> (i32, i32) {
        let axis = if i < 0 {
            self.access / 2 + 4
        } else {
            self.access + self.step * i + self.step / 2 + 6
        };
        if self.vertical() {
            (self.width / 2, axis)
        } else {
            (axis, self.height / 2)
        }
    }
    pub fn hit(&self, point: POINT) -> i32 {
        let pos = if self.vertical() { point.y } else { point.x };
        if self.step == 0 || pos < self.access + 6 {
            return -1;
        }
        let at = (pos - self.access - 6) / self.step;
        if at < self.count as i32 { at } else { -1 }
    }
    pub fn fit(&mut self, data: &bridge::Library, offscreen: bool) {
        unsafe {
            self.tray = !offscreen && preference("TrayAccess", false);
            self.edge = setting("DockEdge", 3).min(3);
            self.light = system_value(
                r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "AppsUseLightTheme",
                1,
            ) != 0;
            let mut area = RECT::default();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
            self.step = (GetDpiForSystem().clamp(96, 288) * 52 / 96) as i32;
            self.access = if self.tray { 0 } else { self.step * 39 / 52 };
            let along = if self.vertical() {
                area.bottom - area.top
            } else {
                area.right - area.left
            };
            let max = ((along - 32 - self.access) / self.step).max(1) as usize;
            self.count = data
                .games
                .len()
                .max(1)
                .min(max)
                .min(setting("VisibleCount", 12).clamp(1, 24) as usize);
            self.first = self.first.min(data.games.len().saturating_sub(self.count));
            self.hover = -2;
            let length = self.count as i32 * self.step + self.access + 12;
            let cross = self.step + 6;
            (self.width, self.height) = if self.vertical() {
                (cross, length)
            } else {
                (length, cross)
            };
            let x = match self.edge {
                0 => area.left + 8,
                2 => area.right - self.width - 8,
                _ => (area.left + area.right - self.width) / 2,
            };
            let y = match self.edge {
                1 => area.top + 8,
                3 => area.bottom - self.height - 8,
                _ => (area.top + area.bottom - self.height) / 2,
            };
            SetWindowPos(
                dock(),
                if preference("AlwaysOnTop", false) {
                    HWND_TOPMOST
                } else {
                    HWND_BOTTOM
                },
                if offscreen { -12000 } else { x },
                if offscreen { -12000 } else { y },
                self.width,
                self.height,
                SWP_NOACTIVATE,
            );
            self.paint(data);
            self.tooltips(data);
        }
    }
    pub fn scroll(&mut self, data: &bridge::Library, forward: bool) {
        let n = if forward {
            self.first
                .saturating_add(1)
                .min(data.games.len().saturating_sub(self.count))
        } else {
            self.first.saturating_sub(1)
        };
        if n != self.first {
            self.first = n;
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
                    dock(),
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                );
                SendMessageW(self.tooltip, TTM_SETDELAYTIME, TTDT_INITIAL as usize, 240);
            }
            let mut t = TTTOOLINFOW {
                cbSize: size_of::<TTTOOLINFOW>() as u32,
                hwnd: dock(),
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
        let (w, h) = (self.width, self.height);
        if w <= 0 || h <= 0 {
            return;
        }
        let mut c = Canvas {
            w,
            h,
            pixels: vec![0; (w * h) as usize],
        };
        let mut accent = 0xff0078d4u32;
        unsafe {
            let mut opaque = 0;
            windows_sys::Win32::Graphics::Dwm::DwmGetColorizationColor(&mut accent, &mut opaque);
        }
        let base = if self.light { 0xf7f7f8u32 } else { 0x242426 };
        let mix = |n: u32| ((((base >> n) & 255u32) * 11 + ((accent >> n) & 255u32)) / 12) << n;
        let ink = if self.light { 0xff202329 } else { 0xffffffff };
        let radius = self.step * 18 / 52;
        c.box_at(0, 0, w, h, radius, rgba(mix(0) | mix(8) | mix(16), 244));
        if !self.tray {
            let (x, y) = self.center(-1);
            let gap = self.step / 8;
            for i in -1..=1 {
                c.box_at(x + i * gap - 2, y - 2, 4, 4, 2, ink);
            }
            if data.update {
                c.box_at(x + 9, y - 11, 7, 7, 3, 0xff29cbb6)
            }
            if self.vertical() {
                c.box_at(14, self.access + 2, w - 28, 1, 0, 0x50454545)
            } else {
                c.box_at(self.access + 2, 14, 1, h - 28, 0, 0x50454545)
            }
        }
        for i in 0..self.count as i32 {
            let (x, y) = self.center(i);
            let d = self.step * 32 / 52;
            let a = self.step / 2 - 3;
            if self.hover == i {
                c.box_at(
                    x - a,
                    y - a,
                    2 * a,
                    2 * a,
                    10,
                    if self.light { 0x1c000000 } else { 0x28282828 },
                );
            }
            if let Some(entry) = data.games.get(self.first + i as usize) {
                if entry.image.len() == 4096 {
                    c.image(&entry.image, x - d / 2, y - d / 2, d);
                } else {
                    c.box_at(x - 11, y - 11, 22, 22, 6, 0xff4c83b3);
                    c.box_at(x - 6, y - 2, 12, 4, 2, ink);
                }
            } else {
                c.box_at(x - 7, y - 1, 14, 2, 1, ink);
                c.box_at(x - 1, y - 7, 2, 14, 1, ink);
            }
        }
        c.upload();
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
