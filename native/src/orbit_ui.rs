//! Live Black Hole previews and the Appearance editor. Preview input never
//! launches games or changes the active theme.
use super::*;
use crate::bar::orbit::{COLORS, HALOS, Live, Style};

pub(super) struct View {
    games: bridge::Library,
    pub(super) renderer: Live,
    style: Style,
    pointer: Option<POINT>,
    last_x: i32,
    animate: bool,
}
fn games() -> bridge::Library {
    let mut d = bridge::Library::default();
    for g in position::games().into_iter().skip(1) {
        d.games.push(bridge::Entry {
            image: g.icon,
            name: g.name,
            ..Default::default()
        })
    }
    if d.games.is_empty() {
        // Small original pixel glyphs keep an empty library's store useful.
        for (id, shape) in [
            [0x18, 0x3c, 0x7e, 0xff, 0x18, 0x18, 0x3c, 0x7e],
            [0x3c, 0x7e, 0xdb, 0xff, 0xff, 0xa5, 0x81, 0x00],
            [0x66, 0xff, 0xff, 0xff, 0x7e, 0x3c, 0x18, 0x00],
            [0x18, 0x3c, 0x7e, 0xff, 0xff, 0x7e, 0x3c, 0x18],
            [0x00, 0x3c, 0x7e, 0x7c, 0x70, 0x7c, 0x3e, 0x00],
            [0x18, 0x3c, 0x3c, 0x5a, 0x7e, 0xff, 0x42, 0x18],
            [0x00, 0x7e, 0xdb, 0x81, 0x81, 0xdb, 0x7e, 0x00],
            [0x08, 0x18, 0x38, 0x7e, 0x1c, 0x18, 0x10, 0x00],
            [0x24, 0x24, 0x7e, 0xdb, 0xff, 0x3c, 0x24, 0x42],
        ]
        .iter()
        .enumerate()
        {
            let mut image = vec![0; 4096];
            for y in 0..32 {
                for x in 0..32 {
                    if shape[y / 4] & (128 >> (x / 4)) != 0 {
                        let color = mix(COLORS[id % 5], 0xffffff, 50 - y as u32);
                        let pos = (32 * y + x) * 4;
                        image[pos..pos + 4].copy_from_slice(&(color | 0xff000000).to_le_bytes());
                    }
                }
            }
            d.games.push(bridge::Entry {
                image,
                ..Default::default()
            });
        }
    }
    d
}
impl Ui {
    pub(super) fn orbit_open(&self) -> bool {
        self.page == 3 && self.scene == 3 && !self.store
    }
    pub(super) fn orbit_editor(&self) -> bool {
        self.orbit_open() && self.orbit_tab.is_some() && self.preview_row.is_none() && self.owned[3]
    }
    pub(super) fn orbit_rect(&self) -> RECT {
        let (y, height) = if self.orbit_editor() {
            (77, 169)
        } else if self.preview_row.is_some() {
            (136, 146)
        } else {
            (213, 116)
        };
        let left = self.dim(self.x(222, 586));
        let top = self.dim(y);
        RECT {
            left,
            top,
            right: left + self.dim(586),
            bottom: top + self.dim(height),
        }
    }
    pub(super) fn orbit_pixels(&mut self, w: i32, h: i32) -> Vec<u32> {
        let bg = 0xff090a11;
        let width = (h * 568 / 190).min(w);
        let sample = w < 586;
        let owned = self.owned[3];
        let view = self.orbit_view.get_or_insert_with(|| {
            Box::new({
                let pack = if owned {
                    match themes::load(3) {
                        Some(themes::Skin::Orbit(p)) => Some(p),
                        _ => None,
                    }
                } else {
                    None
                };
                let style = if owned {
                    Style::load()
                } else {
                    Style::default()
                };
                let games = games();
                let renderer = Live::new(style, games.games.len(), width, pack);
                View {
                    games,
                    renderer,
                    style,
                    pointer: None,
                    last_x: 0,
                    animate: bar::animations(),
                }
            })
        });
        view.renderer
            .update(view.style, view.games.games.len(), width);
        view.renderer
            .step(&view.games, view.pointer, view.animate, false);
        let (pixels, src_w, src_h) = view.renderer.frame();
        let mut buf = vec![bg; (w * h) as usize];
        for y in 0..src_h.min(h) {
            let start = (y * w + (w - src_w) / 2) as usize;
            for (x, p) in buf[start..start + src_w as usize].iter_mut().enumerate() {
                *p = bar::over(pixels[(y * src_w) as usize + x], bg);
            }
        }
        if !sample {
            let card = self.card();
            preview_corners(w, h, |i, coverage| {
                buf[i] = 0xff000000 | mix(card, buf[i], coverage)
            });
        }
        buf
    }
    pub(super) fn orbit_pointer(&mut self, x: i32, y: i32) {
        let r = self.orbit_rect();
        let Some(v) = &mut self.orbit_view else {
            return;
        };
        let (_, w, h) = v.renderer.frame();
        let dx = self.scale * x / 96 - r.left;
        let dy = self.scale * y / 96 - r.top;
        v.pointer = if dx >= 0 && dx < r.right - r.left && dy >= 0 && dy < r.bottom - r.top {
            Some(POINT {
                x: dx * 586 / (r.right - r.left) - (586 - w) / 2,
                y: dy * h / (r.bottom - r.top),
            })
        } else {
            None
        };
        if self.down == 606 && v.last_x != x && x >= 0 {
            v.renderer.spin((v.last_x - x) as f64 / 70.);
        }
        v.last_x = x;
    }
    pub(super) fn orbit_spin(&mut self, steps: f64) {
        if let Some(v) = &mut self.orbit_view {
            v.renderer.spin(steps)
        }
    }
    pub(super) fn orbit_actions(&mut self, id: u32) {
        if id == 604 || id == 605 {
            self.orbit_spin(if id == 604 { -1. } else { 1. });
            return;
        }
        if self.preview_row.is_some() || !self.owned[3] || self.active() != 3 {
            return;
        }
        if id == 601 {
            self.orbit_tab = Some(0);
            self.focus = 0;
            self.offset = 0;
            return;
        }
        if !self.orbit_editor() {
            return;
        }
        let Some(view) = &mut self.orbit_view else {
            return;
        };
        let s = &mut view.style;
        let old = *s;
        let v = (id % 10) as usize;
        match id - 600 {
            3 => {
                let count = s.visible;
                *s = Style::default();
                s.visible = count;
            }
            10..=13 => self.orbit_tab = Some(v),

            20..=24 => s.palette = v,
            30..=34 => s.halo = v,
            40..=44 => s.glow = v,
            50..=52 => s.grain = v,
            60..=62 => {
                s.motion = v > 0;
                s.drift = v == 2
            }
            70..=74 => s.speed = v,
            80..=81 => s.reverse = v == 1,
            90..=93 => {
                s.trails = v & 1 != 0;
                s.sparks = v & 2 != 0
            }
            100..=104 => s.tilt = v,
            110..=114 => s.depth = v,
            120..=124 => s.icons = v,
            130..=133 => s.density = v,
            140..=144 => s.scale = v,
            150..=151 => s.top = v == 0,
            160..=162 => s.side = v,
            170 => {
                self.orbit_tab = None;
                self.page = 0;
                self.open_subpage(Subpage::Home);
                self.offset = 0;
                self.focus = 0;
                return;
            }
            _ => return,
        }
        if *s != old {
            s.save();
            post(APPLY)
        }
    }
    pub(super) fn orbit_custom(&mut self, dc: HDC) {
        self.start = 74;
        self.limit = 0;
        self.offset = 0;
        self.box_at(dc, X, 73, W, 177, 14, self.card());
        self.preview(dc);
        self.spot(606, [222, 77, 586, 169]);
        self.btn(
            dc,
            604,
            [if self.en { 222 } else { 770 }, 531, 38, 32],
            "",
            false,
        );
        self.btn(
            dc,
            605,
            [if self.en { 770 } else { 222 }, 531, 38, 32],
            "",
            false,
        );
        self.btn(
            dc,
            603,
            [515, 22, 81, 34],
            self.t("Reset", "إعادة ضبط"),
            false,
        );
        let s = self.orbit_view.as_ref().unwrap().style;
        let en = self.en;
        let t = |a: &'static str, b: &'static str| if en { a } else { b };
        let tab = self.orbit_tab.unwrap_or(0);
        let u = self;
        let accent = u.accent;
        u.accent = s.accent();
        for (i, title) in [
            t("Colour", "الألوان"),
            t("Motion", "الحركة"),
            t("Orbit", "المدار"),
            t("Placement", "الموضع"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 212 + i as i32 * 151;
            let on = i == tab;
            let id = 610 + i as u32;
            let rect = [x, 255, 151, 44];
            u.spot(id, rect);
            if u.hot == id {
                u.box_at(dc, x + 6, 258, 139, 36, 10, 0x202127)
            }
            u.text(
                dc,
                rect,
                title,
                16,
                on,
                if on { u.accent } else { u.fg() },
                true,
            );
            if on {
                u.box_at(dc, x + 41, 297, 69, 3, 2, u.accent)
            }
        }
        let sizes = [
            t("Tiny", "مصغّر"),
            t("Small", "صغير"),
            t("Medium", "متوسط"),
            t("Large", "كبير"),
            t("Max", "الأكبر"),
        ];
        match tab {
            0 => {
                choose(
                    u,
                    dc,
                    0,
                    t("Disk", "القرص"),
                    2,
                    s.palette,
                    &[
                        t("Solar", "شمسي"),
                        t("Iris", "بنفسجي"),
                        t("Ice", "جليدي"),
                        t("Ruby", "ياقوتي"),
                        t("Jade", "يشمي"),
                    ],
                    &COLORS,
                );
                choose(
                    u,
                    dc,
                    1,
                    t("Light trails", "خيوط الضوء"),
                    3,
                    s.halo,
                    &[
                        t("Moon", "قمري"),
                        t("Gold", "ذهبي"),
                        t("Lilac", "ليلكي"),
                        t("Mint", "نعناعي"),
                        t("Pearl", "لؤلؤي"),
                    ],
                    &HALOS,
                );
                choose(
                    u,
                    dc,
                    2,
                    t("Glow", "التوهّج"),
                    4,
                    s.glow,
                    &[
                        t("Faint", "خافت"),
                        t("Soft", "ناعم"),
                        t("Warm", "معتدل"),
                        t("Bright", "ساطع"),
                        t("Blaze", "متّقد"),
                    ],
                    &[],
                );
                choose(
                    u,
                    dc,
                    3,
                    t("Pixel detail", "تفاصيل البكسل"),
                    5,
                    s.grain,
                    &[
                        t("Fine", "دقيق"),
                        t("Classic", "كلاسيكي"),
                        t("Chunky", "بارز"),
                    ],
                    &[],
                );
            }
            1 => {
                choose(
                    u,
                    dc,
                    0,
                    t("Idle motion", "الحركة التلقائية"),
                    6,
                    if s.motion { 1 + s.drift as usize } else { 0 },
                    &[
                        t("Still", "ثابت"),
                        t("Disk only", "القرص فقط"),
                        t("Disk and icons", "القرص والأيقونات"),
                    ],
                    &[],
                );
                choose(
                    u,
                    dc,
                    1,
                    t("Orbit speed", "سرعة الدوران"),
                    7,
                    s.speed,
                    &[
                        t("Gentle", "هادئة"),
                        t("Slow", "بطيئة"),
                        t("Normal", "عادية"),
                        t("Fast", "سريعة"),
                        t("Rapid", "خاطفة"),
                    ],
                    &[],
                );
                choose(
                    u,
                    dc,
                    2,
                    t("Direction", "الاتجاه"),
                    8,
                    s.reverse as usize,
                    &[t("Forward", "للأمام"), t("Reverse", "للعكس")],
                    &[],
                );
                choose(
                    u,
                    dc,
                    3,
                    t("Effects", "المؤثرات"),
                    9,
                    s.trails as usize + s.sparks as usize * 2,
                    &[
                        t("None", "بدون"),
                        t("Trails", "خيوط"),
                        t("Sparks", "شرر"),
                        t("Both", "كلاهما"),
                    ],
                    &[],
                );
            }
            2 => {
                choose(
                    u,
                    dc,
                    0,
                    t("Tilt", "الميل"),
                    10,
                    s.tilt,
                    &[
                        t("Left", "يسار"),
                        t("Level", "أفقي"),
                        t("Subtle", "خفيف"),
                        t("Classic", "كلاسيكي"),
                        t("Steep", "حاد"),
                    ],
                    &[],
                );
                choose(
                    u,
                    dc,
                    1,
                    t("Depth", "العمق"),
                    11,
                    s.depth,
                    &[
                        t("Flat", "مسطّح"),
                        t("Low", "قليل"),
                        t("Medium", "متوسط"),
                        t("Deep", "عميق"),
                        t("Max", "الأعمق"),
                    ],
                    &[],
                );
                choose(
                    u,
                    dc,
                    2,
                    t("Icon size", "حجم الأيقونات"),
                    12,
                    s.icons,
                    &sizes,
                    &[],
                );
                choose(
                    u,
                    dc,
                    3,
                    t("Spacing", "التباعد"),
                    13,
                    s.density,
                    &[
                        t("Wide", "واسع"),
                        t("Regular", "عادي"),
                        t("Close", "متقارب"),
                        t("Tight", "ضيق"),
                    ],
                    &[],
                );
            }
            _ => {
                choose(
                    u,
                    dc,
                    0,
                    t("Dock size", "حجم الشريط"),
                    14,
                    s.scale,
                    &sizes,
                    &[],
                );
                choose(
                    u,
                    dc,
                    1,
                    t("Screen edge", "حافة الشاشة"),
                    15,
                    (!s.top) as usize,
                    &[t("Top", "الأعلى"), t("Bottom", "الأسفل")],
                    &[],
                );
                choose(
                    u,
                    dc,
                    2,
                    t("Alignment", "المحاذاة"),
                    16,
                    s.side,
                    &[t("Left", "يسار"), t("Centre", "وسط"), t("Right", "يمين")],
                    &[],
                );
                u.btn(
                    dc,
                    770,
                    [X, 486, W, 43],
                    t(
                        "Choose displays in General",
                        "اختيار الشاشات في الإعدادات العامة",
                    ),
                    false,
                );
            }
        }
        u.text(
            dc,
            [267, 532, 496, 28],
            t(
                "Scroll or drag to spin · Changes save automatically",
                "مرّر أو اسحب للتدوير · تُحفظ التغييرات تلقائيًا",
            ),
            13,
            false,
            u.muted(),
            true,
        );
        u.accent = accent;
    }
}
fn choose(
    u: &mut Ui,
    dc: HDC,
    row: i32,
    label: &str,
    group: u32,
    choice: usize,
    labels: &[&str],
    colors: &[u32],
) {
    let y = 309 + row * 57;
    u.box_at(dc, X, y, W, 49, 11, u.card());
    u.text(dc, [223, y, 125, 49], label, 14, true, u.fg(), false);
    let n = labels.len() as i32;
    for (i, &text) in labels.iter().enumerate() {
        let id = 600 + group * 10 + i as u32;
        let on = choice == i;
        let x = 350 + 465 * i as i32 / n;
        let w = 350 + 465 * (i as i32 + 1) / n - x - 3;
        let rect = [x, y + 6, w, 37];
        let tint = colors.get(i).copied().unwrap_or(u.accent);
        let fill = if on {
            mix(0x202128, tint, 18)
        } else if u.hot == id {
            0x33353e
        } else {
            0x14151b
        };
        u.spot(id, rect);
        if on {
            u.box_at(dc, x, y + 6, w, 37, 9, mix(fill, tint, 68));
        }
        u.box_at(dc, x + 1, y + 7, w - 2, 35, 8, u.tile_fill(id, fill));
        let sw = if colors.is_empty() { 0 } else { 21 };
        if sw != 0 {
            u.box_at(dc, x + 7, y + 18, 13, 13, 8, tint)
        }
        u.text(
            dc,
            [x + sw, y + 6, w - sw, 37],
            text,
            13,
            on,
            if on || u.hot == id { u.fg() } else { 0xc1c2ca },
            true,
        );
    }
}
#[derive(Default)]
pub struct DockSurface(Option<PanelSurface>);
impl DockSurface {
    pub fn show(&mut self, hwnd: HWND, w: i32, h: i32, src: &[u32]) -> bool {
        if !self.0.as_ref().is_some_and(|p| (p.w, p.h) == (w, h)) {
            self.0 = PanelSurface::new(w, h)
        }
        let Some(p) = &self.0 else { return false };
        if src.len() != (p.w * p.h) as usize {
            return false;
        }
        unsafe { std::ptr::copy_nonoverlapping(src.as_ptr(), p.pixels, src.len()) }
        p.show(hwnd, None)
    }
}
