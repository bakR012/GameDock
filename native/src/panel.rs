//! Native settings window. Coordinates below are DIPs, shared between painting and hit testing.
use super::*;
use std::sync::atomic::AtomicBool;
use windows_sys::Win32::UI::Controls::Dialogs::*;
pub const WIDTH: i32 = 836;
pub const HEIGHT: i32 = 590;
const SWITCH_Y: i32 = 264;
static BUSY: AtomicBool = AtomicBool::new(false);
static WINDOW: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
const SELECT: u32 = WM_APP + 62;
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
    unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(s).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}
fn choose(h: HWND, theme: bool) -> Option<PathBuf> {
    unsafe {
        let mut buf = [0u16; 8192];
        let filter = wide(if theme {
            "GameDock theme\0*.gdtheme\0"
        } else {
            "Applications & shortcuts\0*.exe;*.lnk;*.url\0All files\0*.*\0"
        });
        let mut o = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: h,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: buf.as_mut_ptr(),
            nMaxFile: buf.len() as u32,
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT,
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
fn mix(a: u32, b: u32, n: u32) -> u32 {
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
struct Ui {
    page: u32,
    scene: u32,
    en: bool,
    light: bool,
    accent: u32,
    scale: i32,
    hot: u32,
    focus: u32,
    spots: Vec<Spot>,
    preview: Option<(u32, themes::Image)>,
    owned: [bool; 3],
    tick: i32,
    screen: Vec<Screen>,
    info: String,
}
impl Ui {
    fn new(page: u32) -> Self {
        let mut u = Self {
            page,
            scene: setting("DockScene", 0).min(2),
            en: preference("English", false),
            light: false,
            accent: 0,
            scale: 96,
            hot: 0,
            focus: 0,
            spots: vec![],
            preview: None,
            owned: [true, themes::load(1).is_some(), themes::load(2).is_some()],
            tick: 0,
            screen: screens(),
            info: String::new(),
        };
        u.colours();
        u
    }
    fn colours(&mut self) {
        self.light = system_value(
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "AppsUseLightTheme",
            1,
        ) != 0;
        let mut a = 0x2582cb;
        let mut op = 0;
        unsafe {
            windows_sys::Win32::Graphics::Dwm::DwmGetColorizationColor(&mut a, &mut op);
        }
        self.accent = mix(
            a & 0xffffff,
            if self.light { 0x152444 } else { 0xffffff },
            if self.light { 33 } else { 48 },
        );
    }
    fn t<'a>(&self, en: &'a str, ar: &'a str) -> &'a str {
        if self.en { en } else { ar }
    }
    fn dim(&self, x: i32) -> i32 {
        x * self.scale / 96
    }
    fn fg(&self) -> u32 {
        if self.light { 0x181b21 } else { 0xf4f5f7 }
    }
    fn muted(&self) -> u32 {
        if self.light { 0x565e69 } else { 0xb5bdc9 }
    }
    fn bg(&self) -> u32 {
        if self.light { 0xf3f5f8 } else { 0x1b1d21 }
    }
    fn card(&self) -> u32 {
        if self.light { 0xffffff } else { 0x272a2f }
    }
    fn box_at(&self, dc: HDC, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        unsafe {
            let brush = CreateSolidBrush(rgb(c));
            let old = SelectObject(dc, brush);
            let pen = SelectObject(dc, GetStockObject(NULL_PEN));
            RoundRect(
                dc,
                self.dim(x),
                self.dim(y),
                self.dim(x + w) + 1,
                self.dim(y + h) + 1,
                self.dim(r * 2),
                self.dim(r * 2),
            );
            SelectObject(dc, pen);
            SelectObject(dc, old);
            DeleteObject(brush);
        }
    }
    fn text(&self, dc: HDC, b: [i32; 4], s: &str, size: i32, bold: bool, color: u32, center: bool) {
        let [x, y, w, h] = b;
        unsafe {
            let font = CreateFontW(
                -self.dim(size),
                0,
                0,
                0,
                if bold { 600 } else { 400 },
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                wide(
                    if s.chars().any(|v| ('\u{e000}'..='\u{f8ff}').contains(&v)) {
                        "Segoe MDL2 Assets"
                    } else {
                        "Segoe UI"
                    },
                )
                .as_ptr(),
            );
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
                };
            DrawTextW(dc, wide(s).as_ptr(), -1, &mut rect, flags);
            SelectObject(dc, old);
            DeleteObject(font);
        }
    }
    fn btn(&mut self, dc: HDC, id: u32, b: [i32; 4], s: &str, on: bool) {
        let [x, y, w, h] = b;
        self.spots.push(Spot { x, y, w, h, id });
        let base = if self.light { 0xe6eaf0 } else { 0x34383f };
        let bg = if id == 89 {
            self.accent
        } else if on {
            mix(base, self.accent, 32)
        } else {
            base
        };
        let color = if id == 89 {
            if self.light { 0xffffff } else { 0x101216 }
        } else if id == 98 {
            if self.light { 0x90252b } else { 0xffb7ba }
        } else {
            self.fg()
        };
        if self.focus == id {
            self.box_at(dc, x - 2, y - 2, w + 4, h + 4, 11, self.accent);
        }
        self.box_at(
            dc,
            x,
            y,
            w,
            h,
            9,
            if self.hot == id {
                mix(bg, self.fg(), 10)
            } else {
                bg
            },
        );
        if on && id != 89 {
            self.box_at(dc, x + w / 2 - 12, y + h - 3, 24, 3, 1, self.accent)
        }
        self.text(
            dc,
            [x + 3, y, w - 6, h],
            s,
            if id == 99 { 22 } else { 14 },
            on,
            color,
            true,
        );
    }
    fn row(&mut self, dc: HDC, id: u32, y: i32, s: &str, on: bool) {
        self.box_at(
            dc,
            205,
            y,
            609,
            54,
            11,
            if self.hot == id {
                mix(self.card(), self.fg(), 5)
            } else {
                self.card()
            },
        );
        self.spots.push(Spot {
            x: 205,
            y,
            w: 609,
            h: 54,
            id,
        });
        if id == 20 {
            for i in 0..4 {
                self.box_at(
                    dc,
                    222 + (i % 2) * 10,
                    y + 18 + (i / 2) * 10,
                    8,
                    8,
                    0,
                    self.accent,
                )
            }
        }
        let offset = if id == 20 { 34 } else { 0 };
        self.text(
            dc,
            [222 + offset, y, 495 - offset, 54],
            s,
            15,
            false,
            self.fg(),
            false,
        );
        self.box_at(
            dc,
            750,
            y + 15,
            46,
            24,
            12,
            if on { self.accent } else { self.muted() },
        );
        self.box_at(
            dc,
            if on { 775 } else { 753 },
            y + 18,
            18,
            18,
            9,
            if self.light { 0xffffff } else { 0x15191f },
        );
    }
    fn choices(&mut self, dc: HDC, id: u32, y: i32, labels: &[&str], selected: u32) {
        let width = (609 - 6 * (labels.len() as i32 - 1)) / labels.len() as i32;
        for (i, s) in labels.iter().enumerate() {
            self.btn(
                dc,
                id + i as u32,
                [205 + (width + 6) * i as i32, y, width, 37],
                s,
                i as u32 == selected,
            )
        }
    }
    fn hint(&self, dc: HDC, y: i32, s: &str) {
        self.text(dc, [209, y, 601, 30], s, 14, false, self.muted(), false);
    }
    fn draw(&mut self, dc: HDC) {
        self.spots.clear();
        self.box_at(dc, 0, 0, WIDTH, HEIGHT, 0, self.bg());
        self.box_at(dc, 0, 0, 182, HEIGHT, 0, mix(self.bg(), self.card(), 56));
        self.box_at(dc, 17, 21, 33, 33, 10, mix(self.card(), self.accent, 40));
        for j in 0..2 {
            self.box_at(dc, 23 + j * 11, 31, 10, 9, 2, self.fg());
            self.box_at(dc, 27 + j * 11, 34, 3, 3, 1, self.bg());
        }
        self.box_at(dc, 23, 42, 21, 2, 1, self.fg());
        self.text(dc, [59, 18, 120, 40], "GameDock", 18, true, self.fg(), true);
        let names = if self.en {
            ["General", "Library", "Games", "Appearance", "About"]
        } else {
            ["عام", "المكتبة", "الألعاب", "المظهر", "عن التطبيق"]
        };
        for (i, label) in names.iter().enumerate() {
            let y = 82 + 50 * i as i32;
            let id = 1 + i as u32;
            self.spots.push(Spot {
                x: 10,
                y,
                w: 162,
                h: 43,
                id,
            });
            let sel = self.page == i as u32;
            if sel || self.hot == id || self.focus == id {
                self.box_at(
                    dc,
                    10,
                    y,
                    162,
                    43,
                    10,
                    mix(self.card(), self.accent, if sel { 22 } else { 11 }),
                );
            }
            if sel {
                self.box_at(dc, 10, y + 12, 4, 19, 2, self.accent);
            }
            self.text(
                dc,
                [17, y, 32, 43],
                ["\u{e713}", "\u{e8f1}", "\u{e7fc}", "\u{e790}", "\u{e946}"][i],
                17,
                false,
                if sel { self.accent } else { self.fg() },
                true,
            );
            self.text(dc, [54, y, 106, 43], label, 15, sel, self.fg(), false);
        }
        self.text(
            dc,
            [18, 535, 147, 34],
            "v1.14.1   ·   bakR",
            13,
            false,
            self.muted(),
            false,
        );
        self.text(
            dc,
            [205, 15, 390, 43],
            names[self.page as usize],
            25,
            true,
            self.fg(),
            false,
        );
        self.btn(
            dc,
            98,
            [625, 19, 144, 34],
            self.t("Exit GameDock", "خروج من التطبيق"),
            false,
        );
        self.btn(dc, 99, [780, 19, 34, 34], "×", false);
        match self.page {
            0 => {
                self.hint(dc, 66, self.t("Dock position", "موضع الشريط"));
                self.choices(
                    dc,
                    10,
                    99,
                    &if self.en {
                        ["Left", "Top", "Right", "Bottom"]
                    } else {
                        ["يسار", "أعلى", "يمين", "أسفل"]
                    },
                    setting("DockEdge", 3),
                );
                self.row(
                    dc,
                    20,
                    151,
                    self.t("Start with Windows", "التشغيل مع ويندوز"),
                    reg_string(bridge::RUN, "GameDock").is_some(),
                );
                self.row(
                    dc,
                    21,
                    212,
                    self.t("Always on top", "دائمًا في المقدمة"),
                    preference("AlwaysOnTop", false),
                );
                self.row(
                    dc,
                    22,
                    273,
                    self.t(
                        "Use the system tray instead of the dots",
                        "أيقونة بجانب الساعة بدل النقاط",
                    ),
                    preference("TrayAccess", false),
                );
                self.row(
                    dc,
                    23,
                    334,
                    self.t("Show in Alt + Tab", "إظهار في مبدّل النوافذ"),
                    preference("ShowInSwitcher", false),
                );
                let label = match reg_string(bridge::PREFS, "Display").as_deref() {
                    Some("all") => self.t("All displays", "كل الشاشات").to_owned(),
                    Some(s) if s != "primary" => s.into(),
                    _ => self.t("Primary display", "الشاشة الرئيسية").to_owned(),
                };
                self.btn(dc, 24, [205, 404, 301, 41], &format!("{label}   ▾"), false);
                self.btn(
                    dc,
                    25,
                    [514, 404, 300, 41],
                    self.t("Language   ·   English", "اللغة   ·   العربية"),
                    false,
                );
                self.hint(dc, 459, self.t("Visible games", "الألعاب الظاهرة"));
                self.btn(dc, 26, [205, 495, 90, 39], "−", false);
                self.text(
                    dc,
                    [300, 495, 420, 39],
                    &setting("VisibleCount", 12).to_string(),
                    18,
                    true,
                    self.fg(),
                    true,
                );
                self.btn(dc, 27, [724, 495, 90, 39], "+", false);
            }
            1 => {
                self.row(
                    dc,
                    30,
                    81,
                    self.t(
                        "Discover installed games automatically",
                        "اكتشاف الألعاب تلقائيًا",
                    ),
                    preference("AutomaticGames", true),
                );
                self.btn(
                    dc,
                    31,
                    [205, 151, 298, 42],
                    self.t("Add app or file", "إضافة تطبيق أو ملف"),
                    false,
                );
                self.btn(
                    dc,
                    32,
                    [512, 151, 302, 42],
                    self.t("Choose folder", "اختيار مجلد"),
                    false,
                );
                self.btn(
                    dc,
                    33,
                    [205, 205, 298, 42],
                    self.t("Restore hidden items", "إظهار العناصر المخفية"),
                    false,
                );
                self.btn(
                    dc,
                    34,
                    [512, 205, 302, 42],
                    self.t("Scan now", "إعادة الفحص"),
                    false,
                );
                self.hint(
                    dc,
                    268,
                    self.t(
                        "Drag icons to reorder them. Right-click an icon for more actions.",
                        "اسحب الأيقونات لترتيبها أو اضغط بالزر الأيمن لخيارات إضافية.",
                    ),
                );
                let folder =
                    std::fs::read_to_string(bridge::root().join("folder.txt")).unwrap_or_default();
                self.hint(dc, 304, folder.trim());
                for (i, name) in INVENTORY.lock().unwrap().iter().take(6).enumerate() {
                    self.text(
                        dc,
                        [214, 344 + i as i32 * 34, 586, 32],
                        name,
                        15,
                        false,
                        self.fg(),
                        false,
                    )
                }
            }
            2 => {
                self.row(
                    dc,
                    40,
                    80,
                    self.t(
                        "Game mode   ·   Hide the dock while playing",
                        "وضع اللعب   ·   إخفاء الشريط عند اللعب",
                    ),
                    preference("GameMode", true),
                );
                self.row(
                    dc,
                    41,
                    144,
                    self.t("FPS counter", "عدّاد الإطارات"),
                    preference("FpsEnabled", false),
                );
                self.choices(
                    dc,
                    42,
                    211,
                    &[
                        self.t("Top left", "أعلى اليسار"),
                        self.t("Top right", "أعلى اليمين"),
                    ],
                    setting("FpsCorner", 0),
                );
                self.hint(dc,257,self.t("Always visible, including video. Shows desktop frames when app data is unavailable.","يبقى ظاهرًا أثناء الفيديو. يعرض إطارات سطح المكتب عند غياب قراءة التطبيق."));
                self.btn(
                    dc,
                    44,
                    [205, 303, 609, 42],
                    self.t(
                        "Enable detailed FPS capture for this session",
                        "تفعيل القياس المفصل لهذه الجلسة",
                    ),
                    false,
                );
                self.hint(dc, 369, "Minecraft");
                self.btn(
                    dc,
                    45,
                    [205, 406, 300, 40],
                    self.t("Choose launcher", "اختر مشغّل اللعبة"),
                    false,
                );
                self.btn(
                    dc,
                    46,
                    [514, 406, 300, 40],
                    self.t("Automatic", "تلقائي"),
                    false,
                );
                self.row(
                    dc,
                    47,
                    460,
                    self.t(
                        "Prism Launcher   ·   Last profile",
                        "آخر ملف في Prism Launcher",
                    ),
                    preference("LastMinecraftProfile", false),
                );
            }
            3 => self.appearance(dc),
            _ => {
                self.text(
                    dc,
                    [205, 91, 609, 54],
                    "GameDock   1.14.1",
                    28,
                    true,
                    self.fg(),
                    false,
                );
                self.hint(
                    dc,
                    155,
                    self.t(
                        "A native Windows game dock by bakR",
                        "شريط ألعاب لويندوز من تطوير bakR",
                    ),
                );
                self.row(
                    dc,
                    90,
                    214,
                    self.t("Notify me about updates", "نبّهني عند توفر تحديث"),
                    preference("CheckUpdatesAtStartup", true),
                );
                self.btn(
                    dc,
                    91,
                    [205, 288, 298, 42],
                    self.t("Check for updates", "فحص التحديثات"),
                    true,
                );
                self.btn(
                    dc,
                    92,
                    [512, 288, 302, 42],
                    self.t("Releases", "الإصدارات"),
                    false,
                );
                self.btn(
                    dc,
                    93,
                    [205, 350, 609, 42],
                    self.t(
                        "Source code   ·   GPL-3.0",
                        "الشيفرة المصدرية   ·   GPL-3.0",
                    ),
                    false,
                );
            }
        }
        if !self.info.is_empty() {
            self.hint(dc, 552, &self.info)
        }
    }

    fn appearance(&mut self, dc: HDC) {
        let id = self.scene;
        let v = match id {
            1 => setting("ReefHabitat", 0).min(1),
            2 => setting("ForgeMetal", 0).min(2),
            _ => 0,
        };
        let p = setting(
            if id == 1 {
                "ReefPalette"
            } else {
                "ForgePalette"
            },
            0,
        )
        .min(2);
        self.box_at(dc, 205, 73, 609, 177, 15, self.card());
        self.box_at(dc, 217, 85, 585, 116, 11, mix(self.bg(), self.accent, 8));
        if id == 0 {
            let base = match setting("Theme", 3) {
                0 => 0x26282b,
                1 => 0xedeef1,
                2 => self.accent,
                _ => mix(self.card(), self.accent, 18),
            };
            self.box_at(dc, 250, 111, 518, 62, 18, base);
            self.text(
                dc,
                [258, 114, 50, 56],
                "···",
                23,
                true,
                if base == 0xedeef1 {
                    0x333333
                } else {
                    self.fg()
                },
                true,
            );
            self.box_at(dc, 310, 127, 2, 30, 0, self.muted());
            self.box_at(dc, 342, 139, 333, 5, 2, mix(base, self.muted(), 43));
        } else {
            let key = id * 100 + v * 10 + p;
            if self.preview.as_ref().is_none_or(|x| x.0 != key) {
                self.preview = themes::preview(id, v, p).map(|i| (key, i));
            }
            if let Some((_, im)) = &self.preview {
                let mut pixels = vec![mix(self.bg(), self.accent, 8); 585 * 116];
                if id == 1 {
                    for j in 0..116 {
                        for i in 0..585 {
                            pixels[(j * 585 + i) as usize] = im.at(i * 468 / 585, j * 78 / 116);
                        }
                    }
                    let count = setting("ReefDensity", 2).clamp(1, 3) as i32 * 2;
                    for n in 0..count {
                        let x = (self.tick * (1 + n % 2) + n * 585 / count + 80) % 630 - 45;
                        let y = 11 + (n * 41 + (self.tick / 6) % 15) % 70;
                        for j in 0..30 {
                            for i in 0..45 {
                                if !(0..585).contains(&(x + i)) {
                                    continue;
                                }
                                let c = im.at(
                                    (n * 4 + (self.tick / 2) % 4) % 12 * 39 + i * 39 / 45,
                                    78 + j * 24 / 30,
                                );
                                if c >> 24 > 100 {
                                    pixels[((j + y) * 585 + x + i) as usize] = c
                                }
                            }
                        }
                    }
                } else {
                    for n in 0..7 {
                        for j in 0..74 {
                            for i in 0..74 {
                                let c =
                                    im.at(i * 44 / 74 + if n == 3 { 44 } else { 0 }, j * 44 / 74);
                                if c >> 24 > 100 {
                                    pixels[((j + 21) * 585 + 22 + n * 78 + i) as usize] = c
                                }
                            }
                        }
                    }
                }
                bitmap(
                    dc,
                    self.dim(217),
                    self.dim(85),
                    self.dim(585),
                    self.dim(116),
                    585,
                    116,
                    &pixels,
                );
            }
        }
        let title = if id == 0 {
            self.t("Standard", "العادي").into()
        } else {
            format!(
                "{}   ·   {}",
                themes::TITLES[id as usize],
                themes::PRICES[id as usize]
            )
        };
        self.text(dc, [221, 205, 300, 38], &title, 17, true, self.fg(), false);
        self.text(
            dc,
            [647, 205, 150, 38],
            if setting("DockScene", 0) == id && self.owned[id as usize] {
                self.t("In use", "قيد الاستخدام")
            } else if self.owned[id as usize] {
                self.t("Available", "متاح")
            } else {
                self.t("Preview", "معاينة")
            },
            14,
            false,
            self.muted(),
            true,
        );
        self.choices(
            dc,
            50,
            SWITCH_Y,
            &[self.t("Standard", "العادي"), "AquaDrift", "Pixel Forge"],
            id,
        );
        if id == 0 {
            self.hint(dc, 316, self.t("Dock colour", "لون الشريط"));
            self.choices(
                dc,
                60,
                351,
                &[
                    self.t("Dark", "داكن"),
                    self.t("Light", "فاتح"),
                    self.t("Accent", "تمييز"),
                    "Windows",
                ],
                setting("Theme", 3),
            );
        } else {
            self.hint(
                dc,
                309,
                if id == 1 {
                    self.t("Habitat", "البيئة")
                } else {
                    self.t("Frame material", "خامة الإطار")
                },
            );
            if id == 1 {
                self.choices(
                    dc,
                    64,
                    340,
                    &[self.t("Ocean", "البحر"), self.t("River", "النهر")],
                    v,
                )
            } else {
                self.choices(
                    dc,
                    66,
                    340,
                    &[
                        self.t("Iron", "حديد"),
                        self.t("Bronze", "برونز"),
                        self.t("Obsidian", "أوبسيديان"),
                    ],
                    v,
                )
            }
            self.hint(dc, 380, self.t("Palette", "الألوان"));
            let names = match (id, self.en) {
                (1, true) => ["Lagoon", "Dusk", "Jade"],
                (1, false) => ["فيروزي", "الغسق", "يشم"],
                (_, true) => ["Silver", "Verdigris", "Amethyst"],
                _ => ["فضي", "زنجار", "جمشت"],
            };
            self.choices(dc, 70, 411, &names, p);
            if id == 1 {
                self.btn(
                    dc,
                    74,
                    [205, 460, 198, 35],
                    self.t("Motion", "الحركة"),
                    preference("ReefMotion", true),
                );
                self.btn(
                    dc,
                    75,
                    [410, 460, 198, 35],
                    self.t("Bubbles", "الفقاعات"),
                    preference("ReefBubbles", true),
                );
                self.btn(
                    dc,
                    76,
                    [615, 460, 199, 35],
                    &format!(
                        "{}    {}",
                        self.t("Density", "الكثافة"),
                        setting("ReefDensity", 2)
                    ),
                    false,
                );
            }
        }
        self.btn(
            dc,
            88,
            [205, 508, 296, 40],
            self.t("Import theme", "استيراد مظهر"),
            false,
        );
        let action = if self.owned[id as usize] {
            self.t("Apply theme", "تطبيق المظهر")
        } else {
            self.t("View on itch.io", "عرض على itch.io")
        };
        self.btn(dc, 89, [511, 508, 303, 40], action, true);
    }
    fn act(&mut self, h: HWND, id: u32) {
        use bridge::{PREFS, set};
        let flip = |name: &str, default: bool| set(name, (!preference(name, default)) as u32);
        self.info.clear();
        match id {
            1..=5 => {
                self.page = id - 1;
                self.focus = 0;
                self.hot = 0;
                return;
            }
            10..=13 => set("DockEdge", id - 10),
            20 => {
                if bridge::startup(reg_string(bridge::RUN, "GameDock").is_none()).is_err() {
                    self.info = "Unable to change startup preference".into()
                }
                return;
            }
            21 => flip("AlwaysOnTop", false),
            22 => flip("TrayAccess", false),
            23 => flip("ShowInSwitcher", false),
            24 => {
                self.screen = screens();
                let mut values = vec!["primary".into(), "all".into()];
                values.extend(self.screen.iter().map(|s| s.name.clone()));
                let old = reg_string(PREFS, "Display").unwrap_or_else(|| "primary".into());
                let next = (values.iter().position(|s| *s == old).unwrap_or(0) + 1) % values.len();
                bridge::string("Display", &values[next]);
            }
            25 => {
                flip("English", false);
                self.en = !self.en;
            }
            26 => set(
                "VisibleCount",
                setting("VisibleCount", 12).saturating_sub(1).max(1),
            ),
            27 => set(
                "VisibleCount",
                (setting("VisibleCount", 12).min(24) + 1).min(24),
            ),
            30 => {
                flip("AutomaticGames", true);
                post(RELOAD);
            }
            31 => {
                if let Some(p) = choose(h, false) {
                    if bridge::pin(&p).is_err() {
                        alert(h, "Could not create shortcut.")
                    }
                    post(RELOAD)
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
            33 => {
                bridge::put(r"Software\GameDock\Hidden", &bridge::order_key(), &[]);
                post(RELOAD);
                return;
            }
            34 => {
                post(RELOAD);
                self.info = self
                    .t("Scanning game folders…", "جاري فحص مجلدات الألعاب…")
                    .into();
                return;
            }
            40 => flip("GameMode", true),
            41 => flip("FpsEnabled", false),
            42..=43 => set("FpsCorner", id - 42),
            44 => {
                set("FpsEnabled", 1);
                if let Ok(path) = env::current_exe() {
                    unsafe {
                        ShellExecuteW(
                            h,
                            wide("runas").as_ptr(),
                            wide(&bridge::path(&path)).as_ptr(),
                            wide(&format!("--meter {}", std::process::id())).as_ptr(),
                            null(),
                            SW_HIDE,
                        );
                    }
                }
            }
            45 => {
                if let Some(p) = choose(h, false)
                    && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                {
                    bridge::put(
                        PREFS,
                        "MinecraftLauncher",
                        &["Minecraft".into(), bridge::path(&p)],
                    );
                    post(RELOAD)
                }
                return;
            }
            46 => {
                bridge::put(PREFS, "MinecraftLauncher", &[]);
                post(RELOAD);
                return;
            }
            47 => {
                flip("LastMinecraftProfile", false);
                post(RELOAD)
            }
            50..=52 => {
                self.scene = id - 50;
                return;
            }
            60..=63 => set("Theme", id - 60),
            64..=65 => set("ReefHabitat", id - 64),
            66..=68 => set("ForgeMetal", id - 66),
            70..=72 => set(
                if self.scene == 1 {
                    "ReefPalette"
                } else {
                    "ForgePalette"
                },
                id - 70,
            ),
            74 => flip("ReefMotion", true),
            75 => flip("ReefBubbles", true),
            76 => set("ReefDensity", setting("ReefDensity", 2) % 3 + 1),
            88 => {
                if let Some(p) = choose(h, true) {
                    if let Some(scene) = themes::import(&p) {
                        self.scene = scene;
                        self.owned[scene as usize] = true;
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
            89 => {
                if self.owned[self.scene as usize] {
                    set("DockScene", self.scene)
                } else {
                    url(themes::URL[self.scene as usize]);
                    return;
                }
            }
            90 => flip("CheckUpdatesAtStartup", true),
            91 => {
                self.info = self.t("Checking GitHub…", "جاري التحقق…").into();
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
}
pub static INVENTORY: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
pub fn changed() {
    let h = WINDOW.load(Ordering::Acquire);
    if !h.is_null() {
        unsafe {
            PostMessageW(h, WM_APP + 70, 0, 0);
        }
    }
}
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
    }
}

thread_local! {static UI:RefCell<Option<Ui>>=const{RefCell::new(None)};}
fn invalidate(h: HWND) {
    unsafe {
        InvalidateRect(h, null(), 0);
    }
}
fn sync_timer(h: HWND, u: &Ui) {
    unsafe {
        KillTimer(h, 7);
        if u.page == 3 && u.scene == 1 && preference("ReefMotion", true) && IsIconic(h) == 0 {
            SetTimer(h, 7, 80, None);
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
                PostQuitMessage(0);
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let out = BeginPaint(h, &mut ps);
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                let dc = CreateCompatibleDC(out);
                let bmp = CreateCompatibleBitmap(out, r.right, r.bottom);
                if !dc.is_null() && !bmp.is_null() {
                    let old = SelectObject(dc, bmp);
                    UI.with_borrow_mut(|u| {
                        if let Some(u) = u {
                            u.draw(dc);
                            BitBlt(out, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
                        }
                    });
                    SelectObject(dc, old);
                }
                DeleteObject(bmp);
                DeleteDC(dc);
                EndPaint(h, &ps);
                return 0;
            }
            WM_LBUTTONUP | WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_KEYDOWN | WM_TIMER
            | WM_THEMECHANGED | WM_SETTINGCHANGE | WM_SIZE | SELECT => {}
            x if x == WM_APP + 70 => {}
            _ => return DefWindowProcW(h, m, w, l),
        }
        let Some(mut ui) = UI.with_borrow_mut(|s| s.take()) else {
            return 0;
        };
        let x = (l as i16 as i32) * 96 / ui.scale;
        let y = ((l >> 16) as i16 as i32) * 96 / ui.scale;
        let hit = ui
            .spots
            .iter()
            .find(|b| b.contains(x, y))
            .map_or(0, |b| b.id);
        let mut redraw = true;
        match m {
            WM_LBUTTONDOWN if y < 66 && hit == 0 => {
                UI.with_borrow_mut(|s| *s = Some(ui));
                ReleaseCapture();
                SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                return 0;
            }
            WM_LBUTTONDOWN => {
                ui.focus = 0;
                SetCapture(h);
            }
            WM_LBUTTONUP => {
                ReleaseCapture();
                ui.act(h, hit);
                sync_timer(h, &ui);
            }
            WM_MOUSEMOVE => {
                redraw = ui.hot != hit;
                ui.hot = hit;
                if hit != 0 {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                }
            }
            WM_TIMER => ui.tick = (ui.tick + 1) % 6300,
            WM_KEYDOWN => match w as u16 {
                VK_ESCAPE => {
                    PostMessageW(h, WM_CLOSE, 0, 0);
                }
                VK_TAB | VK_DOWN | VK_UP if !ui.spots.is_empty() => {
                    let n = ui.spots.len();
                    let back = w as u16 == VK_UP || GetKeyState(VK_SHIFT as i32) < 0;
                    let idx = ui
                        .spots
                        .iter()
                        .position(|s| s.id == ui.focus)
                        .map_or(0, |i| if back { (i + n - 1) % n } else { (i + 1) % n });
                    ui.focus = ui.spots[idx].id;
                }
                VK_RETURN | VK_SPACE => {
                    ui.act(h, ui.focus);
                    sync_timer(h, &ui);
                }
                _ => (),
            },
            SELECT => {
                ui.page = (w as u32).min(4);
                sync_timer(h, &ui);
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED => ui.colours(),
            WM_SIZE => sync_timer(h, &ui),
            _ => {
                ui.info.clear();
                if ui.page == 3 {
                    ui.owned = [true, themes::load(1).is_some(), themes::load(2).is_some()]
                }
            }
        }
        UI.with_borrow_mut(|s| *s = Some(ui));
        if redraw {
            invalidate(h)
        }
        0
    }
}
pub fn open(page: u32) {
    if BUSY.swap(true, Ordering::AcqRel) {
        let h = WINDOW.load(Ordering::Acquire);
        if !h.is_null() {
            unsafe {
                PostMessageW(h, SELECT, page as usize, 0);
                ShowWindow(h, SW_RESTORE);
                SetForegroundWindow(h);
            }
        }
        return;
    }
    thread::spawn(move || unsafe {
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let module = GetModuleHandleW(null());
        let class = wide("GameDock.Settings.141");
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
        let mut r = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0);
        ui.scale = (GetDpiForSystem() as i32)
            .min((r.bottom - r.top - 18) * 96 / HEIGHT)
            .min((r.right - r.left - 18) * 96 / WIDTH)
            .max(48);
        let (width, height) = (ui.dim(WIDTH), ui.dim(HEIGHT));
        let dark = (!ui.light) as i32;
        UI.with_borrow_mut(|s| *s = Some(ui));
        let h = CreateWindowExW(
            WS_EX_APPWINDOW,
            class.as_ptr(),
            wide("GameDock").as_ptr(),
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
            let corner = 2i32;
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
pub fn check() {
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let mut ptr = null_mut();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: WIDTH,
                biHeight: -HEIGHT,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        assert!(!bmp.is_null());
        let prev = SelectObject(dc, bmp);
        let mut ui = Ui::new(0);
        for en in [true, false] {
            ui.en = en;
            for i in 0..7 {
                ui.page = [0, 1, 2, 3, 3, 3, 4][i];
                ui.scene = i.saturating_sub(3).min(2) as u32;
                ui.light = false;
                ui.draw(dc);
                GdiFlush();
                if ui.page == 3 {
                    assert_eq!(
                        ui.spots
                            .iter()
                            .filter(|b| (50..=52).contains(&b.id) && b.y == SWITCH_Y)
                            .count(),
                        3
                    );
                }
                let mut buf =
                    std::slice::from_raw_parts(ptr.cast::<u8>(), (WIDTH * HEIGHT * 4) as usize)
                        .to_vec();
                for p in buf.chunks_exact_mut(4) {
                    p.swap(0, 2);
                    p[3] = 255;
                }
                let mut enc = png::Encoder::new(
                    OpenOptions::new()
                        .create_new(true)
                        .write(true)
                        .open(format!("settings-{}-{i}.png", if en { "en" } else { "ar" }))
                        .unwrap(),
                    WIDTH as u32,
                    HEIGHT as u32,
                );
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header().unwrap().write_image_data(&buf).unwrap();
            }
        }
        SelectObject(dc, prev);
        DeleteObject(bmp);
        DeleteDC(dc);
    }
}
