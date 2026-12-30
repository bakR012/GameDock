use super::*;
use winreg::{RegKey, enums::HKEY_CURRENT_USER};
pub static EDITING: AtomicBool = AtomicBool::new(false);
const KEY: &str = r"Software\GameDock\OverlayPositions";
pub(super) fn sample(l: Layout) -> Dashboard {
    Dashboard {
        fields: l.fields,
        backdrop: l.backdrop,
        fps: Some(144),
        readings: Values {
            cpu: Some(32),
            gpu: Some(74),
            temp: Some(61),
            vram: Some(48),
            ram: Some(36),
        },
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    #[default]
    Left,
    Right,
    Free(u32, u32),
}
impl From<bool> for Anchor {
    fn from(right: bool) -> Self {
        if right { Self::Right } else { Self::Left }
    }
}
fn ratio(n: i32, total: i32) -> u32 {
    if total <= 0 {
        return 0;
    }
    ((n.clamp(0, total) as i64 * 100000 + total as i64 / 2) / total as i64) as u32
}
impl Anchor {
    pub(super) fn at(self, r: RECT, w: i32, h: i32, dpi: i32) -> POINT {
        let (a, b) = ((r.right - r.left - w).max(0), (r.bottom - r.top - h).max(0));
        let pad = (10 * dpi / 96).min(a);
        let scale = |n: u32, size: i32| ((n as i64 * size as i64 + 50000) / 100000) as i32;
        let (x, y) = match self {
            Self::Free(x, y) => (scale(x, a), scale(y, b)),
            _ => (
                if self == Self::Right { a - pad } else { pad },
                (7 * dpi / 96).min(b),
            ),
        };
        POINT {
            x: r.left + x,
            y: r.top + y,
        }
    }
    fn drag(p: POINT, r: RECT, w: i32, h: i32) -> Self {
        Self::Free(
            ratio(p.x - r.left, r.right - r.left - w),
            ratio(p.y - r.top, r.bottom - r.top - h),
        )
    }
}
#[derive(Default, Clone)]
pub struct Placement {
    pub anchor: Anchor,
    device: String,
}
impl Placement {
    pub fn corner(right: bool) -> Self {
        Self {
            anchor: right.into(),
            device: String::new(),
        }
    }
    pub fn monitor(&self) -> Option<RECT> {
        if self.device.is_empty() {
            return None;
        }
        screens()
            .into_iter()
            .find(|s| s.name == self.device)
            .map(|s| s.bounds)
    }
    fn parse(s: &str) -> Option<Self> {
        if matches!(s, "L" | "R") {
            return Some(Self::corner(s == "R"));
        }
        let mut parts = s.splitn(3, ':');
        let x = parts.next()?.parse().ok()?;
        let y = parts.next()?.parse().ok()?;
        let device = parts.next()?.to_owned();
        (x <= 100000 && y <= 100000 && !device.is_empty()).then_some(Self {
            anchor: Anchor::Free(x, y),
            device,
        })
    }
}
pub fn profile(name: &str) -> String {
    let s = name.to_lowercase();
    match s.as_str() {
        "aion2-win64-shipping.exe" | "aion2client.exe" | "aion2client-win64-shipping.exe" => {
            "aion2.exe".into()
        }
        "arkascended-win64-shipping.exe" => "arkascended.exe".into(),
        _ => s,
    }
}
#[derive(Default, Clone)]
pub struct Choice {
    pub key: String,
    pub name: String,
    pub icon: Vec<u8>,
    dir: Option<PathBuf>,
}
#[cfg(test)]
impl Choice {
    pub fn test(s: &str) -> Self {
        Self {
            key: s.into(),
            name: s.into(),
            ..Default::default()
        }
    }
}
static DOCK: Mutex<Vec<Choice>> = Mutex::new(Vec::new());
pub fn league_icon() -> Option<Vec<u8>> {
    DOCK.lock()
        .ok()?
        .iter()
        .find(|g| artwork::key(&g.name) == "leagueoflegends")
        .map(|g| g.icon.clone())
}
pub fn games() -> Vec<Choice> {
    let mut v = vec![Choice::default()];
    v.extend(DOCK.lock().unwrap().iter().cloned());
    v
}
fn mapping(e: &bridge::Entry, games: &[Game]) -> (String, Option<PathBuf>) {
    let steam = e
        .steam()
        .or_else(|| e.aliases.iter().find_map(|s| s.strip_prefix("steam-")));
    let dir = games
        .iter()
        .find(|g| {
            g.directory.is_some()
                && (g.target == e.target
                    || steam
                        .is_some_and(|id| g.target.strip_prefix("steam://rungameid/") == Some(id)))
        })
        .and_then(|g| g.directory.as_ref())
        .map(|p| PathBuf::from(p.to_string_lossy().to_lowercase()));
    let key = if e.minecraft() {
        "minecraft-java".to_owned()
    } else if let Some(id) = steam
        && dir.is_some()
    {
        format!("steam-{id}")
    } else if dir.is_some() {
        e.id.clone()
    } else if e.name.eq_ignore_ascii_case("League of Legends")
        || e.id == "riot-league_of_legends"
        || e.aliases.iter().any(|s| s == "riot-league_of_legends")
    {
        "league of legends.exe".into()
    } else if e.name.replace(' ', "").eq_ignore_ascii_case("AION2") {
        "aion2.exe".into()
    } else {
        [&e.proof, &e.target]
            .into_iter()
            .find(|s| s.to_lowercase().ends_with(".exe"))
            .and_then(|s| Path::new(s).file_name())
            .map(|s| profile(&s.to_string_lossy()))
            .unwrap_or_else(|| e.id.clone())
    };
    (key, dir)
}
pub fn sync(data: &bridge::Library) {
    let mut entries = Vec::new();
    for e in &data.games {
        let (key, dir) = mapping(e, &data.matches);
        let icon = if e.image.len() == 4096 {
            e.image.clone()
        } else {
            bridge::initial(&e.name)
        };
        entries.push(Choice {
            key,
            name: e.name.clone(),
            icon,
            dir,
        });
    }
    *DOCK.lock().unwrap() = entries;
}
pub fn for_path(path: &Path, name: &str) -> String {
    let lower = path.to_string_lossy().to_lowercase();
    let path = Path::new(&lower);
    let entries = DOCK.lock().unwrap();
    if let Some(e) = entries
        .iter()
        .filter(|e| e.dir.as_ref().is_some_and(|d| path.starts_with(d)))
        .max_by_key(|e| e.dir.as_ref().unwrap().as_os_str().len())
    {
        return e.key.clone();
    }
    profile(name)
}
// A foreground game owns its placement until the window closes or another
// game takes over. This never redirects the FPS reader to a background PID.
#[derive(Default)]
pub(super) struct Session {
    window: HWND,
    pid: u32,
    key: String,
}
impl Session {
    pub(super) fn current<'a>(&'a mut self, focus: &'a GameFocus) -> &'a str {
        let alive = if self.window.is_null() {
            false
        } else if focus.window == self.window && focus.pid == self.pid {
            true
        } else {
            let mut pid = 0;
            unsafe {
                GetWindowThreadProcessId(self.window, &mut pid);
            }
            pid != 0 && pid == self.pid
        };
        self.select(focus, alive)
    }
    fn select<'a>(&'a mut self, focus: &'a GameFocus, alive: bool) -> &'a str {
        if focus.game && !focus.profile.is_empty() {
            self.window = focus.window;
            self.pid = focus.pid;
            if self.key != focus.profile {
                self.key.clone_from(&focus.profile);
            }
        } else if !alive || focus.window == self.window {
            self.window = null_mut();
            self.pid = 0;
            self.key.clear()
        }
        if self.key.is_empty() {
            &focus.profile
        } else {
            &self.key
        }
    }
}
// Capture each axis separately, then release with a wider threshold to avoid jitter.
fn snap(value: i32, span: i32, dpi: i32, latch: &mut Option<i32>) -> i32 {
    let span = span.max(0);
    if let Some(n) = *latch
        && (value - n).abs() <= 18 * dpi / 96
    {
        return n;
    }
    let near = [0, span / 2, span]
        .into_iter()
        .min_by_key(|n| (value - n).abs())
        .unwrap();
    *latch = ((value - near).abs() <= 9 * dpi / 96).then_some(near);
    latch.unwrap_or(value.clamp(0, span))
}
pub fn load(id: &str) -> Placement {
    if let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(KEY) {
        for name in [id, ""] {
            if let Ok(s) = k.get_value::<String, _>(name)
                && let Some(p) = Placement::parse(&s)
            {
                return p;
            }
        }
    }
    Placement::corner(setting("FpsCorner", 0) == 1)
}
pub fn save(id: &str, p: &Placement) -> bool {
    let s = match p.anchor {
        Anchor::Right => "R".to_owned(),
        Anchor::Left => "L".to_owned(),
        Anchor::Free(x, y) => format!("{x}:{y}:{}", p.device),
    };
    RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(KEY)
        .and_then(|(k, _)| k.set_value(id, &s))
        .is_ok()
}
pub fn reset(id: &str) -> bool {
    if id.is_empty() {
        return save("", &Placement::default());
    }
    match RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(KEY)
        .and_then(|(k, _)| k.delete_value(id))
    {
        Ok(()) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

// Positions refer to the available travel, not the raw screen resolution.
// That keeps a saved position inside the work area after size or DPI changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DockPosition {
    Grid(u32),
    Free(u32, u32, u32),
}
impl DockPosition {
    fn legacy(edge: u32) -> Self {
        Self::Grid(match edge {
            0 => 3,
            1 => 1,
            2 => 5,
            _ => 7,
        })
    }
    pub fn load() -> Self {
        reg_string(bridge::PREFS, "DockPlacement")
            .and_then(|s| serde_json::from_str(&s).ok())
            .filter(|p| match *p {
                Self::Grid(n) => n < 9,
                Self::Free(x, y, e) => x <= 100000 && y <= 100000 && e < 4,
            })
            .unwrap_or_else(|| Self::legacy(setting("DockEdge", 3)))
    }
    pub fn save(self) {
        if let Ok(s) = serde_json::to_string(&self) {
            bridge::string("DockPlacement", &s);
            bridge::set("DockEdge", self.edge())
        }
    }
    pub fn edge(self) -> u32 {
        match self {
            Self::Grid(3) => 0,
            Self::Grid(5) => 2,
            Self::Grid(0..=2) => 1,
            Self::Free(_, _, e) => e,
            _ => 3,
        }
    }
    pub fn point(self, area: RECT, w: i32, h: i32, pad: i32) -> POINT {
        match self {
            Self::Free(x, y, _) => Anchor::Free(x, y).at(area, w, h, 96),
            Self::Grid(i) => {
                let axis = |span: i32, n: u32| {
                    let span = span.max(0);
                    let inset = pad.min(span / 2);
                    match n {
                        0 => inset,
                        1 => span / 2,
                        _ => span - inset,
                    }
                };
                POINT {
                    x: area.left + axis(area.right - area.left - w, i % 3),
                    y: area.top + axis(area.bottom - area.top - h, i / 3),
                }
            }
        }
    }
}
pub fn migrate_dock() {
    if reg_string(bridge::PREFS, "DockPlacement").is_none() && setting("DockScene", 0) == 3 {
        let old = bar::orbit::Style::load();
        DockPosition::Grid(old.side as u32 + if old.top { 0 } else { 6 }).save();
    }
}
pub struct DockImage {
    pub pixels: Vec<u32>,
    pub w: i32,
    pub h: i32,
    pub dpi: i32,
    pub rect: RECT,
}
impl DockImage {
    fn canvas(&self, dpi: i32, r: RECT) -> Option<Canvas> {
        if self.w <= 0 || self.h <= 0 || self.pixels.len() != (self.w * self.h) as usize {
            return None;
        }
        let factor = (dpi as f64 / self.dpi as f64)
            .min((r.right - r.left) as f64 / self.w as f64)
            .min((r.bottom - r.top) as f64 / self.h as f64);
        let w = (factor * self.w as f64).round().max(1.) as i32;
        let h = (factor * self.h as f64).round().max(1.) as i32;
        let c = Canvas::new(w, h)?;
        let pixels = unsafe { std::slice::from_raw_parts_mut(c.bytes, (w * h) as usize) };
        if (self.w, self.h) == (w, h) {
            pixels.copy_from_slice(&self.pixels)
        } else {
            for y in 0..h {
                for x in 0..w {
                    pixels[(y * w + x) as usize] =
                        self.pixels[((y * self.h / h) * self.w + x * self.w / w) as usize];
                }
            }
        }
        Some(c)
    }
}
pub static MOVING_DOCK: AtomicBool = AtomicBool::new(false);
static REQUEST: std::sync::Mutex<Option<mpsc::Sender<DockImage>>> = std::sync::Mutex::new(None);
pub fn send_snapshot(bar: &bar::Bar, data: &bridge::Library, ready: bool) {
    if let Ok(mut slot) = REQUEST.lock()
        && let Some(tx) = slot.take()
        && ready
    {
        let _ = tx.send(bar.snapshot(data));
    }
}
pub fn edit_dock(owner: HWND) -> bool {
    let (tx, rx) = mpsc::channel();
    if let Ok(mut slot) = REQUEST.lock() {
        *slot = Some(tx)
    } else {
        return false;
    }
    post(SNAP_DOCK);
    let Ok(image) = rx.recv_timeout(Duration::from_secs(2)) else {
        return false;
    };
    let screens = screens();
    let Some(screen) = screens.iter().find(|s| unsafe {
        MonitorFromRect(&s.bounds, MONITOR_DEFAULTTONEAREST)
            == MonitorFromRect(&image.rect, MONITOR_DEFAULTTONEAREST)
    }) else {
        return false;
    };
    let initial = Placement {
        device: screen.name.clone(),
        anchor: Anchor::drag(
            POINT {
                x: image.rect.left,
                y: image.rect.top,
            },
            screen.area,
            image.w,
            image.h,
        ),
    };
    MOVING_DOCK.store(true, Ordering::Release);
    post(TRIGGER);
    let result = run_editor(owner, initial, Layout::load(), Some(&image));
    if let Some(Placement {
        anchor: Anchor::Free(x, y),
        device,
    }) = result
    {
        if device != screen.name && reg_string(bridge::PREFS, "Display").as_deref() != Some("all") {
            bridge::string("Display", &device)
        }
        DockPosition::Free(x, y, DockPosition::load().edge()).save();
    }
    MOVING_DOCK.store(false, Ordering::Release);
    post(APPLY);
    true
}
struct Editor {
    screen: Screen,
    canvas: Canvas,
    point: POINT,
    button: i32,
}
impl Editor {
    fn new(
        screen: Screen,
        layout: Layout,
        anchor: Anchor,
        dock: Option<&DockImage>,
    ) -> Option<Self> {
        let mut dx = 96;
        let mut dy = 96;
        unsafe {
            GetDpiForMonitor(
                MonitorFromRect(&screen.bounds, MONITOR_DEFAULTTONEAREST),
                MDT_EFFECTIVE_DPI,
                &mut dx,
                &mut dy,
            );
        }
        let dpi = dx.clamp(96, 384) as i32;
        let canvas = if let Some(image) = dock {
            image.canvas(dpi, screen.bounds)?
        } else {
            Canvas::paint(sample(layout), dpi)?
        };
        let point = anchor.at(screen.bounds, canvas.w, canvas.h, dpi);
        Some(Self {
            screen,
            canvas,
            point,
            button: 26 * dpi / 96,
        })
    }
    fn placement(&self) -> Placement {
        Placement {
            device: self.screen.name.clone(),
            anchor: Anchor::drag(self.point, self.screen.bounds, self.canvas.w, self.canvas.h),
        }
    }
    fn width(&self) -> i32 {
        (self.canvas.w + 4).max(self.button * 2)
    }
    fn above(&self) -> bool {
        self.point.y + self.canvas.h + 2 + self.button > self.screen.bounds.bottom
    }
    fn toolbar(&self) -> i32 {
        if self.above() { 0 } else { self.canvas.h + 4 }
    }
    fn show(&self, h: HWND) {
        unsafe {
            SetWindowPos(
                h,
                HWND_TOPMOST,
                self.point.x - 2,
                self.point.y - 2 - if self.above() { self.button } else { 0 },
                self.width(),
                self.canvas.h + 4 + self.button,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
            InvalidateRect(h, null(), 0);
        }
    }
    fn hit(&self, h: HWND, mut p: POINT) -> i32 {
        unsafe {
            ScreenToClient(h, &mut p);
        }
        if p.x < 0 || p.x >= self.width() || p.y < 0 || p.y >= self.button + self.canvas.h + 4 {
            return -1;
        }
        if (self.toolbar()..self.toolbar() + self.button).contains(&p.y) {
            if p.x < self.width() / 2 { 1 } else { 2 }
        } else {
            0
        }
    }
    fn paint(&self, h: HWND) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let c = &self.canvas;
            let w = self.width();
            let y = if self.above() { self.button } else { 0 };
            let fill = |left, top, right, bottom, color| {
                let brush = CreateSolidBrush(color);
                FillRect(
                    dc,
                    &RECT {
                        left,
                        top,
                        right,
                        bottom,
                    },
                    brush,
                );
                DeleteObject(brush);
            };
            fill(0, y, w, y + c.h + 4, 0xffa339);
            let r = self.screen.bounds;
            if 2 * (self.point.x - r.left) == r.right - r.left - c.w
                || (2 * (self.point.x - r.left) - (r.right - r.left - c.w)).abs() == 1
            {
                fill(w / 2 - 10, y, w / 2 + 10, y + 2, 0xffffff);
                fill(w / 2 - 10, y + c.h + 2, w / 2 + 10, y + c.h + 4, 0xffffff);
            }
            if (2 * (self.point.y - r.top) - (r.bottom - r.top - c.h)).abs() <= 1 {
                fill(0, y + c.h / 2 - 5, 2, y + c.h / 2 + 6, 0xffffff);
                fill(w - 2, y + c.h / 2 - 5, w, y + c.h / 2 + 6, 0xffffff);
            }
            fill(2, y + 2, w - 2, y + c.h + 2, 0x211811);
            GdiAlphaBlend(
                dc,
                2,
                y + 2,
                c.w,
                c.h,
                c.dc,
                0,
                0,
                c.w,
                c.h,
                BLENDFUNCTION {
                    BlendOp: 0,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                },
            );
            let t = self.toolbar();
            fill(0, t, w / 2, t + self.button, 0xd46a09);
            fill(w / 2, t, w, t + self.button, 0x403327);
            let pen = CreatePen(PS_SOLID, self.button / 12, 0xffffff);
            let old = SelectObject(dc, pen);
            let line = |x, y, a, b| {
                MoveToEx(dc, x, y, null_mut());
                LineTo(dc, a, b);
            };
            let (x, y, d) = (w / 4, t + self.button / 2, self.button / 5);
            line(x - d, y, x - d / 3, y + d);
            line(x - d / 3, y + d, x + d, y - d);
            let x = 3 * w / 4;
            line(x - d, y - d, x + d, y + d);
            line(x - d, y + d, x + d, y - d);
            SelectObject(dc, old);
            DeleteObject(pen);
            EndPaint(h, &ps);
        }
    }
}
unsafe extern "system" fn editor_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_CLOSE | WM_DISPLAYCHANGE => {
                PostMessageW(h, WM_APP + 900, 0, 0);
                0
            }
            WM_ERASEBKGND => 1,
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}
pub fn edit(owner: HWND, placement: Placement, layout: Layout) -> Option<Placement> {
    run_editor(owner, placement, layout, None)
}
fn run_editor(
    owner: HWND,
    placement: Placement,
    layout: Layout,
    dock: Option<&DockImage>,
) -> Option<Placement> {
    unsafe {
        let mut displays = screens();
        if dock.is_some() {
            for s in &mut displays {
                s.bounds = s.area
            }
        }
        let mon = MonitorFromWindow(owner, MONITOR_DEFAULTTOPRIMARY);
        let screen = displays
            .iter()
            .find(|s| s.name == placement.device)
            .or_else(|| {
                displays
                    .iter()
                    .find(|s| MonitorFromRect(&s.bounds, MONITOR_DEFAULTTONEAREST) == mon)
            })
            .or_else(|| displays.first())?;
        let mut e = Editor::new(screen.clone(), layout, placement.anchor, dock)?;
        let name = wide("GameDock.PositionEditor");
        let module = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(editor_proc),
            hInstance: module,
            lpszClassName: name.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_SIZEALL),
            ..Default::default()
        });
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            name.as_ptr(),
            wide("GameDock").as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if h.is_null() {
            return None;
        }
        EDITING.store(true, Ordering::Release);
        post(HUD_READING);
        ShowWindow(owner, SW_HIDE);
        e.show(h);
        SetForegroundWindow(h);
        let mut drag = None;
        let mut locks = [None, None];
        SetTimer(h, 1, 500, None);
        let mut pressed = -1;
        let mut msg = MSG::default();
        let result = loop {
            let rc = GetMessageW(&mut msg, h, 0, 0);
            if rc <= 0 {
                if rc == 0 {
                    PostQuitMessage(msg.wParam as i32)
                }
                break None;
            }
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            match msg.message {
                WM_TIMER => {
                    SetWindowPos(
                        h,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
                WM_PAINT => e.paint(h),
                WM_KEYDOWN if msg.wParam == VK_ESCAPE as usize => break None,
                WM_KEYDOWN if msg.wParam == VK_RETURN as usize => break Some(e.placement()),

                m if m == WM_APP + 900 => break None,
                WM_LBUTTONDOWN => {
                    locks = [None, None];
                    pressed = e.hit(h, p);
                    SetCapture(h);
                    if pressed == 0 {
                        drag = Some((p.x - e.point.x, p.y - e.point.y))
                    }
                }
                WM_MOUSEMOVE if GetCapture() == h => {
                    if let Some((x, y)) = drag {
                        let m = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
                        if MonitorFromRect(&e.screen.bounds, MONITOR_DEFAULTTONEAREST) != m
                            && let Some(s) = displays
                                .iter()
                                .find(|s| MonitorFromRect(&s.bounds, MONITOR_DEFAULTTONEAREST) == m)
                            && let Some(next) = Editor::new(s.clone(), layout, Anchor::Left, dock)
                        {
                            locks = [None, None];
                            drag = Some((
                                x * next.canvas.w / e.canvas.w.max(1),
                                y * next.canvas.h / e.canvas.h.max(1),
                            ));
                            e = next
                        }
                        let (x, y) = drag.unwrap();
                        let r = e.screen.bounds;
                        let dpi = e.button * 96 / 26;
                        e.point = POINT {
                            x: r.left
                                + snap(
                                    p.x - x - r.left,
                                    r.right - r.left - e.canvas.w,
                                    dpi,
                                    &mut locks[0],
                                ),
                            y: r.top
                                + snap(
                                    p.y - y - r.top,
                                    r.bottom - r.top - e.canvas.h,
                                    dpi,
                                    &mut locks[1],
                                ),
                        };
                        e.show(h);
                    }
                }
                WM_LBUTTONUP => {
                    drag = None;
                    ReleaseCapture();
                    if pressed == e.hit(h, p) {
                        match pressed {
                            1 => break Some(e.placement()),
                            2 => break None,
                            _ => {}
                        }
                    }
                    pressed = -1
                }
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        };
        DestroyWindow(h);
        EDITING.store(false, Ordering::Release);
        ShowWindow(owner, SW_SHOW);
        SetForegroundWindow(owner);
        post(HUD_READING);
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dock_grid_includes_corners_and_respects_work_area() {
        let r = RECT {
            left: -1600,
            top: 40,
            right: 0,
            bottom: 900,
        };
        for i in 0..9 {
            let p = DockPosition::Grid(i).point(r, 340, 60, 8);
            assert_eq!(p.x, [-1592, -970, -348][i as usize % 3]);
            assert_eq!(p.y, [48, 440, 832][i as usize / 3]);
        }
        for e in 0..4 {
            assert_eq!(DockPosition::legacy(e).edge(), e)
        }
        let p = DockPosition::Free(100000, 50000, 3).point(r, 340, 60, 8);
        assert_eq!((p.x, p.y), (-340, 440));
    }
    #[test]
    fn monitor_edges() {
        let r = RECT {
            left: -1920,
            top: -120,
            right: 0,
            bottom: 960,
        };
        for (x, y) in [(-1920, -120), (-110, 930), (-805, 600)] {
            let a = Anchor::drag(POINT { x, y }, r, 110, 30);
            let p = a.at(r, 110, 30, 96);
            assert_eq!((p.x, p.y), (x, y));
            let p = a.at(r, 550, 80, 192);
            assert!(p.x >= r.left && p.x + 550 <= 0 && p.y + 80 <= 960);
        }
    }
    #[test]
    fn invalid_positions() {
        for s in ["", "100001:0:abc", "12:43:", "-1:10:screen"] {
            assert!(Placement::parse(s).is_none())
        }
    }
    #[test]
    fn snapping() {
        let mut l = None;
        for (x, y) in [
            (8, 0),
            (16, 0),
            (21, 21),
            (493, 500),
            (516, 500),
            (520, 520),
            (993, 1000),
        ] {
            assert_eq!(snap(x, 1000, 96, &mut l), y)
        }
    }
    #[test]
    fn session_switches_on_play_and_reverts_on_close() {
        let mut current = Session::default();
        let mut f = GameFocus {
            game: true,
            profile: "league of legends.exe".into(),
            window: std::ptr::without_provenance_mut(1),
            pid: 55,
            ..Default::default()
        };
        assert_eq!(current.select(&f, false), "league of legends.exe");
        let other = GameFocus::default();
        assert_eq!(current.select(&other, true), "league of legends.exe");
        f.window = std::ptr::without_provenance_mut(2);
        f.profile = "steam-2399830".into();
        assert_eq!(current.select(&f, true), "steam-2399830");
        assert_eq!(current.select(&other, false), "");
    }
    #[test]
    fn pinned_launchers_match_runtime() {
        let pinned = bridge::Entry {
            id: "pin:123".into(),
            aliases: vec!["steam-2399830".into()],
            ..Default::default()
        };
        let games = [Game {
            name: "ARK".into(),
            target: "steam://rungameid/2399830".into(),
            directory: Some(PathBuf::from(r"C:\Games\Ark")),
        }];
        let mapping_result = mapping(&pinned, &games);
        assert_eq!(mapping_result.0, "steam-2399830");
        assert_eq!(mapping_result.1.unwrap(), PathBuf::from(r"c:\games\ark"));
        let riot = bridge::Entry {
            name: "League of Legends".into(),
            target: "RiotClientServices.exe".into(),
            ..Default::default()
        };
        assert_eq!(mapping(&riot, &[]).0, "league of legends.exe");
    }
    #[test]
    fn games_are_independent() {
        assert_eq!(profile("AION2-Win64-Shipping.exe"), "aion2.exe");
        assert_ne!(profile("ArkAscended.exe"), profile("ShooterGame.exe"));
        assert_eq!(profile("League of Legends.exe"), "league of legends.exe")
    }
}
