//! Settings for real display backlights. Only the worker communicates with hardware.
use super::*;

const ALL: u32 = 500;
const HERO: i32 = 142;
const PRESETS: [u32; 4] = [25, 50, 75, 100];

// Line metrics include ascenders, bearings and space below the baseline. Trim
// those once per label and pixel size so even "1" has a centred silhouette.
pub(super) struct Number {
    label: String,
    size: i32,
    mask: image::GrayImage,
}
impl Number {
    fn raster(label: &str, size: i32, font: HFONT) -> Option<Self> {
        let text = wide(label);
        let surface = PanelSurface::new(size * text.len() as i32, size * 2)?;
        let (w, h) = (surface.w, surface.h);
        let pixels = unsafe {
            std::ptr::write_bytes(surface.pixels, 0, (w * h) as usize);
            let prev = SelectObject(surface.dc, font);
            SetBkMode(surface.dc, TRANSPARENT as i32);
            SetTextColor(surface.dc, 0xffffff);
            TextOutW(surface.dc, 0, 0, text.as_ptr(), text.len() as i32 - 1);
            SelectObject(surface.dc, prev);
            GdiFlush();
            std::slice::from_raw_parts(surface.pixels, (w * h) as usize)
        };
        let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
        let alpha = image::GrayImage::from_fn(w as u32, h as u32, |x, y| {
            let (x, y) = (x as i32, y as i32);
            let [blue, green, red, _] = pixels[(y * w + x) as usize].to_le_bytes();
            let a = ((blue as u32 + 2 * green as u32 + red as u32) / 4) as u8;
            if a >= 32 {
                l = l.min(x);
                t = t.min(y);
                r = r.max(x + 1);
                b = b.max(y + 1);
            }
            image::Luma([a])
        });
        if l >= r || t >= b {
            return None;
        }
        let mask =
            image::imageops::crop_imm(&alpha, l as u32, t as u32, (r - l) as u32, (b - t) as u32)
                .to_image();
        Some(Self {
            label: label.into(),
            size,
            mask,
        })
    }
}
fn track(id: u32) -> (i32, i32) {
    if id == ALL {
        (X + 54, W - 108)
    } else {
        (X + 260, W - 352)
    }
}
const FIRST: u32 = ALL + 1;
const END: u32 = 899;

pub(super) fn slider(id: u32) -> bool {
    (ALL..=END).contains(&id)
}

fn value_at(id: u32, en: bool, x: i32) -> u32 {
    let p = if en { x } else { WIDTH - x };
    let (left, span) = track(id);
    (((p - left).clamp(0, span) * 100 + span / 2) / span) as u32
}
impl Ui {
    pub(super) fn adjust_light(&mut self, id: u32, x: i32) {
        self.stop_light();
        self.apply_light(id, value_at(id, self.en, x))
    }
    pub(super) fn step_light(&mut self, id: u32, key: u16) {
        let Some((raw, _)) = self.read_level(id) else {
            return;
        };
        let value = match key {
            VK_HOME => 0,
            VK_END => 100,
            VK_UP => (raw + 1).min(100),
            VK_DOWN => raw.saturating_sub(1),
            _ if (key == VK_RIGHT) == self.en => (raw + 1).min(100),
            _ => raw.saturating_sub(1),
        };
        self.stop_light();
        self.apply_light(id, value);
    }
    fn read_level(&self, id: u32) -> Option<(u32, bool)> {
        if id == ALL {
            let mut levels = self.displays.iter().filter_map(|m| m.percent);
            let first = levels.next()?;
            let (mut sum, mut count, mut varied) = (first, 1, false);
            for next in levels {
                sum += next;
                count += 1;
                varied |= first != next
            }
            return Some(((sum + count / 2) / count, varied));
        }
        let level = self
            .displays
            .get(id.checked_sub(FIRST)? as usize)?
            .percent?;
        Some((level, false))
    }
    fn apply_light(&mut self, id: u32, value: u32) {
        for (i, m) in self.displays.iter_mut().enumerate() {
            if (id == ALL || id == FIRST + i as u32)
                && m.percent.is_some()
                && (m.failed || m.percent != Some(value))
            {
                brightness::set(&m.id, value);
                m.percent = Some(value);
                m.failed = false;
                m.busy = true;
            }
        }
    }
    pub(super) fn light_preset(&mut self, id: u32) {
        let Some((current, _)) = self.read_level(ALL) else {
            return;
        };
        let Some(&value) = PRESETS.get(id.wrapping_sub(171) as usize) else {
            return;
        };
        self.glide_light(self.light_level(current), value);
        // Only the final target goes to the worker. Interpolation is strictly visual.
        self.apply_light(ALL, value);
    }
    fn brightness_track(&mut self, dc: HDC, id: u32, mid: i32, level: u32, tone: u32) {
        let (left, span) = track(id);
        let focus = self.focus == id;
        let heat = if focus || self.down == id {
            100
        } else {
            self.hover(id)
        };
        let n = (level.min(100) as i32 * span + 50) / 100;
        self.spot(id, [left - 14, mid - 19, span + 28, 38]);
        let thumb = left + n;
        let r = if id == ALL { 4 } else { 3 };
        self.box_at(
            dc,
            left,
            mid - r,
            span,
            2 * r,
            r,
            if id == ALL { 0x46536d } else { 0x394252 },
        );
        self.box_at(dc, left, mid - r, n, 2 * r, r, tone);
        let radius = if self.down == id {
            8
        } else {
            (if id == ALL { 10 } else { 8 }) + (heat / 50) as i32
        };
        if heat > 0 {
            let a = radius + 4;
            self.box_at(
                dc,
                thumb - a,
                mid - a,
                2 * a,
                2 * a,
                a,
                mix(0x263244, tone, heat * 33 / 100),
            );
        }
        self.box_at(
            dc,
            thumb - radius,
            mid - radius,
            2 * radius,
            2 * radius,
            radius,
            0xf8faff,
        );
        let a = radius - 4;
        self.box_at(
            dc,
            thumb - a,
            mid - a,
            2 * a,
            2 * a,
            a,
            if focus { 0x245280 } else { tone },
        );
    }
    fn master(&mut self, dc: HDC, y: i32, total: usize, pct: u32, mixed: bool) -> i32 {
        let shown = self.light_level(pct);
        if self
            .daylight
            .as_ref()
            .is_none_or(|(v, en, _)| *v != shown || *en != self.en)
        {
            self.daylight = Some((shown, self.en, landscape(shown, self.en, self.bg())));
        }
        let single;
        let heading = if total > 1 {
            self.t("All displays", "كل الشاشات")
        } else {
            let display = self.displays.iter().find(|d| d.percent.is_some()).unwrap();
            single = format!("{} · {}", display.number, display.name);
            &single
        };
        bitmap(
            dc,
            self.dim(self.x(X, W)),
            self.dim(y),
            self.dim(W),
            self.dim(HERO),
            W,
            HERO,
            &self.daylight.as_ref().unwrap().2,
        );
        self.text(
            dc,
            [X + 21, y + 13, 279, 25],
            heading,
            15,
            true,
            0xe6efff,
            false,
        );
        let number = format!("{shown}%");
        self.text(
            dc,
            [X + 19, y + 36, 119, 51],
            &number,
            38,
            true,
            0xffffff,
            false,
        );
        let failed = self
            .displays
            .iter()
            .any(|m| m.failed && m.percent.is_some());
        let busy = self.displays.iter().any(|m| m.busy && m.percent.is_some());
        let label = if failed {
            self.t("Not saved", "لم يُحفظ")
        } else if mixed {
            self.t("Average", "المتوسط")
        } else if busy {
            self.t("Adjusting…", "جارٍ الضبط…")
        } else {
            ""
        };
        self.text(
            dc,
            [X + 136, y + 46, 148, 33],
            label,
            14,
            false,
            if failed { 0xffb69a } else { 0xccdefe },
            false,
        );
        let mid = y + HERO - 28;
        let tone = mix(0x94b2ff, 0xffda92, shown);
        self.text(
            dc,
            [X + 13, mid - 17, 24, 34],
            "\u{e708}",
            15,
            false,
            0xdce8ff,
            true,
        );
        self.text(
            dc,
            [X + W - 37, mid - 17, 24, 34],
            "\u{e706}",
            18,
            false,
            0xffde9d,
            true,
        );
        self.brightness_track(dc, ALL, mid, shown, tone);
        for (i, value) in PRESETS.iter().enumerate() {
            let cmd = 171 + i as u32;
            let x = X + i as i32 * 155;
            let top = y + HERO + 10;
            let color = [0xadb9ff, 0x91cfff, 0xffce85, 0xffaf77][i];
            let on = !mixed && *value == pct && !failed;
            let base = mix(
                self.card(),
                color,
                if on { 17 } else { self.hover(cmd) * 9 / 100 },
            );
            self.tile(dc, cmd, [x, top, 147, 40], false, base);
            self.text(
                dc,
                [x + 26, top, 25, 40],
                ["\u{e708}", "\u{e793}", "\u{e706}", "\u{e706}"][i],
                if i == 3 { 20 } else { 15 },
                false,
                color,
                true,
            );
            self.text(
                dc,
                [x + 51, top, 73, 40],
                &format!("{value}%"),
                15,
                true,
                if on { color } else { self.fg() },
                true,
            );
            if on {
                self.box_at(dc, x + 56, top + 37, 35, 3, 1, color)
            }
        }
        y + HERO + 50
    }
    fn monitor(&mut self, dc: HDC, index: usize, y: i32, base: u32, ink: u32) {
        let label = &self.displays[index].number;
        let x = X + 18;
        self.box_at(dc, x, y, 32, 22, 4, ink);
        self.box_at(dc, x + 2, y + 2, 28, 18, 2, base);
        self.box_at(dc, x + 10, y + 25, 12, 2, 1, ink);
        let size = self.dim(if label.len() >= 4 { 10 } else { 13 });
        let number = if let Some(found) = self
            .display_numbers
            .iter()
            .find(|n| n.size == size && n.label == *label)
        {
            found
        } else {
            let Some(mut n) = Number::raster(label, size, self.resources.font(size, false, true))
            else {
                self.text(dc, [x + 2, y + 2, 28, 18], label, 12, true, ink, true);
                return;
            };
            let max_width = self.dim(24) as u32;
            if n.mask.width() > max_width {
                n.mask = image::imageops::resize(
                    &n.mask,
                    max_width,
                    n.mask.height(),
                    image::imageops::FilterType::Triangle,
                );
            }
            self.display_numbers.push(n);
            self.display_numbers.last().unwrap()
        };
        let (w, h) = (number.mask.width() as i32, number.mask.height() as i32);
        let left = self.x(x, 32);
        let px = (self.dim(left) + self.dim(left + 32) - w + 1) / 2;
        let py = (self.dim(y) + self.dim(y + 22) - h + 1) / 2;
        let pixels: Vec<_> = number
            .mask
            .as_raw()
            .iter()
            .map(|&a| 0xff000000 | mix(base, ink, (a as u32 * 100 + 127) / 255))
            .collect();
        bitmap(dc, px, py, w, h, w, h, &pixels);
    }
    fn light_card(&mut self, dc: HDC, id: u32, y: i32) -> i32 {
        let index = (id - FIRST) as usize;
        let h = 62;
        let base = mix(self.card(), self.accent, self.hover(id) * 7 / 100);
        self.box_at(dc, X, y, W, h, 12, base);
        let ink = if self.displays[index].percent.is_some() {
            self.accent
        } else {
            self.rail()
        };
        self.monitor(dc, index, y + 17, base, ink);
        let m = &self.displays[index];
        if let Some(level) = m.percent {
            let status = if m.failed {
                self.t("Not saved", "لم يُحفظ")
            } else if m.busy {
                self.t("Adjusting…", "جارٍ الضبط…")
            } else {
                ""
            };
            self.text(
                dc,
                [X + 65, y + if status.is_empty() { 0 } else { -10 }, 176, h],
                &m.name,
                14,
                true,
                self.fg(),
                false,
            );
            self.text(
                dc,
                [X + 65, y + 34, 170, 24],
                status,
                12,
                false,
                if m.failed { 0xffbd86 } else { self.muted() },
                false,
            );
            self.text(
                dc,
                [X + W - 74, y, 68, h],
                &format!("{level}%"),
                15,
                true,
                self.fg(),
                true,
            );
            self.brightness_track(dc, id, y + h / 2, level, self.accent);
        } else {
            self.text(
                dc,
                [X + 65, y + 8, W - 80, 24],
                &m.name,
                14,
                true,
                self.fg(),
                false,
            );
            let help = if m.busy {
                self.t("Reading brightness…", "جارٍ قراءة السطوع…")
            } else if m.failed {
                self.t(
                    "Check the connection and refresh.",
                    "تحقّق من الاتصال ثم أعد الفحص.",
                )
            } else {
                self.t(
                    "Unavailable. Check DDC/CI in the display menu.",
                    "التحكّم غير متاح. تحقّق من تفعيل DDC/CI في قائمة الشاشة.",
                )
            };
            self.text(
                dc,
                [X + 65, y + 32, W - 80, 25],
                help,
                13,
                false,
                self.muted(),
                false,
            );
        }
        y + h
    }
    pub(super) fn brightness_page(&mut self, dc: HDC) -> i32 {
        let mut y = 77 - self.offset;
        if self.displays.is_empty() {
            let scan = brightness::scanning();
            self.box_at(dc, X, y, W, 142, 14, self.card());
            self.text(
                dc,
                [X, y + 22, W, 42],
                "\u{e7f4}",
                30,
                false,
                self.accent,
                true,
            );
            self.text(
                dc,
                [X, y + 72, W, 27],
                if scan {
                    self.t("Looking for displays…", "جارٍ البحث عن الشاشات…")
                } else {
                    self.t(
                        "No displays found. Check your connection and refresh.",
                        "لم يُعثر على شاشة. تحقّق من الاتصال ثم أعد الفحص.",
                    )
                },
                15,
                true,
                self.fg(),
                true,
            );
            return y + 142;
        }
        let count = self.displays.iter().filter(|m| m.percent.is_some()).count();
        if let Some((pct, mixed)) = self.read_level(ALL) {
            y = self.master(dc, y, count, pct, mixed) + 14;
        }
        if count != 1 || self.displays.len() > 1 {
            self.text(
                dc,
                [X + 2, y, W - 8, 24],
                if count == 1 {
                    self.t("Other displays", "شاشات أخرى")
                } else {
                    self.t("Connected displays", "الشاشات المتصلة")
                },
                14,
                true,
                self.fg(),
                false,
            );
            y += 31;
            for i in 0..self.displays.len().min((END - FIRST + 1) as usize) {
                if count == 1 && self.displays[i].percent.is_some() {
                    continue;
                }
                y = self.light_card(dc, FIRST + i as u32, y) + 8;
            }
        }
        if count > 0 {
            self.text(
                dc,
                [X + 1, y, 24, 35],
                "\u{e946}",
                14,
                false,
                self.muted(),
                true,
            );
            self.text(
                dc,
                [X + 30, y, W - 33, 35],
                if this_build_starts_with_windows() {
                    self.t(
                        "Saved levels return at sign-in and when displays reconnect.",
                        "يُستعاد السطوع عند تسجيل الدخول أو إعادة توصيل الشاشات.",
                    )
                } else {
                    self.t(
                        "To restore brightness at sign-in, enable Start with Windows in General.",
                        "لاستعادة السطوع عند تسجيل الدخول، فعّل «تشغيل مع ويندوز» في «عام».",
                    )
                },
                13,
                false,
                self.muted(),
                false,
            );
            y += 35;
        }
        y
    }
}

// A tiny day/night panorama, rasterized only when the displayed percentage changes.
fn landscape(level: u32, en: bool, back: u32) -> Vec<u32> {
    let mut out = vec![0xff171e30; (W * HERO) as usize];
    let sky = mix(0x161936, 0x467fc3, level);
    let dusk = 100 - level.abs_diff(50) * 2;
    let horizon = mix(mix(0x61598a, 0xbfe0ff, level), 0xff9a74, dusk * 85 / 100);
    let sun_x = 394 + level as i32;
    let sun_y = 65 - level as i32 * 37 / 100;
    let sun = mix(0xdfeaff, 0xfff4d3, level.min(35) * 100 / 35);
    let rock = mix(0x1c2339, 0x27405e, level);
    let water = mix(0x202b4a, horizon, 25);
    let ripple = mix(0x202b4a, horizon, 70);
    // One profile per column. The sky, water and fade are shared across the row.
    let columns: [_; W as usize] = std::array::from_fn(|i| {
        let f = i as f32;
        let far =
            (61. + (f * 0.031).sin() * 9. + (f * 0.076).cos() * 3. + (f * 0.17).cos() * 1.6) as i32;
        let near =
            (80. + (f * 0.018).sin() * 13. + (f * 0.044).cos() * 5. + (f * 0.19).cos()) as i32;
        let veil = ((i as i32 - 78).max(0) * 100 / 310).min(100) as u32;
        (far, near, veil * veil * (300 - 2 * veil) / 10000)
    });
    for (i, row) in out.chunks_exact_mut(W as usize).take(110).enumerate() {
        let y = i as i32;
        let dy = y - sun_y;
        let shade = ((y - 76) * 100 / 34).clamp(0, 100) as u32;
        let ink = mix(0x1c2943, 0x171e30, shade);
        let base = mix(sky, horizon, (y * 100 / 76).min(100) as u32);
        let star = mix(base, 0xffeecc, (100 - level) * 60 / 100);
        for (x, (pixel, &(far, near, veil))) in row.iter_mut().zip(&columns).enumerate() {
            if veil == 0 {
                *pixel = 0xff000000 | ink;
                continue;
            }
            let x = x as i32;
            let dx = x - sun_x;
            let c = if y > 81 {
                if y % 3 == 0 && (((y * 37) % 13 - 6) * 4 + dx).abs() < 49 {
                    ripple
                } else {
                    water
                }
            } else if y > near {
                rock
            } else {
                let d = dx * dx + dy * dy;
                let mut c = if (x * 197 + y * 71 + x * y * 3) % 473 == 0 {
                    star
                } else {
                    base
                };
                if d < 9000 {
                    let glow = (100 - d / 90) as u32;
                    c = mix(c, 0xffd788, glow * glow * level.min(50) / 10000);
                    if d <= 225 && (level >= 26 || (dx - 6) * (dx - 6) + (dy + 5) * (dy + 5) >= 190)
                    {
                        c = sun;
                    }
                }
                if y > far { mix(c, 0x323859, 57) } else { c }
            };
            let blend = veil * (100 - shade) / 100;
            *pixel = 0xff000000 | if blend == 100 { c } else { mix(ink, c, blend) };
        }
        if !en {
            row.reverse();
        }
    }
    preview_corners(W, HERO, |i, a| out[i] = 0xff000000 | mix(back, out[i], a));
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monitor_ink_is_centered_at_windows_scales_in_both_directions() {
        let _graphics = GraphicsToken::new();
        for scale in [96, 120, 144, 168, 192] {
            let mut ui = Ui {
                scale,
                ..Default::default()
            };
            let panel = PanelSurface::new(ui.dim(WIDTH), ui.dim(70)).unwrap();
            for en in [true, false] {
                ui.en = en;
                for label in ["1", "2", "3", "10", "2.1", "2.10"] {
                    ui.displays.clear();
                    ui.displays.push(brightness::Display {
                        id: String::new(),
                        number: label.into(),
                        name: String::new(),
                        percent: Some(50),
                        busy: false,
                        failed: false,
                    });
                    ui.monitor(panel.dc, 0, 17, 0, 0xffffff);
                    let pixels = unsafe {
                        GdiFlush();
                        std::slice::from_raw_parts(panel.pixels, (panel.w * panel.h) as usize)
                    };
                    let x = ui.x(X + 18, 32);
                    let (mut l, mut t, mut r, mut b) = (panel.w, panel.h, 0, 0);
                    // Stay clear of the rounded corners of the monitor bezel.
                    for py in ui.dim(21)..ui.dim(35) {
                        for px in ui.dim(x + 4)..ui.dim(x + 28) {
                            if pixels[(py * panel.w + px) as usize] & 255 >= 30 {
                                l = l.min(px);
                                r = r.max(px + 1);
                                t = t.min(py);
                                b = b.max(py + 1);
                            }
                        }
                    }
                    let dx = l + r - ui.dim(x) - ui.dim(x + 32);
                    let dy = t + b - ui.dim(17) - ui.dim(39);
                    assert!(
                        l < r && t < b && dx.abs() <= 1 && dy.abs() <= 1,
                        "{label} at {scale} dpi, en={en}, twice the offset ({dx},{dy})"
                    );
                }
            }
        }
    }
    #[test]
    fn brightness_track_maps_both_directions() {
        for id in [ALL, FIRST] {
            let (left, span) = track(id);
            for p in 0..=100 {
                let x = left + (span * p + 50) / 100;
                assert_eq!(value_at(id, true, x), p as u32);
                assert_eq!(value_at(id, false, WIDTH - x), p as u32);
            }
            assert_eq!(value_at(id, true, 0), 0);
            assert_eq!(value_at(id, false, 0), 100);
        }
    }
    #[test]
    fn mixed_levels_ignore_unavailable_monitors() {
        let mut ui = Ui::default();
        for (i, n) in [Some(40), None, Some(80)].into_iter().enumerate() {
            ui.displays.push(brightness::Display {
                id: i.to_string(),
                number: (i + 1).to_string(),
                name: String::new(),
                percent: n,
                busy: false,
                failed: false,
            });
        }
        assert_eq!(ui.read_level(ALL), Some((60, true)));
        assert_eq!(ui.read_level(FIRST + 1), None);
        assert_eq!(ui.read_level(FIRST + 2), Some((80, false)));
    }
    #[test]
    fn scene_reflects_language_and_actual_level() {
        let a = landscape(10, true, 0);
        let b = landscape(10, false, 0);
        for (l, r) in a.chunks_exact(W as usize).zip(b.chunks_exact(W as usize)) {
            assert!(l.iter().eq(r.iter().rev()))
        }
        assert_ne!(a, landscape(90, true, 0));
    }
}
