//! Settings for real display backlights. Only the worker communicates with hardware.
use super::*;

const ALL: u32 = 500;
const LEFT: i32 = X + 30;
const TRACK: i32 = W - 60;
const FIRST: u32 = ALL + 1;
const END: u32 = 899;

pub(super) fn slider(id: u32) -> bool {
    (ALL..=END).contains(&id)
}

fn value_at(en: bool, x: i32) -> u32 {
    let p = if en { x } else { WIDTH - x };
    (((p - LEFT).clamp(0, TRACK) * 100 + TRACK / 2) / TRACK) as u32
}

impl Ui {
    pub(super) fn adjust_light(&mut self, id: u32, x: i32) {
        self.apply_light(id, value_at(self.en, x))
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
    fn light_card(&mut self, dc: HDC, id: u32, y: i32) -> i32 {
        let level = self.read_level(id);
        let group = id == ALL;
        let h = if level.is_some() { 92 } else { 70 };
        let focus = self.focus == id;
        let bg = if group {
            mix(self.card(), self.accent, 7)
        } else {
            self.card()
        };
        if focus {
            self.box_at(dc, X - 1, y - 1, W + 2, h + 2, 15, self.accent);
        }
        self.box_at(dc, X, y, W, h, 14, bg);
        let screen = if group {
            None
        } else {
            self.displays.get((id - FIRST) as usize)
        };
        let title = screen.map_or(self.t("All displays", "كل الشاشات"), |m| {
            m.name.as_str()
        });
        let failed = screen.is_some_and(|m| m.failed);
        let pending = screen.is_some_and(|m| m.busy);
        let ink = if group { self.accent } else { self.fg() };
        if group {
            self.text(
                dc,
                [X + 16, y + 8, 30, 34],
                "\u{e706}",
                22,
                false,
                ink,
                true,
            )
        } else {
            self.box_at(dc, X + 18, y + 16, 25, 16, 3, self.muted());
            self.box_at(dc, X + 19, y + 17, 23, 14, 2, bg);
            self.box_at(dc, X + 26, y + 34, 9, 2, 1, self.muted());
            self.text(
                dc,
                [X + 17, y + 15, 27, 17],
                &(id - ALL).to_string(),
                11,
                true,
                ink,
                true,
            );
        }
        self.text(
            dc,
            [X + 55, y + 8, 365, 34],
            title,
            15,
            true,
            self.fg(),
            false,
        );
        if let Some((pct, mixed)) = level {
            let meter = if mixed {
                self.t("Mixed", "متفاوت").to_string()
            } else {
                format!("{pct}%")
            };
            if failed || pending {
                self.text(
                    dc,
                    [X + 416, y + 8, 92, 34],
                    if failed {
                        self.t("Not saved", "لم يُحفظ")
                    } else {
                        self.t("Adjusting…", "جارٍ الضبط…")
                    },
                    12,
                    false,
                    if failed { 0xffb68d } else { self.muted() },
                    true,
                );
            }
            self.box_at(dc, X + W - 94, y + 11, 74, 28, 9, mix(bg, self.accent, 12));
            self.text(
                dc,
                [X + W - 94, y + 11, 74, 28],
                &meter,
                14,
                true,
                self.accent,
                true,
            );
            let mid = y + 62;
            self.spot(id, [LEFT - 15, mid - 21, TRACK + 30, 42]);
            let n = (pct.min(100) as i32 * TRACK + 50) / 100;
            self.box_at(dc, LEFT, mid - 2, TRACK, 5, 3, mix(bg, self.fg(), 24));
            if n > 0 {
                self.box_at(dc, LEFT, mid - 2, n, 5, 3, self.accent)
            }
            let thumb = LEFT + n;
            self.box_at(dc, thumb - 11, mid - 11, 22, 22, 11, mix(bg, self.fg(), 25));
            self.box_at(dc, thumb - 10, mid - 10, 20, 20, 10, mix(bg, self.fg(), 7));
            let r = if self.down == id {
                5
            } else {
                6 + (self.hover(id) * 2 / 100) as i32
            };
            self.box_at(dc, thumb - r, mid - r, r * 2, r * 2, r, self.accent);
        } else {
            let help = if pending {
                self.t("Reading brightness…", "جارٍ قراءة السطوع…")
            } else if failed {
                self.t(
                    "Couldn’t read brightness. Check the connection and refresh.",
                    "تعذّرت قراءة السطوع. تحقّق من الاتصال ثم أعد الفحص.",
                )
            } else {
                self.t(
                    "No brightness control detected. Check DDC/CI in your monitor menu.",
                    "التحكّم غير متاح. تحقّق من تفعيل DDC/CI في قائمة الشاشة.",
                )
            };
            self.text(
                dc,
                [X + 55, y + 35, W - 72, 24],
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
        self.text(
            dc,
            [X + 1, y, 406, 35],
            self.t("Connected displays", "الشاشات المتصلة"),
            16,
            true,
            self.fg(),
            false,
        );
        self.tile(
            dc,
            170,
            [X + W - 117, y, 117, 34],
            false,
            self.surface(170, false),
        );
        self.text(
            dc,
            [X + W - 108, y, 28, 34],
            "\u{e72c}",
            14,
            false,
            self.fg(),
            true,
        );
        self.text(
            dc,
            [X + W - 81, y, 69, 34],
            self.t("Refresh", "تحديث"),
            14,
            false,
            self.fg(),
            true,
        );
        y += 48;
        if self.displays.is_empty() {
            self.box_at(dc, X, y, W, 130, 14, self.card());
            self.text(
                dc,
                [X, y + 17, W, 45],
                "\u{e7f4}",
                28,
                false,
                self.muted(),
                true,
            );
            self.text(
                dc,
                [X, y + 67, W, 28],
                self.t("Looking for displays…", "جارٍ البحث عن الشاشات…"),
                15,
                false,
                self.muted(),
                true,
            );
            return y + 130;
        }
        if self.displays.iter().filter(|m| m.percent.is_some()).count() > 1 {
            y = self.light_card(dc, ALL, y) + 14;
        }
        for i in 0..self.displays.len() {
            y = self.light_card(dc, FIRST + i as u32, y) + 10;
        }
        if self.displays.iter().any(|m| m.percent.is_some()) {
            self.text(
                dc,
                [X + 2, y + 2, 24, 32],
                "\u{e946}",
                15,
                false,
                self.muted(),
                true,
            );
            self.text(
                dc,
                [X + 32, y + 2, W - 36, 32],
                if this_build_starts_with_windows() {
                    self.t(
                        "Brightness is restored when GameDock starts or displays reconnect.",
                        "يُستعاد السطوع عند تشغيل GameDock أو إعادة توصيل الشاشات.",
                    )
                } else {
                    self.t(
                        "For automatic restore at sign-in, enable Start with Windows in General.",
                        "لاستعادة السطوع عند تسجيل الدخول، فعّل «تشغيل مع ويندوز» في «عام».",
                    )
                },
                13,
                false,
                self.muted(),
                false,
            );
            y += 34;
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brightness_track_maps_both_directions() {
        for p in 0..=100 {
            let x = LEFT + (TRACK * p + 50) / 100;
            for (en, px) in [(true, x), (false, WIDTH - x)] {
                assert_eq!(value_at(en, px), p as u32)
            }
        }
        assert_eq!(value_at(true, 0), 0);
        assert_eq!(value_at(false, 0), 100);
    }
}
