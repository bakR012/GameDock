//! The pending selection belongs to this page. Back, Escape and navigation discard it.
use super::*;
use std::result::Result::Ok;
type Rows = Vec<(bridge::Entry, bool)>;
#[derive(Default)]
pub(super) struct Selection {
    pub(super) rows: Rows,
    pending: Option<mpsc::Receiver<std::io::Result<Rows>>>,
    failed: bool,
    manual: bool,
}
const FIRST: u32 = 10000;
#[derive(Default)]
pub(super) struct Badges {
    icons: Vec<Vec<u8>>,
    loading: Option<mpsc::Receiver<Vec<Vec<u8>>>>,
    ready: bool,
}
impl Badges {
    fn poll(&mut self) {
        if self.ready {
            return;
        }
        if let Some(rx) = &self.loading {
            if let Ok(icons) = rx.try_recv() {
                self.icons = icons;
                self.ready = true;
                self.loading = None;
            }
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.loading = Some(rx);
        thread::spawn(move || {
            let com = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0 };
            let icons = bridge::companions()
                .into_iter()
                .map(|(e, _)| e.image)
                .collect();
            if com {
                unsafe { CoUninitialize() }
            }
            if tx.send(icons).is_ok() {
                changed()
            }
        });
    }
}
impl Ui {
    pub(super) fn league_art(&mut self, dc: HDC, top: i32, bg: u32) {
        self.badges.poll();
        let ink = mix(bg, self.accent, 16);
        if let Some(icon) = position::league_icon().filter(|icon| icon.len() == 4096) {
            self.picture(dc, X + 17, top + 17, 36, &icon, bg);
        } else {
            self.box_at(dc, X + 16, top + 16, 38, 38, 10, ink);
            self.text(
                dc,
                [X + 16, top + 16, 38, 38],
                "\u{e7fc}",
                21,
                false,
                self.accent,
                true,
            );
        }
        let icons = &self.badges.icons;
        let count = icons.len().min(4);
        let y = top + 19 - (self.hover(180) * 3 / 100) as i32;
        for i in 0..count {
            let x = X + W - 61 - 36 * (count - i) as i32;
            self.box_at(dc, x, y, 32, 32, 9, self.bg());
            if i == 3 && icons.len() > 4 {
                self.text(
                    dc,
                    [x, y, 32, 32],
                    &format!("+{}", icons.len() - 3),
                    12,
                    true,
                    self.fg(),
                    true,
                );
            } else if icons[i].len() == 4096 {
                self.picture(dc, x + 4, y + 4, 24, &icons[i], self.bg());
            } else {
                self.text(
                    dc,
                    [x, y, 32, 32],
                    "\u{e7ba}",
                    15,
                    false,
                    self.muted(),
                    true,
                );
            }
        }
    }
    pub(super) fn navigate_collection(&mut self, key: u16) {
        let n = self.selection.rows.len();
        if n == 0 {
            return;
        }
        let i = self.focus.checked_sub(FIRST).map(|v| v as usize);
        let next = match key {
            VK_HOME => 0,
            VK_END => n - 1,
            VK_UP => i.map_or(n - 1, |i| i.saturating_sub(1)),
            _ => i.map_or(0, |i| (i + 1).min(n - 1)),
        };
        self.focus = FIRST + next as u32;
        let top = next as i32 * 66;
        let goal = self.offset.clamp((top + 224 - BOTTOM).max(0), top);
        self.scroll_to(goal);
    }
}
impl Ui {
    pub(super) fn collecting(&self) -> bool {
        matches!(self.subpage, Subpage::Discovery | Subpage::League)
    }
    fn begin_collection(&mut self, league: bool, manual: bool) {
        self.open_subpage(if league {
            Subpage::League
        } else {
            Subpage::Discovery
        });
        self.selection.manual = manual;
        let (tx, rx) = mpsc::channel();
        self.selection.pending = Some(rx);
        thread::spawn(move || {
            let result = if league {
                let com = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0 };
                let rows = bridge::companion_choices();
                if com {
                    unsafe { CoUninitialize() }
                }
                Ok(rows)
            } else {
                bridge::Library::review(!manual)
            };
            if tx.send(result).is_ok() {
                changed()
            }
        });
    }
    pub(super) fn collection_action(&mut self, h: HWND, id: u32) -> bool {
        if id == 180 && self.page == 2 && self.subpage == Subpage::Home {
            self.begin_collection(true, false);
            return true;
        }
        if matches!(id, 30 | 34) && self.page == 1 && self.subpage == Subpage::Home {
            self.begin_collection(false, id == 34 && !preference("AutomaticGames", true));
            return true;
        }
        if !self.collecting() || self.selection.pending.is_some() {
            return false;
        }
        let league = self.subpage == Subpage::League;
        let rows = &mut self.selection.rows;
        match id {
            FIRST.. => {
                if let Some((_, on)) = rows.get_mut((id - FIRST) as usize) {
                    *on = !*on;
                }
            }
            181 if league => {
                let Some(p) = choose_with_filter(h, false, true) else {
                    return true;
                };
                let Some(app) = bridge::companion(&p) else {
                    alert(
                        h,
                        self.t(
                            "Choose a local app (.exe) or its shortcut (.lnk).",
                            "اختر تطبيقًا محليًا أو اختصاره بصيغة EXE أو LNK.",
                        ),
                    );
                    return true;
                };
                rows.retain(|(e, _)| {
                    !e.id.eq_ignore_ascii_case(&app.id)
                        && !(e.target.eq_ignore_ascii_case(&app.target) && e.args == app.args)
                });
                rows.insert(0, (app, true));
                self.offset = 0;
            }
            181 => {
                let on = !rows.iter().all(|(_, on)| *on);
                for (_, v) in rows {
                    *v = on
                }
            }
            182 if !self.selection.failed => {
                let saved = if league {
                    bridge::save_companions(rows)
                } else {
                    bridge::Library::accept(rows, !self.selection.manual)
                };
                if saved.is_err() {
                    alert(
                        h,
                        self.t(
                            "Couldn’t save your selection. Please try again.",
                            "تعذّر حفظ الاختيارات. أعد المحاولة.",
                        ),
                    );
                } else {
                    if league {
                        self.badges = Default::default();
                    }
                    self.open_subpage(Subpage::Home);
                    if !league {
                        post(RELOAD)
                    }
                }
            }
            183 => self.begin_collection(league, self.selection.manual),
            _ => return false,
        }
        true
    }
    pub(super) fn collection_header(&mut self, dc: HDC) {
        if let Some(rx) = &self.selection.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Ok(Ok(rows)) => self.selection.rows = rows,
                _ => self.selection.failed = true,
            }
            self.selection.pending = None;
        }
        if self.selection.failed {
            self.action(
                dc,
                183,
                [X, 77, 180, 39],
                "\u{e72c}",
                self.t("Try again", "أعد المحاولة"),
                false,
            );
            return;
        }
        let league = self.subpage == Subpage::League;
        let count = self.selection.rows.len();
        let n = self.selection.rows.iter().filter(|(_, v)| *v).count();
        let title = if league && count == 0 {
            self.t("Companion apps", "التطبيقات المرافقة")
        } else if league {
            self.t("Open with League", "تفتح مع اللعبة")
        } else {
            self.t("Selected games", "الألعاب المحددة")
        };
        let label = if count == 0 {
            title.to_string()
        } else if self.en {
            format!("{title}   {n} / {count}")
        } else {
            format!("{title}   {n} من {count}")
        };
        self.text(dc, [X + 2, 77, 284, 40], &label, 15, true, self.fg(), false);
        if league || count > 0 {
            let (glyph, title) = if league {
                ("\u{e710}", self.t("Add app", "إضافة تطبيق"))
            } else if n == count {
                ("\u{e739}", self.t("Clear selection", "إلغاء تحديد الكل"))
            } else {
                ("\u{e73a}", self.t("Select all", "تحديد الكل"))
            };
            self.action(dc, 181, [X + 292, 77, 181, 39], glyph, title, false);
        }
        self.action(
            dc,
            182,
            [X + 481, 77, W - 481, 39],
            "\u{e73e}",
            self.t("Done", "تم"),
            true,
        );
        let hint = if league {
            self.t(
                "Select installed apps to open with League, or add your own.",
                "اختر من البرامج المثبّتة ما يفتح مع اللعبة، أو أضف تطبيقًا آخر.",
            )
        } else {
            self.t(
                "Select games to show on the dock. Previously hidden games are unchecked.",
                "حدّد ما يظهر على الشريط. الألعاب التي أخفيتها سابقًا تظهر دون تحديد.",
            )
        };
        self.label(dc, 124, hint);
    }
    pub(super) fn collection_rows(&mut self, dc: HDC) -> i32 {
        let league = self.subpage == Subpage::League;
        let total = self.selection.rows.len();
        if total == 0 {
            let msg = if self.selection.pending.is_some() {
                self.t(
                    "Looking for apps and games…",
                    "جارٍ البحث عن الألعاب والتطبيقات…",
                )
            } else if self.selection.failed {
                self.t("Couldn’t load the list.", "تعذر تحميل القائمة.")
            } else if league {
                self.t(
                    "Add an app or shortcut from your PC.",
                    "أضف تطبيقًا أو اختصارًا من جهازك.",
                )
            } else {
                self.t(
                    "No games found in the scanned folders.",
                    "لم نعثر على ألعاب في المجلدات المفحوصة.",
                )
            };
            self.box_at(dc, X, 163, W, 186, 14, self.card());
            self.text(
                dc,
                [X, 193, W, 65],
                if league { "\u{e71d}" } else { "\u{e721}" },
                35,
                false,
                self.accent,
                true,
            );
            self.text(dc, [X, 263, W, 40], msg, 15, true, self.fg(), true);
            return 349;
        }
        let first = self.offset as usize / 66;
        let top = 160 - self.offset;
        for i in first..(first + 8).min(total) {
            let y = top + 66 * i as i32;
            let id = FIRST + i as u32;
            let on = self.selection.rows[i].1;
            let bg = mix(self.card(), self.accent, if on { 8 } else { 0 });
            self.tile(dc, id, [X, y, W, 60], false, bg);
            let bg = self.tile_fill(id, bg);
            let e = &self.selection.rows[i].0;
            if e.image.len() == 4096 {
                self.picture(dc, X + 16, y + 14, 32, &e.image, bg);
            } else {
                self.box_at(dc, X + 14, y + 12, 36, 36, 9, mix(bg, self.accent, 16));
                self.text(
                    dc,
                    [X + 14, y + 12, 36, 36],
                    if league { "\u{e71d}" } else { "\u{e7fc}" },
                    19,
                    false,
                    self.accent,
                    true,
                );
            }
            let origin = if league && e.target.is_empty() {
                self.t("App not found", "التطبيق غير موجود")
            } else if league {
                &e.id
            } else if e.id.starts_with("riot-") {
                "Riot Games"
            } else if e.steam().is_some() {
                "Steam"
            } else if e.id.starts_with("epic") {
                "Epic Games"
            } else if e.id.starts_with("desktop:") {
                self.t("Desktop", "سطح المكتب")
            } else {
                self.t("Game library", "مكتبة الألعاب")
            };
            self.text(
                dc,
                [X + 64, y + 7, W - 133, 23],
                &e.name,
                15,
                true,
                self.fg(),
                false,
            );
            self.text(
                dc,
                [X + 64, y + 30, W - 133, 21],
                origin,
                12,
                false,
                self.muted(),
                false,
            );
            let x = X + W - 42;
            self.box_at(
                dc,
                x,
                y + 19,
                22,
                22,
                6,
                if on { self.accent } else { self.muted() },
            );
            if on {
                self.text(
                    dc,
                    [x, y + 19, 22, 22],
                    "\u{e73e}",
                    14,
                    true,
                    0x111820,
                    true,
                )
            } else {
                self.box_at(dc, x + 1, y + 20, 20, 20, 5, bg)
            }
        }
        top + 66 * total as i32 - 6
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn review_is_pending_until_done_and_keyboard_reaches_last_item() {
        let mut ui = Ui {
            page: 1,
            limit: 940,
            ..Default::default()
        };
        ui.open_subpage(Subpage::Discovery);
        ui.selection.rows = vec![(bridge::Entry::default(), true); 20];
        ui.act(null_mut(), FIRST + 2);
        assert!(!ui.selection.rows[2].1);
        ui.act(null_mut(), 181);
        assert!(ui.selection.rows.iter().all(|e| e.1));
        ui.act(null_mut(), 181);
        assert!(ui.selection.rows.iter().all(|e| !e.1));
        ui.navigate_collection(VK_END);
        assert_eq!(ui.focus, FIRST + 19);
        ui.act(null_mut(), ui.focus);
        assert!(ui.selection.rows[19].1);
        ui.act(null_mut(), 46);
        assert_eq!(ui.subpage, Subpage::Home);
        assert!(ui.selection.rows.is_empty());
    }
}
