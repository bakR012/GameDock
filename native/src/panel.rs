//! Native settings window. Coordinates below are DIPs, shared between painting and hit testing.
use super::*;
use crate::counter::position;
use std::sync::atomic::AtomicBool;
use windows_sys::Win32::UI::Controls::Dialogs::*;
pub const WIDTH: i32 = 840;
pub const HEIGHT: i32 = 580;
const STORE_ROWS: usize = 3;
const STORE_TABS: i32 = 78;
const STORE_TOP: i32 = STORE_TABS + 46;
const CARD_HEIGHT: i32 = 134;
const SAMPLE_W: i32 = 266;
const SAMPLE_H: i32 = CARD_HEIGHT - 28;
const CARD_STEP: i32 = CARD_HEIGHT + 11;
const STORE_BOTTOM: i32 = STORE_TOP + STORE_ROWS as i32 * CARD_STEP - 11;
const STORE_CARD: u32 = 2000;
const PREVIEW_Y: i32 = 214;
const PREVIEW_H: i32 = 188;
const PREVIOUS_THEME: u32 = 57;
const NEXT_THEME: u32 = 58;
const SWIPE_THEME: u32 = 59;
const THEME_MARK: u32 = 320;
const LAST_MARK: u32 = THEME_MARK + themes::CATALOG.len() as u32 - 1;
const BANNER_Y: i32 = 490;
static BUSY: AtomicBool = AtomicBool::new(false);
static WINDOW: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
const SELECT: u32 = WM_APP + 62;
const REFRESH_THEMES: u32 = WM_APP + 71;
const EXPIRY_TIMER: usize = 8;
const MOTION_TIMER: usize = 9;
const CHOICE_ROWS: usize = 7;
#[path = "catalog.rs"]
mod catalog;
#[path = "collection.rs"]
mod collection;
#[path = "display_ui.rs"]
mod display_ui;
#[path = "panel_motion.rs"]
mod panel_motion;
#[path = "storefront.rs"]
mod storefront;
pub fn alert(owner: HWND, text: &str) {
    unsafe {
        MessageBoxW(
            owner,
            wide(text).as_ptr(),
            wide("GameDock").as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}
pub fn url(s: &str) {
    let _ = try_url(s);
}
fn try_url(s: &str) -> bool {
    unsafe {
        let result = ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(s).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
        result as isize > 32
    }
}
pub fn choose(h: HWND, theme: bool) -> Option<PathBuf> {
    choose_with_filter(h, theme, false)
}
fn choose_with_filter(h: HWND, theme: bool, companion: bool) -> Option<PathBuf> {
    unsafe {
        let mut buf = [0u16; 8192];
        let filter = wide(if companion {
            "Applications & shortcuts\0*.exe;*.lnk\0"
        } else if theme {
            "GameDock theme\0*.gdtheme\0"
        } else {
            "Applications & shortcuts\0*.exe;*.lnk;*.url;*.jar\0All files\0*.*\0"
        });
        let mut o = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: h,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: buf.as_mut_ptr(),
            nMaxFile: buf.len() as u32,
            Flags: OFN_NODEREFERENCELINKS
                | OFN_FILEMUSTEXIST
                | OFN_PATHMUSTEXIST
                | OFN_NOCHANGEDIR
                | OFN_DONTADDTORECENT,
            ..Default::default()
        };
        if GetOpenFileNameW(&mut o) == 0 {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(
            &buf[..buf.iter().position(|x| *x == 0)?],
        )))
    }
}
fn folder(h: HWND) -> Option<PathBuf> {
    unsafe {
        let bi = BROWSEINFOW {
            hwndOwner: h,
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            ..Default::default()
        };
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let mut p = [0; 260];
        let yes = SHGetPathFromIDListW(pidl, p.as_mut_ptr());
        CoTaskMemFree(pidl.cast());
        if yes == 0 {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(
            &p[..p.iter().position(|v| *v == 0)?],
        )))
    }
}
fn rgb(c: u32) -> u32 {
    (c & 255) << 16 | (c & 0xff00) | (c >> 16) & 255
}
pub fn mix(a: u32, b: u32, n: u32) -> u32 {
    let f = |x: u32| ((((a >> x) & 255) * (100 - n) + ((b >> x) & 255) * n) / 100) << x;
    f(0) | f(8) | f(16)
}
#[derive(Clone, Copy)]
struct Spot {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    id: u32,
}
impl Spot {
    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

use windows_sys::Win32::Graphics::GdiPlus::*;
struct GraphicsToken(usize);
impl GraphicsToken {
    fn new() -> Self {
        unsafe {
            let mut id = 0;
            let input = GdiplusStartupInput {
                GdiplusVersion: 1,
                ..zeroed()
            };
            GdiplusStartup(&mut id, &input, null_mut());
            Self(id)
        }
    }
}
impl Drop for GraphicsToken {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { GdiplusShutdown(self.0) }
        }
    }
}
pub fn accent() -> u32 {
    let raw = system_value(
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent",
        "AccentColorMenu",
        system_value(r"Software\Microsoft\Windows\DWM", "AccentColor", 0),
    );
    if raw != 0 {
        return rgb(raw & 0xffffff);
    }
    let mut c = 0x687781;
    let mut opaque = 0;
    unsafe {
        windows_sys::Win32::Graphics::Dwm::DwmGetColorizationColor(&mut c, &mut opaque);
    }
    c & 0xffffff
}
const W: i32 = 612;
const X: i32 = 209;
const BOTTOM: i32 = 570;
// Cache the raw curved edge once. The card behind it changes on hover and press.
struct StoreSample {
    id: usize,
    pixels: Vec<u32>,
    edge: Vec<(usize, u32, u32)>,
    background: Option<u32>,
}
fn preview_corners(w: i32, h: i32, mut visit: impl FnMut(usize, u32)) {
    const R: i32 = 13;
    for dy in 1..=R {
        for dx in 1..=R {
            let dist = dx * dx + dy * dy;
            if dist <= R * R {
                continue;
            }
            let coverage =
                (((R + 1) as f32 - (dist as f32).sqrt()).clamp(0., 1.) * 100.).round() as u32;
            for x in [R - dx, w - 1 - R + dx] {
                for y in [R - dy, h - 1 - R + dy] {
                    visit((y * w + x) as usize, coverage);
                }
            }
        }
    }
}
impl StoreSample {
    fn new(id: usize, pixels: Vec<u32>, w: i32, h: i32) -> Self {
        let mut edge = Vec::new();
        preview_corners(w, h, |i, coverage| edge.push((i, pixels[i], coverage)));
        Self {
            id,
            pixels,
            edge,
            background: None,
        }
    }
    fn on(&mut self, background: u32) -> &[u32] {
        if self.background != Some(background) {
            for &(i, original, coverage) in &self.edge {
                self.pixels[i] = 0xff000000 | mix(background, original, coverage);
            }
            self.background = Some(background);
        }
        &self.pixels
    }
}
#[derive(Default, PartialEq, Eq, Debug, Copy, Clone)]
enum Subpage {
    #[default]
    Home,
    Performance,
    Minecraft,
    League,
    Discovery,
}
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    GitHub,
    Law,
    Gpl,
}

#[derive(Default)]
struct Ui {
    selection: collection::Selection,
    badges: collection::Badges,
    about_marks: [Option<image::RgbaImage>; 3],
    page: u32,
    scene: u32,
    en: bool,
    light: bool,
    banner: storefront::Banner,
    accent: u32,
    tint: u32,
    scale: i32,
    hot: u32,
    fx: panel_motion::Motion,
    resources: panel_motion::Resources,
    body_shift: i32,
    refresh_pointer: bool,
    hud_wheel: i32,
    displays: Vec<brightness::Display>,
    display_numbers: Vec<display_ui::Number>,
    daylight: Option<(u32, bool, Vec<u32>)>,
    down: u32,
    focus: u32,
    spots: Vec<Spot>,
    preview: Option<(u32, themes::Image)>,
    owned: [bool; themes::CATALOG.len()],
    next_expiry: Option<u64>,
    store: bool,
    preview_row: Option<u32>,
    orbit_tab: Option<usize>,
    orbit_view: Option<Box<orbit_ui::View>>,
    owned_only: bool,
    store_offset: i32,
    store_wheel: i32,
    samples: Vec<StoreSample>,
    film: Option<catalog::Film>,
    film_slot: Option<(i32, u32)>,
    tick: i32,
    screen: Vec<Screen>,
    info: String,
    editing: bool,
    editor_origin: Option<u32>,
    dock_demo: Option<u32>,
    reef_demo: Option<(u32, bool, bool)>,
    hud_demo: Option<(bool, counter::Layout)>,
    hud_profile: String,
    hud_games: Vec<position::Choice>,
    hud_start: usize,
    hud_preview: counter::Preview,
    subpage: Subpage,
    advanced_hud: bool,
    fps_access: performance_access::Access,
    launchers: Vec<(String, String)>,
    menu: u32,
    offset: i32,
    limit: i32,
    start: i32,
    colour: u32,
    demo: [u32; 4],
    clip: bool,
    drag_x: i32,
    page_wheel: i32,
    drag_y: i32,
    drag_offset: i32,
}
fn this_build_starts_with_windows() -> bool {
    let Some(entry) = reg_string(bridge::RUN, "GameDock") else {
        return false;
    };
    env::current_exe().is_ok_and(|path| {
        entry
            .trim()
            .trim_matches('"')
            .eq_ignore_ascii_case(&path.to_string_lossy())
    })
}
impl Ui {
    fn new(page: u32) -> Self {
        let mut u = Self {
            page: if page == 5 { 2 } else { page.min(4) },
            subpage: if page == 5 {
                Subpage::Minecraft
            } else {
                Subpage::Home
            },
            en: preference("English", false),
            scale: 96,
            scene: setting("DockScene", 0).min((themes::CATALOG.len() - 1) as u32),
            screen: Self::display_list(),
            ..Default::default()
        };
        if u.subpage == Subpage::Minecraft {
            u.scan()
        }
        u.refresh_ownership();
        u.scene = u.active();
        u.colours();
        u
    }
    fn colours(&mut self) {
        self.light = false;
        self.tint = accent();
        self.recolor();
    }
    fn recolor(&mut self) {
        let t = self.tint;
        let lum = ((t >> 16) * 213 + (t >> 8 & 255) * 715 + (t & 255) * 72) / 1000;
        self.accent = if self.light {
            mix(0x08090b, t, (10900 / lum.max(1)).min(88))
        } else {
            mix(0xfafafb, t, (7800 / (255 - lum).max(1)).min(80))
        };
        // Neutral Windows tints need enough chroma to identify interactive elements.
        if !self.light {
            let rgb = [t >> 16, (t >> 8) & 255, t & 255];
            if rgb.iter().max().unwrap() - rgb.iter().min().unwrap() < 40 {
                self.accent = mix(0x80bcff, self.accent, 18)
            }
        }
    }
    fn t<'a>(&self, en: &'a str, ar: &'a str) -> &'a str {
        if self.en { en } else { ar }
    }
    fn dim(&self, x: i32) -> i32 {
        (x * self.scale + 48).div_euclid(96)
    }
    fn x(&self, x: i32, w: i32) -> i32 {
        if self.en { x } else { WIDTH - x - w }
    }
    fn fg(&self) -> u32 {
        if self.light { 0x212327 } else { 0xf4f4f5 }
    }
    fn muted(&self) -> u32 {
        if self.light { 0x585b64 } else { 0xb9bbc3 }
    }
    fn rail(&self) -> u32 {
        if self.light { 0x888c94 } else { 0x82848b }
    }
    fn bg(&self) -> u32 {
        mix(if self.light { 0xf7f7f9 } else { 0x101217 }, self.tint, 3)
    }
    fn card(&self) -> u32 {
        mix(if self.light { 0xffffff } else { 0x1b1e25 }, self.tint, 2)
    }
    fn surface(&self, id: u32, on: bool) -> u32 {
        let heat = self.hover(id);
        let idle = if on {
            mix(self.card(), self.accent, 18)
        } else {
            mix(self.card(), self.fg(), 6)
        };
        mix(
            idle,
            if on { self.accent } else { self.fg() },
            heat * (if on { 12 } else { 7 }) / 100,
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn box_at(&self, dc: HDC, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        if w <= 0 || h <= 0 || y >= HEIGHT || y + h <= 0 {
            return;
        }
        let left = self.x(x, w);
        let (x0, y0, x1, y1) = (
            self.dim(left),
            self.dim(y),
            self.dim(left + w),
            self.dim(y + h),
        );
        let d = self.dim(2 * r).min(x1 - x0).min(y1 - y0);
        unsafe {
            if d < 2 {
                let brush = CreateSolidBrush(rgb(c));
                FillRect(
                    dc,
                    &RECT {
                        left: x0,
                        top: y0,
                        right: x1,
                        bottom: y1,
                    },
                    brush,
                );
                DeleteObject(brush);
                return;
            }
            let (mut gfx, mut brush, mut shape) = (null_mut(), null_mut(), null_mut());
            if GdipCreateFromHDC(dc, &mut gfx) != 0 {
                return;
            }
            GdipSetSmoothingMode(gfx, SmoothingModeAntiAlias);
            GdipCreatePath(FillModeAlternate, &mut shape);
            GdipCreateSolidFill(0xff000000 | c, &mut brush);
            for (x, y, angle) in [
                (x0, y0, 180.),
                (x1 - d, y0, 270.),
                (x1 - d, y1 - d, 0.),
                (x0, y1 - d, 90.),
            ] {
                GdipAddPathArcI(shape, x, y, d, d, angle, 90.);
            }
            GdipClosePathFigure(shape);
            GdipFillPath(gfx, brush.cast(), shape);
            GdipDeleteBrush(brush.cast());
            GdipDeletePath(shape);
            GdipDeleteGraphics(gfx);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn text(&self, dc: HDC, b: [i32; 4], s: &str, size: i32, bold: bool, color: u32, center: bool) {
        let [x, y, w, h] = b;
        if h <= 0 || w <= 0 || y >= HEIGHT || y + h <= 0 || s.is_empty() {
            return;
        }
        let x = self.x(x, w);
        let icon = s.chars().any(|v| ('\u{e000}'..='\u{f8ff}').contains(&v));
        let rtl = !self.en && !icon && s.chars().any(|v| ('\u{0600}'..='\u{06ff}').contains(&v));
        unsafe {
            let font = self.resources.font(self.dim(size), icon, bold);
            let old = SelectObject(dc, font);
            SetTextColor(dc, rgb(color));
            SetBkMode(dc, TRANSPARENT as i32);
            let mut rect = RECT {
                left: self.dim(x),
                top: self.dim(y),
                right: self.dim(x + w),
                bottom: self.dim(y + h),
            };
            let flags = DT_SINGLELINE
                | DT_VCENTER
                | DT_END_ELLIPSIS
                | DT_NOPREFIX
                | if center {
                    DT_CENTER
                } else if !self.en {
                    DT_RIGHT
                } else {
                    0
                }
                | if rtl { DT_RTLREADING } else { 0 };
            // Draw the glyphs on the final pixel grid using the Windows text rasterizer.
            DrawTextW(dc, wide(s).as_ptr(), -1, &mut rect, flags);
            SelectObject(dc, old);
        }
    }
    fn spot(&mut self, id: u32, b: [i32; 4]) {
        let [x, y, w, h] = b;
        let top = if self.clip { self.start } else { 0 };
        let bottom = if self.clip {
            self.scroll_bottom()
        } else {
            HEIGHT
        };
        if y + h > top && y < bottom {
            self.spots.push(Spot {
                x: self.x(x, w),
                y: y.max(top) + self.body_shift,
                w,
                h: (y + h).min(bottom) - y.max(top),
                id,
            });
        }
    }
    fn tile_fill(&self, id: u32, c: u32) -> u32 {
        mix(c, self.bg(), self.pressure(id) * 21 / 100)
    }
    fn tile_fill_only(&self, dc: HDC, id: u32, b: [i32; 4], bg: u32) {
        let [x, y, w, h] = b;
        self.box_at(
            dc,
            x,
            y,
            w,
            h,
            10,
            if id == self.focus {
                mix(bg, self.accent, 21)
            } else {
                self.tile_fill(id, bg)
            },
        );
    }
    fn action(&mut self, dc: HDC, id: u32, b: [i32; 4], icon: &str, label: &str, primary: bool) {
        let [x, y, w, h] = b;
        let heat = self.hover(id);
        let fill = if primary {
            mix(self.accent, 0xffffff, heat * 18 / 100)
        } else {
            self.surface(id, false)
        };
        let ink = if primary { 0x101722 } else { self.fg() };
        self.tile(dc, id, b, false, fill);
        let dy = (self.pressure(id) > 40) as i32;
        self.text(
            dc,
            [x + 9, y + dy, 22, h],
            icon,
            15,
            false,
            if primary { ink } else { self.accent },
            true,
        );
        self.text(dc, [x + 30, y + dy, w - 38, h], label, 14, true, ink, true);
    }
    fn forward(&self, dc: HDC, id: u32, x: i32, y: i32, h: i32, color: u32) {
        let heat = self.hover(id);
        self.text(
            dc,
            [x + (heat as i32 * 4 / 100), y, 22, h],
            if self.en { "" } else { "" },
            13,
            false,
            mix(self.muted(), color, heat),
            true,
        );
    }
    fn tile(&mut self, dc: HDC, id: u32, b: [i32; 4], on: bool, c: u32) {
        let [x, y, w, h] = b;
        self.spot(id, b);
        let border = on || self.focus == id;
        let inset = border as i32;
        if border {
            self.box_at(
                dc,
                x,
                y,
                w,
                h,
                11,
                if self.focus == id {
                    self.accent
                } else {
                    mix(c, self.accent, 48)
                },
            );
        }
        self.box_at(
            dc,
            x + inset,
            y + inset,
            w - inset * 2,
            h - inset * 2,
            11 - inset,
            self.tile_fill(id, c),
        );
    }
    fn btn(&mut self, dc: HDC, id: u32, b: [i32; 4], s: &str, on: bool) {
        self.tile(dc, id, b, on, self.surface(id, on));
        let [x, y, w, h] = b;
        self.text(
            dc,
            [x, y + (self.pressure(id) > 40) as i32, w, h],
            s,
            14,
            on,
            if on { self.accent } else { self.fg() },
            true,
        );
    }
    fn label(&self, dc: HDC, y: i32, s: &str) {
        self.text(dc, [212, y, 606, 24], s, 13, false, self.muted(), false)
    }
    fn control(&mut self, dc: HDC, id: u32, y: i32, title: &str, glyph: &str, on: bool) {
        self.tile(
            dc,
            id,
            [X, y, W, 46],
            false,
            mix(self.card(), self.fg(), self.hover(id) * 5 / 100),
        );
        if glyph == "win" {
            for i in 0..4 {
                self.box_at(
                    dc,
                    227 + 9 * (i % 2),
                    y + 15 + 9 * (i / 2),
                    7,
                    7,
                    0,
                    self.muted(),
                )
            }
        } else {
            self.text(dc, [224, y, 22, 46], glyph, 16, false, self.muted(), true)
        }
        let a = if glyph.is_empty() { 225 } else { 257 };
        self.text(dc, [a, y, 754 - a, 46], title, 14, false, self.fg(), false);
        let stage = self.toggle_level(id);
        let amount = if on { stage } else { 100 - stage };
        let halo = self.hover(id) * 12 / 100;
        let off = mix(self.card(), self.fg(), 24 + halo);
        self.box_at(dc, 765, y + 12, 40, 22, 11, mix(off, self.accent, amount));
        let reach = (self.pressure(id) / 32) as i32;
        let center = 776 + (18 * amount as i32 + 50) / 100;
        self.box_at(
            dc,
            center - 7 - reach * amount as i32 / 100,
            y + 16,
            14 + reach,
            14,
            7,
            mix(self.fg(), self.bg(), amount),
        );
    }
    fn section(&mut self, dc: HDC, y: i32, label: &str, id: u32, opts: &[(&str, i32)], ix: usize) {
        self.box_at(dc, X, y, W, 86, 16, self.card());
        self.text(
            dc,
            [225, y + 10, 570, 21],
            label,
            14,
            true,
            self.fg(),
            false,
        );
        let mut x = 224;
        for (i, (s, w)) in opts.iter().enumerate() {
            self.btn(dc, id + i as u32, [x, y + 39, *w, 34], s, i == ix);
            x += w + 5;
        }
    }
    fn display_list() -> Vec<Screen> {
        let mut list = screens();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        list
    }
    fn display_names(&self) -> Vec<String> {
        let mut names = vec![
            self.t("Primary display", "الشاشة الرئيسية").to_string(),
            self.t("All displays", "كل الشاشات").to_string(),
        ];
        for (i, m) in self.screen.iter().enumerate() {
            let n = m
                .name
                .rsplit('Y')
                .next()
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(i + 1);
            names.push(format!(
                "{} {n} (\u{200e}{} × {})",
                self.t("Display", "شاشة"),
                m.bounds.right - m.bounds.left,
                m.bounds.bottom - m.bounds.top
            ));
        }
        names
    }
    fn reload_choices(&mut self) {
        self.hud_games = position::games();
        if !self.hud_games.iter().any(|g| g.key == self.hud_profile) {
            self.hud_profile.clear()
        }
        self.hud_start = self.hud_start.min(self.last_start());
    }
    fn last_start(&self) -> usize {
        self.hud_games.len().saturating_sub(CHOICE_ROWS)
    }
    fn open_choices(&mut self) {
        let at = self
            .hud_games
            .iter()
            .position(|g| g.key == self.hud_profile)
            .unwrap_or(0);
        self.hud_start = at.saturating_sub(CHOICE_ROWS / 2).min(self.last_start());
        self.menu = 164;
        self.hud_wheel = 0;
        self.focus = 1000 + (at - self.hud_start) as u32;
    }
    fn scroll_choices(&mut self, delta: i32) {
        self.hud_wheel += delta;
        let lines = self.hud_wheel / 60;
        self.hud_wheel %= 60;
        if lines != 0 {
            self.hud_start =
                (self.hud_start as i32 - lines).clamp(0, self.last_start() as i32) as usize;
            self.focus = 0;
            self.hot = 0;
            self.fx.clear_hover();
        }
    }
    fn navigate_choices(&mut self, key: u16) {
        let current = self.hud_start + self.focus.saturating_sub(1000) as usize;
        let last = self.hud_games.len().saturating_sub(1);
        let next = match key {
            VK_HOME => 0,
            VK_END => last,
            VK_UP => current.saturating_sub(1),
            VK_DOWN => (current + 1).min(last),
            VK_PRIOR => current.saturating_sub(CHOICE_ROWS),
            _ => (current + CHOICE_ROWS).min(last),
        };
        self.hud_start = self
            .hud_start
            .min(next)
            .max((next + 1).saturating_sub(CHOICE_ROWS));
        self.focus = 1000 + (next - self.hud_start) as u32;
        self.hot = 0
    }
    fn choice_thumb(&self) -> (i32, i32) {
        let span = 34 * CHOICE_ROWS as i32 - 6;
        let size = (span * CHOICE_ROWS as i32 / self.hud_games.len().max(1) as i32).clamp(24, span);
        (size, span - size)
    }
    fn hud_label(&self, key: &str) -> String {
        if !key.is_empty()
            && let Some(g) = self.hud_games.iter().find(|g| g.key == key)
        {
            return g.name.clone();
        }
        self.t("All games", "كل الألعاب").into()
    }
    fn game_icon(&self, dc: HDC, index: usize, x: i32, y: i32, bg: u32) {
        let Some(g) = self.hud_games.get(index) else {
            return;
        };
        if g.key.is_empty() {
            self.text(dc, [x, y, 22, 22], "\u{e7fc}", 16, false, self.fg(), true);
            return;
        }
        if g.icon.len() != 4096 {
            return;
        }
        let mut pixels = [0u32; 1024];
        for (out, rgba) in pixels.iter_mut().zip(g.icon.as_chunks::<4>().0) {
            *out = bar::over(u32::from_le_bytes(*rgba), bg | 0xff000000)
        }
        bitmap(
            dc,
            self.dim(self.x(x, 22)),
            self.dim(y),
            self.dim(22),
            self.dim(22),
            32,
            32,
            &pixels,
        );
    }
    fn options(&self, id: u32) -> (Vec<String>, usize) {
        if id == 164 {
            let page = self.hud_games.iter().skip(self.hud_start).take(CHOICE_ROWS);
            let ix = page
                .clone()
                .position(|g| g.key == self.hud_profile)
                .unwrap_or(usize::MAX);
            let labels = page
                .map(|g| {
                    if g.key.is_empty() {
                        self.hud_label("")
                    } else {
                        g.name.clone()
                    }
                })
                .collect();
            return (labels, ix);
        }
        match id {
            24 => {
                let current = reg_string(bridge::PREFS, "Display").unwrap_or_default();
                let mut names = self.display_names();
                let ix = match current.as_str() {
                    "" | "primary" => 0,
                    "all" => 1,
                    _ => self
                        .screen
                        .iter()
                        .position(|s| s.name.eq_ignore_ascii_case(&current))
                        .map_or_else(
                            || {
                                names.push(
                                    self.t(
                                        "Saved display disconnected",
                                        "الشاشة المحفوظة غير متصلة",
                                    )
                                    .into(),
                                );
                                names.len() - 1
                            },
                            |i| i + 2,
                        ),
                };
                (names, ix)
            }
            25 => (vec!["العربية".into(), "English".into()], self.en as usize),
            22 => (
                vec![
                    self.t("⋯ On the dock", "⋯ على الشريط").into(),
                    self.t("System tray icon", "أيقونة بجانب الساعة").into(),
                ],
                preference("TrayAccess", false) as usize,
            ),
            _ => {
                let mut names = vec![self.t("Automatic", "تلقائي").into()];
                names.extend(self.launchers.iter().map(|v| v.0.clone()));
                let current = bridge::list(bridge::PREFS, "MinecraftLauncher");
                let ix = self
                    .launchers
                    .iter()
                    .position(|v| Some(&v.1) == current.get(1))
                    .map_or(0, |i| i + 1);
                (names, ix)
            }
        }
    }
    fn dropdown(&mut self, dc: HDC, id: u32, y: i32, title: &str, glyph: &str, width: i32) {
        self.box_at(
            dc,
            X,
            y,
            W,
            52,
            11,
            mix(self.card(), self.fg(), self.hover(id) * 4 / 100),
        );
        self.text(dc, [224, y, 22, 52], glyph, 16, false, self.muted(), true);
        self.text(
            dc,
            [257, y, 530 - width, 52],
            title,
            14,
            false,
            self.fg(),
            false,
        );
        let (names, i) = self.options(id);
        let w = if id == 24 && i > 1 { 243 } else { width };
        self.tile(
            dc,
            id,
            [808 - w, y + 9, w, 34],
            self.menu == id,
            self.surface(id, false),
        );
        self.text(
            dc,
            [821 - w, y + 8, w - 45, 36],
            &names[i],
            14,
            false,
            self.fg(),
            false,
        );
        self.text(
            dc,
            [779, y + (self.hover(id) / 60) as i32, 26, 52],
            if self.menu == id {
                "\u{e70e}"
            } else {
                "\u{e70d}"
            },
            11,
            false,
            self.accent,
            true,
        );
    }
    fn popup(&mut self, dc: HDC) {
        let id = self.menu;
        if id == 0 {
            return;
        }
        let Some(item) = self.spots.iter().find(|s| s.id == id).copied() else {
            self.menu = 0;
            return;
        };
        let (items, ix) = self.options(id);
        let height = items.len() as i32 * 34 + 12;
        let w = match id {
            24 => 252,
            164 => item.w.max(300),
            _ => item.w.max(175),
        };
        let x = self.x(item.x, item.w) + item.w - w;
        let top = if item.y + item.h + height + 5 > BOTTOM {
            (item.y - height - 5).max(6)
        } else {
            item.y + item.h + 5
        };
        self.box_at(dc, x - 1, top - 1, w + 2, height + 2, 14, self.rail());
        self.box_at(dc, x, top, w, height, 13, self.card());
        let scroll = id == 164 && self.last_start() > 0;
        if scroll {
            let (size, room) = self.choice_thumb();
            let y = top + 9 + room * self.hud_start as i32 / self.last_start() as i32;
            self.box_at(
                dc,
                x + w - 9,
                y,
                4,
                size,
                2,
                if self.down == 999 {
                    self.accent
                } else {
                    self.rail()
                },
            );
            self.spot(999, [x + w - 14, y, 14, size]);
        }
        let w = w - if scroll { 10 } else { 0 };
        for (i, s) in items.iter().enumerate() {
            let row = 1000 + i as u32;
            let y = top + 6 + 34 * i as i32;
            self.spot(row, [x + 5, y, w - 10, 33]);
            if self.hot == row || self.focus == row || ix == i {
                self.box_at(dc, x + 5, y, w - 10, 33, 9, self.surface(row, ix == i));
            }
            if ix == i {
                self.text(
                    dc,
                    [x + 7, y, 26, 33],
                    "\u{e73e}",
                    12,
                    false,
                    self.accent,
                    true,
                )
            }
            let extra = if id == 164 && self.hud_start + i < self.hud_games.len() {
                self.game_icon(
                    dc,
                    self.hud_start + i,
                    x + 34,
                    y + 5,
                    if self.hot == row || self.focus == row || ix == i {
                        self.surface(row, ix == i)
                    } else {
                        self.card()
                    },
                );
                28
            } else {
                0
            };
            self.text(
                dc,
                [x + 35 + extra, y, w - 42 - extra, 33],
                s,
                14,
                false,
                self.fg(),
                false,
            )
        }
    }

    fn brand(&mut self, dc: HDC, x: i32, y: i32, d: i32) {
        let size = self.dim(d);
        let icon = self.resources.icon(size);
        if !icon.is_null() {
            unsafe {
                DrawIconEx(
                    dc,
                    self.dim(self.x(x, d)) + (size + 16) / 32,
                    self.dim(y) - (size + 16) / 32,
                    icon,
                    size,
                    size,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
            }
        }
    }
    fn draw(&mut self, dc: HDC) {
        self.spots.clear();
        self.body_shift = 0;
        self.clip = false;
        self.box_at(dc, 0, 0, WIDTH, HEIGHT, 0, self.bg());
        self.box_at(
            dc,
            0,
            0,
            185,
            HEIGHT,
            0,
            mix(if self.light { 0xedeef1 } else { 0x15181e }, self.tint, 4),
        );
        self.box_at(dc, 19, 23, 34, 34, 10, mix(0x222d3d, self.accent, 20));
        self.brand(dc, 24, 28, 24);
        self.text(dc, [63, 1, 119, 78], "GameDock", 18, true, self.fg(), false);
        let titles = [
            self.t("General", "عام"),
            self.t("Library", "المكتبة"),
            self.t("Games", "الألعاب"),
            self.t("Appearance", "المظهر"),
            self.t("About", "عن التطبيق"),
            self.t("Brightness", "السطوع"),
        ];
        let rail_bg = mix(if self.light { 0xedeef1 } else { 0x15181e }, self.tint, 4);
        let marker = self.nav_position();
        self.box_at(dc, 12, marker, 162, 44, 11, mix(rail_bg, self.accent, 13));
        self.box_at(dc, 12, marker + 11, 3, 22, 2, self.accent);
        for (index, (id, glyph)) in [
            (1u32, "\u{e713}"),
            (2, "\u{e8f1}"),
            (3, "\u{e7fc}"),
            (4, "\u{e790}"),
            (6, "\u{e706}"),
            (5, "\u{e946}"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 82 + index as i32 * 50;
            let on = self.page == id - 1;
            self.spot(id, [12, y, 162, 44]);
            let heat = self.hover(id);
            if heat > 0 || self.focus == id {
                let base = if marker == y {
                    mix(rail_bg, self.accent, 13)
                } else {
                    rail_bg
                };
                let fill = mix(
                    base,
                    self.accent,
                    if self.focus == id { 20 } else { heat * 8 / 100 },
                );
                self.tile_fill_only(dc, id, [16, y, 158, 44], fill)
            }
            let push = (heat / 45) as i32;
            self.text(
                dc,
                [24 + push, y, 24, 44],
                glyph,
                17,
                false,
                if on {
                    self.accent
                } else {
                    mix(self.muted(), self.accent, heat)
                },
                true,
            );
            self.text(
                dc,
                [57 + push, y, 110, 44],
                titles[id as usize - 1],
                14,
                on,
                if on {
                    self.fg()
                } else {
                    mix(0xd1d5df, self.fg(), heat)
                },
                false,
            );
        }
        self.box_at(dc, 20, 476, 145, 1, 0, mix(rail_bg, self.fg(), 10));
        let heat = self.hover(98);
        let exit = mix(self.muted(), 0xff9d9d, heat);
        self.spot(98, [12, 488, 162, 42]);
        self.tile_fill_only(
            dc,
            98,
            [12, 488, 162, 42],
            mix(rail_bg, 0xff7c82, heat * 11 / 100),
        );
        self.text(dc, [23, 488, 22, 42], "", 15, false, exit, true);
        self.text(
            dc,
            [51, 488, 121, 42],
            self.t("Exit GameDock", "خروج من GameDock"),
            13,
            false,
            exit,
            false,
        );
        self.text(
            dc,
            [23, 535, 150, 27],
            concat!("v", env!("CARGO_PKG_VERSION"), "  ·  bakR"),
            12,
            false,
            mix(self.muted(), rail_bg, 19),
            false,
        );
        let catalog = self.page == 3 && (self.store || self.preview_row.is_some());
        let nested = self.subpage != Subpage::Home || self.theme_editor() || catalog;
        let back = if self.store {
            56
        } else if self.preview_row.is_some() {
            53
        } else {
            46
        };
        if nested {
            let bg = mix(self.bg(), self.accent, self.hover(back) * 12 / 100);
            self.tile(dc, back, [X, 21, 36, 36], false, bg);
            self.text(
                dc,
                [X, 21, 36, 36],
                if self.en { "\u{e72b}" } else { "\u{e72a}" },
                17,
                false,
                self.fg(),
                true,
            );
        }
        self.text(
            dc,
            [
                if nested { X + 46 } else { 210 },
                1,
                if nested { 340 } else { 390 },
                76,
            ],
            if self.theme_editor() {
                self.theme_name(self.scene as usize)
            } else if self.page == 3 && (self.store || self.preview_row.is_some()) {
                self.t("Theme store", "متجر المظاهر")
            } else if self.subpage == Subpage::League {
                "League of Legends"
            } else if self.subpage == Subpage::Discovery {
                self.t("Review games", "مراجعة الألعاب")
            } else if nested && self.subpage == Subpage::Minecraft {
                "Minecraft"
            } else if nested {
                self.t("Performance", "الأداء")
            } else {
                titles[self.page as usize]
            },
            24,
            true,
            self.fg(),
            false,
        );
        if self.page == 5 {
            self.action(
                dc,
                170,
                [653, 21, 120, 36],
                "\u{e72c}",
                self.t("Refresh", "تحديث"),
                false,
            );
        }
        if self.orbit_editor() {
            let width = if self.en { 94 } else { 146 };
            self.action(
                dc,
                603,
                [774 - width, 21, width, 36],
                "\u{e777}",
                self.t("Reset", "إعادة الضبط"),
                false,
            );
        }
        self.spot(99, [785, 21, 36, 36]);
        self.tile_fill_only(
            dc,
            99,
            [785, 21, 36, 36],
            mix(self.bg(), 0xff7c82, self.hover(99) * 17 / 100),
        );
        self.text(
            dc,
            [785, 21, 36, 36],
            "\u{e8bb}",
            14,
            false,
            self.fg(),
            true,
        );
        let shift = self.enter_y();
        self.body_shift = shift;
        unsafe {
            SetViewportOrgEx(dc, 0, self.dim(shift), null_mut());
        }
        let fit = self.content(dc);
        unsafe {
            SetViewportOrgEx(dc, 0, 0, null_mut());
        }
        self.body_shift = 0;
        if !fit {
            self.draw(dc);
            return;
        }
        if self.on_gallery() {
            self.store_banner(dc);
            self.popup(dc);
        }
    }
    fn content(&mut self, dc: HDC) -> bool {
        if self.orbit_editor() {
            self.orbit_custom(dc);
            return true;
        }
        if self.page == 3 && (self.store || self.preview_row.is_some()) {
            self.start = 74;
            self.limit = 0;
            self.offset = 0;
            if self.store {
                self.offset = self.store_offset;
                self.market(dc);
            } else {
                self.store_detail(dc);
            }
            return true;
        }
        if self.on_gallery() {
            self.start = 74;
            self.offset = 0;
            self.limit = 0;
            self.gallery(dc);
            return true;
        }
        self.start = if self.collecting() {
            self.collection_header(dc);
            156
        } else if self.page == 3 {
            let (top, height) = self.preview_layout();
            self.box_at(dc, X, top - 8, W, height + 16, 16, self.card());
            self.preview(dc);
            top + height + 16
        } else {
            74
        };
        self.clip = true;
        let saved = unsafe {
            let s = SaveDC(dc);
            IntersectClipRect(
                dc,
                0,
                self.dim(self.start),
                self.dim(WIDTH),
                self.dim(self.scroll_bottom()),
            );
            s
        };
        let mut y = if self.collecting() {
            self.collection_rows(dc)
        } else {
            match self.page {
                0 => self.general(dc),
                1 => self.library(dc),
                2 => self.games(dc),
                3 => self.look(dc),
                5 => self.brightness_page(dc),
                _ => self.about(dc),
            }
        };
        if self.page != 3 && !self.info.is_empty() {
            self.label(dc, y + 6, &self.info);
            y += 32
        }
        unsafe {
            RestoreDC(dc, saved);
        }
        self.clip = false;

        self.limit = (y + self.offset - self.scroll_bottom() + 6).max(0);
        if self.limit > 0 {
            let view = self.scroll_bottom() - self.start;
            let thumb = (view * view / (view + self.limit)).max(26);
            let top = self.start + (view - thumb) * self.offset / self.limit;
            self.box_at(dc, 828, top, 4, thumb, 2, self.rail());
            self.spot(96, [822, top, 15, thumb]);
        }
        if self.offset > self.limit {
            self.offset = self.limit;
            return false;
        }
        if !self.on_gallery() {
            self.popup(dc);
        }
        true
    }
    fn general(&mut self, dc: HDC) -> i32 {
        let y = 77 - self.offset;
        if self.subpage == Subpage::Performance {
            return self.performance_page(dc, y);
        }
        self.control(
            dc,
            20,
            y,
            self.t("Start with Windows", "تشغيل مع ويندوز"),
            "win",
            this_build_starts_with_windows(),
        );
        self.control(
            dc,
            21,
            y + 54,
            self.t("Always on top", "دائمًا في المقدّمة"),
            "\u{e718}",
            preference("AlwaysOnTop", false),
        );
        self.dropdown(
            dc,
            22,
            y + 108,
            self.t("Settings access", "فتح الإعدادات"),
            "\u{e713}",
            204,
        );
        self.dropdown(dc, 25, y + 168, self.t("Language", "اللغة"), "\u{e774}", 93);
        self.subpage_row(dc, y + 238, Subpage::Performance);
        y + 308
    }
    fn library(&mut self, dc: HDC) -> i32 {
        let y = 77 - self.offset;
        let auto = preference("AutomaticGames", true);
        self.text(
            dc,
            [X + 2, y, W - 4, 26],
            self.t("Game source", "مصدر الألعاب"),
            15,
            true,
            self.fg(),
            false,
        );
        for (i, glyph, title) in [
            (
                0,
                "\u{e721}",
                self.t("Automatic discovery", "اكتشاف تلقائي"),
            ),
            (1, "\u{e8da}", self.t("Manual folder", "مجلد يدوي")),
        ] {
            let x = X + i * 311;
            let id = 30 + i as u32;
            let on = auto == (i == 0);
            let fill = if on {
                self.surface(id, true)
            } else {
                mix(self.card(), self.fg(), self.hover(id) * 6 / 100)
            };
            let ink = if on { self.accent } else { self.muted() };
            self.tile(dc, id, [x, y + 36, 301, 78], on, fill);
            let top = y + 36 + i32::from(self.pressure(id) > 40);
            self.box_at(
                dc,
                x + 15,
                top + 19,
                40,
                40,
                13,
                mix(fill, ink, 12 + self.hover(id) / 10),
            );
            self.text(dc, [x + 15, top, 40, 78], glyph, 20, false, ink, true);
            self.text(
                dc,
                [x + 69, top, 185, 78],
                title,
                15,
                true,
                self.fg(),
                false,
            );
            self.box_at(dc, x + 267, y + 67, 16, 16, 8, ink);
            let r = if on { 4 } else { 7 };
            self.box_at(
                dc,
                x + 275 - r,
                y + 75 - r,
                2 * r,
                2 * r,
                r,
                self.tile_fill(id, fill),
            );
        }
        let mut top = y + 127;
        if auto {
            self.action(
                dc,
                36,
                [X, top, 193, 40],
                "\u{e710}",
                self.t("Add app or file", "إضافة تطبيق أو ملف"),
                true,
            );
            self.action(
                dc,
                34,
                [X + 202, top, 168, 40],
                "\u{e72c}",
                self.t("Rescan games", "إعادة فحص الألعاب"),
                false,
            );
        } else {
            if let Some(p) = bridge::folder() {
                self.label(dc, top, &bridge::path(&p));
                top += 33;
            }
            self.action(
                dc,
                37,
                [X, top, 165, 40],
                "\u{e8da}",
                self.t("Open folder", "فتح المجلد"),
                true,
            );
            self.action(
                dc,
                32,
                [X + 174, top, 170, 40],
                "\u{e70f}",
                self.t("Change folder", "تغيير المجلد"),
                false,
            );
        }
        if !auto {
            self.action(
                dc,
                34,
                [X + 354, top, 197, 40],
                "\u{e72c}",
                self.t("Review folder", "مراجعة المجلد"),
                false,
            );
        }
        top += 70;
        self.control(
            dc,
            35,
            top,
            self.t(
                "Download game icons automatically",
                "تنزيل أيقونات الألعاب تلقائيًا",
            ),
            "\u{e896}",
            preference("AutoDownloadIcons", true),
        );
        top + 46
    }
    fn open_subpage(&mut self, page: Subpage) {
        self.selection = Default::default();
        self.subpage = page;
        self.menu = 0;
        self.info.clear();
        self.offset = 0;
        self.hot = 0;
        self.down = 0;
        self.focus = 0;
        self.advanced_hud = false;
        self.fx.clear_hover();

        self.hud_preview = counter::Preview::default();
    }
    fn games(&mut self, dc: HDC) -> i32 {
        let y = 77 - self.offset;
        if self.subpage == Subpage::Minecraft {
            return self.minecraft(dc, y);
        }
        self.control(
            dc,
            40,
            y,
            self.t("Game mode", "وضع اللعب"),
            "\u{e7fc}",
            preference("GameMode", true),
        );
        self.label(dc,y+55,self.t("Hide the dock on the game screen and pause animations and background downloads while playing.","يختفي الشريط عن شاشة اللعبة وتتوقف الحركة والتنزيلات في الخلفية أثناء اللعب."));
        self.subpage_row(dc, y + 88, Subpage::Minecraft);
        self.subpage_row(dc, y + 166, Subpage::League);
        y + 236
    }
    fn subpage_row(&mut self, dc: HDC, top: i32, page: Subpage) {
        let id = match page {
            Subpage::Performance => 157,
            Subpage::Minecraft => 45,
            Subpage::League => 180,
            Subpage::Discovery | Subpage::Home => return,
        };
        let bg = mix(self.card(), self.accent, self.hover(id) * 9 / 100);
        self.tile(dc, id, [X, top, W, 70], false, bg);
        let (name, caption) = if page == Subpage::Performance {
            self.box_at(dc, X + 16, top + 16, 38, 38, 10, mix(bg, self.accent, 16));
            for (n, h) in [10, 18, 14, 23].into_iter().enumerate() {
                let h = h + [6, -5, 7, -4][n] * self.hover(id) as i32 / 100;
                self.box_at(
                    dc,
                    X + 24 + 6 * n as i32,
                    top + 46 - h,
                    4,
                    h,
                    2,
                    self.accent,
                );
            }
            (
                self.t("Performance", "الأداء"),
                self.t(
                    "FPS, hardware metrics and overlay position",
                    "عدّاد الإطارات ومؤشرات الجهاز وموضع الشريط",
                ),
            )
        } else if page == Subpage::League {
            self.league_art(dc, top, bg);
            (
                "League of Legends",
                self.t(
                    "Choose apps to launch alongside League",
                    "اختر التطبيقات التي تفتح مع اللعبة",
                ),
            )
        } else {
            self.picture(dc, X + 16, top + 16, 38, &artwork::mc(), bg);
            (
                "Minecraft",
                self.t(
                    "Choose your launcher and game instance",
                    "اختيار المشغّل ونسخة اللعبة",
                ),
            )
        };
        self.text(
            dc,
            [X + 70, top + 10, 448, 24],
            name,
            15,
            true,
            self.fg(),
            false,
        );
        self.text(
            dc,
            [
                X + 70,
                top + 34,
                if page == Subpage::League { 330 } else { 458 },
                23,
            ],
            caption,
            13,
            false,
            self.muted(),
            false,
        );
        self.forward(dc, id, X + W - 44, top, 70, self.accent);
    }
    fn hud_metrics(&mut self, dc: HDC, y: i32, mask: u32) {
        self.text(
            dc,
            [X + 2, y, 350, 26],
            self.t("Metrics", "المؤشرات"),
            15,
            true,
            self.fg(),
            false,
        );
        let quick = [X + W - 113, y, 112, 26];
        if self.hot == 163 || self.focus == 163 {
            self.tile(dc, 163, quick, false, self.card())
        } else {
            self.spot(163, quick)
        }
        self.text(
            dc,
            quick,
            if mask == metrics::FPS {
                self.t("Show all", "إظهار الكل")
            } else {
                self.t("FPS only", "الإطارات فقط")
            },
            13,
            true,
            self.accent,
            true,
        );
        let labels = [
            "FPS",
            "CPU",
            "GPU",
            self.t("GPU temperature", "حرارة الرسوميات"),
            "VRAM",
            "RAM",
        ];
        self.box_at(dc, X, y + 32, W, 78, 14, self.card());
        for (i, label) in labels.into_iter().enumerate() {
            let id = 150 + i as u32;
            let on = mask & (1 << i) != 0;
            let left = X + 5 + (i as i32 % 3) * 201;
            let top = y + 36 + (i as i32 / 3) * 36;
            let b = [left, top, 200, 34];
            let bg = mix(self.card(), self.fg(), self.hover(id) * 6 / 100);
            if self.hover(id) > 0 || self.focus == id || self.pressure(id) > 0 {
                self.tile(dc, id, b, false, bg)
            } else {
                self.spot(id, b)
            }
            self.box_at(
                dc,
                left + 12,
                top + 9,
                16,
                16,
                5,
                if on { self.accent } else { self.rail() },
            );
            if on {
                self.text(
                    dc,
                    [left + 10, top + 7, 20, 20],
                    "\u{e73e}",
                    10,
                    false,
                    self.bg(),
                    true,
                )
            } else {
                self.box_at(dc, left + 13, top + 10, 14, 14, 4, bg)
            }
            self.text(
                dc,
                [left + 39, top, 154, 34],
                label,
                14,
                false,
                if on { self.fg() } else { self.muted() },
                false,
            );
        }
    }
    fn placement_row(&mut self, dc: HDC, top: i32, anchor: position::Anchor) {
        self.box_at(dc, X, top, W, 54, 14, self.card());
        self.text(
            dc,
            [X + 16, top, 87, 54],
            self.t("Position", "الموضع"),
            14,
            true,
            self.fg(),
            false,
        );
        let row = top + 9;
        let bg = self.surface(164, self.menu == 164);
        self.tile(dc, 164, [X + 102, row, 238, 36], false, bg);
        self.game_icon(
            dc,
            self.hud_games
                .iter()
                .position(|g| g.key == self.hud_profile)
                .unwrap_or(0),
            X + 112,
            row + 7,
            bg,
        );
        self.text(
            dc,
            [X + 144, row, 166, 36],
            &self.hud_label(&self.hud_profile),
            14,
            false,
            self.fg(),
            false,
        );
        self.text(
            dc,
            [X + 308, row, 27, 36],
            if self.menu == 164 {
                "\u{e70e}"
            } else {
                "\u{e70d}"
            },
            12,
            false,
            self.muted(),
            true,
        );
        self.box_at(dc, X + 348, row, 83, 36, 10, self.bg());
        for j in 0..2 {
            let id = 42 + j;
            let slot = if self.en { j } else { 1 - j };
            let x = X + 351 + slot as i32 * 39;
            let selected = anchor == position::Anchor::from(j == 1);
            let fill = if selected {
                self.surface(id, true)
            } else {
                mix(self.bg(), self.fg(), self.hover(id) * 9 / 100)
            };
            self.tile(dc, id, [x, row + 3, 38, 30], false, fill);
            let ink = if selected { self.accent } else { self.muted() };
            self.box_at(dc, x + 9, row + 11, 20, 14, 3, ink);
            self.box_at(dc, x + 10, row + 12, 18, 12, 2, self.tile_fill(id, fill));
            self.box_at(
                dc,
                x + if slot == 0 { 12 } else { 19 },
                row + 14,
                7,
                3,
                1,
                ink,
            );
        }
        let edit = [X + 439, row, 83, 36];
        self.tile(
            dc,
            165,
            edit,
            false,
            mix(self.card(), self.accent, 18 + self.hover(165) * 10 / 100),
        );
        self.text(
            dc,
            [X + 446, row, 24, 36],
            "\u{e70f}",
            14,
            false,
            self.accent,
            true,
        );
        self.text(
            dc,
            [X + 468, row, 48, 36],
            self.t("Edit", "تحريك"),
            14,
            true,
            self.fg(),
            true,
        );
        self.btn(
            dc,
            166,
            [X + 530, row, 70, 36],
            self.t("Reset", "استعادة"),
            false,
        );
    }
    fn hud_backdrop(&mut self, dc: HDC, top: i32, layout: counter::Layout) {
        self.box_at(dc, X, top, W, 50, 14, self.card());
        self.text(
            dc,
            [X + 16, top, 138, 50],
            self.t("Background", "الخلفية"),
            14,
            true,
            self.fg(),
            false,
        );
        self.box_at(dc, X + 160, top + 7, 440, 36, 10, self.bg());
        for (i, s) in [
            self.t("Translucent", "شبه شفافة"),
            self.t("Black", "سوداء"),
            self.t("Text only", "نص فقط"),
        ]
        .iter()
        .enumerate()
        {
            let id = 160 + i as u32;
            let selected = layout.backdrop as usize == i;
            let b = [X + 163 + i as i32 * 145, top + 10, 144, 30];
            let fill = if selected {
                self.surface(id, true)
            } else {
                mix(self.bg(), self.fg(), self.hover(id) * 9 / 100)
            };
            self.tile(dc, id, b, false, fill);
            self.text(
                dc,
                b,
                s,
                14,
                selected,
                if selected { self.fg() } else { self.muted() },
                true,
            )
        }
    }
    fn performance_page(&mut self, dc: HDC, y: i32) -> i32 {
        let (enabled, layout) = self
            .hud_demo
            .unwrap_or_else(|| (counter::enabled(), counter::Layout::load()));
        self.control(
            dc,
            41,
            y,
            self.t("Show overlay", "إظهار شريط الأداء"),
            "\u{e7f4}",
            enabled,
        );
        // A compact, labelled sample in the same surface as the position controls.
        let top = y + 58;
        self.box_at(dc, X, top, W, 138, 14, self.card());
        self.text(
            dc,
            [X + 15, top + 5, 200, 21],
            self.t("Preview", "معاينة"),
            12,
            true,
            self.muted(),
            false,
        );
        self.box_at(
            dc,
            X + 11,
            top + 30,
            W - 22,
            40,
            9,
            mix(0x131720, self.accent, 12),
        );
        let (x, top, w, h) = (
            self.dim(self.x(X + 11, W - 22)),
            self.dim(top + 30),
            self.dim(W - 22),
            self.dim(40),
        );
        let anchor = if self.hud_demo.is_some() {
            layout.right.into()
        } else {
            position::load(&self.hud_profile).anchor
        };
        let preview = if self.menu == 0 && matches!(self.hot, 42 | 43) {
            position::Anchor::from(self.hot == 43)
        } else {
            anchor
        };
        self.hud_preview
            .draw(dc, [x, top, w, h], self.scale, layout, preview);
        self.placement_row(dc, y + 144, anchor);
        self.hud_backdrop(dc, y + 206, layout);
        self.hud_metrics(dc, y + 266, layout.fields);
        let visible = enabled
            && layout.fields & metrics::FPS != 0
            && (self.fps_access != performance_access::Access::Ready || counter::denied());
        if visible {
            self.access_row(dc, y + 387, enabled, layout.fields);
        }
        let bottom = y + if visible { 455 } else { 394 };
        let last = (enabled && layout.fields & metrics::FPS != 0 && self.hud_demo.is_none())
            .then(|| counter::game_hint(self.en)).flatten();
        self.text(
            dc,
            [X + 3, bottom, 24, 27],
            "\u{e7ba}",
            14,
            false,
            self.muted(),
            true,
        );
        self.text(
            dc,
            [X + 32, bottom, W - 36, 27],
            last.as_deref().unwrap_or_else(|| self.t(
                "Some games require Borderless mode.",
                "تحتاج بعض الألعاب إلى وضع بلا حدود (Borderless).",
            )),
            13,
            false,
            self.muted(),
            false,
        );
        bottom + 27
    }
    fn check_fps_access(&mut self) {
        self.advanced_hud = false;
        self.fps_access =
            if self.hud_demo.is_none() && counter::enabled() && counter::mask() & metrics::FPS != 0
            {
                performance_access::check()
            } else {
                performance_access::Access::Unknown
            };
        if self.fps_access == performance_access::Access::Ready {
            counter::retry_events();
        }
    }
    fn access_row(&mut self, dc: HDC, y: i32, enabled: bool, mask: u32) {
        if !enabled || mask & metrics::FPS == 0 {
            return;
        }
        use performance_access::Access::*;
        if !self.advanced_hud {
            let state = if self.fps_access == Ready && counter::denied() {
                Blocked(5)
            } else {
                self.fps_access
            };
            let error;
            let (title, hint, button) = match state {
                Ready => return,
                SignIn => (
                    self.t("FPS permission saved", "تم حفظ إذن الإطارات"),
                    self.t(
                        "Sign out of Windows, then sign back in.",
                        "سجّل الخروج من ويندوز ثم ادخل مجددًا.",
                    ),
                    self.t("Recheck", "إعادة الفحص"),
                ),
                Blocked(code) => {
                    error = format!(
                        "{} ({code})",
                        self.t("Frame events unavailable", "تعذّر الوصول لأحداث الإطارات")
                    );
                    (
                        error.as_str(),
                        self.t(
                            "Standard FPS counters remain active.",
                            "يبقى القياس العادي للإطارات نشطًا.",
                        ),
                        self.t("Retry", "إعادة الفحص"),
                    )
                }
                Failed => (
                    self.t("Could not enable frame events", "تعذّر تفعيل أحداث الإطارات"),
                    self.t(
                        "Check Windows permissions and try again.",
                        "تحقّق من أذونات ويندوز وحاول مجددًا.",
                    ),
                    self.t("Retry", "إعادة الفحص"),
                ),
                Setup => (
                    self.t(
                        "Windows blocked frame events",
                        "منع ويندوز الوصول لأحداث الإطارات",
                    ),
                    self.t(
                        "Set up access if a game shows FPS —.",
                        "اضبط الإذن إذا ظهر مكان الإطارات خط فقط داخل اللعبة.",
                    ),
                    self.t("Set up", "إعداد الإذن"),
                ),
                Cancelled => (
                    self.t("FPS setup cancelled", "أُلغي إعداد الإذن"),
                    self.t(
                        "Standard FPS counters remain active.",
                        "يبقى القياس العادي للإطارات نشطًا.",
                    ),
                    self.t("Set up", "إعداد الإذن"),
                ),
                Unknown => (
                    self.t("FPS access", "إذن قياس الإطارات"),
                    self.t(
                        "Some games need Windows frame events to show FPS.",
                        "تحتاج بعض الألعاب إلى إذن ويندوز لقياس الإطارات.",
                    ),
                    self.t("Set up", "إعداد الإذن"),
                ),
            };
            self.box_at(dc, X, y, W, 58, 14, self.card());
            self.text(
                dc,
                [X + 15, y + 6, 415, 22],
                title,
                14,
                true,
                self.fg(),
                false,
            );
            self.text(
                dc,
                [X + 15, y + 28, 415, 22],
                hint,
                13,
                false,
                self.muted(),
                false,
            );
            self.btn(dc, 158, [X + 443, y + 11, 153, 36], button, false);
        } else {
            self.box_at(dc, X, y, W, 58, 14, self.card());
            self.text(
                dc,
                [X + 15, y + 6, 410, 22],
                self.t(
                    "Adds your account to Performance Log Users permanently.",
                    "يُضاف حسابك بشكل دائم إلى مجموعة Performance Log Users.",
                ),
                13,
                true,
                self.fg(),
                false,
            );
            self.text(
                dc,
                [X + 15, y + 28, 410, 22],
                self.t(
                    "Other apps can trace performance after you sign in again.",
                    "يتيح للتطبيقات الأخرى قياس الأداء بعد تسجيل الدخول.",
                ),
                13,
                false,
                self.muted(),
                false,
            );
            self.btn(
                dc,
                156,
                [X + 431, y + 11, 128, 36],
                self.t("Allow", "السماح"),
                false,
            );
            self.btn(dc, 158, [X + 565, y + 11, 36, 36], "\u{e70e}", false);
        }
    }
    fn picture(&self, dc: HDC, x: i32, y: i32, d: i32, bytes: &[u8], bg: u32) {
        if bytes.len() != 4096 {
            return;
        }
        let pix: Vec<_> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| {
                bar::over(
                    u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                    0xff000000 | bg,
                )
            })
            .collect();
        bitmap(
            dc,
            self.dim(self.x(x, d)),
            self.dim(y),
            self.dim(d),
            self.dim(d),
            32,
            32,
            &pix,
        )
    }
    fn minecraft(&mut self, dc: HDC, y: i32) -> i32 {
        let y = y - 39;
        let (names, index) = self.options(48);
        self.label(
            dc,
            y + 43,
            &format!(
                "{} · {}",
                self.t("Current launcher", "اللانشر الحالي"),
                names[index]
            ),
        );
        let mut cells = vec![];
        let mut x = 224;
        let mut top = y + 114;
        for (i, n) in names.iter().enumerate() {
            let w = (30 + 8 * n.chars().count() as i32).clamp(90, 295);
            if x + w > 810 {
                x = 224;
                top += 39
            }
            cells.push((i, [x, top, w, 34]));
            x += w + 5;
        }
        self.box_at(dc, X, y + 75, W, top + 47 - y - 75, 16, self.card());
        self.text(
            dc,
            [225, y + 84, 555, 21],
            self.t("Launch Minecraft with", "تشغيل Minecraft بواسطة"),
            14,
            true,
            self.fg(),
            false,
        );
        for (i, b) in cells {
            self.btn(dc, 200 + i as u32, b, &names[i], i == index)
        }
        let mut action = top + 57;
        if self.launchers.is_empty() {
            self.label(
                dc,
                action,
                self.t(
                    "Choose a launcher file or shortcut below.",
                    "يمكنك اختيار ملف اللانشر أو اختصاره مباشرة.",
                ),
            );
            action += 34
        }
        self.btn(
            dc,
            49,
            [211, action, 150, 34],
            self.t("Browse…", "اختيار من الجهاز…"),
            false,
        );
        self.btn(
            dc,
            47,
            [366, action, 120, 34],
            self.t("Scan again", "إعادة البحث"),
            false,
        );
        let prism = if index == 0 {
            preference("AutomaticGames", true)
                && self.launchers.iter().any(|p| p.0 == "Prism Launcher")
        } else {
            self.launchers[index - 1].1.to_lowercase().contains("prism")
        };
        if prism {
            self.section(
                dc,
                action + 46,
                self.t("When opening Prism", "عند فتح Prism"),
                54,
                &[
                    (self.t("Choose a profile", "اختيار النسخة"), 152),
                    (self.t("Last played profile", "آخر نسخة لعبتها"), 166),
                ],
                preference("LastMinecraftProfile", false) as usize,
            );
        }

        action + if prism { 139 } else { 51 }
    }
    // Keep the native pixel grid and reading direction of the artwork in both languages.
    fn about_mark(&mut self, dc: HDC, mark: Mark, b: [i32; 4], ink: u32, bg: u32) {
        let [x, y, w, h] = b;
        let (left, top) = (self.dim(self.x(x, w)), self.dim(y));
        let (w, h) = (self.dim(w) as u32, self.dim(h) as u32);
        let slot = &mut self.about_marks[mark as usize];
        if slot.as_ref().is_none_or(|im| im.dimensions() != (w, h)) {
            let png: &[u8] = match mark {
                Mark::GitHub => include_bytes!("../../GameDock/GitHub.png"),
                Mark::Law => include_bytes!("../../GameDock/Law.png"),
                Mark::Gpl => include_bytes!("../../GameDock/GPLv3.png"),
            };
            let Some(src) = image::load_from_memory(png).ok() else {
                return;
            };
            let mut im = src.into_rgba8();
            if mark == Mark::Gpl {
                // Composite before downsampling to keep transparent edges clean on white.
                for p in im.pixels_mut() {
                    let a = p[3] as u32;
                    for c in &mut p.0[..3] {
                        *c = (255 - a + *c as u32 * a / 255) as u8;
                    }
                    p[3] = 255;
                }
            }
            *slot = Some(image::imageops::resize(
                &im,
                w,
                h,
                image::imageops::FilterType::Lanczos3,
            ));
        }
        let im = slot.as_ref().unwrap();
        let pixels: Vec<_> = im
            .pixels()
            .map(|p| {
                let color = if mark == Mark::Gpl {
                    u32::from_be_bytes([0, p[0], p[1], p[2]])
                } else {
                    mix(bg, ink, (p[3] as u32 * 100 + 127) / 255)
                };
                0xff000000 | color
            })
            .collect();
        bitmap(
            dc, left, top, w as i32, h as i32, w as i32, h as i32, &pixels,
        );
    }

    fn source_links(&mut self, dc: HDC, y: i32) {
        let (ink, github) = (self.fg(), if self.light { 0x000000 } else { 0xffffff });
        let mut link = |id, x, w| {
            let fill = self.surface(id, false);
            self.tile(dc, id, [x, y, w, 44], false, fill);
            (
                y + i32::from(self.pressure(id) > 40),
                self.tile_fill(id, fill),
            )
        };
        let (gy, gbg) = link(93, X, 130);
        let x = X + 140;
        let (ly, lbg) = link(94, x, 190);
        self.about_mark(dc, Mark::GitHub, [X + 24, gy + 11, 22, 22], github, gbg);
        self.text(dc, [X + 53, gy, 57, 44], "GitHub", 14, true, ink, true);
        self.about_mark(dc, Mark::Law, [x + 16, ly + 12, 20, 20], self.accent, lbg);
        self.text(
            dc,
            [x + 40, ly, 65, 44],
            self.t("Licence", "الترخيص"),
            14,
            true,
            ink,
            true,
        );
        self.box_at(dc, x + 113, ly + 9, 62, 26, 5, 0xffffff);
        self.about_mark(dc, Mark::Gpl, [x + 119, ly + 12, 50, 20], 0, 0xffffff);
    }

    fn about(&mut self, dc: HDC) -> i32 {
        let y = 77 - self.offset;
        let state = update::status();
        let check = if matches!(state, update::State::Checking) {
            self.t("Checking…", "جارٍ التحقق…")
        } else {
            self.t("Check for updates", "التحقق من التحديثات")
        };
        self.box_at(dc, X, y, W, 102, 16, mix(self.card(), self.accent, 6));
        self.box_at(
            dc,
            X + 19,
            y + 22,
            58,
            58,
            17,
            mix(self.card(), self.accent, 20),
        );
        self.brand(dc, X + 30, y + 33, 36);
        self.text(
            dc,
            [X + 94, y + 18, 258, 36],
            concat!("GameDock  ", env!("CARGO_PKG_VERSION")),
            20,
            true,
            self.fg(),
            false,
        );
        self.text(
            dc,
            [X + 94, y + 54, 258, 25],
            "© 2026 bakR",
            14,
            false,
            self.muted(),
            false,
        );
        self.action(
            dc,
            91,
            [X + 397, y + 30, 196, 42],
            "\u{e72c}",
            check,
            !matches!(
                state,
                update::State::Available(_) | update::State::Applying(_)
            ),
        );
        let mut pos = y + 113;
        match state {
            update::State::Current => {
                self.label(
                    dc,
                    pos + 2,
                    self.t("You’re up to date.", "لديك أحدث إصدار."),
                );
                pos += 34
            }
            update::State::Available(tag) => {
                self.label(
                    dc,
                    pos + 2,
                    &format!(
                        "{} · {tag}",
                        self.t("New version available", "يتوفر إصدار جديد")
                    ),
                );
                self.action(
                    dc,
                    95,
                    [X, pos + 34, 216, 38],
                    "\u{e896}",
                    self.t("Update and restart", "تحديث وإعادة تشغيل"),
                    true,
                );
                if update::notify() {
                    self.btn(
                        dc,
                        97,
                        [X + 226, pos + 34, 95, 38],
                        self.t("Later", "لاحقًا"),
                        false,
                    );
                }
                pos += 86;
            }
            update::State::Applying(tag) => {
                self.label(
                    dc,
                    pos + 2,
                    &format!("{} {tag}…", self.t("Updating", "جارٍ التحديث")),
                );
                pos += 34
            }
            update::State::Failed(reason) => {
                let message = match reason {
                    update::Failure::Connection => self.t(
                        "Couldn’t reach GitHub. Check your connection and try again.",
                        "تعذّر الاتصال بـ GitHub. تحقّق من الإنترنت وأعد المحاولة.",
                    ),
                    update::Failure::Busy => self.t(
                        "GitHub is limiting requests. Try again later.",
                        "قيّد GitHub طلبات التحديث مؤقتًا. حاول لاحقًا.",
                    ),
                    update::Failure::Invalid => self.t(
                        "Couldn’t verify the release details. No update was installed.",
                        "تعذّر التحقّق من بيانات الإصدار. لم يُثبّت أي تحديث.",
                    ),
                    update::Failure::Install => self.t(
                        "Couldn’t download or install the update. Try again or open Releases.",
                        "تعذّر تنزيل التحديث أو تثبيته. أعد المحاولة أو افتح صفحة الإصدارات.",
                    ),
                };
                self.label(dc, pos + 2, message);
                self.action(
                    dc,
                    92,
                    [X, pos + 34, 180, 38],
                    "\u{e8a7}",
                    self.t("Releases", "صفحة الإصدارات"),
                    false,
                );
                pos += 86;
            }
            _ => (),
        }
        self.control(
            dc,
            90,
            pos,
            self.t("Notify me about updates", "نبّهني عند توفر تحديث"),
            "\u{ea8f}",
            preference("CheckUpdatesAtStartup", true),
        );
        self.text(
            dc,
            [X + 2, pos + 72, W - 4, 24],
            self.t("Open source", "المصدر المفتوح"),
            15,
            true,
            self.fg(),
            false,
        );
        self.source_links(dc, pos + 108);
        pos + 152
    }
    fn look_values(&self) -> (u32, u32) {
        let i = match self.scene {
            1 => 0,
            2 => 2,
            _ => return (0, 0),
        };
        if self.owned[self.scene as usize] {
            if i == 0 {
                (
                    setting("ReefHabitat", 0).min(1),
                    setting("ReefPalette", 0).min(2),
                )
            } else {
                (
                    setting("ForgeMetal", 0).min(2),
                    setting("ForgePalette", 0).min(2),
                )
            }
        } else {
            (self.demo[i], self.demo[i + 1])
        }
    }
    fn preview_rect(&self) -> RECT {
        if self.orbit_open() {
            return self.orbit_rect();
        }
        let (y, h) = self.preview_layout();
        let left = self.dim(self.x(222, 586));
        let top = self.dim(y);
        RECT {
            left,
            top,
            right: left + self.dim(586),
            bottom: top + self.dim(h),
        }
    }
    fn preview_layout(&self) -> (i32, i32) {
        if self.orbit_editor() {
            return (77, 169);
        }
        if self.preview_row.is_some() {
            (91, if self.scene == 3 { 238 } else { 177 })
        } else if self.theme_editor() {
            (
                82,
                if matches!(self.scene, 0 | 4) {
                    122
                } else {
                    166
                },
            )
        } else {
            (PREVIEW_Y, PREVIEW_H)
        }
    }
    fn preview(&mut self, dc: HDC) {
        let w = 586;
        let (_, h) = self.preview_layout();
        let rect = self.preview_rect();
        let mut buf = self.preview_pixels(w, h);
        if self.on_gallery() && self.fx.composite_page(&mut buf, w as usize) {
            let card = self.card();
            preview_corners(w, h, |i, coverage| {
                buf[i] = 0xff000000 | mix(card, buf[i], coverage)
            });
        }
        bitmap(
            dc,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            w,
            h,
            &buf,
        );
    }
    fn dock_mode(&self) -> u32 {
        self.dock_demo.unwrap_or_else(|| setting("Theme", 3).min(3))
    }
    fn preview_pixels(&mut self, w: i32, h: i32) -> Vec<u32> {
        if self.scene == 3 {
            if self.preview_row.is_some() {
                return self.catalog_pixels(w, h);
            }
            return self.orbit_pixels(w, h);
        }
        let (v, p) = self.look_values();
        let key = self.scene * 100 + v * 10 + p;
        if self.preview.as_ref().is_none_or(|item| item.0 != key) {
            self.preview = (if self.scene == 1
                && self.owned[1]
                && let Some(themes::Skin::Aqua(img)) = themes::load(1)
            {
                Some(img)
            } else {
                themes::preview(self.scene, v, p)
            })
            .map(|img| (key, img));
        }
        let sample = w < 586;
        let catalog = sample || self.preview_row.is_some();
        let bg = 0xff000000 | self.card();
        let mut buf = vec![bg; (w * h) as usize];

        let mut put = |x: i32, y: i32, pixel: u32| {
            if (0..w).contains(&x) && (0..h).contains(&y) {
                let dst = &mut buf[(y * w + x) as usize];
                *dst = bar::over(pixel, *dst)
            }
        };

        if matches!(self.scene, 0 | 1 | 4) {
            let paint = bar::paint_for(self.dock_mode(), self.tint);
            let (width, height) = if catalog {
                (w - 42, if sample { 47 } else { 64 })
            } else {
                let pct = bar::size_percent(setting("DockSize", 2));
                let width = ((setting("VisibleCount", 12).clamp(1, 24) as i32 * 35 + 72) * pct
                    / 100)
                    .min(w - 22);
                (width, 60 * pct / 100)
            };
            let (l, t) = ((w - width) / 2, (h - height) / 2);
            let mut dock = Vec::with_capacity((width * height) as usize);
            for y in 0..height {
                dock.extend((0..width).map(|x| paint.surface(x, y, width, height, false)));
            }
            if self.scene == 1
                && let Some((_, img)) = &self.preview
            {
                let opts = self.reef_controls();
                let time = if opts.1 { self.tick as f64 * 0.04 } else { 0. };
                if img.w == 768 && img.h == 1072 {
                    dock = bar::aquarium_preview(img, width, height, v, p, opts, time);
                } else {
                    // The public sample sheet is one horizontal dock and four frames per fish.
                    for y in 0..height {
                        for x in 0..width {
                            dock[(y * width + x) as usize] =
                                img.at(x * 468 / width, y * 78 / height);
                        }
                    }
                    let mut blend = |x: i32, y: i32, col: u32| {
                        if (0..width).contains(&x) && (0..height).contains(&y) {
                            let dst = &mut dock[(y * width + x) as usize];
                            *dst = bar::over(col, *dst);
                        }
                    };
                    if opts.2 {
                        bar::bubbles(
                            width as f64,
                            height as f64,
                            height as f64 / 60.,
                            time,
                            &mut blend,
                        );
                    }
                    let n = (opts.0.clamp(1, 3) as i32 + 1).min((width / 66).max(1));
                    let sw = 38 * height / 60;
                    let sh = 24 * height / 60;
                    for i in 0..n {
                        let phase = (i as f64 + 0.5) / n as f64;
                        let rev = i % 2 == 1;
                        let (u, flip, _) = bar::swim(
                            (if rev { 1. - phase } else { phase }) + time / (20. + i as f64),
                            rev,
                        );
                        let left = 5 + (u * (width - sw - 10) as f64) as i32;
                        let top = height * (if rev { 64 } else { 31 }) / 100 - sh / 2;
                        let sx = ((i % 3) * 4 + ((time * 6.) as i32 + i) % 4) * 38;
                        for y in 0..sh {
                            for x in 0..sw {
                                let a = x * 38 / sw;
                                blend(
                                    left + x,
                                    top + y,
                                    img.at(sx + if flip { 37 - a } else { a }, 78 + y * 24 / sh),
                                );
                            }
                        }
                    }
                }
            }
            let radius = (height * 18 + 30) / 60;
            bar::finish_dock(&mut dock, width, height, radius, 1, paint, self.scene == 4);
            for x in 0..w {
                let u = x as f32 / w as f32;
                let ridge = (0.57
                    + 0.085 * (u * 9.).sin()
                    + 0.028 * (u * 28.).sin()
                    + 0.012 * (u * 74.).cos())
                    * h as f32;
                let front =
                    (0.72 + 0.092 * (u * 7.5 + 1.8).sin() + 0.018 * (u * 41.).sin()) * h as f32;
                for y in 0..h {
                    let horizon = (100 * y / h) as u32;
                    let mut c = if self.scene == 4 {
                        mix(0x122440, 0x92b7d1, horizon)
                    } else {
                        mix(0x19223a, 0x56728a, horizon)
                    };
                    if y as f32 > ridge {
                        c = mix(c, 0x182944, 48);
                    }
                    if y as f32 > front {
                        c = mix(c, 0x0d192e, 63);
                    }
                    let (px, py) = (x - l, y - t);
                    let base = 0xff000000 | c;
                    let out = if (0..width).contains(&px) && (0..height).contains(&py) {
                        bar::over(dock[(py * width + px) as usize], base)
                    } else {
                        base
                    };
                    put(x, y, out);
                }
            }
        } else if let Some((_, img)) = &self.preview {
            // A centred sample keeps each bevel readable even on long docks.
            let count = if catalog {
                5
            } else {
                setting("VisibleCount", 12).clamp(1, 7) as i32
            };
            let tile = if catalog {
                ((w - 12) / count).min(96)
            } else {
                (78 * bar::size_percent(setting("DockSize", 2)) / 100).min((w - 12) / count)
            };
            let cast = img.at(44 + 21, 40);
            for y in 0..h {
                for x in 0..w {
                    let edge = (2 * x - w).abs() * 100 / w;
                    let light =
                        (100 - edge).max(0) * (100 - (2 * y - h).abs() * 100 / h).max(0) / 540;
                    let ground = mix(0x0e1118, cast, light as u32);
                    put(x, y, 0xff000000 | ground);
                }
            }
            for i in 0..count {
                for y in 0..tile {
                    for x in 0..tile {
                        put(
                            (w - count * tile) / 2 + i * tile + x,
                            (h - tile) / 2 + y,
                            img.at(
                                if i == count / 2 { 44 } else { 0 } + x * 44 / tile,
                                y * 44 / tile,
                            ),
                        )
                    }
                }
            }
        }
        if !sample {
            preview_corners(w, h, |i, coverage| {
                buf[i] = 0xff000000 | mix(bg, buf[i], coverage)
            });
        }
        buf
    }

    fn appearance_accent(&self, scene: u32) -> u32 {
        match scene {
            1 => {
                if self.light {
                    0x006e8a
                } else {
                    0x67d9f5
                }
            }
            2 => {
                if self.light {
                    0x7c4531
                } else {
                    0xffbf85
                }
            }
            _ => self.accent,
        }
    }
    // One track for each global control. Painting and pointer hit tests share the same stops.
    fn track(id: u32) -> (i32, i32) {
        match id {
            26 | 27 => (562, 216),
            _ => (219, 592),
        }
    }
    fn dock_position(&mut self, dc: HDC) {
        use position::DockPosition;
        let pos = DockPosition::load();
        let panel = self.card();
        self.box_at(dc, X, 77, 302, 120, 14, panel);
        let outline = mix(panel, self.muted(), 46);
        self.box_at(dc, X + 12, 91, 130, 82, 9, outline);
        self.box_at(dc, X + 14, 93, 126, 78, 7, self.bg());
        self.box_at(dc, X + 72, 173, 10, 7, 1, outline);
        self.box_at(dc, X + 54, 180, 46, 3, 2, outline);
        for n in 0..9 {
            let id = 310 + n;
            let row = n as i32 / 3;
            let col = n as i32 % 3;
            let x = X + 18 + 40 * if self.en { col } else { 2 - col };
            let y = 97 + 24 * row;
            let on = pos == DockPosition::Grid(n);
            let heat = self.hover(id);
            self.spot(id, [x - 1, y - 1, 40, 24]);
            self.box_at(
                dc,
                x,
                y,
                38,
                22,
                4,
                if self.focus == id {
                    self.fg()
                } else if on {
                    self.accent
                } else {
                    mix(panel, self.accent, 5 + heat * 35 / 100)
                },
            );
            let vertical = self.scene != 3 && matches!(n, 3 | 5);
            let (w, h) = if vertical { (4, 14) } else { (20, 4) };
            let ink = if on || self.focus == id {
                self.bg()
            } else {
                mix(self.muted(), self.fg(), heat)
            };
            self.box_at(
                dc,
                x + (38 - w) / 2,
                y + if vertical { 4 } else { 4 + 5 * row },
                w,
                h,
                2,
                if on {
                    ink
                } else {
                    mix(panel, ink, 44 + heat * 56 / 100)
                },
            );
        }
        if let DockPosition::Free(a, b, _) = pos {
            let px = (a * 109 / 100000) as i32;
            let x = X + 18 + if self.en { px } else { 109 - px };
            self.box_at(dc, x, 97 + (b * 61 / 100000) as i32, 9, 9, 5, self.accent)
        }
        let x = X + 152;
        let (names, idx) = self.options(24);
        let label = if idx > 1 && idx - 2 < self.screen.len() {
            names[idx].split(" (").next().unwrap_or(&names[idx])
        } else if idx == 0 {
            self.t("Primary", "الرئيسية")
        } else if idx == 1 {
            self.t("All displays", "كل الشاشات")
        } else {
            self.t("Disconnected", "غير متصلة")
        };
        self.text(
            dc,
            [x + 3, 83, 144, 23],
            self.t("Dock placement", "موضع الشريط"),
            14,
            true,
            self.fg(),
            false,
        );
        self.tile(dc, 24, [x, 110, 138, 34], false, self.surface(24, false));
        self.text(dc, [x + 7, 110, 102, 34], label, 13, false, self.fg(), true);
        self.text(
            dc,
            [x + 109, 110, 22, 34],
            "\u{e70d}",
            11,
            false,
            self.muted(),
            true,
        );
        self.action(
            dc,
            319,
            [x, 151, 138, 34],
            "\u{e7c2}",
            self.t("Move freely", "تحريك حر"),
            false,
        );
    }
    fn dock_slider(&mut self, dc: HDC, id: u32) {
        let y = if id == 27 { 77 } else { 141 };
        let size = id == 27;
        let x = X + 310;
        let (origin, span) = Self::track(id);
        let (_, n, min, max) = self.slide_info(id);
        let accent = self.accent;
        self.box_at(dc, x, y, 302, 56, 14, self.card());
        self.text(
            dc,
            [x + 15, y + 4, 19, 21],
            if size { "\u{e740}" } else { "\u{e80a}" },
            14,
            false,
            self.muted(),
            true,
        );
        self.text(
            dc,
            [x + 41, y + 3, 155, 23],
            if size {
                self.t("Dock size", "حجم الشريط")
            } else {
                self.t("Visible icons", "الأيقونات الظاهرة")
            },
            14,
            true,
            self.fg(),
            false,
        );
        if !size && self.scene == 3 {
            self.text(
                dc,
                [x + 254, y + 4, 36, 21],
                "\u{e72e}",
                13,
                false,
                self.muted(),
                true,
            );
            self.text(
                dc,
                [x + 15, y + 25, 276, 24],
                self.t(
                    "Black Hole fits icons to the orbit",
                    "يضبط المدار عدد الأيقونات تلقائيًا",
                ),
                13,
                false,
                self.muted(),
                false,
            );
            return;
        }
        let nudge = if size { 110 } else { 112 };
        if size {
            let name = [
                self.t("Mini", "مصغّر"),
                self.t("Compact", "صغير"),
                self.t("Classic", "عادي"),
                self.t("Large", "كبير"),
                self.t("Wide", "واسع"),
            ][n as usize];
            self.text(dc, [x + 200, y + 3, 90, 23], name, 12, true, accent, true);
        } else {
            self.text(
                dc,
                [x + 240, y + 3, 50, 23],
                &n.to_string(),
                14,
                true,
                accent,
                true,
            );
        }
        for (cmd, left, sign) in [(nudge, x + 8, "\u{e738}"), (nudge + 1, x + 267, "\u{e710}")] {
            self.spot(cmd, [left, y + 22, 27, 29]);
            self.tile_fill_only(
                dc,
                cmd,
                [left, y + 23, 27, 26],
                mix(self.card(), self.accent, self.hover(cmd) * 16 / 100),
            );
            self.text(dc, [left, y + 22, 27, 29], sign, 12, false, self.fg(), true);
        }
        let strength = if self.focus == id || self.down == id {
            100
        } else {
            self.hover(id)
        };
        self.spot(id, [origin - 8, y + 22, span + 16, 30]);
        let idx = (n - min) as i32;
        let end = (max - min) as i32;
        for i in 0..=end {
            let line = origin + (span * i + end / 2) / end;
            let color = if i <= idx {
                accent
            } else {
                mix(self.card(), self.muted(), 40)
            };
            if size {
                if i < end {
                    self.box_at(
                        dc,
                        line,
                        y + 35,
                        span / end + 1,
                        3,
                        1,
                        if i < idx {
                            accent
                        } else {
                            mix(self.card(), self.muted(), 34)
                        },
                    )
                }
                self.box_at(dc, line - 3, y + 33, 7, 7, 3, color);
            } else {
                self.box_at(dc, line - 2, y + 31, 5, 11, 2, color);
            }
        }
        let thumb = origin + (span * idx + end / 2) / end;
        self.box_at(
            dc,
            thumb - 8,
            y + 28,
            17,
            17,
            8,
            mix(accent, 0xffffff, strength),
        );
        self.box_at(
            dc,
            thumb - 4,
            y + 32,
            9,
            9,
            4,
            mix(self.card(), accent, strength),
        );
    }
    fn theme_name(&self, index: usize) -> &'static str {
        if index == 0 {
            self.t("Standard", "العادي")
        } else {
            themes::CATALOG[index].title
        }
    }
    fn store_ids(&self) -> Vec<usize> {
        std::iter::once(0)
            .chain((1..themes::CATALOG.len()).rev())
            .filter(|&id| !self.owned_only || self.owned[id])
            .collect()
    }
    fn scroll_bottom(&self) -> i32 {
        if self.page == 3 && self.store {
            STORE_BOTTOM
        } else if self.on_gallery() {
            BANNER_Y - 8
        } else {
            BOTTOM
        }
    }
    fn scroll_store(&mut self, delta: i32) {
        if self.down != 0 {
            return;
        }
        let units = self.store_wheel + delta * CARD_STEP;
        self.store_wheel = units % 120;
        self.store_offset = (self.store_offset - units / 120).clamp(0, self.limit);
        self.focus = 0;
        self.hot = 0;
    }
    fn store_key(&mut self, key: u16) {
        let count = self.store_ids().len();
        if count == 0 {
            return;
        }
        let current = self.focus.checked_sub(STORE_CARD).map(|i| i as usize);
        let first = (self.store_offset / CARD_STEP) as usize;
        let next = match key {
            VK_HOME => 0,
            VK_END => count - 1,
            VK_NEXT => current.unwrap_or(first) + STORE_ROWS,
            VK_PRIOR => current.unwrap_or(first).saturating_sub(STORE_ROWS),
            VK_UP => current.map_or(first, |i| i.saturating_sub(1)),
            _ => current.map_or(first, |i| i + 1),
        }
        .min(count - 1);
        let y = next as i32 * CARD_STEP;
        self.store_offset = self
            .store_offset
            .clamp((y + CARD_HEIGHT - (STORE_BOTTOM - STORE_TOP)).max(0), y);
        self.focus = STORE_CARD + next as u32;
        self.hot = 0;
        self.store_wheel = 0;
    }
    fn refresh_ownership(&mut self) {
        if self.page == 3 {
            let (owned, expiry) = themes::ownership();
            self.next_expiry = expiry;
            self.set_owned(owned);
        }
    }
    fn set_owned(&mut self, owned: [bool; themes::CATALOG.len()]) {
        if self.owned != owned {
            self.owned = owned;
            self.fx.stop_page();
            self.page_wheel = 0;
            self.orbit_view = None;
            if !owned[3] {
                self.orbit_tab = None
            }
            if !self.store && self.preview_row.is_none() && !owned[self.scene as usize] {
                self.pick_theme(self.active());
            }
            self.preview = None;
            self.samples.clear();
            self.reef_demo = None;
            // Discard a pending click or key press when its target changes.
            self.spots.clear();
            self.focus = 0;
            self.down = 0;
            self.hot = 0;
        }
    }
    fn pick_theme(&mut self, scene: u32) {
        self.fx.stop_page();
        self.page_wheel = 0;
        self.limit = 0;
        self.orbit_tab = None;
        self.editing = false;
        self.editor_origin = None;
        self.orbit_view = None;
        self.store = false;
        self.film_slot = None;
        self.preview_row = None;
        self.samples.clear();
        self.scene = scene;

        self.offset = 0;
        self.tick = 0;
        self.preview = None;
        self.hot = 0;
        self.focus = 0;
    }
    fn browse(&mut self) {
        self.editing = false;
        self.editor_origin = None;
        self.orbit_tab = None;
        self.orbit_view = None;
        self.store = true;
        self.store_wheel = 0;
        let row = self.preview_row.take();

        self.offset = 0;
        self.preview = None;
        self.samples.clear();
        self.hot = 0;
        self.focus = if self.focus != 0 {
            row.unwrap_or(56)
        } else {
            0
        };
    }
    fn sample(&mut self, dc: HDC, id: usize, y: i32, background: u32) {
        const SW: i32 = SAMPLE_W;
        const SH: i32 = SAMPLE_H;
        if id == 3 {
            self.film_slot = Some((y, background));
        }
        if !self.samples.iter().any(|s| s.id == id) {
            let buf = if id == 3 {
                self.catalog_pixels(SW, SH)
            } else {
                let mut demo = Ui {
                    scene: id as u32,
                    tint: self.tint,
                    accent: self.accent,
                    light: self.light,
                    owned: self.owned,
                    dock_demo: self.dock_demo,
                    reef_demo: Some((2, false, true)),
                    demo: [0, 0, 1, 1],
                    ..Default::default()
                };
                demo.preview_pixels(SW, SH)
            };
            self.samples.push(StoreSample::new(id, buf, SW, SH));
        }
        let x = self.dim(self.x(221, SW));
        let y = self.dim(y);
        let (w, h) = (self.dim(SW), self.dim(SH));
        if let Some(image) = self.samples.iter_mut().find(|s| s.id == id) {
            bitmap(dc, x, y, w, h, SW, SH, image.on(background));
        }
    }
    fn winter_label(&self) -> String {
        let s = themes::winter_remaining();
        if s == 0 {
            return self.t("Offer ended", "انتهى العرض").into();
        }
        let (d, h, m, sec) = (s / 86400, s / 3600 % 24, s / 60 % 60, s % 60);
        if self.en {
            format!("Limited time  ·  {d}d  {h:02}:{m:02}:{sec:02}")
        } else {
            format!("لفترة محدودة  ·  {d} يوم  {h:02}:{m:02}:{sec:02}")
        }
    }
    fn market(&mut self, dc: HDC) {
        self.film_slot = None;
        let ids = self.store_ids();
        for (n, x, w, label) in [
            (120, 209, 112, self.t("All themes", "كل المظاهر")),
            (121, 326, 107, self.t("Owned", "مظاهري")),
        ] {
            let on = self.owned_only == (n == 121);
            self.tile(
                dc,
                n,
                [x, STORE_TABS, w, 33],
                false,
                mix(
                    self.bg(),
                    self.accent,
                    if on { 12 } else { self.hover(n) * 8 / 100 },
                ),
            );
            self.text(
                dc,
                [x, STORE_TABS, w, 33],
                label,
                14,
                on,
                if on { self.fg() } else { self.muted() },
                true,
            );
        }
        self.box_at(
            dc,
            self.store_indicator(self.owned_only),
            STORE_TABS + 31,
            36,
            3,
            1,
            self.accent,
        );
        self.theme_actions(dc, STORE_TABS, self.accent);
        self.start = STORE_TOP;
        self.limit = ids.len().saturating_sub(STORE_ROWS) as i32 * CARD_STEP;
        self.offset = self.offset.clamp(0, self.limit);
        self.store_offset = self.offset;
        let view = STORE_BOTTOM - STORE_TOP;
        self.clip = true;
        let saved = unsafe {
            let saved = SaveDC(dc);
            IntersectClipRect(
                dc,
                0,
                self.dim(STORE_TOP),
                self.dim(WIDTH),
                self.dim(STORE_BOTTOM),
            );
            saved
        };
        let active = self.active() as usize;
        let first = (self.offset / CARD_STEP) as usize;
        for (pos, &id) in ids.iter().enumerate().skip(first).take(STORE_ROWS + 1) {
            let y = STORE_TOP + pos as i32 * CARD_STEP - self.offset;
            if y >= STORE_BOTTOM || y + CARD_HEIGHT <= STORE_TOP {
                continue;
            }
            let cmd = STORE_CARD + pos as u32;
            let item = &themes::CATALOG[id];
            let tone = self.appearance_accent(id as u32);
            let c = mix(self.card(), tone, self.hover(cmd) * 10 / 100);
            self.tile(dc, cmd, [X, y, W, CARD_HEIGHT], false, c);
            self.sample(dc, id, y + 14, self.tile_fill(cmd, c));
            self.text(
                dc,
                [505, y + 18, 270, 29],
                self.theme_name(id),
                18,
                true,
                self.fg(),
                false,
            );
            self.text(
                dc,
                [505, y + 50, 283, 22],
                &if id == 4 && !self.owned[4] {
                    self.winter_label()
                } else {
                    item.description[usize::from(!self.en)].to_string()
                },
                13,
                false,
                self.muted(),
                false,
            );
            let (badge, tint) = if id == active && id != 3 {
                (
                    self.t("Active", "مفعّل"),
                    if self.light { 0x06744c } else { 0x80e5bd },
                )
            } else if id == 4 && !self.owned[4] {
                (
                    if themes::winter_remaining() > 0 {
                        self.t("Claim Free", "استلم مجاناً")
                    } else {
                        self.t("Ended", "انتهى")
                    },
                    self.accent,
                )
            } else if self.owned[id] {
                (self.t("Owned", "مملوك"), self.accent)
            } else {
                (item.price, self.appearance_accent(id as u32))
            };
            self.box_at(dc, 505, y + 84, 83, 29, 12, mix(c, tint, 14));
            self.text(
                dc,
                [505, y + 84, 83, 29],
                badge,
                if self.owned[id] || id == 4 { 13 } else { 16 },
                true,
                tint,
                true,
            );
            let heat = self.hover(cmd);
            if heat > 0 {
                self.box_at(dc, 759, y + 81, 36, 34, 12, mix(c, tone, heat * 13 / 100));
            }
            self.forward(dc, cmd, 763, y + 81, 34, tone);
        }
        unsafe {
            RestoreDC(dc, saved);
        }
        self.clip = false;
        if self.limit > 0 {
            let thumb = (view * view / (view + self.limit)).max(26);
            let y = STORE_TOP + (view - thumb) * self.offset / self.limit;
            self.box_at(dc, 828, STORE_TOP, 4, view, 2, self.card());
            self.box_at(dc, 827, y, 6, thumb, 3, self.muted());
            self.spot(96, [822, y, 15, thumb]);
        }
    }
    fn on_gallery(&self) -> bool {
        self.page == 3 && !self.store && self.preview_row.is_none() && !self.theme_editor()
    }
    fn theme_editor(&self) -> bool {
        self.page == 3
            && !self.store
            && self.preview_row.is_none()
            && (self.editing || self.orbit_editor())
    }
    fn edit_theme(&mut self) {
        if self.page != 3
            || self.store
            || !self.owned[self.scene as usize]
            || self.scene != self.active()
        {
            return;
        }
        let origin = self.preview_row;
        self.pick_theme(self.scene);
        self.editor_origin = origin;
        if self.scene == 3 {
            self.orbit_tab = Some(0);
        } else {
            self.editing = true;
        }
        self.info.clear();
    }
    fn close_editor(&mut self) {
        let origin = self.editor_origin;
        self.pick_theme(self.scene);
        self.preview_row = origin;
    }
    fn my_themes(&self) -> Vec<usize> {
        self.store_ids()
            .into_iter()
            .filter(|&i| self.owned[i])
            .collect()
    }
    fn theme_target(&self, id: u32) -> Option<(u32, i32)> {
        if !self.on_gallery() {
            return None;
        }
        let pages = self.my_themes();
        let n = pages.len();
        if n < 2 {
            return None;
        }
        let current = pages.iter().position(|&i| i == self.scene as usize)?;
        let (next, direction) = match id {
            PREVIOUS_THEME => ((current + n - 1) % n, -1),
            NEXT_THEME => ((current + 1) % n, 1),
            THEME_MARK..=LAST_MARK => {
                let next = pages.iter().position(|&i| i as u32 == id - THEME_MARK)?;
                (next, if next > current { 1 } else { -1 })
            }
            _ => return None,
        };
        (current != next).then_some((
            pages[next] as u32,
            if self.en { direction } else { -direction },
        ))
    }
    fn turn_page(&mut self, id: u32) {
        let Some((next, dir)) = self.theme_target(id) else {
            return;
        };
        // Revalidate just the target, including time-limited grants. Never route
        // a stale page indicator to a purchase when the owned set changes.
        if themes::owned(next).is_none() {
            self.refresh_ownership();
            return;
        }
        let last = if bar::animations() {
            let mut frame = self.preview_pixels(586, PREVIEW_H);
            self.fx.composite_page(&mut frame, 586);
            Some(frame)
        } else {
            None
        };
        let keyboard = self.focus != 0;
        self.info.clear();
        bridge::set("DockScene", next);
        self.pick_theme(next);
        if let Some(pixels) = last {
            self.fx.slide_page(dir * 586, pixels);
        }
        self.fx.clear_hover();
        self.refresh_pointer = !keyboard;
        if keyboard {
            self.focus = id;
        }
        post(APPLY);
    }
    fn pager(&mut self, dc: HDC) {
        let pages = self.my_themes();
        if pages.len() < 2 {
            return;
        }
        let span = 24 * pages.len() as i32;
        let start = X + (W - span) / 2;
        for (id, x) in [(PREVIOUS_THEME, start - 41), (NEXT_THEME, start + 7 + span)] {
            let level = self.hover(id);
            let fill = mix(self.card(), self.accent, 10 + 22 * level / 100);
            self.tile(dc, id, [x, 421, 34, 34], false, fill);
            let left = (id == PREVIOUS_THEME) == self.en;
            let push = if id == PREVIOUS_THEME { -1 } else { 1 } * (level as i32 / 60);
            self.text(
                dc,
                [x + push, 421, 34, 34],
                if left { "\u{e76b}" } else { "\u{e76c}" },
                14,
                false,
                self.fg(),
                true,
            );
        }
        for (i, scene) in pages.into_iter().enumerate() {
            let id = THEME_MARK + scene as u32;
            let x = start + i as i32 * 24;
            let active = scene == self.scene as usize;
            let level = if self.focus == id {
                100
            } else {
                self.hover(id)
            };
            let width = if active { 20 } else { 8 + level as i32 / 24 };
            let color = if active {
                self.accent
            } else {
                mix(self.rail(), self.fg(), level)
            };
            self.box_at(dc, x + 12 - width / 2, 434, width, 8, 4, color);
            self.spot(id, [x, 422, 24, 32]);
        }
    }
    fn gallery(&mut self, dc: HDC) {
        self.dock_position(dc);
        self.dock_slider(dc, 27);
        self.dock_slider(dc, 26);
        self.box_at(dc, X, 205, W, 268, 16, self.card());
        self.preview(dc);
        self.pager(dc);
        self.text(
            dc,
            [227, 418, 180, 39],
            self.theme_name(self.scene as usize),
            19,
            true,
            self.fg(),
            false,
        );
        self.action(
            dc,
            601,
            [656, 418, 149, 40],
            "\u{e713}",
            self.t("Customize", "تخصيص"),
            false,
        );
    }
    fn store_detail(&mut self, dc: HDC) {
        let (_, height) = self.preview_layout();
        self.box_at(dc, X, 80, W, height + 120, 16, self.card());
        self.preview(dc);
        let i = self.scene as usize;
        let owned = self.owned[i];
        let current = self.active() == self.scene;
        let name = self.theme_name(i);
        let tone = self.appearance_accent(self.scene);
        let y = 91 + height + 21;
        self.text(dc, [228, y, 346, 32], name, 20, true, self.fg(), false);
        self.text(
            dc,
            [228, y + 34, 360, 26],
            themes::CATALOG[i].description[usize::from(!self.en)],
            14,
            false,
            self.muted(),
            false,
        );
        let bx = 647;
        if i == 4 && !owned {
            let open = themes::winter_remaining() > 0;
            if open {
                self.btn(
                    dc,
                    89,
                    [bx, y + 10, 156, 40],
                    self.t("Claim Free", "استلم مجاناً"),
                    true,
                );
            }
            self.box_at(dc, X, y + 98, W, 112, 16, self.card());
            self.text(
                dc,
                [228, y + 107, 564, 36],
                &self.winter_label(),
                18,
                true,
                self.accent,
                false,
            );
            self.text(
                dc,
                [228, y + 145, 564, 25],
                self.t(
                    "Ends 28 February 2027 at 23:59 Kuwait time",
                    "ينتهي العرض في ٢٨ فبراير ٢٠٢٧ الساعة ١١:٥٩ مساءً بتوقيت الكويت",
                ),
                14,
                false,
                self.fg(),
                false,
            );
            self.text(
                dc,
                [228, y + 173, 564, 25],
                self.t(
                    "Once claimed, Snowcap stays on this Windows profile.",
                    "بعد الاستلام يبقى المظهر محفوظاً في حساب ويندوز على هذا الجهاز.",
                ),
                14,
                false,
                self.muted(),
                false,
            );
            return;
        }
        if current {
            self.btn(
                dc,
                601,
                [bx, y + 10, 156, 40],
                self.t("Customize", "تخصيص"),
                false,
            );
        } else {
            let w = 156;
            self.tile(
                dc,
                89,
                [bx, y, w, 40],
                false,
                mix(tone, self.fg(), self.hover(89) * 17 / 100),
            );
            let ink = if self.light { 0xffffff } else { 0x10131a };
            self.text(
                dc,
                [bx + 12, y, 24, 40],
                if owned { "\u{e73e}" } else { "\u{e7bf}" },
                15,
                true,
                ink,
                true,
            );
            if owned {
                self.text(
                    dc,
                    [bx + 36, y, 102, 40],
                    self.t("Apply", "تطبيق"),
                    14,
                    true,
                    ink,
                    true,
                );
            } else {
                self.text(
                    dc,
                    [bx + 37, y, 40, 40],
                    self.t("Buy", "شراء"),
                    13,
                    true,
                    ink,
                    true,
                );
                self.text(
                    dc,
                    [bx + 79, y, 64, 40],
                    themes::CATALOG[i].price,
                    17,
                    true,
                    ink,
                    true,
                );
            }
            self.text(
                dc,
                [bx - 6, y + 42, w + 12, 22],
                if owned {
                    self.t("Owned", "مملوك")
                } else {
                    self.t("One-time · itch.io", "دفعة واحدة · itch.io")
                },
                12,
                false,
                self.muted(),
                true,
            );
        }
    }
    fn theme_actions(&mut self, dc: HDC, y: i32, tone: u32) {
        for (id, x, w, glyph, title) in [
            (
                87,
                565,
                131,
                "\u{e8d7}",
                self.t("Activate key", "تفعيل مفتاح"),
            ),
            (88, 703, 104, "\u{e8b5}", self.t("Import", "استيراد")),
        ] {
            self.tile(dc, id, [x, y, w, 32], false, self.surface(id, false));
            self.text(
                dc,
                [x + 8, y, 23, 32],
                glyph,
                14,
                false,
                if id == 87 { tone } else { self.muted() },
                true,
            );
            self.text(
                dc,
                [x + 29, y, w - 35, 32],
                title,
                13,
                true,
                self.fg(),
                true,
            );
        }
    }
    fn active(&self) -> u32 {
        let scene = setting("DockScene", 0).min((themes::CATALOG.len() - 1) as u32);
        if self.owned[scene as usize] { scene } else { 0 }
    }
    fn slide_info(&self, id: u32) -> (String, u32, u32, u32) {
        if id == 27 {
            return ("DockSize".into(), setting("DockSize", 2).min(4), 0, 4);
        }
        if id == 26 {
            return (
                "VisibleCount".into(),
                setting("VisibleCount", 12).clamp(1, 24),
                1,
                24,
            );
        }
        let (name, v, max) = bar::component(self.colour, id - 81);
        (name, v, 0, max)
    }
    fn slide(&mut self, dc: HDC, y: i32, id: u32, title: &str, unit: &str) {
        let (_, n, min, max) = self.slide_info(id);
        self.text(
            dc,
            [211, y, 586, 25],
            &format!("{title} · {n}{unit}"),
            14,
            false,
            self.fg(),
            false,
        );
        self.spot(id, [211, y + 23, 608, 27]);
        self.box_at(dc, 215, y + 36, 600, 3, 1, self.rail());
        let left = 211 + 592 * (n - min) as i32 / (max - min) as i32;
        self.box_at(dc, left, y + 29, 16, 16, 8, self.accent);
        self.box_at(
            dc,
            left + 2,
            y + 31,
            12,
            12,
            6,
            if self.hot == id || self.focus == id {
                self.accent
            } else {
                0xffffff
            },
        )
    }
    fn slide_to(&mut self, id: u32, x: i32) {
        if (self.scene == 3 && id == 26)
            || self.page == 3 && (self.store || self.preview_row.is_some())
        {
            return;
        }
        let (key, v, min, max) = self.slide_info(id);
        let (start, span) = Self::track(id);
        let dx = (self.x(x, 0) - start).clamp(0, span) as u32;
        let n = min + (dx * (max - min) + span as u32 / 2) / span as u32;
        if v != n {
            if matches!(id, 26 | 27) {
                self.orbit_view = None;
            }
            bridge::set(&key, n);
            post(APPLY)
        }
    }

    fn reef_controls(&self) -> (u32, bool, bool) {
        self.reef_demo.unwrap_or_else(|| {
            (
                setting("ReefDensity", 2).clamp(1, 3),
                preference("ReefMotion", true),
                preference("ReefBubbles", true),
            )
        })
    }
    fn choices(&mut self, dc: HDC, y: i32, title: &str, id: u32, opts: &[(&str, u32)], ix: usize) {
        let compact = matches!(self.scene, 0 | 4) && self.dock_mode() == 2;
        let height = if compact { 42 } else { 56 };
        self.box_at(dc, X, y, W, height, 13, self.card());
        let y = y - (56 - height) / 2;
        let start = if opts.len() == 4 { 333 } else { 366 };
        self.text(
            dc,
            [224, y, start - 230, 56],
            title,
            14,
            true,
            self.fg(),
            false,
        );
        let step = (816 - start) / opts.len() as i32;
        for (j, &(label, color)) in opts.iter().enumerate() {
            let x = start + j as i32 * step;
            let w = step - 6;
            let n = id + j as u32;
            let on = j == ix;
            let hot = self.focus == n;
            let habitat = id == 64;
            let fill = if habitat {
                mix(self.card(), color, if on { 46 } else { 18 })
            } else {
                mix(self.card(), color, if on { 21 } else { 7 })
            };
            let inner = self.tile_fill(n, mix(fill, self.fg(), self.hover(n) * 9 / 100));
            let inset = if compact { 2 } else { 0 };
            self.spot(n, [x, y + 9 + inset, w, 38 - 2 * inset]);
            if on || hot {
                self.box_at(
                    dc,
                    x,
                    y + 9 + inset,
                    w,
                    38 - 2 * inset,
                    10,
                    if hot {
                        self.fg()
                    } else {
                        mix(inner, color, 78)
                    },
                )
            }
            self.box_at(dc, x + 1, y + 10 + inset, w - 2, 36 - 2 * inset, 9, inner);
            if habitat {
                let icon_x = x + 13;
                for k in 0..10 {
                    let rise = [0, 1, 2, 1, 0, -1, -2, -1, 0, 1][k];
                    self.box_at(dc, icon_x + 2 * k as i32, y + 24 + rise, 3, 3, 1, color);
                    self.box_at(
                        dc,
                        icon_x + 2 * k as i32,
                        y + 29 + rise,
                        3,
                        3,
                        1,
                        mix(inner, color, 72),
                    );
                }
            } else {
                self.box_at(dc, x + 10, y + 21, 14, 14, 7, mix(color, self.fg(), 20));
                self.box_at(dc, x + 11, y + 22, 12, 12, 6, color);
                if on {
                    self.box_at(
                        dc,
                        x + 15,
                        y + 26,
                        4,
                        4,
                        2,
                        if color == 0x151518 {
                            0xffffff
                        } else {
                            0x101726
                        },
                    )
                }
            }
            let pad = if habitat { 33 } else { 24 };
            self.text(
                dc,
                [x + pad, y + 8, w - pad - 5, 40],
                label,
                if opts.len() == 4 { 13 } else { 14 },
                on,
                self.fg(),
                true,
            );
        }
    }
    fn look(&mut self, dc: HDC) -> i32 {
        let y = self.start + 3 - self.offset;
        let (v, p) = self.look_values();
        let mut end = match self.scene {
            0 | 4 => {
                let ix = (self.dock_mode() + 1) % 4;
                self.choices(
                    dc,
                    y,
                    self.t("Dock color", "لون الشريط"),
                    60,
                    &[
                        (self.t("Windows", "ويندوز"), self.appearance_accent(0)),
                        (self.t("Clear", "شفاف"), 0xa7b4bf),
                        (self.t("Black", "أسود"), 0x151518),
                        (self.t("Custom", "مخصّص"), 0xbf9cf2),
                    ],
                    ix as usize,
                );
                let mut pos = y + 48;
                if ix == 3 {
                    let grad = preference("Gradient", true);
                    self.choices(
                        dc,
                        pos,
                        self.t("Dock fill", "تعبئة الشريط"),
                        79,
                        &[
                            (self.t("Solid", "لون واحد"), 0x9ebefe),
                            (self.t("Gradient", "تدرّج"), 0xdcb5fb),
                        ],
                        grad as usize,
                    );
                    pos += 48;
                    {
                        if grad {
                            self.choices(
                                dc,
                                pos,
                                self.t("Edit color", "تعديل اللون"),
                                84,
                                &[
                                    (self.t("First color", "اللون الأول"), 0x99caff),
                                    (self.t("Second color", "اللون الثاني"), 0xe0bcff),
                                ],
                                self.colour as usize,
                            );
                            pos += 48;
                        }
                        let paint = bar::paint_for(self.dock_mode(), self.tint);
                        let stripe: Vec<_> = (0..606)
                            .map(|x| bar::over(paint.at(x, 605), 0xff000000 | self.bg()))
                            .collect();
                        bitmap(
                            dc,
                            self.dim(self.x(212, 606)),
                            self.dim(pos + 4),
                            self.dim(606),
                            self.dim(12),
                            606,
                            1,
                            &stripe,
                        );
                        pos += 22;
                        for (id, title) in [
                            (81, self.t("Hue", "درجة اللون")),
                            (82, self.t("Saturation", "التشبّع")),
                            (83, self.t("Brightness", "السطوع")),
                        ] {
                            self.slide(dc, pos, id, title, if id == 81 { "°" } else { "%" });
                            pos += 55;
                        }
                    }
                }
                if ix == 3 { pos - 6 } else { y + 56 }
            }
            1 => {
                self.choices(
                    dc,
                    y,
                    self.t("Habitat", "البيئة"),
                    64,
                    &[
                        (self.t("Ocean · Saltwater", "محيط · مياه مالحة"), 0x37b9f9),
                        (self.t("River · Freshwater", "نهر · مياه عذبة"), 0x46c89a),
                    ],
                    v as usize,
                );
                self.choices(
                    dc,
                    y + 64,
                    self.t("Water palette", "لون الماء"),
                    70,
                    &[
                        if v == 0 {
                            (self.t("Lagoon", "بحيرة"), 0x37d6e6)
                        } else {
                            (self.t("Spring", "ينبوع"), 0x73d8a3)
                        },
                        (self.t("Dusk", "غسق"), 0xa691eb),
                        (self.t("Jade", "يشم"), 0x38c7a0),
                    ],
                    p as usize,
                );
                let y = y + 128;
                let (density, moving, bubbles) = self.reef_controls();
                self.choices(
                    dc,
                    y,
                    self.t("School size", "حجم السرب"),
                    76,
                    &[
                        (self.t("Sparse", "قليل"), 0x8ac5ed),
                        (self.t("Medium", "متوسط"), 0x63c9ee),
                        (self.t("Full", "كبير"), 0x4dd6b3),
                    ],
                    density as usize - 1,
                );
                for (x, id, title, on) in [
                    (X, 74, self.t("Aquarium motion", "حركة الحوض"), moving),
                    (X + 310, 75, self.t("Air bubbles", "فقاعات الهواء"), bubbles),
                ] {
                    let accent = self.appearance_accent(1);
                    let fill = mix(self.card(), accent, self.hover(id) * 8 / 100);
                    let stage = self.toggle_level(id);
                    let amount = if on { stage } else { 100 - stage };
                    self.tile(dc, id, [x, y + 64, 302, 56], false, fill);
                    self.text(
                        dc,
                        [x + 15, y + 64, 222, 56],
                        title,
                        14,
                        true,
                        self.fg(),
                        false,
                    );
                    self.box_at(
                        dc,
                        x + 248,
                        y + 82,
                        38,
                        20,
                        10,
                        mix(self.rail(), accent, amount),
                    );
                    self.box_at(
                        dc,
                        x + 251 + (18 * amount as i32 + 50) / 100,
                        y + 85,
                        14,
                        14,
                        7,
                        self.bg(),
                    );
                }
                y + 120
            }
            _ => {
                self.choices(
                    dc,
                    y,
                    self.t("Slot finish", "خامة الخانات"),
                    66,
                    &[
                        (self.t("Iron", "حديد"), 0x90a6c6),
                        (self.t("Bronze", "برونز"), 0xd79160),
                        (self.t("Obsidian", "سبج"), 0x9887b9),
                    ],
                    v as usize,
                );
                self.choices(
                    dc,
                    y + 64,
                    self.t("Slot accent", "لون التحديد"),
                    70,
                    &[
                        (self.t("Silver", "فضة"), 0xd6e6fa),
                        (self.t("Verdigris", "زنجار"), 0x52dcb5),
                        (self.t("Amethyst", "جمشت"), 0xca9af9),
                    ],
                    p as usize,
                );
                y + 120
            }
        };
        if !self.info.is_empty() && end <= 528 {
            self.label(dc, end + 5, &self.info);
            end += 30
        }
        end
    }
    fn act(&mut self, h: HWND, id: u32) {
        use bridge::{PREFS, set};
        let flip = |name: &str, default: bool| set(name, (!preference(name, default)) as u32);
        self.info.clear();
        let menu = std::mem::take(&mut self.menu);
        if menu != 0 {
            if id < 1000 {
                return;
            }
            let ix = (id - 1000) as usize;
            match menu {
                164 => {
                    if let Some(game) = self.hud_games.get(self.hud_start + ix) {
                        self.hud_profile = game.key.clone();
                    }
                    self.focus = 164;
                    return;
                }
                24 => {
                    if ix < 2 {
                        bridge::string("Display", if ix == 0 { "primary" } else { "all" })
                    } else if let Some(s) = self.screen.get(ix - 2) {
                        bridge::string("Display", &s.name)
                    }
                }
                22 => set("TrayAccess", (ix == 1) as u32),
                25 => {
                    self.en = ix == 1;
                    set("English", ix as u32);
                    unsafe {
                        SetWindowTextW(
                            h,
                            wide(self.t("GameDock settings", "إعدادات GameDock")).as_ptr(),
                        );
                    }
                }
                48 => {
                    if ix == 0 {
                        bridge::put(PREFS, "MinecraftLauncher", &[])
                    } else if let Some((n, p)) = self.launchers.get(ix - 1) {
                        bridge::put(PREFS, "MinecraftLauncher", &[n.clone(), p.clone()])
                    }
                    post(RELOAD);
                    return;
                }
                _ => return,
            }
            self.focus = menu;
            post(APPLY);
            return;
        }
        if self.collection_action(h, id) {
            return;
        }
        match id {
            1..=6 => {
                self.page = id - 1;
                if id == 6 {
                    self.displays = brightness::list();
                    brightness::refresh()
                } else {
                    self.displays.clear()
                }
                self.refresh_ownership();
                self.pick_theme(self.active());

                self.open_subpage(Subpage::Home);
                self.offset = 0;
                self.preview = None;
                self.focus = 0;
                self.hot = 0;
                return;
            }
            170 if self.page == 5 => {
                brightness::refresh();
                return;
            }
            310..=318
                if self.page == 3
                    && !self.store
                    && self.preview_row.is_none()
                    && !self.theme_editor() =>
            {
                position::DockPosition::Grid(id - 310).save()
            }
            319 if self.page == 3
                && !self.store
                && self.preview_row.is_none()
                && !self.theme_editor() =>
            {
                if !position::edit_dock(h) {
                    alert(
                        h,
                        self.t(
                            "The dock isn’t ready yet. Try again in a moment.",
                            "الشريط غير جاهز بعد. حاول بعد لحظات.",
                        ),
                    );
                }
                return;
            }
            26 | 112 | 113 if self.scene == 3 => return,
            20 => {
                if bridge::startup(!this_build_starts_with_windows()).is_err() {
                    alert(
                        h,
                        self.t(
                            "Unable to change startup preference.",
                            "تعذّر تغيير إعداد بدء التشغيل.",
                        ),
                    )
                }
                return;
            }
            21 => {
                flip("AlwaysOnTop", false);
                unsafe {
                    SetWindowPos(
                        h,
                        if preference("AlwaysOnTop", false) {
                            HWND_TOPMOST
                        } else {
                            HWND_NOTOPMOST
                        },
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
            22 | 24 | 25 | 48 => {
                if id == 24 {
                    self.screen = Self::display_list()
                }
                self.menu = id;
                self.focus = 1000 + self.options(id).1 as u32;
                return;
            }
            31 => {
                if bridge::folder().is_none() {
                    self.act(h, 32);
                    return;
                }
                set("AutomaticGames", 0);
                post(RELOAD);
                return;
            }
            35 => {
                flip("AutoDownloadIcons", true);
                post(RELOAD);
                return;
            }
            36 => {
                pick_items(h);
                return;
            }
            37 => {
                if let Some(p) = bridge::folder() {
                    url(&bridge::path(&p))
                }
                return;
            }
            32 => {
                if let Some(dir) = folder(h) {
                    let root = bridge::root();
                    if std::fs::create_dir_all(&root)
                        .and_then(|_| std::fs::write(root.join("folder.txt"), bridge::path(&dir)))
                        .is_ok()
                    {
                        set("AutomaticGames", 0);
                        post(RELOAD)
                    }
                }
                return;
            }
            40 => flip("GameMode", true),
            157 if self.page == 0 && self.subpage == Subpage::Home => {
                self.reload_choices();
                self.hud_profile.clear();
                self.hud_start = 0;
                self.open_subpage(Subpage::Performance);
                self.check_fps_access();
                return;
            }
            42..=43 | 164..=166 if self.page == 0 && self.subpage == Subpage::Performance => {
                let key = &self.hud_profile;
                let ok = match id {
                    164 => {
                        self.open_choices();
                        return;
                    }
                    165 => {
                        let Some(p) =
                            position::edit(h, position::load(key), counter::Layout::load())
                        else {
                            return;
                        };
                        position::save(key, &p)
                    }
                    166 => position::reset(key),
                    _ => position::save(key, &position::Placement::corner(id == 43)),
                };
                if ok {
                    post(HUD_CONFIG)
                } else {
                    self.info = self.t("Could not save position", "تعذّر حفظ الموضع").into()
                }
                return;
            }
            41 | 150..=156 | 158 | 160..=163
                if self.page == 0 && self.subpage == Subpage::Performance =>
            {
                match id {
                    41 => flip("FpsEnabled", false),

                    160..=162 => set("PerformanceBackground", id - 160),
                    163 => set(
                        "PerformanceFields",
                        if counter::mask() == metrics::FPS {
                            metrics::ALL
                        } else {
                            metrics::FPS
                        },
                    ),
                    150..=155 => {
                        let old = counter::mask();
                        let selected = counter::toggle_field(old, 1 << (id - 150));
                        if selected == old {
                            return;
                        }
                        set("PerformanceFields", selected);
                    }
                    156 if self.advanced_hud
                        && counter::enabled()
                        && counter::mask() & metrics::FPS != 0 =>
                    {
                        self.fps_access = performance_access::setup(h);
                        if self.fps_access == performance_access::Access::Ready {
                            counter::retry_events();
                        }
                        self.advanced_hud = false;
                    }
                    158 => {
                        if self.advanced_hud {
                            self.advanced_hud = false;
                        } else {
                            self.check_fps_access();
                            self.advanced_hud =
                                self.fps_access == performance_access::Access::Setup;
                        }
                        return;
                    }
                    _ => return,
                }
                if matches!(id, 41 | 150 | 163) {
                    self.check_fps_access();
                }
                post(HUD_CONFIG);
                return;
            }
            200..=299 if self.subpage == Subpage::Minecraft => {
                self.menu = 48;
                self.act(h, 1000 + id - 200);
                return;
            }
            45 if self.page == 2 && self.subpage == Subpage::Home => {
                self.open_subpage(Subpage::Minecraft);
                self.offset = 0;
                self.scan();
                return;
            }
            601 => {
                self.edit_theme();
                return;
            }
            602..=770 if self.orbit_editor() => {
                self.orbit_actions(id);
                return;
            }
            46 if self.theme_editor() => {
                self.close_editor();
                return;
            }
            46 => {
                self.orbit_tab = None;
                self.open_subpage(Subpage::Home);
                self.offset = 0;
                return;
            }
            47 => {
                self.scan();
                return;
            }
            49 => {
                if let Some(p) = choose(h, false) {
                    if !matches!(bridge::ext(&p).as_str(), "exe" | "lnk" | "jar") {
                        alert(
                            h,
                            self.t(
                                "Choose an EXE, LNK or JAR file.",
                                "اختر ملف EXE أو LNK أو JAR.",
                            ),
                        );
                        return;
                    }
                    bridge::put(
                        PREFS,
                        "MinecraftLauncher",
                        &[
                            p.file_stem()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned(),
                            bridge::path(&p),
                        ],
                    );
                    self.scan();
                    post(RELOAD)
                }
                return;
            }
            54 | 55 => {
                set("LastMinecraftProfile", id - 54);
                post(RELOAD);
                return;
            }
            26 | 27 | 60..=85 | 110..=113
                if self.page == 3 && (self.store || self.preview_row.is_some()) =>
            {
                return;
            }
            110..=113 => {
                self.orbit_view = None;
                let slider = if id <= 111 { 27 } else { 26 };
                let (key, n, min, max) = self.slide_info(slider);
                let next = if id.is_multiple_of(2) {
                    n.saturating_sub(1).max(min)
                } else {
                    (n + 1).min(max)
                };
                if next == n {
                    return;
                }
                set(&key, next)
            }
            STORE_CARD.. if self.page == 3 && self.store => {
                let pos = (id - STORE_CARD) as usize;
                if let Some(scene) = self.store_ids().get(pos).copied() {
                    let keyboard = self.focus != 0;
                    self.pick_theme(scene as u32);
                    self.preview_row = Some(id);
                    if keyboard {
                        self.focus = 53;
                    }
                }
                return;
            }
            PREVIOUS_THEME | NEXT_THEME | THEME_MARK..=LAST_MARK if self.on_gallery() => {
                self.turn_page(id);
                return;
            }
            53 => {
                self.browse();
                return;
            }
            56 => {
                self.pick_theme(self.active());
                return;
            }
            120 | 121 if self.store => {
                self.owned_only = id == 121;
                self.store_offset = 0;
                self.store_wheel = 0;
                self.focus = 0;
                self.samples.clear();
                return;
            }
            60..=85 if !self.theme_editor() => return,
            60..=63 => {
                self.offset = 0;

                set("Theme", (id - 60 + 3) % 4)
            }
            64..=68 | 70..=72 => {
                let (i, n) = match id {
                    64 | 65 => (0, id - 64),
                    66..=68 => (2, id - 66),
                    _ => (if self.scene == 1 { 1 } else { 3 }, id - 70),
                };
                if self.owned[self.scene as usize] {
                    set(
                        ["ReefHabitat", "ReefPalette", "ForgeMetal", "ForgePalette"][i],
                        n,
                    )
                } else {
                    self.demo[i] = n;
                    return;
                }
            }
            74..=78 if !self.owned[1] => {
                let (mut d, mut m, mut b) = self.reef_controls();
                match id {
                    74 => m = !m,
                    75 => b = !b,
                    _ => d = id - 75,
                }
                self.reef_demo = Some((d, m, b));
                return;
            }
            74 => flip("ReefMotion", true),
            75 => flip("ReefBubbles", true),
            76..=78 => set("ReefDensity", id - 75),
            79 | 80 => {
                self.colour = 0;
                set("Gradient", id - 79)
            }
            84 | 85 => {
                self.colour = id - 84;
                return;
            }
            87 if self.page == 3 && self.store => {
                let Some(scene) = license::show(h, self.en) else {
                    return;
                };
                self.pick_theme(scene);
                self.reef_demo = None;
                self.refresh_ownership();
                if self.owned[scene as usize] {
                    set("DockScene", scene);
                    self.info = self.t("Theme activated", "تم تفعيل المظهر").into();
                } else {
                    alert(
                        h,
                        self.t("Unable to open this licence.", "تعذّر فتح الرخصة."),
                    );
                    return;
                }
            }
            88 if self.page == 3 && self.store => {
                if let Some(p) = choose(h, true) {
                    if let Some(scene) = themes::import(&p) {
                        self.pick_theme(scene);
                        self.reef_demo = None;
                        self.refresh_ownership();
                        set("DockScene", scene);
                        self.info = self.t("Theme installed", "تم تثبيت المظهر").into();
                    } else {
                        alert(
                            h,
                            self.t(
                                "Invalid or modified GameDock theme.",
                                "ملف المظهر غير صالح أو تم تعديله.",
                            ),
                        )
                    }
                }
            }
            89 if self.page == 3 && !self.store && self.preview_row.is_some() => {
                // A click on Apply must never become a purchase when a timed grant expires.
                let was_owned = self.owned[self.scene as usize];
                self.refresh_ownership();
                if self.owned[self.scene as usize] != was_owned {
                    return;
                }
                if self.scene == 4 && !was_owned {
                    let ok = themes::claim_winter();
                    self.refresh_ownership();
                    alert(
                        h,
                        if ok {
                            self.t(
                                "Snowcap is yours! Select Apply to use it.",
                                "تم استلام Snowcap مجاناً. اختر تطبيق لاستخدامه.",
                            )
                        } else if themes::winter_remaining() == 0 {
                            self.t("The winter offer has ended.", "انتهى العرض الشتوي.")
                        } else {
                            self.t(
                                "Could not save Snowcap. Try again.",
                                "تعذّر حفظ المظهر. حاول مجدداً.",
                            )
                        },
                    );
                    return;
                }
                if was_owned {
                    if self.active() == self.scene {
                        return;
                    }
                    set("DockScene", self.scene);
                    self.pick_theme(self.scene);
                } else {
                    if let Some(link) = themes::purchase_url(self.scene)
                        && !try_url(link)
                    {
                        let message = self.t(
                            "Could not open your browser. Visit the theme page directly.",
                            "تعذّر فتح المتصفح. افتح رابط المظهر مباشرة.",
                        );
                        alert(h, &format!("{message}\n\n{link}"));
                    }
                    return;
                }
            }
            90 => {
                flip("CheckUpdatesAtStartup", true);
                if preference("CheckUpdatesAtStartup", true) && update::blocked() {
                    url("ms-settings:notifications");
                }
                post(NEW_VERSION);
                update::auto();
                return;
            }
            95 => {
                update::install();
                return;
            }
            97 => {
                update::later();
                return;
            }
            91 => {
                self.info.clear();
                update::manual();
                return;
            }
            92 => {
                url("https://github.com/bakR012/GameDock/releases/latest");
                return;
            }
            93 => {
                url("https://github.com/bakR012/GameDock");
                return;
            }
            94 => {
                url("https://github.com/bakR012/GameDock/blob/main/LICENSE");
                return;
            }
            98 => {
                post(EXIT);
                return;
            }
            99 => {
                unsafe {
                    PostMessageW(h, WM_CLOSE, 0, 0);
                }
                return;
            }
            _ => return,
        }
        post(APPLY)
    }
    fn scan(&mut self) {
        self.launchers = bridge::launchers();
        let prefs = bridge::list(bridge::PREFS, "MinecraftLauncher");
        if let [label, p] = prefs.as_slice()
            && !self.launchers.iter().any(|e| e.1 == *p)
        {
            self.launchers.insert(0, (label.clone(), p.clone()));
        }
    }
}
pub fn pick_items(h: HWND) {
    unsafe {
        let mut buf = vec![0u16; 65535];
        let filter = wide("All files\0*.*\0");
        let mut o = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: h,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: buf.as_mut_ptr(),
            nMaxFile: buf.len() as u32,
            Flags: OFN_EXPLORER
                | OFN_ALLOWMULTISELECT
                | OFN_NODEREFERENCELINKS
                | OFN_FILEMUSTEXIST
                | OFN_PATHMUSTEXIST
                | OFN_NOCHANGEDIR
                | OFN_DONTADDTORECENT,
            ..Default::default()
        };
        if GetOpenFileNameW(&mut o) == 0 {
            return;
        }
        let mut items = buf
            .split(|x| *x == 0)
            .take_while(|v| !v.is_empty())
            .map(|v| PathBuf::from(String::from_utf16_lossy(v)));
        let Some(first) = items.next() else { return };
        let mut paths: Vec<_> = items.map(|n| first.join(n)).collect();
        if paths.is_empty() {
            paths.push(first)
        }
        if paths.iter().filter(|p| bridge::pin(p).is_err()).count() != 0 {
            alert(
                h,
                if preference("English", false) {
                    "Could not create one or more shortcuts."
                } else {
                    "تعذر إنشاء بعض الاختصارات."
                },
            )
        }
        post(RELOAD)
    }
}

pub fn changed() {
    let h = WINDOW.load(Ordering::Acquire);
    if !h.is_null() {
        unsafe {
            PostMessageW(h, WM_APP + 70, 0, 0);
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn bitmap(dc: HDC, x: i32, y: i32, w: i32, h: i32, sw: i32, sh: i32, p: &[u32]) {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: sw,
            biHeight: -sh,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let old_mode = SetStretchBltMode(dc, COLORONCOLOR);
        StretchDIBits(
            dc,
            x,
            y,
            w,
            h,
            0,
            0,
            sw,
            sh,
            p.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        SetStretchBltMode(dc, old_mode);
    }
}

// The Settings window is a single per-pixel surface. Only the corners need
// fractional coverage; text and controls remain on opaque native-resolution pixels.
struct PanelSurface {
    dc: HDC,
    bmp: HBITMAP,
    prev: HGDIOBJ,
    pixels: *mut u32,
    w: i32,
    h: i32,
}
impl Drop for PanelSurface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.prev);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
impl PanelSurface {
    fn new(w: i32, h: i32) -> Option<Self> {
        if w <= 0 || h <= 0 || w > 16384 || h > 16384 {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut ptr = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
            if bmp.is_null() || ptr.is_null() {
                DeleteObject(bmp);
                DeleteDC(dc);
                return None;
            }
            let prev = SelectObject(dc, bmp);
            if prev.is_null() {
                DeleteObject(bmp);
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bmp,
                prev,
                pixels: ptr.cast(),
                w,
                h,
            })
        }
    }
    fn paint(&mut self, u: &mut Ui, dirty: Option<RECT>) {
        let (w, h) = (self.w, self.h);
        if let Some(r) = dirty {
            if u.store
                && let Some((y, c)) = u.film_slot
            {
                unsafe {
                    let saved = SaveDC(self.dc);
                    IntersectClipRect(self.dc, r.left, r.top, r.right, r.bottom);
                    u.sample(self.dc, 3, y, c);
                    RestoreDC(self.dc, saved);
                }
            } else {
                u.preview(self.dc);
            }
            unsafe {
                GdiFlush();
            }
            for y in r.top.max(0)..r.bottom.min(h) {
                let x = r.left.max(0);
                let n = (r.right.min(w) - x).max(0);
                if n > 0 {
                    let row = unsafe {
                        std::slice::from_raw_parts_mut(
                            self.pixels.add((w * y + x) as usize),
                            n as usize,
                        )
                    };
                    for p in row {
                        *p |= 0xff000000;
                    }
                }
            }
        } else {
            u.draw(self.dc);
            unsafe {
                GdiFlush();
            }
            let p = unsafe { std::slice::from_raw_parts_mut(self.pixels, (w * h) as usize) };
            compose_frame(p, w as usize, h as usize, u.scale, mix(u.bg(), u.fg(), 15));
        }
    }
    fn show(&self, hwnd: HWND, dirty: Option<RECT>) -> bool {
        let size = SIZE {
            cx: self.w,
            cy: self.h,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let origin = POINT::default();
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            hdcSrc: self.dc,
            psize: &size,
            pptSrc: &origin,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: dirty.as_ref().map_or(null(), std::ptr::from_ref),
            ..Default::default()
        };
        unsafe {
            UpdateLayeredWindowIndirect(hwnd, &info) != 0
                || UpdateLayeredWindow(
                    hwnd,
                    null_mut(),
                    null(),
                    &size,
                    self.dc,
                    &origin,
                    0,
                    &blend,
                    ULW_ALPHA,
                ) != 0
        }
    }
}
fn compose_frame(p: &mut [u32], w: usize, h: usize, dpi: i32, stroke: u32) {
    let radius = ((20 * dpi + 48) / 96).max(1) as usize;
    let r = radius.min(w / 2).min(h / 2);
    let line = ((dpi + 48) / 96).max(1) as usize;
    for c in p.iter_mut() {
        *c |= 0xff000000;
    }
    for n in 0..line.min(r) {
        let color = stroke | 0xff000000;
        p[n * w + r..(n + 1) * w - r].fill(color);
        p[(h - 1 - n) * w + r..(h - n) * w - r].fill(color);
        for y in r..h - r {
            p[y * w + n] = color;
            p[(y + 1) * w - 1 - n] = color
        }
    }
    for y in 0..r {
        for x in 0..r {
            let dx = (r - x) as f32 - 0.5;
            let dy = (r - y) as f32 - 0.5;
            let edge = r as f32 + 0.5 - (dx * dx + dy * dy).sqrt();
            if edge >= line as f32 + 1.0 {
                continue;
            }
            let alpha = (edge.clamp(0.0, 1.0) * 255.0).round() as u32;
            let tint = (((line as f32 + 1.0 - edge).clamp(0.0, 1.0)) * 100.0).round() as u32;
            for i in [
                y * w + x,
                (y + 1) * w - x - 1,
                (h - y - 1) * w + x,
                (h - y) * w - x - 1,
            ] {
                let v = mix(p[i], stroke, tint);
                let component = |n: u32| ((((v >> n) & 255) * alpha + 127) / 255) << n;
                p[i] = (alpha << 24) | component(16) | component(8) | component(0);
            }
        }
    }
}
thread_local! {static SURFACE:RefCell<Option<PanelSurface>>=const{RefCell::new(None)};}
fn fit_scale(dpi: i32, work: RECT) -> i32 {
    dpi.min((work.bottom - work.top - 18) * 96 / HEIGHT)
        .min((work.right - work.left - 18) * 96 / WIDTH)
        .max(48)
}

thread_local! {static UI:RefCell<Option<Ui>>=const{RefCell::new(None)};}
fn invalidate(h: HWND) {
    unsafe {
        InvalidateRect(h, null(), 0);
    }
}
fn sync_timer(h: HWND, u: &Ui) {
    unsafe {
        // A non-active theme can expire while its preview or the Owned list is open.
        KillTimer(h, 11);
        if u.page == 3
            && !u.owned[4]
            && ((u.store && !u.owned_only) || (u.scene == 4 && u.preview_row.is_some()))
            && themes::winter_remaining() > 0
            && IsIconic(h) == 0
        {
            SetTimer(h, 11, 1000, None);
        }
        KillTimer(h, EXPIRY_TIMER);
        if u.page == 3
            && let Some(end) = u.next_expiry
        {
            let ms = end.saturating_sub(license_net::now()).saturating_mul(1000);
            SetTimer(h, EXPIRY_TIMER, ms.clamp(1, i32::MAX as u64) as u32, None);
        }
        KillTimer(h, 7);
        if u.page == 3
            && !u.store
            && bar::animations()
            && ((u.scene == 3
                && u.preview_row.is_none()
                && u.orbit_view.as_ref().is_none_or(|v| v.running()))
                || (u.scene == 1 && u.reef_controls().1))
            && IsIconic(h) == 0
        {
            SetTimer(h, 7, if u.scene == 3 { 24 } else { 40 }, None);
        }
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_CLOSE => {
                DestroyWindow(h);
                return 0;
            }
            WM_DESTROY => {
                SURFACE.with_borrow_mut(|s| *s = None);
                PostQuitMessage(0);
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_SETFOCUS => {
                PostMessageW(h, REFRESH_THEMES, 0, 0);
                return DefWindowProcW(h, m, w, l);
            }
            WM_DPICHANGED => {
                let mut pos = *(l as *const RECT);
                let mut mi = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                let dpi = (w & 0xffff) as i32;
                let scale =
                    if GetMonitorInfoW(MonitorFromRect(&pos, MONITOR_DEFAULTTONEAREST), &mut mi)
                        != 0
                    {
                        fit_scale(dpi, mi.rcWork)
                    } else {
                        dpi.max(48)
                    };
                let dims = UI.with_borrow_mut(|u| {
                    u.as_mut().map(|ui| {
                        ui.scale = scale;
                        (ui.dim(WIDTH), ui.dim(HEIGHT))
                    })
                });
                if let Some((width, height)) = dims {
                    if mi.rcWork.right > mi.rcWork.left {
                        pos.left = pos.left.clamp(
                            mi.rcWork.left,
                            (mi.rcWork.right - width).max(mi.rcWork.left),
                        );
                        pos.top = pos.top.clamp(
                            mi.rcWork.top,
                            (mi.rcWork.bottom - height).max(mi.rcWork.top),
                        );
                    }
                    SetWindowPos(
                        h,
                        null_mut(),
                        pos.left,
                        pos.top,
                        width,
                        height,
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                    invalidate(h);
                }
                return 0;
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(h, &mut ps);
                if IsIconic(h) == 0 {
                    UI.with_borrow_mut(|ui| {
                        if let Some(u) = ui {
                            let (width, height) = (u.dim(WIDTH), u.dim(HEIGHT));
                            SURFACE.with_borrow_mut(|slot| {
                                let fresh =
                                    slot.as_ref().is_none_or(|s| s.w != width || s.h != height);
                                if fresh {
                                    *slot = PanelSurface::new(width, height)
                                }
                                if let Some(s) = slot {
                                    let rect = ps.rcPaint;
                                    let movie = u.film_rect();
                                    let preview = movie.unwrap_or_else(|| u.preview_rect());
                                    let small = !fresh
                                        && u.enter_y() == 0
                                        && u.page == 3
                                        && (movie.is_some()
                                            || (!u.store && matches!(u.scene, 1 | 3)))
                                        && u.menu == 0
                                        && rect.left >= preview.left
                                        && rect.top >= preview.top
                                        && rect.right <= preview.right
                                        && rect.bottom <= preview.bottom;
                                    let dirty = small.then_some(preview);
                                    s.paint(u, dirty);
                                    u.sync_film(h, true);
                                    s.show(h, dirty);
                                    // Refresh hover once the final scrolled frame has rebuilt the hit boxes.
                                    if u.refresh_pointer
                                        && dirty.is_none()
                                        && u.down == 0
                                        && u.menu == 0
                                    {
                                        u.refresh_pointer = false;
                                        let mut p = POINT::default();
                                        if GetCursorPos(&mut p) != 0
                                            && WindowFromPoint(p) == h
                                            && ScreenToClient(h, &mut p) != 0
                                        {
                                            PostMessageW(
                                                h,
                                                WM_MOUSEMOVE,
                                                0,
                                                ((p.y as isize) << 16) | (p.x as u16 as isize),
                                            );
                                        }
                                    }
                                }
                            });
                        }
                    });
                }
                EndPaint(h, &ps);
                return 0;
            }
            0x02a3
            | WM_CAPTURECHANGED
            | WM_MOUSEWHEEL
            | WM_LBUTTONUP
            | WM_MOUSEMOVE
            | WM_LBUTTONDOWN
            | WM_KEYDOWN
            | WM_TIMER
            | WM_THEMECHANGED
            | WM_SETTINGCHANGE
            | WM_DWMCOLORIZATIONCOLORCHANGED
            | WM_DISPLAYCHANGE
            | WM_SIZE
            | SELECT
            | REFRESH_THEMES => {}
            x if x == WM_APP + 70 => {}
            _ => return DefWindowProcW(h, m, w, l),
        }
        let Some(mut ui) = UI.with_borrow_mut(|s| s.take()) else {
            return 0;
        };
        if m == WM_APP + 70 && ui.subpage == Subpage::Performance && ui.menu == 0 {
            ui.reload_choices()
        }
        if m == WM_APP + 70 && ui.page == 3 {
            ui.orbit_view = None;
            ui.samples.clear();
        }
        if m == WM_APP + 70 && ui.page == 5 && !display_ui::slider(ui.down) {
            ui.displays = brightness::list()
        }
        let mut pointer = POINT {
            x: l as i16 as i32,
            y: (l >> 16) as i16 as i32,
        };
        if m == WM_MOUSEWHEEL {
            ScreenToClient(h, &mut pointer);
        }
        let x = pointer.x * 96 / ui.scale;
        let y = pointer.y * 96 / ui.scale;
        let on_card = ui.on_gallery()
            && ui.menu == 0
            && (ui.x(X, W)..ui.x(X, W) + W).contains(&x)
            && (205..473).contains(&(y - ui.enter_y()));
        let hit = ui
            .spots
            .iter()
            .rev()
            .find(|b| (ui.menu == 0 || b.id >= 999) && b.contains(x, y))
            .map_or(0, |b| b.id);
        if m == WM_LBUTTONUP
            && ui.down == 606
            && let Some(v) = ui.orbit_view.as_mut()
        {
            v.renderer.settle();
        }
        if ui.orbit_open() && matches!(m, WM_MOUSEMOVE | WM_LBUTTONDOWN | 0x02a3) {
            let changed = if m == 0x02a3 {
                ui.orbit_pointer(-1, -1)
            } else {
                ui.orbit_pointer(x, y - ui.enter_y())
            };
            if changed
                && let Some(view) = &ui.orbit_view
                && view.needs_pointer_tick()
            {
                InvalidateRect(h, &ui.preview_rect(), 0);
                if !view.running() && bar::animations() {
                    SetTimer(h, 7, 24, None);
                }
            }
        }
        let mut redraw = true;
        let old_route = ui.route();
        match m {
            WM_LBUTTONDOWN if y < 76 && hit == 0 && ui.menu == 0 => {
                UI.with_borrow_mut(|s| *s = Some(ui));
                ReleaseCapture();
                SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                return 0;
            }
            WM_LBUTTONDOWN => {
                ui.focus = 0;
                ui.fx.stop_scroll();
                ui.down = if hit == 0 && on_card && ui.my_themes().len() > 1 {
                    SWIPE_THEME
                } else {
                    hit
                };
                ui.drag_x = x;
                if ui.menu != 0 && hit == 0 {
                    ui.menu = 0
                }
                ui.drag_y = y;
                ui.drag_offset = if hit == 999 {
                    ui.hud_start as i32
                } else {
                    ui.offset
                };
                if ui.page == 5 && display_ui::slider(hit) {
                    ui.adjust_light(hit, x);
                    ui.focus = hit
                }
                if matches!(hit, 26 | 27 | 81..=83) {
                    ui.slide_to(hit, x)
                }
                SetCapture(h);
            }
            0x02a3 => ui.warm(0),
            WM_CAPTURECHANGED => {
                if ui.page == 5 && display_ui::slider(ui.down) {
                    ui.displays = brightness::list()
                }
                ui.down = 0
            }
            WM_LBUTTONUP => {
                let old = std::mem::take(&mut ui.down);
                ReleaseCapture();
                if ui.page == 5 && display_ui::slider(old) {
                    ui.adjust_light(old, x);
                    ui.displays = brightness::list()
                } else if old == SWIPE_THEME && ui.on_gallery() {
                    let dx = x - ui.drag_x;
                    if dx.abs() >= 36 && dx.abs() > (y - ui.drag_y).abs() {
                        ui.turn_page(if (dx < 0) == ui.en {
                            NEXT_THEME
                        } else {
                            PREVIOUS_THEME
                        });
                    }
                } else if hit == old && hit != 0 && hit != 999 {
                    ui.act(h, hit);
                    ui.released(hit);
                }
                sync_timer(h, &ui);
            }
            WM_MOUSEWHEEL if ui.menu == 164 => {
                if ui.down == 0 {
                    ui.scroll_choices((w >> 16) as i16 as i32)
                }
            }
            WM_MOUSEWHEEL if ui.down != 0 => redraw = false,
            WM_MOUSEWHEEL
                if on_card && (!ui.orbit_open() || y - ui.enter_y() >= PREVIEW_Y + PREVIEW_H) =>
            {
                ui.focus = 0;
                ui.page_wheel += (w >> 16) as i16 as i32;
                if ui.page_wheel.abs() >= 120 {
                    let d = ui.page_wheel;
                    ui.turn_page(if d < 0 { NEXT_THEME } else { PREVIOUS_THEME });
                    ui.page_wheel = d % 120;
                    sync_timer(h, &ui);
                }
            }
            WM_MOUSEWHEEL if ui.orbit_open() && (!ui.on_gallery() || on_card) => {
                ui.orbit_spin(-((w >> 16) as i16 as f64) / 120.);
                sync_timer(h, &ui);
            }
            WM_MOUSEWHEEL => {
                ui.menu = 0;
                let d = (w >> 16) as i16 as i32;
                ui.wheel(d);
            }
            WM_MOUSEMOVE => {
                redraw = ui.hot != hit;
                if ui.hot == 0 && hit != 0 {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut track);
                }
                ui.warm(hit);
                if ui.page == 5 && display_ui::slider(ui.down) {
                    ui.adjust_light(ui.down, x);
                    redraw = true
                }
                if ui.menu == 164 && ui.down == 999 {
                    let (_, room) = ui.choice_thumb();
                    let max = ui.last_start() as i32;
                    ui.hud_start = (ui.drag_offset + (y - ui.drag_y) * max / room.max(1))
                        .clamp(0, max) as usize;
                    ui.focus = 0;
                    redraw = true;
                }
                if matches!(ui.down, 26 | 27 | 81..=83) {
                    ui.slide_to(ui.down, x);
                    redraw = true
                }
                if ui.down == 96 {
                    let range = ui.scroll_bottom() - ui.start;
                    let d = range - (range * range / (range + ui.limit)).max(26);
                    ui.offset =
                        (ui.drag_offset + (y - ui.drag_y) * ui.limit / d.max(1)).clamp(0, ui.limit);
                    if ui.page == 3 && ui.store {
                        ui.store_offset = ui.offset;
                        ui.store_wheel = 0;
                    }
                    redraw = true
                }
                if ui.down == SWIPE_THEME {
                    SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
                } else if hit != 0 {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                }
            }
            WM_TIMER if w == catalog::TIMER => {
                ui.advance_film(h);
                redraw = false;
            }
            WM_TIMER if w == MOTION_TIMER => ui.animate(Instant::now()),
            WM_TIMER if w == 11 => {
                if themes::winter_remaining() == 0 {
                    KillTimer(h, 11);
                }
            }
            WM_TIMER if w == EXPIRY_TIMER => {
                KillTimer(h, EXPIRY_TIMER);
                ui.refresh_ownership();
                sync_timer(h, &ui);
            }
            WM_TIMER => {
                if ui.page == 3 && !ui.store && matches!(ui.scene, 1 | 3) {
                    if ui.scene == 3 && ui.orbit_view.as_ref().is_some_and(|v| !v.running()) {
                        KillTimer(h, 7);
                    }
                    ui.tick = (ui.tick + 1) % 2_000_000;
                    let r = ui.preview_rect();
                    InvalidateRect(h, &r, 0);
                    redraw = false;
                }
            }
            WM_KEYDOWN => match w as u16 {
                VK_ESCAPE if ui.menu != 0 => {
                    ui.focus = ui.menu;
                    ui.menu = 0
                }
                VK_HOME | VK_END | VK_UP | VK_DOWN if ui.collecting() => {
                    ui.navigate_collection(w as u16)
                }
                VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_UP | VK_DOWN if ui.menu == 164 => {
                    ui.navigate_choices(w as u16)
                }
                VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_UP | VK_DOWN
                    if ui.page == 5 && display_ui::slider(ui.focus) =>
                {
                    ui.step_light(ui.focus, w as u16)
                }
                VK_LEFT | VK_RIGHT if ui.orbit_editor() => {
                    ui.orbit_spin(if w as u16 == VK_RIGHT { 1. } else { -1. });
                    sync_timer(h, &ui);
                }
                VK_ESCAPE if ui.theme_editor() => {
                    ui.close_editor();
                    sync_timer(h, &ui);
                }
                VK_ESCAPE if ui.subpage != Subpage::Home => {
                    ui.open_subpage(Subpage::Home);
                    ui.info.clear()
                }
                VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_UP | VK_DOWN
                    if ui.page == 3 && ui.store =>
                {
                    ui.store_key(w as u16);
                    ui.scroll_to(ui.store_offset);
                    ui.store_offset = ui.offset;
                }
                VK_PRIOR | VK_NEXT => ui.wheel(if w as u16 == VK_NEXT { -320 } else { 320 }),
                VK_ESCAPE if ui.store => {
                    ui.pick_theme(ui.active());
                    sync_timer(h, &ui);
                }
                VK_ESCAPE
                    if ui.page == 3 && (ui.preview_row.is_some() || ui.scene != ui.active()) =>
                {
                    ui.browse();
                    sync_timer(h, &ui);
                }
                VK_LEFT | VK_RIGHT
                    if matches!(ui.focus, 26 | 27 | 81..=83)
                        && !(ui.scene == 3 && ui.focus == 26) =>
                {
                    if ui.focus == 27 {
                        ui.orbit_view = None;
                    }
                    let (key, n, min, max) = ui.slide_info(ui.focus);
                    bridge::set(
                        &key,
                        if (w as u16 == VK_RIGHT) == ui.en {
                            (n + 1).min(max)
                        } else {
                            n.saturating_sub(1).max(min)
                        },
                    );
                    post(APPLY)
                }
                VK_LEFT | VK_RIGHT if ui.on_gallery() && ui.menu == 0 => {
                    let id = if (w as u16 == VK_RIGHT) == ui.en {
                        NEXT_THEME
                    } else {
                        PREVIOUS_THEME
                    };
                    ui.focus = id;
                    ui.turn_page(id);
                    sync_timer(h, &ui);
                }
                VK_ESCAPE => {
                    PostMessageW(h, WM_CLOSE, 0, 0);
                }
                VK_TAB | VK_DOWN | VK_UP if !ui.spots.is_empty() => {
                    let spots = ui
                        .spots
                        .iter()
                        .filter(|s| ui.menu == 0 || s.id >= 1000)
                        .collect::<Vec<_>>();
                    let n = spots.len();
                    if n > 0 {
                        let back = w as u16 == VK_UP || GetKeyState(VK_SHIFT as i32) < 0;
                        let idx = spots
                            .iter()
                            .position(|s| s.id == ui.focus)
                            .map_or(0, |i| if back { (i + n - 1) % n } else { (i + 1) % n });
                        ui.focus = spots[idx].id;
                    }
                }
                VK_RETURN | VK_SPACE => {
                    ui.fx.stop_scroll();
                    ui.act(h, ui.focus);
                    ui.released(ui.focus);
                    sync_timer(h, &ui);
                }
                _ => (),
            },
            SELECT => {
                ui.open_subpage(if w == 5 {
                    Subpage::Minecraft
                } else {
                    Subpage::Home
                });
                if ui.subpage == Subpage::Minecraft {
                    ui.scan()
                }
                ui.offset = 0;
                ui.menu = 0;
                ui.page = if ui.subpage == Subpage::Minecraft {
                    2
                } else {
                    (w as u32).min(4)
                };
                ui.refresh_ownership();
                ui.pick_theme(ui.active());
                sync_timer(h, &ui);
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
                ui.colours();
                ui.orbit_view = None;
                ui.daylight = None;
                if !bar::animations() {
                    ui.animate(Instant::now() + Duration::from_secs(1));
                }
                ui.samples.clear();
                sync_timer(h, &ui);
            }
            WM_DISPLAYCHANGE => {
                ui.screen = Ui::display_list();
                ui.menu = 0;
                let mut r = RECT::default();
                GetWindowRect(h, &mut r);
                if MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_null() {
                    let mut work = RECT::default();
                    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
                    SetWindowPos(
                        h,
                        null_mut(),
                        (work.left + work.right - ui.dim(WIDTH)) / 2,
                        (work.top + work.bottom - ui.dim(HEIGHT)) / 2,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            WM_SIZE => {
                ui.sync_film(h, IsIconic(h) == 0);
                sync_timer(h, &ui);
            }
            _ => {
                if m != REFRESH_THEMES {
                    ui.info.clear();
                }
                if ui.page == 3 {
                    ui.refresh_ownership();
                    sync_timer(h, &ui);
                }
            }
        }
        ui.navigate(old_route);
        ui.fx.sync(h);
        UI.with_borrow_mut(|s| *s = Some(ui));
        if redraw {
            invalidate(h);
            if matches!(m, WM_LBUTTONUP | WM_KEYDOWN) {
                UpdateWindow(h);
            }
        }
        0
    }
}
pub fn open(page: u32) {
    if BUSY.swap(true, Ordering::AcqRel) {
        let h = WINDOW.load(Ordering::Acquire);
        if !h.is_null() {
            unsafe {
                if page != 0 {
                    PostMessageW(h, SELECT, page as usize, 0);
                }
                ShowWindow(h, SW_RESTORE);
                SetForegroundWindow(h);
            }
        }
        return;
    }
    thread::spawn(move || unsafe {
        let _graphics = GraphicsToken::new();
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let module = GetModuleHandleW(null());
        let class = wide("GameDock.Settings.142");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: module,
            hIcon: LoadIconW(module, std::ptr::without_provenance(1)),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let mut ui = Ui::new(page);
        let title = wide(ui.t("GameDock settings", "إعدادات GameDock"));
        let mut r = RECT::default();
        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor);
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let m = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(m, &mut monitor) != 0 {
            r = monitor.rcWork
        } else {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0);
        }
        let (mut dx, mut dy) = (GetDpiForSystem(), GetDpiForSystem());
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        ui.scale = fit_scale(dx as i32, r);
        let (width, height) = (ui.dim(WIDTH), ui.dim(HEIGHT));
        let dark = (!ui.light) as i32;
        UI.with_borrow_mut(|s| *s = Some(ui));
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW
                | WS_EX_LAYERED
                | if preference("AlwaysOnTop", false) {
                    WS_EX_TOPMOST
                } else {
                    0
                },
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
            (r.left + r.right - width) / 2,
            (r.top + r.bottom - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if !h.is_null() {
            WINDOW.store(h, Ordering::Release);
            // The surface supplies its own anti-aliased edges. Disable a second DWM rim.
            let corner = 1i32;
            windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                h,
                33,
                (&corner as *const i32).cast(),
                4,
            );
            windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                h,
                20,
                (&dark as *const i32).cast(),
                4,
            );
            ShowWindow(h, SW_NORMAL);
            invalidate(h);
            UpdateWindow(h);
            UI.with_borrow(|s| {
                if let Some(u) = s {
                    sync_timer(h, u)
                }
            });
            SetForegroundWindow(h);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        WINDOW.store(null_mut(), Ordering::Release);
        UI.with_borrow_mut(|s| *s = None);
        if com {
            CoUninitialize();
        }
        BUSY.store(false, Ordering::Release);
    });
}
/// Render the empty activation dialog in the isolated installer smoke test.
pub(crate) unsafe fn check_prompt(h: HWND, en: bool) -> bool {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let Some(s) = PanelSurface::new(r.right, r.bottom) else {
            return false;
        };
        if GetWindowTextLengthW(GetDlgItem(h, 202)) != 0 {
            return false;
        }
        let dc = s.dc;
        let ids = [204, 201, 202, 203, 1, 2];
        SendMessageW(h, WM_ERASEBKGND, dc as usize, 0);
        for id in ids {
            let child = GetDlgItem(h, id);
            if child.is_null() {
                continue;
            }
            let mut area = RECT::default();
            GetWindowRect(child, &mut area);
            MapWindowPoints(null_mut(), h, (&mut area as *mut RECT).cast(), 2);
            let saved = SaveDC(dc);
            IntersectClipRect(dc, area.left, area.top, area.right, area.bottom);
            SetViewportOrgEx(dc, area.left, area.top, null_mut());
            SendMessageW(
                child,
                WM_PRINT,
                dc as usize,
                (PRF_CLIENT | PRF_NONCLIENT | PRF_CHILDREN | PRF_ERASEBKGND) as isize,
            );
            RestoreDC(dc, saved);
        }
        GdiFlush();
        let buf = std::slice::from_raw_parts_mut(
            s.pixels.cast::<u8>(),
            (r.right * r.bottom * 4) as usize,
        );
        for pixel in buf.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        let std::result::Result::Ok(out) = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(if en { "key-en.png" } else { "key-ar.png" })
        else {
            return false;
        };
        let mut enc = png::Encoder::new(out, r.right as u32, r.bottom as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .and_then(|mut w| w.write_image_data(buf))
            .is_ok()
    }
}
pub fn check() {
    let _graphics = GraphicsToken::new();
    unsafe {
        let mut surface = PanelSurface::new(WIDTH, HEIGHT).expect("settings pixels");
        let mut ui = Ui::new(0);
        if env::current_exe().ok().and_then(|s| {
            s.file_name()
                .map(|n| n.eq_ignore_ascii_case("GameDock.exe"))
        }) == Some(true)
        {
            assert!(
                !LoadIconW(GetModuleHandleW(null()), std::ptr::without_provenance(1)).is_null(),
                "Missing application icon"
            );
        }
        for en in [true, false] {
            ui.en = en;
            for shot in 0..45 {
                let i = match shot {
                    18..=20 | 22..=26 => 0,
                    21 => 2,
                    27..=31 => 3,
                    32 => 1,
                    33 => 2,
                    34..=36 | 38..=42 => 3,
                    43 => 12,
                    44 => 3,
                    37 => 7,
                    _ => shot,
                };
                ui.open_subpage(match shot {
                    18..=20 | 22..=23 | 26 => Subpage::Performance,
                    21 => Subpage::Minecraft,
                    32 => Subpage::Discovery,
                    33 => Subpage::League,
                    _ => Subpage::Home,
                });
                ui.hud_demo = Some((
                    shot != 19,
                    counter::Layout {
                        fields: if shot == 23 {
                            metrics::FPS
                        } else {
                            metrics::ALL
                        },
                        right: matches!(shot, 20 | 23),
                        backdrop: match shot {
                            20 => counter::Backdrop::Black,
                            22 | 23 => counter::Backdrop::Text,
                            _ => counter::Backdrop::Glass,
                        },
                    },
                ));
                ui.advanced_hud = shot == 20;
                ui.fps_access = match shot {
                    19 | 20 => performance_access::Access::Setup,
                    22 => performance_access::Access::SignIn,
                    23 => performance_access::Access::Blocked(5),
                    _ => performance_access::Access::Ready,
                };
                ui.hud_games = vec![position::Choice::default()];
                if shot == 26 {
                    for n in 0..10 {
                        let name = format!("Game {}", n + 1);
                        let mut g = position::Choice::default();
                        g.key = name.clone();
                        g.name = name;
                        g.icon = bridge::initial(&g.name);
                        ui.hud_games.push(g);
                    }
                    ui.open_choices();
                    ui.scroll_choices(-120);
                }
                ui.page = [0, 1, 2, 3, 3, 3, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3][i];
                if matches!(shot, 24 | 25) {
                    ui.page = 5;
                    ui.displays = vec![];
                    for (i, pct) in [Some(75), Some(38), None].into_iter().enumerate() {
                        ui.displays.push(brightness::Display {
                            id: i.to_string(),
                            number: (i + 1).to_string(),
                            name: if en {
                                ["Desk monitor", "Side monitor", "Projector"][i]
                            } else {
                                ["شاشة المكتب", "الشاشة الجانبية", "جهاز العرض"][i]
                            }
                            .into(),
                            percent: pct,
                            busy: false,
                            failed: false,
                        });
                    }
                    if shot == 25 {
                        ui.displays.truncate(1)
                    }
                }
                ui.scene = [0, 0, 0, 0, 1, 2, 0, 1, 1, 2, 1, 2, 0, 1, 0, 0, 0, 0][i];
                if shot == 34 {
                    ui.scene = 4;
                }
                ui.owned = std::array::from_fn(|idx| match idx {
                    0 | 4 => true,
                    1 => (7..10).contains(&i) || i == 13,
                    2 => (7..11).contains(&i),
                    _ => false,
                });
                ui.store = (12..=13).contains(&i) || i >= 15;
                ui.hot = if i >= 15 {
                    STORE_CARD + (i - 15) as u32
                } else {
                    0
                };
                ui.preview_row = if ui.page == 3 && matches!(i, 4 | 5 | 10 | 11) {
                    Some(STORE_CARD)
                } else {
                    None
                };
                ui.owned_only = i == 13;
                ui.samples.clear();
                ui.store_offset = 0;
                if i == 14 {
                    ui.scene = ui.active();
                }
                ui.editing = false;
                ui.editor_origin = None;
                ui.offset = 0;
                ui.preview = None;
                ui.demo = match i {
                    10 => [1, 1, 0, 0],
                    11 => [0, 0, 1, 1],
                    _ => [0; 4],
                };
                ui.orbit_tab = None;
                ui.orbit_view = None;
                if shot == 32 {
                    ui.selection.rows = [
                        "League of Legends",
                        "Teamfight Tactics",
                        "Minecraft",
                        "ARK",
                        "Hearthstone",
                        "Raft",
                        "VALORANT",
                        "2XKO",
                        "Legends of Runeterra",
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(n, name)| {
                        (
                            bridge::Entry {
                                name: name.into(),
                                id: if matches!(n, 0 | 1 | 6 | 7 | 8) {
                                    format!("riot-{n}")
                                } else {
                                    format!("desktop:{n}")
                                },
                                ..Default::default()
                            },
                            n % 3 != 1,
                        )
                    })
                    .collect();
                }
                if shot == 32 {
                    for (e, _) in &mut ui.selection.rows {
                        e.image = bridge::initial(&e.name);
                    }
                }
                if (27..=31).contains(&shot) {
                    ui.scene = 3;
                    ui.owned[3] = shot != 27;
                    ui.preview_row = (shot == 27).then_some(STORE_CARD);
                    ui.orbit_tab = (shot >= 29).then(|| shot - 29);
                }
                ui.light = false;
                ui.tint = match shot {
                    35 => 0x2178dd,
                    36 => 0x8545ca,
                    _ => accent(),
                };
                if shot >= 35 {
                    ui.owned.fill(true);
                }
                if shot == 44 {
                    ui.scene = 4;
                    ui.preview_row = Some(STORE_CARD + 1);
                }
                if matches!(shot, 12 | 44) {
                    ui.owned[4] = false;
                }
                if shot == 36 {
                    ui.scene = 4;
                    ui.hot = 53;
                }
                if shot == 37 {
                    ui.offset = 1000;
                }
                ui.dock_demo = match shot {
                    38 | 39 | 43 => Some(0),
                    42 => Some(2),
                    _ => None,
                };
                if (38..=42).contains(&shot) {
                    ui.scene = [0, 4, 1, 2, 4][shot - 38];
                    ui.editing = true;
                }
                ui.recolor();
                surface.paint(&mut ui, None);
                if ui.page == 5 {
                    let has = |id| ui.spots.iter().any(|s| s.id == id);
                    assert!(!(171..=174).any(has));
                    for id in [170, 500] {
                        assert!(has(id));
                    }
                    assert_eq!(has(501), shot == 24);
                    assert_eq!(has(502), shot == 24);
                    assert!(!has(503));
                    assert_eq!(ui.limit, 0, "three displays should fit");
                }
                if ui.orbit_editor() {
                    assert!(!ui.spots.iter().any(|s| matches!(s.id, 613 | 740..=770)));
                    for id in 610..=612 {
                        assert!(ui.spots.iter().any(|s| s.id == id));
                    }
                    assert!(!ui.spots.iter().any(|s| matches!(s.id, 87..=89)));
                } else if ui.theme_editor() {
                    let has = |id| ui.spots.iter().any(|s| s.id == id);
                    assert!(has(46));
                    assert!(![53, 56, 601, 26, 27].into_iter().any(has));
                    let controls: &[u32] = match ui.scene {
                        0 | 4 => &[60, 61, 62, 63],
                        1 => &[64, 65, 70, 71, 72, 74, 75, 76, 77, 78],
                        2 => &[66, 67, 68, 70, 71, 72],
                        _ => unreachable!(),
                    };
                    for &id in controls {
                        assert!(has(id), "missing control {id} for theme {}", ui.scene);
                    }
                } else if ui.store {
                    assert_eq!(
                        ui.limit,
                        ui.store_ids().len().saturating_sub(STORE_ROWS) as i32 * CARD_STEP
                    );
                    assert_eq!(ui.samples.len(), ui.store_ids().len().min(STORE_ROWS));
                    for id in [56, 87, 88, 120, 121] {
                        assert!(ui.spots.iter().any(|s| s.id == id));
                    }
                    assert!(!ui.spots.iter().any(|s| matches!(s.id, 26 | 27 | 89)));
                } else if ui.page == 3 {
                    if ui.preview_row.is_none() {
                        assert!(
                            ui.spots
                                .iter()
                                .all(|s| s.id == 53 || s.y + s.h <= 482 || s.x < 185 || s.x > 650)
                        );
                    }
                    let detail = ui.preview_row.is_some();
                    assert!(ui.spots.iter().any(|s| s.id == 53));
                    for id in [26, 27, 110, 111, 112, 113] {
                        assert_eq!(
                            ui.spots.iter().any(|s| s.id == id),
                            !detail && (ui.scene != 3 || !matches!(id, 26 | 112 | 113))
                        );
                    }
                    if detail {
                        assert!(!ui.spots.iter().any(|s| matches!(s.id, 60..=85)));
                    }
                    for id in [87, 88] {
                        assert!(!ui.spots.iter().any(|s| s.id == id));
                    }
                    assert_eq!(
                        ui.spots.iter().any(|s| s.id == 89),
                        detail
                            && ui.scene != ui.active()
                            && (ui.scene != 4 || ui.owned[4] || themes::winter_remaining() > 0)
                    );
                    assert!(!ui.spots.iter().any(|s| s.id >= STORE_CARD));
                }
                let mut buf = std::slice::from_raw_parts(
                    surface.pixels.cast::<u8>(),
                    (WIDTH * HEIGHT * 4) as usize,
                )
                .to_vec();
                for p in buf.as_chunks_mut::<4>().0 {
                    p.swap(0, 2);
                    let alpha = p[3] as u32;
                    if alpha > 0 && alpha < 255 {
                        for c in &mut p[..3] {
                            *c = ((*c as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
                        }
                    }
                }
                let mut enc = png::Encoder::new(
                    OpenOptions::new()
                        .create_new(true)
                        .write(true)
                        .open(format!(
                            "settings-{}-{shot}.png",
                            if en { "en" } else { "ar" }
                        ))
                        .unwrap(),
                    WIDTH as u32,
                    HEIGHT as u32,
                );
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header().unwrap().write_image_data(&buf).unwrap();
            }
        }
    }
}

#[cfg(test)]
mod surface_tests {
    use super::*;

    #[test]
    fn frame_access_setup_is_explicit_and_status_does_not_require_elevation() {
        use performance_access::Access::*;
        let _graphics = GraphicsToken::new();
        let surface = PanelSurface::new(WIDTH, HEIGHT).unwrap();
        for en in [true, false] {
            let mut ui = Ui {
                en,
                scale: 96,
                ..Default::default()
            };
            ui.fps_access = Ready;
            ui.access_row(surface.dc, 464, true, metrics::FPS);
            assert!(!ui.spots.iter().any(|s| matches!(s.id, 156 | 158)));
            for state in [Setup, SignIn, Blocked(5), Failed, Cancelled] {
                ui.fps_access = state;
                ui.spots.clear();
                ui.access_row(surface.dc, 464, true, metrics::FPS);
                assert!(ui.spots.iter().any(|s| s.id == 158));
                assert!(!ui.spots.iter().any(|s| s.id == 156));
            }
            ui.spots.clear();
            ui.advanced_hud = true;
            ui.access_row(surface.dc, 464, false, metrics::FPS);
            ui.access_row(surface.dc, 464, true, metrics::CPU);
            assert!(ui.spots.is_empty());
            ui.access_row(surface.dc, 464, true, metrics::FPS);
            assert!(ui.spots.iter().any(|s| s.id == 156));
        }
    }
    #[test]
    fn hud_menu_scrolls_continuously_and_chooses_the_visible_game() {
        let mut ui = Ui::new(0);
        ui.subpage = Subpage::Performance;
        ui.hud_games = (0..18)
            .map(|i| position::Choice::test(&i.to_string()))
            .collect();
        ui.open_choices();
        assert_eq!(ui.options(164).0.len(), CHOICE_ROWS);
        ui.scroll_choices(-120);
        assert_eq!(ui.hud_start, 2);
        assert_eq!(ui.menu, 164);
        assert_eq!(ui.options(164).0[0], "2");
        ui.scroll_choices(-1200);
        assert_eq!(ui.hud_start, 11);
        ui.act(null_mut(), 1006);
        assert_eq!(ui.hud_profile, "17");
        ui.open_choices();
        assert_eq!(ui.focus, 1006);
        ui.navigate_choices(VK_HOME);
        assert_eq!(ui.hud_start, 0);
        ui.navigate_choices(VK_END);
        assert_eq!(ui.focus, 1006);
        ui.scroll_choices(1200);
        assert_eq!(ui.hud_start, 0);
        ui.scroll_choices(-30);
        ui.scroll_choices(-30);
        assert_eq!(ui.hud_start, 1);
    }
    #[test]
    fn general_and_games_route_to_their_own_settings_in_both_languages() {
        let _token = GraphicsToken::new();
        let mut surface = PanelSurface::new(WIDTH, HEIGHT).unwrap();
        for en in [true, false] {
            let mut ui = Ui {
                en,
                page: 2,
                scale: 96,
                ..Default::default()
            };
            ui.recolor();
            let has = |u: &Ui, id| u.spots.iter().any(|s| s.id == id);
            for enabled in [false, true] {
                ui.hud_demo = Some((
                    enabled,
                    counter::Layout {
                        fields: metrics::ALL,
                        ..Default::default()
                    },
                ));
                surface.paint(&mut ui, None);
                assert!(has(&ui, 40) && has(&ui, 45) && !has(&ui, 157));
                assert!(
                    !ui.spots
                        .iter()
                        .any(|s| matches!(s.id,41..=44|150..=158|160..=163))
                );
                ui.page = 0;
                surface.paint(&mut ui, None);
                assert!(has(&ui, 157) && !has(&ui, 45));
                assert!(
                    !ui.spots
                        .iter()
                        .any(|s| matches!(s.id,41..=44|150..=156|158|160..=163))
                );
                assert_eq!(ui.limit, 0);
                assert!(has(&ui, 22) && !has(&ui, 29) && !has(&ui, 24));
                ui.act(null_mut(), 4);
                surface.paint(&mut ui, None);
                assert_eq!(ui.page, 3);
                assert!((310..=319).all(|id| has(&ui, id)) && has(&ui, 24));
                let left = ui.spots.iter().find(|s| s.id == 310).unwrap();
                let right = ui.spots.iter().find(|s| s.id == 312).unwrap();
                assert!(left.x < right.x);
                ui.act(null_mut(), 1);
                ui.act(null_mut(), 157);
                ui.hud_games = vec![
                    position::Choice::default(),
                    position::Choice::test("Game A"),
                    position::Choice::test("Game B"),
                ];
                ui.act(null_mut(), 164);
                assert_eq!(ui.options(164).0.len(), 3);
                ui.act(null_mut(), 1001);
                assert_eq!(ui.hud_profile, "Game A");
                ui.act(null_mut(), 164);
                ui.act(null_mut(), 1002);
                assert_eq!(ui.hud_profile, "Game B");
                for expanded in [false, true] {
                    ui.advanced_hud = expanded;
                    surface.paint(&mut ui, None);
                    for id in [
                        41, 42, 43, 46, 150, 151, 152, 153, 154, 155, 160, 161, 162, 163, 164, 165,
                        166,
                    ] {
                        assert!(has(&ui, id))
                    }
                    assert!(!has(&ui, 40) && !has(&ui, 44) && !has(&ui, 45));
                    if !enabled || !expanded {
                        assert!(!has(&ui, 156))
                    }
                    let pos = |id| ui.spots.iter().find(|s| s.id == id).unwrap().x;
                    assert!(pos(42) < pos(43));
                    assert_eq!(ui.limit, 0);
                }
                ui.act(null_mut(), 46);
                assert_eq!(ui.subpage, Subpage::Home);
                assert_eq!(ui.page, 0);
                ui.page = 2;
                ui.open_subpage(Subpage::Minecraft);
                surface.paint(&mut ui, None);
                assert!(!has(&ui, 44) && has(&ui, 46) && !has(&ui, 41) && !has(&ui, 157));
                ui.act(null_mut(), 46);
            }
        }
    }
    #[test]
    fn activation_and_import_are_store_actions_only() {
        let _token = GraphicsToken::new();
        let mut surface = PanelSurface::new(WIDTH, HEIGHT).unwrap();
        let all = [true; themes::CATALOG.len()];
        for en in [true, false] {
            let mut ui = Ui {
                en,
                page: 3,
                scale: 96,
                owned: all,
                ..Default::default()
            };
            ui.recolor();
            let has = |u: &Ui, id| u.spots.iter().any(|s| s.id == id);
            for id in 1..themes::CATALOG.len() {
                ui.pick_theme(id as u32);
                ui.preview_row = Some(STORE_CARD);
                let mut missing = all;
                missing[id] = false;
                // Ownership can change before Apply, including when a temporary grant expires.
                for owned in [all, missing, all, missing, all] {
                    ui.set_owned(owned);
                    assert_eq!((ui.focus, ui.down, ui.hot), (0, 0, 0));
                    surface.paint(&mut ui, None);
                    assert!(!has(&ui, 87) && !has(&ui, 88));
                    assert_eq!(
                        has(&ui, 89),
                        ui.scene != ui.active()
                            && (id != 4 || owned[4] || themes::winter_remaining() > 0)
                    );
                    assert!(
                        !ui.spots
                            .iter()
                            .any(|s| matches!(s.id,26|27|60..=85|110..=113))
                    );
                    if !owned[id] {
                        ui.focus = 87;
                        ui.down = 88;
                        ui.hot = 88;
                    }
                }
                ui.browse();
                for owned in [missing, all] {
                    ui.set_owned(owned);
                    for only in [false, true] {
                        ui.owned_only = only;
                        surface.paint(&mut ui, None);
                        assert!(has(&ui, 87) && has(&ui, 88));
                        assert_eq!(ui.store_ids().contains(&id), !only || owned[id]);
                    }
                }
            }
        }
    }
    #[test]
    fn store_links_stay_under_the_pointer_and_corners_match_the_card() {
        let _token = GraphicsToken::new();
        let h = null_mut();
        for en in [false, true] {
            let mut ui = Ui {
                en,
                page: 3,
                scale: 96,
                owned: [true; themes::CATALOG.len()],
                tint: 0x2081c0,
                ..Default::default()
            };
            ui.recolor();
            ui.pick_theme(ui.active());
            let mut s = PanelSurface::new(WIDTH, HEIGHT).unwrap();
            let bounds = |u: &Ui, id| {
                let b = u.spots.iter().find(|b| b.id == id).unwrap();
                [b.x, b.y, b.w, b.h]
            };
            s.paint(&mut ui, None);
            assert_eq!(bounds(&ui, 53), [ui.x(X, W), 490, W, 78]);
            let nav = [ui.x(X, 36), 21, 36, 36];
            ui.act(h, 53);
            s.paint(&mut ui, None);
            assert_eq!(nav, bounds(&ui, 56));
            for i in 0..STORE_ROWS {
                let id = STORE_CARD + i as u32;
                for (hover, down, focus) in [(id, 0, 0), (id, id, 0), (0, 0, id), (0, 0, 0)] {
                    ui.hot = hover;
                    ui.down = down;
                    ui.focus = focus;
                    s.paint(&mut ui, None);
                    let x = ui.x(221, 266);
                    let y = STORE_TOP + 14 + CARD_STEP * i as i32;
                    let pixel = |a: i32, b: i32| unsafe { *s.pixels.add((b * WIDTH + a) as usize) };
                    for px in [x, x + 265] {
                        for py in [y, y + SAMPLE_H - 1] {
                            assert_eq!(pixel(px, py), pixel(px, y - 3), "row {i}");
                        }
                    }
                }
            }
            ui.act(h, 121);
            ui.act(h, STORE_CARD);
            s.paint(&mut ui, None);
            assert_eq!(nav, bounds(&ui, 53));
            assert!(
                !ui.spots
                    .iter()
                    .any(|s| matches!(s.id,26|27|60..=85|110..=113))
            );
            assert_eq!(ui.preview_rect().top, 91);
            ui.act(h, 53);
            s.paint(&mut ui, None);
            ui.scroll_store(-60);
            s.paint(&mut ui, None);
            assert_eq!(ui.store_offset, CARD_STEP / 2);
            assert_eq!(bounds(&ui, STORE_CARD)[1], STORE_TOP);
            assert!(bounds(&ui, STORE_CARD + 3)[3] < CARD_HEIGHT);
            ui.scroll_store(-60);
            s.paint(&mut ui, None);
            assert_eq!(ui.store_offset, CARD_STEP);
            ui.act(h, STORE_CARD + 3);
            s.paint(&mut ui, None);
            assert_eq!(ui.scene, 2);
            assert!(
                !ui.spots
                    .iter()
                    .any(|s| matches!(s.id,26|27|60..=85|87|88|110..=113))
            );
            ui.act(h, 53);
            s.paint(&mut ui, None);
            assert!(ui.store && ui.owned_only);
            assert_eq!(ui.store_offset, CARD_STEP);
            ui.store_key(VK_HOME);
            assert_eq!(ui.store_offset, 0);
            ui.store_key(VK_END);
            assert_eq!(ui.focus, STORE_CARD + 4);
            ui.act(h, 120);
            assert_eq!(ui.store_offset, 0);
            assert_eq!(nav, bounds(&ui, 56));
            ui.act(h, 56);
            assert!(!ui.store);
            assert_eq!(ui.active(), ui.scene);
        }
    }
    #[test]
    fn pager_wraps_owned_themes_in_both_reading_directions() {
        for en in [true, false] {
            let dir = if en { 1 } else { -1 };
            let mut ui = Ui {
                page: 3,
                en,
                owned: [true, false, true, false, true],
                ..Default::default()
            };
            assert_eq!(ui.my_themes(), [0, 4, 2]);
            assert_eq!(ui.theme_target(PREVIOUS_THEME), Some((2, -dir)));
            assert_eq!(ui.theme_target(NEXT_THEME), Some((4, dir)));
            assert_eq!(ui.theme_target(THEME_MARK + 1), None);
            assert_eq!(ui.theme_target(THEME_MARK + 3), None);
            assert_eq!(ui.theme_target(THEME_MARK + 2), Some((2, dir)));
            ui.pick_theme(2);
            assert_eq!(ui.theme_target(NEXT_THEME), Some((0, dir)));
            ui.preview_row = Some(STORE_CARD);
            assert_eq!(ui.theme_target(NEXT_THEME), None);
            ui.browse();
            assert_eq!(ui.theme_target(NEXT_THEME), None);
        }
    }
    #[test]
    fn customize_returns_to_its_origin() {
        let mut ui = Ui {
            page: 3,
            owned: [true; themes::CATALOG.len()],
            ..Default::default()
        };
        for origin in [None, Some(STORE_CARD)] {
            ui.pick_theme(ui.active());
            ui.preview_row = origin;
            ui.act(null_mut(), 601);
            assert!(ui.theme_editor());
            assert!(!ui.on_gallery());
            assert!(ui.preview_row.is_none());
            ui.act(null_mut(), 46);
            assert!(!ui.theme_editor());
            assert_eq!(ui.preview_row, origin);
            assert_eq!(ui.on_gallery(), origin.is_none());
        }
    }
    #[test]
    fn banner_stays_fixed_across_themes_and_scroll() {
        let _token = GraphicsToken::new();
        for en in [true, false] {
            for scale in [96, 144] {
                let mut ui = Ui {
                    page: 3,
                    en,
                    scale,
                    owned: [true; themes::CATALOG.len()],
                    tint: 0x3575ea,
                    ..Default::default()
                };
                ui.recolor();
                let mut surface = PanelSurface::new(ui.dim(WIDTH), ui.dim(HEIGHT)).unwrap();
                let mut snapshot = None;
                for scene in [0, 4, 2, 1, 3] {
                    ui.pick_theme(scene);
                    for offset in [0, 999] {
                        ui.offset = offset;
                        surface.paint(&mut ui, None);
                        let mut spots = ui.spots.iter().filter(|s| s.id == 53);
                        let b = spots.next().unwrap();
                        assert!(spots.next().is_none());
                        assert_eq!([b.x, b.y, b.w, b.h], [ui.x(X, W), BANNER_Y, W, 78]);
                        let row = ui.dim(BANNER_Y + 26) * surface.w + ui.dim(b.x);
                        let pixels = unsafe {
                            std::slice::from_raw_parts(
                                surface.pixels.add(row as usize),
                                ui.dim(W) as usize,
                            )
                        };
                        assert_eq!(
                            snapshot.get_or_insert_with(|| pixels.to_vec()).as_slice(),
                            pixels
                        );
                        for id in [PREVIOUS_THEME, NEXT_THEME, THEME_MARK + scene] {
                            assert!(ui.spots.iter().any(|s| s.id == id));
                        }
                        assert!(ui.spots.iter().any(|s| s.id == 601));
                        assert!(!ui.spots.iter().any(|s| matches!(s.id, 60..=85)));
                        if scene == 1 || scene == 2 {
                            assert_eq!(ui.limit, 0);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn store_filters_keep_ids_and_back_returns_to_active() {
        let mut ui = Ui {
            page: 3,
            owned: std::array::from_fn(|i| i == 0 || i == 2),
            ..Default::default()
        };
        let h = null_mut();
        let active = ui.active();
        ui.pick_theme(active);
        ui.act(h, 53);
        assert!(ui.store);
        assert!(ui.store_ids().contains(&1));
        ui.act(h, 121);
        assert_eq!(ui.store_ids(), vec![0, 2]);
        ui.act(h, STORE_CARD + 1);
        assert!(!ui.store);
        assert_eq!(ui.scene, 2);
        ui.act(h, 53);
        ui.act(h, 120);
        ui.act(h, STORE_CARD);
        assert_eq!(ui.scene, 0);
        ui.act(h, 56);
        assert_eq!(ui.scene, active);
        assert!(!ui.store);
        ui.act(h, 53);
        ui.act(h, 1);
        assert_eq!(ui.page, 0);
        assert!(!ui.store);
    }
    #[test]
    fn about_artwork_tracks_dpi_and_stays_inside_its_link() {
        let _graphics = GraphicsToken::new();
        let mut ui = Ui {
            accent: 0x5488ad,
            ..Default::default()
        };
        for scale in [96, 120, 144, 168, 192] {
            ui.scale = scale;
            let surface = PanelSurface::new(ui.dim(WIDTH), ui.dim(60)).unwrap();
            for (en, light) in [(true, false), (false, false), (true, true), (false, true)] {
                ui.en = en;
                ui.light = light;
                ui.spots.clear();
                ui.source_links(surface.dc, 4);
                assert_eq!(ui.spots.len(), 2);
                for (mark, size, id, x) in [
                    (Mark::GitHub, 22, 93, X + 35),
                    (Mark::Law, 20, 94, X + 166),
                    (Mark::Gpl, 50, 94, X + 284),
                ] {
                    let im = ui.about_marks[mark as usize].as_ref().unwrap();
                    assert_eq!(im.width(), ui.dim(size) as u32);
                    assert!(im.pixels().any(|p| p[3] > 200 && p[1] < 64));
                    assert!(
                        ui.spots
                            .iter()
                            .any(|s| s.id == id && s.contains(ui.x(x, 0), 26))
                    );
                }
            }
        }
    }
    #[test]
    fn corners_follow_dpi_and_preserve_opaque_text() {
        for dpi in [96, 120, 144, 168, 192] {
            let w = (WIDTH * dpi / 96) as usize;
            let h = (HEIGHT * dpi / 96) as usize;
            let mut p = vec![0x00385060; w * h];
            compose_frame(&mut p, w, h, dpi, 0x677688);
            assert_eq!(p[w * (h / 2) + w / 2], 0xff385060);
            let r = ((20 * dpi + 48) / 96) as usize;
            let mut partial = 0;
            for y in 0..=r {
                for x in 0..=r {
                    let a = p[w * y + x] >> 24;
                    for i in [
                        w * y + x,
                        w * (y + 1) - 1 - x,
                        w * (h - 1 - y) + x,
                        w * (h - y) - 1 - x,
                    ] {
                        assert_eq!(p[i] >> 24, a);
                        assert!(
                            [0, 8, 16]
                                .into_iter()
                                .all(|shift| ((p[i] >> shift) & 255) <= a)
                        );
                    }
                    if a > 0 && a < 255 {
                        partial += 1
                    }
                }
            }
            assert_eq!(p[0], 0);
            assert_eq!(p[r] >> 24, 255);
            assert!(partial > r / 2);
        }
    }
    #[test]
    fn layered_settings_present_full_and_partial() {
        let _token = GraphicsToken::new();
        unsafe {
            let h = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                wide("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                -12000,
                -12000,
                WIDTH,
                HEIGHT,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!h.is_null());
            let mut ui = Ui::new(3);
            ui.scene = 1;
            for dpi in [96, 120, 144, 192] {
                ui.scale = dpi;
                let mut s = PanelSurface::new(ui.dim(WIDTH), ui.dim(HEIGHT)).unwrap();
                for en in [true, false] {
                    ui.en = en;
                    ui.light = !en;
                    ui.recolor();
                    s.paint(&mut ui, None);
                    assert!(s.show(h, None), "layered settings {}", GetLastError());
                    let left = ui.dim(ui.x(222, 586));
                    let top = ui.dim(PREVIEW_Y);
                    let clip = Some(RECT {
                        left,
                        top,
                        right: left + ui.dim(586),
                        bottom: top + ui.dim(PREVIEW_H),
                    });
                    ui.tick += 1;
                    s.paint(&mut ui, clip);
                    assert!(s.show(h, clip));
                    assert_eq!(*s.pixels, 0);
                    assert_eq!(*s.pixels.add((s.w * top + left) as usize) >> 24, 255);
                }
            }
            DestroyWindow(h);
        }
    }
}
#[path = "orbit_ui.rs"]
pub(crate) mod orbit_ui;
