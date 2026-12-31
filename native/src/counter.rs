#[path = "frame_feed.rs"]
mod frame_feed;
#[path = "position.rs"]
pub mod position;
use super::*;
use std::{
    sync::{Arc, Mutex, atomic::AtomicBool},
    thread,
    time::{Duration, Instant},
};
pub(super) type Sample = Arc<Mutex<Option<(Instant, f64)>>>;
pub(super) fn report(slot: &Sample, value: f64) {
    if value.is_finite() && value > 0. && value < 100000. {
        *slot.lock().unwrap() = Some((Instant::now(), value));
    }
}
fn stopped(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Acquire)
}

static ACTIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
struct Running;
impl Drop for Running {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::AcqRel);
    }
}
pub fn finish() {
    frameview::finish();
    for _ in 0..80 {
        if ACTIVE.load(Ordering::Acquire) == 0 {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
}
static RETRY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static DENIED: AtomicBool = AtomicBool::new(false);
// One session-only result, without titles, file paths or process identifiers.
// Opening Settings changes the foreground PID, so don't use that PID's rate.
static LAST_GAME: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub fn game_hint(en: bool) -> Option<String> {
    let result = LAST_GAME.load(Ordering::Relaxed);
    let fps = result & 0xffffff;
    let source = match result >> 24 {
        1 => "Windows",
        2 => "ETW",
        3 => "RTSS",
        4 => "FrameView",
        5 if denied() => {
            return Some(
                if en {
                    "No game frames received. Check FPS access above."
                } else {
                    "لم تصل إطارات من اللعبة. تحقّق من إذن القياس أعلاه."
                }
                .into(),
            );
        }
        5 => {
            return Some(
                if en {
                    "No game frames received. Try Borderless mode."
                } else {
                    "لم تصل إطارات من اللعبة. جرّب وضع النافذة بلا حدود."
                }
                .into(),
            );
        }
        _ => return None,
    };
    Some(if en {
        format!("Last game reading  ·  {fps} FPS  ·  {source}")
    } else {
        format!("آخر قراءة للعبة  ·  {fps} FPS  ·  {source}")
    })
}
pub fn denied() -> bool {
    if frameview::AVAILABLE.load(Ordering::Acquire) {
        return false;
    }
    DENIED.load(Ordering::Acquire)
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
        ACTIVE.fetch_add(1, Ordering::AcqRel);
        thread::spawn(move || {
            let _active = Running;
            let mut retries = 0;
            while !stopped(&s) {
                let generation = RETRY.load(Ordering::Acquire);
                let rc = trace::run(pid, &s, &v);
                if stopped(&s) {
                    return;
                }
                let blocked = matches!(rc, Err(ERROR_ACCESS_DENIED));
                if blocked {
                    DENIED.store(true, Ordering::Release);
                    // Access is tied to the Windows token. Do not keep a
                    // sleeping worker around when no provider can be opened.
                    return;
                }
                retries = (retries + 1).min(5);
                // Back off for this capture only. A foreground change creates its own
                // capture and a user-requested access recheck wakes this one.
                for _ in 0..1 << retries {
                    if RETRY.load(Ordering::Acquire) != generation {
                        break;
                    }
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
            .filter(|(t, _)| t.elapsed() < Duration::from_millis(600))
            .map(|(_, v)| {
                DENIED.store(false, Ordering::Release);
                v.round().max(1.) as u32
            })
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

// Windows SDK 26100 d3dkmthk.h, x64. Only read the foreground process's
// VidPnSource Frame field. Never count GPU packets or display refreshes.
#[repr(C)]
#[derive(Default)]
struct Adapter {
    dc: HDC,
    handle: u32,
    luid: LUID,
    source: u32,
}
#[repr(C, align(8))]
struct Statistics {
    kind: u32,
    luid: LUID,
    process: HANDLE,
    result: [u64; 97],
    source: u32,
}
const _: () = {
    assert!(size_of::<Statistics>() == 808);
    assert!(std::mem::offset_of!(Statistics, result) == 24);
    assert!(std::mem::offset_of!(Statistics, source) == 800);
};
#[link(name = "gdi32")]
unsafe extern "system" {
    fn D3DKMTOpenAdapterFromHdc(data: *mut Adapter) -> i32;
    fn D3DKMTCloseAdapter(handle: *const u32) -> i32;
    fn D3DKMTEnumAdapters2(data: *mut AdapterList) -> i32;
    fn D3DKMTQueryStatistics(data: *mut Statistics) -> i32;
}
pub(super) fn open(device: &[u16; 32]) -> Option<(LUID, u32, u32)> {
    unsafe {
        let mut a = Adapter {
            dc: CreateDCW(device.as_ptr(), null(), null(), null()),
            ..Default::default()
        };
        if a.dc.is_null() {
            return None;
        }
        let status = D3DKMTOpenAdapterFromHdc(&mut a);
        DeleteDC(a.dc);
        if status < 0 {
            return None;
        }
        Some((a.luid, a.source, a.handle))
    }
}
pub(super) fn close(handle: u32) {
    unsafe {
        D3DKMTCloseAdapter(&handle);
    }
}
fn adapter(device: &[u16; 32]) -> Option<(LUID, u32)> {
    let (luid, src, handle) = open(device)?;
    close(handle);
    Some((luid, src))
}
pub(super) fn query(luid: LUID, kind: u32, source: u32) -> Option<[u64; 97]> {
    let mut s = Statistics {
        kind,
        luid,
        process: null_mut(),
        source,
        result: [0; 97],
    };
    (unsafe { D3DKMTQueryStatistics(&mut s) } >= 0).then_some(s.result)
}
// d3dkmthk.h (x64). On hybrid systems the rendering GPU may not own the screen.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AdapterInfo {
    handle: u32,
    luid: LUID,
    sources: u32,
    precise: i32,
}
#[repr(C)]
struct AdapterList {
    count: u32,
    entries: *mut AdapterInfo,
}
const _: () = assert!(size_of::<AdapterInfo>() == 20 && size_of::<AdapterList>() == 16);

fn alternate_sources(
    adapters: &[AdapterInfo],
    display: Option<(LUID, u32)>,
) -> Vec<(LUID, u32, Series)> {
    let mut other = Vec::new();
    for a in adapters {
        for id in 0..a.sources.clamp(1, 8) {
            if display.is_some_and(|(luid, source)| {
                a.luid.LowPart == luid.LowPart
                    && a.luid.HighPart == luid.HighPart
                    && (id == 0 || id == source)
            }) {
                continue;
            }
            other.push((a.luid, id, Series::default()));
            if other.len() == 16 {
                return other;
            }
        }
    }
    other
}
fn rendering_sources(display: Option<(LUID, u32)>) -> Vec<(LUID, u32, Series)> {
    let mut entries = [AdapterInfo::default(); 16];
    let mut list = AdapterList {
        count: entries.len() as u32,
        entries: entries.as_mut_ptr(),
    };
    if unsafe { D3DKMTEnumAdapters2(&mut list) } < 0 {
        return Vec::new();
    }
    let adapters = &entries[..(list.count as usize).min(entries.len())];
    for a in adapters {
        if a.handle != 0 {
            close(a.handle)
        }
    }
    alternate_sources(adapters, display)
}

#[derive(Default)]
struct Frames {
    target: Option<(u32, [u16; 32])>,
    output: Option<(LUID, u32)>,
    primary: Series,
    fallback: Series,
    others: Option<Vec<(LUID, u32, Series)>>,
    retry: Option<Instant>,
}
#[derive(Default)]
struct Series {
    history: std::collections::VecDeque<(Instant, u32)>,
    changed: Option<Instant>,
}
impl Frames {
    fn read(&mut self, pid: u32, device: &[u16; 32], try_other: bool) -> Option<u32> {
        if pid == 0 {
            return None;
        }
        if self.target != Some((pid, *device)) {
            *self = Self {
                target: Some((pid, *device)),
                output: adapter(device),
                ..Default::default()
            };
        }
        let now = Instant::now();
        if self.output.is_none() && self.retry.is_some_and(|at| now >= at) {
            self.output = adapter(device);
            self.others = None;
            self.retry = None;
        }
        if self.output.is_none() {
            self.retry.get_or_insert(now + Duration::from_secs(5));
            if !try_other {
                return None;
            }
        }
        unsafe {
            let mut process = OpenProcess(PROCESS_QUERY_INFORMATION, 0, pid);
            if process.is_null() {
                process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            }
            if process.is_null() {
                self.primary = Series::default();
                self.fallback = Series::default();
                self.others = None;
                return None;
            }
            let mut q = Statistics {
                kind: 8,
                luid: LUID::default(),
                process,
                result: [0; 97],
                source: 0,
            };
            let mut query = |gpu: LUID, id: u32, series: &mut Series| {
                q.luid = gpu;
                q.source = id;
                q.result[0] = 0;
                if D3DKMTQueryStatistics(&mut q) < 0 {
                    *series = Series::default();
                    return None;
                }
                series.push(now, q.result[0] as u32)
            };
            let mut rate = None;
            // Windowed blits can be accounted on source 0 even on monitor 1.
            // Keep separate histories. Never sum the same process across heads.
            if let Some((luid, source)) = self.output {
                rate = query(luid, source, &mut self.primary);
                if source != 0 {
                    rate = rate.or(query(luid, 0, &mut self.fallback));
                }
            }
            if rate.is_none() && try_other {
                let sources = self
                    .others
                    .get_or_insert_with(|| rendering_sources(self.output));
                // Each stream has its own history. Never add mirrored presents.
                for (gpu, id, series) in sources {
                    if let Some(value) = query(*gpu, *id, series) {
                        rate = Some(value);
                        break;
                    }
                }
            }
            CloseHandle(process);
            rate
        }
    }
}
impl Series {
    fn push(&mut self, now: Instant, count: u32) -> Option<u32> {
        if let Some(&(last, old)) = self.history.back() {
            if count < old
                || now.duration_since(last) > Duration::from_millis(650)
                || self
                    .changed
                    .is_some_and(|at| last.duration_since(at) >= Duration::from_millis(500))
            {
                self.history.clear();
                self.changed = None;
            } else if count != old {
                self.changed = Some(now);
            }
        }
        self.history.push_back((now, count));
        while self.history.len() > 5
            || now.duration_since(self.history[0].0) > Duration::from_millis(1100)
        {
            self.history.pop_front();
        }
        // Keep the longer average for jitter. After a pronounced cap change,
        // use the last two polls if they independently agree on the new rate.
        if self.history.len() == 5 {
            let rate = |a: usize, b: usize| {
                let (start, n) = self.history[a];
                let (end, m) = self.history[b];
                (m - n) as f64 / end.duration_since(start).as_secs_f64()
            };
            let old = rate(0, 2);
            let recent = rate(2, 4);
            if now.duration_since(self.history[2].0) >= Duration::from_millis(420)
                && recent.min(old) >= 12.
                && (recent - old).abs() >= old * 0.3
                && (rate(2, 3) - rate(3, 4)).abs() <= recent * 0.15
            {
                self.history.drain(..2);
            }
        }
        let (then, first) = self.history[0];
        let elapsed = now.duration_since(then).as_secs_f64();
        if elapsed < 0.42 || now.duration_since(self.changed?) >= Duration::from_millis(500) {
            return None;
        }
        let fps = ((count - first) as f64 / elapsed).round() as u32;
        (1..100000).contains(&fps).then_some(fps)
    }
}
use metrics::{ALL, CPU, FPS, GPU, RAM, TEMP, VRAM, Values};
pub fn retry_events() {
    RETRY.fetch_add(1, Ordering::AcqRel);
    DENIED.store(false, Ordering::Release)
}
// Keep the legacy value on upgrades. Reading the default never creates or writes a preference.
pub fn enabled() -> bool {
    enabled_from(setting)
}
fn enabled_from(read: impl FnOnce(&str, u32) -> u32) -> bool {
    read("FpsEnabled", 0) != 0
}
pub fn mask() -> u32 {
    let m = setting("PerformanceFields", ALL) & ALL;
    if m == 0 { FPS } else { m }
}
pub fn toggle_field(old: u32, bit: u32) -> u32 {
    let next = (old ^ bit) & ALL;
    if next == 0 { old } else { next }
}
// Zero is also the appearance used by older versions with no saved background.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Backdrop {
    #[default]
    Glass = 0,
    Black = 1,
    Text = 2,
}
impl Backdrop {
    pub fn from_id(id: u32) -> Self {
        match id {
            1 => Self::Black,
            2 => Self::Text,
            _ => Self::Glass,
        }
    }
}
#[derive(Default, Clone, Copy)]
pub struct Layout {
    pub fields: u32,
    pub right: bool,
    pub backdrop: Backdrop,
}
impl Layout {
    pub fn load() -> Self {
        Self {
            fields: mask(),
            right: setting("FpsCorner", 0) == 1,
            backdrop: Backdrop::from_id(setting("PerformanceBackground", 0)),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Dashboard {
    backdrop: Backdrop,
    fields: u32,

    fps: Option<u32>,
    readings: Values,
}
impl Dashboard {
    fn cells(&self) -> Vec<(&'static str, String, i32)> {
        let v = self.readings;
        let mut items = Vec::with_capacity(6);
        let single = self.fields == FPS;
        if self.fields & FPS != 0 {
            match self.fps {
                Some(n) => items.push((
                    if single { "" } else { "FPS" },
                    n.to_string(),
                    if single { 54 } else { 88 },
                )),

                None => items.push(("FPS", "—".into(), if single { 64 } else { 88 })),
            }
        }
        for (flag, name, value, width) in [
            (CPU, "CPU", v.cpu, 86),
            (GPU, "GPU", v.gpu, 86),
            (TEMP, "", v.temp, 58),
            (VRAM, "VRAM", v.vram, 96),
            (RAM, "RAM", v.ram, 87),
        ] {
            if self.fields & flag != 0 {
                let suffix = if flag == TEMP { "°C" } else { "%" };
                if let Some(n) = value {
                    items.push((name, format!("{n}{suffix}"), width))
                } else if self.fields == flag {
                    items.push((if flag == TEMP { "GPU" } else { name }, "N/A".into(), 82))
                }
            }
        }
        if items.is_empty() {
            items.push(("", "N/A".into(), 58))
        }
        items
    }
}
// Example values are confined to the labelled settings preview. Drawing the preview
// uses the real overlay renderer but never starts a sampler or changes preferences.
#[derive(Default)]
pub struct Preview {
    cached: Option<(Dashboard, i32, Canvas)>,
}
impl Preview {
    pub fn draw(
        &mut self,
        dc: HDC,
        area: [i32; 4],
        dpi: i32,
        layout: Layout,
        anchor: position::Anchor,
    ) {
        let [x, y, width, height] = area;
        let sample = position::sample(layout);
        if self
            .cached
            .as_ref()
            .is_none_or(|(s, scale, _)| *s != sample || *scale != dpi)
        {
            self.cached = Canvas::paint(sample, dpi).map(|canvas| (sample, dpi, canvas));
        }
        let Some((_, _, canvas)) = self.cached.as_ref() else {
            return;
        };
        let strip = RECT {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        };
        let at = anchor.at(strip, canvas.w, canvas.h, dpi);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            GdiAlphaBlend(
                dc, at.x, at.y, canvas.w, canvas.h, canvas.dc, 0, 0, canvas.w, canvas.h, blend,
            );
        }
    }
}
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bytes: *mut u32,
    w: i32,
    h: i32,
}
impl Canvas {
    fn new(w: i32, h: i32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut data = BITMAPINFO::default();
            data.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            data.bmiHeader.biWidth = w;
            data.bmiHeader.biHeight = -h;
            data.bmiHeader.biPlanes = 1;
            data.bmiHeader.biBitCount = 32;
            let mut p = null_mut();
            let bitmap = CreateDIBSection(dc, &data, DIB_RGB_COLORS, &mut p, null_mut(), 0);
            if bitmap.is_null() || p.is_null() {
                DeleteDC(dc);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            let c = Self {
                dc,
                bitmap,
                previous,
                bytes: p.cast(),
                w,
                h,
            };
            Some(c)
        }
    }
    fn paint(d: Dashboard, dpi: i32) -> Option<Self> {
        let cells = d.cells();
        let px = |v: i32| (v * dpi + 48) / 96;
        let w = px(4 + cells.iter().map(|v| v.2).sum::<i32>());
        let h = px(26);
        let c = Self::new(w, h)?;
        let dc = c.dc;
        unsafe {
            let font = CreateFontW(
                -px(13),
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                wide("Segoe UI Semibold").as_ptr(),
            );
            let old = SelectObject(dc, font);
            PatBlt(dc, 0, 0, w, h, BLACKNESS);
            SetBkMode(dc, TRANSPARENT as i32);
            let draw = |s: &str, x: i32, end: i32, colour: u32, align: u32| {
                let mut rc = RECT {
                    left: px(x),
                    top: 0,
                    right: px(end),
                    bottom: h,
                };
                SetTextColor(dc, colour);
                DrawTextW(
                    dc,
                    wide(s).as_ptr(),
                    -1,
                    &mut rc,
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | align,
                );
            };
            let mut x = 2;
            for (idx, (name, value, width)) in cells.iter().enumerate() {
                if idx > 0 {
                    let b = CreateSolidBrush(0x606060);
                    FillRect(
                        dc,
                        &RECT {
                            left: px(x),
                            top: px(7),
                            right: px(x) + px(1),
                            bottom: h - px(7),
                        },
                        b,
                    );
                    DeleteObject(b);
                }
                if name.is_empty() {
                    draw(value, x, x + width, 0xffffff, DT_CENTER)
                } else {
                    let measure = |s: &str| {
                        let mut bounds = SIZE::default();
                        let txt = wide(s);
                        GetTextExtentPoint32W(dc, txt.as_ptr(), txt.len() as i32 - 1, &mut bounds);
                        (bounds.cx * 96 + dpi - 1) / dpi
                    };
                    let span = measure(name) + 6 + measure(value);
                    let left = x + ((width - span) / 2).max(2);
                    let split = left + measure(name);
                    draw(name, left, split + 1, 0xbcbcbc, DT_LEFT);
                    draw(value, split + 6, x + width - 1, 0xffffff, DT_LEFT);
                }
                x += width
            }
            SelectObject(dc, old);
            DeleteObject(font);
            GdiFlush();
            let radius = px(7);
            let pixels = std::slice::from_raw_parts_mut(c.bytes, (w * h) as usize);
            // GDI leaves grey ink on black. UpdateLayeredWindow expects premultiplied
            // channels. Keep glyphs opaque even when the plate is transparent.
            if d.backdrop == Backdrop::Text {
                // A small shadow follows the glyphs, including on a white scene.
                // Read the blue channel in place. It stays equal to the original ink.
                let step = px(1).max(1) as usize;
                let stride = w as usize * step;
                for i in 0..pixels.len() {
                    let ink = pixels[i] & 255;
                    let mut shadow = 0;
                    if i >= stride + step
                        && i + stride + step < pixels.len()
                        && i % w as usize >= step
                        && i % (w as usize) + step < w as usize
                    {
                        let above = i - stride;
                        shadow = [
                            above - step,
                            above,
                            above + step,
                            i - step,
                            i + step,
                            i + stride,
                        ]
                        .into_iter()
                        .map(|j| pixels[j] & 255)
                        .max()
                        .unwrap_or(0)
                            * 3
                            / 4;
                    }
                    let alpha = ink + (255 - ink) * shadow / 255;
                    pixels[i] = (alpha << 24) | (ink * 0x10101);
                }
            } else {
                let (alpha, shade) = if d.backdrop == Backdrop::Black {
                    (255, 0)
                } else {
                    (144, 8)
                };
                for y in 0..h {
                    for x in 0..w {
                        let idx = (y * w + x) as usize;
                        let ink = pixels[idx] & 255;
                        let mut a = alpha + ink * (255 - alpha) / 255;
                        let mut rgb = shade + ink * (255 - shade) / 255;
                        let dx = (radius - x.min(w - x - 1)).max(0);
                        let dy = (radius - y.min(h - y - 1)).max(0);
                        if dx > 0 && dy > 0 {
                            let coverage = ((radius as f32 + 0.4)
                                - ((dx * dx + dy * dy) as f32).sqrt())
                            .clamp(0., 1.);
                            a = (a as f32 * coverage) as u32;
                            rgb = (rgb as f32 * coverage) as u32;
                        }
                        pixels[idx] = (a << 24) | (rgb * 0x10101);
                    }
                }
            }
            Some(c)
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
#[derive(Default)]
struct Overlay {
    hwnd: HWND,
    last: Option<(Dashboard, i32, [i32; 4], position::Anchor)>,
    last_raise: Option<Instant>,
}
unsafe extern "system" fn overlay_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => HTTRANSPARENT as isize,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
        WM_CLOSE => 0,
        _ => unsafe { DefWindowProcW(h, msg, w, l) },
    }
}
// A game's render window can differ from the foreground/input window.
// Reassert only our own z-order. Leave the game, display mode and focus alone.
fn fullscreen_above(h: HWND, area: RECT) -> bool {
    unsafe {
        let mut w = GetWindow(h, GW_HWNDPREV);
        for _ in 0..64 {
            if w.is_null() {
                break;
            }
            if IsWindowVisible(w) != 0 && IsIconic(w) == 0 {
                let mut bounds = RECT::default();
                if GetWindowRect(w, &mut bounds) != 0
                    && bounds.left <= area.left
                    && bounds.right >= area.right
                    && bounds.top <= area.top
                    && bounds.bottom >= area.bottom
                {
                    return true;
                }
            }
            w = GetWindow(w, GW_HWNDPREV);
        }
    }
    false
}
impl Overlay {
    fn show(
        &mut self,
        monitor: RECT,
        dpi: i32,
        anchor: impl Into<position::Anchor>,
        data: Dashboard,
    ) {
        unsafe {
            if self.hwnd.is_null() || IsWindow(self.hwnd) == 0 {
                let class = wide("GameDock.Performance.147");
                let module = GetModuleHandleW(null());
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(overlay_proc),
                    hInstance: module,
                    lpszClassName: class.as_ptr(),
                    ..Default::default()
                };
                RegisterClassW(&wc);
                self.hwnd = CreateWindowExW(
                    WS_EX_NOACTIVATE
                        | WS_EX_TOOLWINDOW
                        | WS_EX_TOPMOST
                        | WS_EX_LAYERED
                        | WS_EX_TRANSPARENT,
                    class.as_ptr(),
                    wide("GameDock Performance").as_ptr(),
                    WS_POPUP,
                    -12000,
                    -12000,
                    1,
                    1,
                    null_mut(),
                    null_mut(),
                    module,
                    null(),
                );
                self.last = None;
                if self.hwnd.is_null() {
                    return;
                }
            }
            let h = self.hwnd;
            let anchor = anchor.into();
            let key = (
                data,
                dpi,
                [monitor.left, monitor.top, monitor.right, monitor.bottom],
                anchor,
            );
            let visible = IsWindowVisible(h) != 0;
            if (self.last != Some(key) || !visible)
                && let Some(canvas) = Canvas::paint(data, dpi)
            {
                let dest = anchor.at(monitor, canvas.w, canvas.h, dpi);
                let size = SIZE {
                    cx: canvas.w,
                    cy: canvas.h,
                };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                if UpdateLayeredWindow(
                    h,
                    null_mut(),
                    &dest,
                    &size,
                    canvas.dc,
                    &POINT::default(),
                    0,
                    &blend,
                    ULW_ALPHA,
                ) != 0
                {
                    self.last = Some(key)
                } else {
                    self.last = None;
                    return;
                }
            }
            let covered = visible && fullscreen_above(h, monitor);
            if !visible
                || covered
                || self
                    .last_raise
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
                || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0
            {
                SetWindowPos(
                    h,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                );
                self.last_raise = Some(Instant::now());
            }
        }
    }
}
impl Drop for Overlay {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}
#[derive(Default)]
pub struct Counter {
    layout: Layout,
    place: position::Placement,
    session: position::Session,
    profile: Option<String>,
    custom_monitor: Option<RECT>,
    overlay: Overlay,
    reader: Option<metrics::Reader>,

    target: u32,
    active: HWND,
    frames: Frames,
    feed: frame_feed::Reader,
    capture: Option<Capture>,
    capture_generation: usize,
    vendor: Option<frameview::Reader>,
    vendor_last_needed: Option<Instant>,
    since: Option<Instant>,
    last_read: Option<Instant>,
    fps: Option<u32>,
}
impl Counter {
    // Offscreen sensor baseline. Never read or export a foreground PID in benchmarks.
    pub fn bench_sensors(&mut self) {
        if self.reader.is_none() {
            self.reader = metrics::Reader::start(ALL);
        }
        let display = Dashboard {
            fields: ALL,
            readings: self
                .reader
                .as_ref()
                .map(metrics::Reader::latest)
                .unwrap_or_default(),
            ..Default::default()
        };
        self.overlay.show(
            RECT {
                left: -11000,
                top: -11000,
                right: -9800,
                bottom: -10100,
            },
            96,
            false,
            display,
        );
    }
    pub fn configure(&mut self, host: HWND) {
        let layout = if enabled() {
            Layout::load()
        } else {
            Layout::default()
        };
        let fields = layout.fields;
        if fields & FPS != 0 && self.vendor.is_none() {
            self.vendor = frameview::Reader::start();
        }
        if self.layout.fields != fields {
            if fields & FPS == 0 {
                LAST_GAME.store(0, Ordering::Relaxed);
                self.capture = None;
                self.frames = Frames::default();
                self.feed = frame_feed::Reader::default();
                self.target = 0;
                self.fps = None;
                self.last_read = None;
                {
                    self.vendor = None;
                    self.vendor_last_needed = None;
                }
            }
            if fields == 0 {
                *self = Self::default();
                unsafe {
                    KillTimer(host, 13);
                }
            } else {
                if self.layout.fields == 0 || (self.layout.fields ^ fields) & FPS != 0 {
                    unsafe {
                        SetTimer(host, 13, if fields & FPS != 0 { 250 } else { 500 }, None);
                    }
                }
                if (fields ^ self.layout.fields) & !FPS != 0 {
                    metrics::Reader::configure(&mut self.reader, fields);
                }
            }
        }
        self.layout = layout;
        self.profile = None;
    }
    pub fn reset_display(&mut self) {
        self.profile = None;
        self.overlay.last = None;
        self.frames = Frames::default();
        self.feed = frame_feed::Reader::default();
        self.last_read = None;
        self.fps = None;
        self.capture = None;
        self.since = Some(Instant::now());
        {
            if let Some(reader) = &mut self.vendor {
                reader.read(0);
            }
            self.vendor_last_needed = None;
        }
    }

    fn measure(&mut self, target: u32, device: &[u16; 32], game: bool) {
        if target != 0
            && self
                .last_read
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(190))
        {
            self.last_read = Some(Instant::now());
            let age = self.since.map(|t| t.elapsed()).unwrap_or_default();
            let generation = RETRY.load(Ordering::Acquire);
            if generation != self.capture_generation {
                self.capture_generation = generation;
                self.capture = None;
            }
            let event_rate = self.capture.as_ref().and_then(Capture::rate);
            let direct = event_rate.or_else(|| {
                self.frames
                    .read(target, device, age >= Duration::from_millis(420))
            });
            let denied = DENIED.load(Ordering::Acquire);
            // Permission can differ by target. Try once per capture, even
            // when an earlier process was denied.
            if self.capture.is_none() && age >= Duration::from_millis(650) && direct.is_none() {
                self.capture = Some(Capture::new(target));
            }
            // A denied ETW session cannot produce samples. Let an installed
            // provider start as soon as the direct counter has had two polls.
            let fallback_ready = fallback_ready(age, denied);
            self.fps = direct.or_else(|| {
                if !fallback_ready {
                    return None;
                }
                self.feed.read(target, age)
            });
            let source = if event_rate.is_some() {
                2
            } else if direct.is_some() {
                1
            } else if self.fps.is_some() {
                3
            } else {
                4
            };
            if self.fps.is_none() && fallback_ready && game {
                self.vendor_last_needed = Some(Instant::now());
                self.fps = self.vendor.as_mut().and_then(|reader| reader.read(target));
            } else if self
                .vendor_last_needed
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(2))
            {
                if let Some(reader) = &mut self.vendor {
                    reader.read(0);
                }
                self.vendor_last_needed = None;
            }
            if game {
                if let Some(rate) = self.fps {
                    LAST_GAME.store((source << 24) | rate, Ordering::Relaxed);
                } else if age >= Duration::from_secs(4) {
                    LAST_GAME.store(5 << 24, Ordering::Relaxed);
                }
            }
        }
    }
    pub fn tick(&mut self, focus: &GameFocus) {
        if self.layout.fields == 0 {
            return;
        }
        if position::EDITING.load(Ordering::Acquire) {
            if !self.overlay.hwnd.is_null() {
                unsafe {
                    ShowWindow(self.overlay.hwnd, SW_HIDE);
                }
            }
            return;
        }
        let key = self.session.current(focus);
        if self.profile.as_deref() != Some(key) {
            self.profile = Some(key.to_owned());
            self.place = position::load(key);
            self.custom_monitor = self.place.monitor();
            self.overlay.last = None;
        }
        let h = focus.window;
        let monitor = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) } == 0 {
            return;
        }
        let target = if self.layout.fields & FPS == 0
            || h.is_null()
            || focus.pid == std::process::id()
            || focus.shell
            || h == unsafe { GetShellWindow() }
        {
            0
        } else {
            focus.render_pid()
        };
        if self.target != target || self.active != h {
            // A fullscreen switch can replace the HWND without replacing the PID.
            if focus.game && target != 0 {
                LAST_GAME.store(0, Ordering::Relaxed);
            }
            self.reset_display();
            self.target = target;
            self.active = h;
            self.overlay.last_raise = None;
        }
        self.measure(target, &info.szDevice, focus.game);
        let mut dx = 96;
        let mut dy = 96;
        unsafe {
            let output = self
                .custom_monitor
                .as_ref()
                .map_or(monitor, |r| MonitorFromRect(r, MONITOR_DEFAULTTONEAREST));
            GetDpiForMonitor(output, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        }
        let data = Dashboard {
            fields: self.layout.fields,
            backdrop: self.layout.backdrop,

            fps: self.fps,
            readings: self
                .reader
                .as_ref()
                .map(metrics::Reader::latest)
                .unwrap_or_default(),
        };
        self.overlay.show(
            self.custom_monitor.unwrap_or(info.monitorInfo.rcMonitor),
            dx.clamp(96, 384) as i32,
            self.place.anchor,
            data,
        );
    }
}

fn fallback_ready(age: Duration, denied: bool) -> bool {
    age >= Duration::from_millis(if denied { 450 } else { 900 })
}

pub fn check() -> bool {
    let area = RECT {
        left: -12000,
        top: -12000,
        right: -10100,
        bottom: -10900,
    };

    let mut overlay = Overlay::default();
    let Some(reader) = metrics::Reader::start(ALL) else {
        return false;
    };
    let mut readings = Values::default();
    for _ in 0..35 {
        readings = reader.latest();
        if readings.cpu.is_some() && readings.ram.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open("metrics.txt")
        .unwrap();
    writeln!(out, "{readings:?}").unwrap();
    for (n, fps) in [None, Some(6), Some(144), Some(1000), None]
        .into_iter()
        .enumerate()
    {
        let d = Dashboard {
            fields: ALL,

            backdrop: [Backdrop::Text, Backdrop::Black, Backdrop::Glass][n % 3],
            fps,
            readings,
        };
        let right = n % 2 == 1;
        overlay.show(area, 96, right, d);
        unsafe {
            let h = overlay.hwnd;
            let mut rc = RECT::default();
            let required = WS_EX_NOACTIVATE
                | WS_EX_TOOLWINDOW
                | WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST;
            if h.is_null()
                || IsWindowVisible(h) == 0
                || GetWindowRect(h, &mut rc) == 0
                || GetWindowLongW(h, GWL_EXSTYLE) as u32 & required != required
                || (if right {
                    rc.right != area.right - 10
                } else {
                    rc.left != area.left + 10
                })
                // An unrelated foreground switch during sampling is fine. The HUD must never take focus.
                || GetForegroundWindow() == h || GetActiveWindow() == h
            {
                return false;
            }
            if n == 2 {
                let Some(c) = Canvas::paint(d, 96) else {
                    return false;
                };
                let pixels = std::slice::from_raw_parts(c.bytes, (c.w * c.h) as usize);
                let mut rgba = Vec::with_capacity(pixels.len() * 4);
                for pixel in pixels {
                    let a = pixel >> 24;
                    let v = ((pixel & 255) * 255).checked_div(a).unwrap_or(0).min(255) as u8;
                    rgba.extend_from_slice(&[v, v, v, a as u8]);
                }
                let f = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open("hud-layout-test.png")
                    .unwrap();
                let mut enc = png::Encoder::new(f, c.w as u32, c.h as u32);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header().unwrap().write_image_data(&rgba).unwrap();
                ShowWindow(h, SW_HIDE);
            }
        }
    }
    let h = overlay.hwnd;
    drop(overlay);
    unsafe { IsWindow(h) == 0 }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocked_events_do_not_delay_other_frame_sources() {
        let age = Duration::from_millis(500);
        assert!(fallback_ready(age, true));
        assert!(!fallback_ready(age, false));
        assert!(!fallback_ready(Duration::ZERO, true));
        assert!(fallback_ready(Duration::from_secs(1), false));
    }
    #[test]
    fn display_change_discards_capture_and_cached_fps() {
        let stop = Arc::new(AtomicBool::new(false));
        let mut c = Counter {
            fps: Some(144),
            last_read: Some(Instant::now()),
            capture: Some(Capture {
                stop: stop.clone(),
                value: Arc::default(),
            }),
            ..Default::default()
        };
        c.reset_display();
        assert!(stop.load(Ordering::Acquire));
        assert!(c.fps.is_none() && c.capture.is_none() && c.last_read.is_none());
    }
    #[test]
    fn hybrid_graphics_preserve_separate_process_counters() {
        let primary = LUID {
            LowPart: 7,
            HighPart: 0,
        };
        let discrete = LUID {
            LowPart: 7,
            HighPart: 1,
        };
        let mut streams = alternate_sources(
            &[
                AdapterInfo {
                    luid: primary,
                    sources: 3,
                    ..Default::default()
                },
                AdapterInfo {
                    luid: discrete,
                    sources: 0,
                    ..Default::default()
                },
            ],
            Some((primary, 1)),
        );
        assert_eq!(streams.len(), 2);
        assert_eq!((streams[0].0.HighPart, streams[0].1), (0, 2));
        assert_eq!((streams[1].0.HighPart, streams[1].1), (1, 0));
        let t = Instant::now();
        for (_, _, series) in &mut streams {
            assert_eq!(series.push(t, 0), None)
        }
        let later = t + Duration::from_millis(500);
        assert_eq!(streams[0].2.push(later, 0), None);
        assert_eq!(streams[1].2.push(later, 60), Some(120));
    }
    #[test]
    fn missing_display_adapter_does_not_disable_other_gpus() {
        let entries = [
            AdapterInfo {
                sources: 2,
                ..Default::default()
            },
            AdapterInfo {
                sources: 0,
                ..Default::default()
            },
        ];
        let ids: Vec<_> = alternate_sources(&entries, None)
            .iter()
            .map(|x| x.1)
            .collect();
        assert_eq!(ids, vec![0, 1, 0]);
    }
    #[test]
    fn restores_position_above_a_separate_fullscreen_render_window() {
        let area = RECT {
            left: -12000,
            top: -12000,
            right: -10080,
            bottom: -10920,
        };
        let mut hud = Overlay::default();
        let d = Dashboard {
            fields: FPS,
            fps: Some(60),
            ..Default::default()
        };
        hud.show(area, 96, false, d);
        unsafe {
            let w = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                wide("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                area.left,
                area.top,
                1920,
                1080,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!w.is_null());
            ShowWindow(w, SW_SHOWNOACTIVATE);
            SetWindowPos(
                w,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            let hidden = fullscreen_above(hud.hwnd, area);
            hud.show(area, 96, false, d);
            let restored = !fullscreen_above(hud.hwnd, area);
            DestroyWindow(w);
            assert!(hidden && restored);
            assert_ne!(GetForegroundWindow(), hud.hwnd);
        }
    }
    #[test]
    fn real_frames_only() {
        let mut d = Series::default();
        let start = Instant::now();
        let mut step = |ms, n| d.push(start + Duration::from_millis(ms), n);
        assert_eq!(step(0, 5), None);
        assert_eq!(step(250, 35), None);
        assert_eq!(step(500, 65), Some(120));
        assert_eq!(step(750, 95), Some(120));
        assert_eq!(step(1250, 95), None);
        assert_eq!(step(1500, 0), None);
        assert_eq!(step(2500, 144), None);
    }
    #[test]
    fn agrees_on_new_cap_in_two_polls_but_ignores_one_uneven_poll() {
        for (a, b) in [(60, 120), (120, 60), (60, 30)] {
            let mut s = Series::default();
            let t = Instant::now();
            let mut read = |i, n| s.push(t + Duration::from_millis(i * 250u64), n);
            for i in 0..=4u32 {
                read(u64::from(i), a * i / 4);
            }
            read(5, a + b / 4);
            assert_eq!(read(6, a + b / 2), Some(b));
        }
        let t = Instant::now();
        let mut s = Series::default();
        let mut read = |ms, n| s.push(t + Duration::from_millis(ms), n);
        for (ms, n) in [(0, 0), (250, 15), (500, 30), (750, 40)] {
            read(ms, n);
        }
        assert_eq!(read(1000, 60), Some(60));
        assert_eq!(read(1250, 60), Some(45));
        assert_eq!(read(1500, 60), None);
        assert_eq!(read(1750, 90), None);
        assert_eq!(read(2000, 120), None);
        assert_eq!(read(2250, 150), Some(120));
    }
    #[test]
    fn native_rates_do_not_depend_on_refresh_or_poll_jitter() {
        for hz in [4u32, 6, 30, 60, 120, 144, 240, 360] {
            let mut series = Series::default();
            let start = Instant::now();
            let mut measured = None;
            for ms in [0u32, 237, 499, 748, 1000] {
                measured = series.push(start + Duration::from_millis(ms as u64), hz * ms / 1000);
            }
            assert_eq!(measured, Some(hz));
        }
    }
    #[test]
    fn clean_install_is_off_and_upgrades_keep_the_stored_flag() {
        for saved in [None, Some(0), Some(1)] {
            assert_eq!(
                enabled_from(|name, default| {
                    assert_eq!(name, "FpsEnabled");
                    saved.unwrap_or(default)
                }),
                saved == Some(1)
            );
        }
    }
    #[test]
    fn background_changes_preserve_size_and_ink_at_multiple_dpis() {
        assert_eq!(Backdrop::from_id(99), Backdrop::Glass);
        for dpi in [96, 120, 144, 192, 288] {
            let mut size = None;
            for (id, backdrop, plate) in [
                (0, Backdrop::Glass, 0x90080808),
                (1, Backdrop::Black, 0xff000000),
                (2, Backdrop::Text, 0),
            ] {
                assert_eq!(Backdrop::from_id(id), backdrop);
                let canvas = Canvas::paint(
                    Dashboard {
                        fields: FPS,
                        fps: Some(144),
                        backdrop,
                        ..Default::default()
                    },
                    dpi,
                )
                .unwrap();
                let dims = (canvas.w, canvas.h);
                assert_eq!(*size.get_or_insert(dims), dims);
                let pixels = unsafe {
                    std::slice::from_raw_parts(canvas.bytes, (canvas.w * canvas.h) as usize)
                };
                assert_eq!(pixels[0], 0);
                assert_eq!(pixels[canvas.w as usize / 2], plate);
                assert!(pixels.iter().any(|p| p & 255 >= 225));
                assert!(pixels.iter().all(|p| p & 255 <= p >> 24));
                if backdrop == Backdrop::Text {
                    assert!(pixels.iter().any(|p| p & 255 == 0 && p >> 24 > 0));
                }
            }
        }
    }
    #[test]
    fn no_fabricated_fps_or_empty_dashboard() {
        let d = Dashboard {
            fields: FPS,
            ..Default::default()
        };
        assert_eq!(d.cells()[0], ("FPS", "—".to_owned(), 64));
        assert_eq!(
            Dashboard { fields: ALL, ..d }.cells()[0],
            ("FPS", "—".to_owned(), 88)
        );
        assert_eq!(
            Dashboard {
                fps: Some(144),
                ..d
            }
            .cells()[0]
                .1,
            "144"
        );
        assert_eq!(toggle_field(FPS, FPS), FPS);
        assert_eq!(toggle_field(ALL, CPU), ALL & !CPU);
    }
    #[test]
    fn stale_measurements_cannot_reappear_after_switch() {
        let c = Capture {
            stop: Arc::new(AtomicBool::new(false)),
            value: Arc::default(),
        };
        *c.value.lock().unwrap() = Some((Instant::now() - Duration::from_secs(1), 5.));
        assert_eq!(c.rate(), None);
        report(&c.value, 144.);
        assert_eq!(c.rate(), Some(144));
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
