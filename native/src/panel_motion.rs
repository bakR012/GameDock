//! Finite, time-based motion for the settings window. No permanent frame loop.
use super::*;

type FontKey = (i32, bool, bool);

// These handles are private to one settings window. Animated repaints reuse them.
#[derive(Default)]
pub(super) struct Resources {
    fonts: std::cell::RefCell<Vec<(FontKey, HFONT)>>,
    icons: Vec<(i32, HICON)>,
}
impl Resources {
    pub(super) fn font(&self, pixels: i32, icon: bool, bold: bool) -> HFONT {
        let key = (pixels, icon, bold);
        let mut fonts = self.fonts.borrow_mut();
        if let Some((_, handle)) = fonts.iter().find(|(k, _)| *k == key) {
            return *handle;
        }
        let font = unsafe {
            CreateFontW(
                -pixels,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                if icon {
                    ANTIALIASED_QUALITY
                } else {
                    CLEARTYPE_QUALITY
                } as u32,
                0,
                wide(if icon {
                    "Segoe MDL2 Assets"
                } else if bold {
                    "Segoe UI Semibold"
                } else {
                    "Segoe UI"
                })
                .as_ptr(),
            )
        };
        if !font.is_null() {
            fonts.push((key, font));
        }
        font
    }
    pub(super) fn icon(&mut self, size: i32) -> HICON {
        if let Some((_, icon)) = self.icons.iter().find(|(k, _)| *k == size) {
            return *icon;
        }
        let icon = unsafe {
            LoadImageW(
                GetModuleHandleW(null()),
                std::ptr::without_provenance(1),
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR,
            )
        };
        if !icon.is_null() {
            self.icons.push((size, icon));
        }
        icon
    }
}
impl Drop for Resources {
    fn drop(&mut self) {
        unsafe {
            for (_, font) in self.fonts.get_mut().drain(..) {
                DeleteObject(font);
            }
            for (_, icon) in self.icons.drain(..) {
                DestroyIcon(icon);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Track {
    start: Instant,
    ms: u32,
    from: i32,
    to: i32,
    value: i32,
}
impl Track {
    fn new(from: i32, to: i32, ms: u32) -> Self {
        Self {
            start: Instant::now(),
            ms,
            from,
            to,
            value: from,
        }
    }
    fn advance(&mut self, now: Instant) -> bool {
        let t = (now.saturating_duration_since(self.start).as_secs_f32() * 1000. / self.ms as f32)
            .min(1.);
        self.value = self.to + ((self.from - self.to) as f32 * (1. - t).powi(3)).round() as i32;
        self.value != self.to
    }
}
#[derive(Default)]
pub(super) struct Motion {
    hover: Vec<(u32, Track)>,
    release: Option<(u32, Track)>,
    toggle: Option<(u32, Track)>,
    scroll: Option<Track>,
    enter: Option<Track>,
    shine: Option<Track>,
    // Signed horizontal distance left for the incoming page, plus the outgoing pixels.
    slide: Option<(Track, Vec<u32>)>,
    nav: Option<Track>,
    tab: Option<Track>,
    light: Option<Track>,
    wheel: i32,
    pub(super) running: bool,
}
impl Motion {
    pub(super) fn clear_hover(&mut self) {
        self.hover.clear();
        self.toggle = None;
    }
    fn busy(&self) -> bool {
        !self.hover.is_empty()
            || self.release.is_some()
            || self.toggle.is_some()
            || self.scroll.is_some()
            || self.shine.is_some()
            || self.enter.is_some()
            || self.slide.is_some()
            || self.nav.is_some()
            || self.tab.is_some()
            || self.light.is_some()
    }
    pub(super) fn store_glint(&self) -> Option<i32> {
        self.shine.map(|t| t.value)
    }
    fn light_store(&mut self) {
        self.shine = Some(Track::new(-90, 780, 980));
    }
    pub(super) fn stop_page(&mut self) {
        self.slide = None;
        self.stop_scroll();
    }
    pub(super) fn slide_page(&mut self, from: i32, image: Vec<u32>) {
        self.slide = Some((Track::new(from, 0, 265), image));
    }
    pub(super) fn composite_page(&self, pixels: &mut [u32], width: usize) -> bool {
        let Some((offset, old)) = &self.slide else {
            return false;
        };
        if old.len() != pixels.len() {
            return false;
        }
        let d = (offset.value.unsigned_abs() as usize).min(width);
        for (row, prior) in pixels.chunks_exact_mut(width).zip(old.chunks_exact(width)) {
            if offset.value > 0 {
                row.copy_within(..width - d, d);
                row[..d].copy_from_slice(&prior[width - d..]);
            } else {
                row.copy_within(d.., 0);
                row[width - d..].copy_from_slice(&prior[..d]);
            }
        }
        true
    }
    pub(super) fn stop_scroll(&mut self) {
        self.scroll = None;
        self.wheel = 0;
    }
    pub(super) fn sync(&mut self, h: HWND) {
        if self.running == self.busy() {
            return;
        }
        unsafe {
            if self.running {
                KillTimer(h, MOTION_TIMER);
                self.running = false;
            } else {
                self.running = SetTimer(h, MOTION_TIMER, 15, None) != 0;
            }
        }
    }
}
fn nav_y(page: u32) -> i32 {
    82 + 50
        * match page {
            4 => 5,
            5 => 4,
            n => n as i32,
        }
}
#[derive(PartialEq, Copy, Clone)]
pub(super) struct Route(u32, Subpage, bool, Option<u32>, Option<usize>, bool, bool);
impl Ui {
    pub(super) fn route(&self) -> Route {
        Route(
            self.page,
            self.subpage,
            self.store,
            self.preview_row,
            self.orbit_tab,
            self.owned_only,
            self.theme_editor(),
        )
    }
    pub(super) fn navigate(&mut self, old: Route) {
        let new = self.route();
        if new == old {
            return;
        }
        let nav = self.nav_position_for(old.0);
        let tab = old.4.map(|i| self.tab_position(i));
        let filter = self.store_indicator(old.5);
        let running = self.fx.running;
        self.fx = Motion {
            running,
            ..Default::default()
        };
        self.hot = 0;
        self.refresh_pointer = false;
        if self.page != 5 {
            self.daylight = None;
        }
        if !bar::animations() {
            return;
        }
        if self.on_gallery() {
            self.fx.light_store();
        }
        if old.2 && new.2 && old.5 != new.5 {
            self.fx.tab = Some(Track::new(filter, self.store_indicator(new.5), 185));
        } else if let (Some(from), Some(i)) = (tab, new.4) {
            self.fx.tab = Some(Track::new(from, i as i32 * 201, 185));
        } else {
            self.fx.enter = Some(Track::new(9, 0, 175));
        }
        if old.0 != new.0 {
            self.fx.nav = Some(Track::new(nav, nav_y(new.0), 205));
        }
    }
    fn nav_position_for(&self, page: u32) -> i32 {
        self.fx.nav.map_or(nav_y(page), |v| v.value)
    }
    pub(super) fn nav_position(&self) -> i32 {
        self.nav_position_for(self.page)
    }
    pub(super) fn tab_position(&self, tab: usize) -> i32 {
        self.fx.tab.map_or(201 * tab as i32, |v| v.value)
    }
    pub(super) fn store_indicator(&self, owned: bool) -> i32 {
        self.fx
            .tab
            .map_or(if owned { 361 } else { 247 }, |v| v.value)
    }
    pub(super) fn enter_y(&self) -> i32 {
        self.fx.enter.map_or(0, |v| v.value)
    }
    pub(super) fn hover(&self, id: u32) -> u32 {
        if id == 0 {
            return 0;
        }
        self.fx
            .hover
            .iter()
            .find(|(n, _)| *n == id)
            .map_or(100 * u32::from(self.hot == id), |(_, v)| v.value as u32)
    }
    pub(super) fn pressure(&self, id: u32) -> u32 {
        if id == 0 {
            0
        } else if id == self.down {
            100
        } else {
            self.fx
                .release
                .filter(|(n, _)| *n == id)
                .map_or(0, |(_, t)| t.value as u32)
        }
    }
    pub(super) fn warm(&mut self, hit: u32) {
        if self.hot == hit {
            return;
        }
        let old = self.hot;
        if self.down == 0 && self.menu == 0 && bar::animations() {
            if self.on_gallery() && hit == 53 {
                self.fx.light_store();
            }
            for (id, to) in [(old, 0), (hit, 100)] {
                if id == 0 {
                    continue;
                }
                let from = self.hover(id) as i32;
                self.fx.hover.retain(|(n, _)| *n != id);
                if from != to {
                    self.fx
                        .hover
                        .push((id, Track::new(from, to, if to == 0 { 155 } else { 125 })))
                }
            }
        } else {
            self.fx.hover.clear()
        }
        self.hot = hit;
    }
    pub(super) fn released(&mut self, id: u32) {
        if id == 0 || !bar::animations() {
            return;
        }
        self.fx.release = Some((id, Track::new(90, 0, 155)));
        if matches!(id, 20 | 21 | 35 | 40 | 41 | 74 | 75 | 90) {
            let from = 100 - self.toggle_level(id);
            self.fx.toggle = Some((id, Track::new(from as i32, 100, 170)));
        }
    }
    pub(super) fn toggle_level(&self, id: u32) -> u32 {
        self.fx
            .toggle
            .filter(|(n, _)| *n == id)
            .map_or(100, |(_, t)| t.value as u32)
    }
    pub(super) fn light_level(&self, pct: u32) -> u32 {
        self.fx.light.map_or(pct, |v| v.value as u32)
    }
    pub(super) fn glide_light(&mut self, from: u32, to: u32) {
        self.fx.light =
            (from != to && bar::animations()).then(|| Track::new(from as i32, to as i32, 225));
    }
    pub(super) fn stop_light(&mut self) {
        self.fx.light = None;
    }
    fn set_offset(&mut self, value: i32) {
        self.offset = value.clamp(0, self.limit);
        if self.page == 3 && self.store {
            self.store_offset = self.offset
        }
    }
    pub(super) fn scroll_to(&mut self, goal: i32) {
        let goal = goal.clamp(0, self.limit);
        if goal == self.offset || !bar::animations() {
            self.fx.scroll = None;
            self.set_offset(goal);
        } else if self.fx.scroll.is_none_or(|v| v.to != goal) {
            self.fx.scroll = Some(Track::new(self.offset, goal, 185));
        }
    }
    pub(super) fn wheel(&mut self, delta: i32) {
        if self.down != 0 || self.limit == 0 {
            return;
        }
        let dest = self.fx.scroll.map_or(self.offset, |v| v.to);
        let goal = if self.page == 3 && self.store {
            self.store_offset = dest;
            self.scroll_store(delta);
            std::mem::replace(&mut self.store_offset, self.offset)
        } else {
            let units = self.fx.wheel + delta * 68;
            self.fx.wheel = units % 120;
            dest - units / 120
        };
        self.focus = 0;
        self.hot = 0;
        self.fx.hover.clear();
        self.scroll_to(goal);
        self.refresh_pointer = self.fx.scroll.is_none();
    }
    pub(super) fn animate(&mut self, now: Instant) {
        self.fx.hover.retain_mut(|(_, t)| t.advance(now));
        if let Some((t, _)) = &mut self.fx.slide
            && !t.advance(now)
        {
            self.fx.slide = None;
        }
        for slot in [&mut self.fx.release, &mut self.fx.toggle] {
            if let Some((_, t)) = slot
                && !t.advance(now)
            {
                *slot = None
            }
        }
        for slot in [
            &mut self.fx.shine,
            &mut self.fx.enter,
            &mut self.fx.nav,
            &mut self.fx.tab,
            &mut self.fx.light,
        ] {
            if let Some(t) = slot
                && !t.advance(now)
            {
                *slot = None
            }
        }
        if let Some(mut t) = self.fx.scroll {
            let moving = t.advance(now);
            self.set_offset(t.value);
            self.fx.scroll = (moving && t.to <= self.limit).then_some(t);
            self.refresh_pointer = self.fx.scroll.is_none() && self.focus == 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn page_animation_keeps_rows_intact_and_releases_frame() {
        for (dx, expected) in [
            (2, [3, 4, 9, 8, 7, 8, 5, 4]),
            (-2, [7, 6, 1, 2, 3, 2, 5, 6]),
        ] {
            let mut ui = Ui::default();
            ui.fx.slide_page(dx, vec![1, 2, 3, 4, 5, 6, 7, 8]);
            let mut new = [9, 8, 7, 6, 5, 4, 3, 2];
            assert!(ui.fx.composite_page(&mut new, 4));
            assert_eq!(new, expected);
            ui.fx.light_store();
            ui.animate(Instant::now() + Duration::from_secs(2));
            assert!(!ui.fx.busy());
            assert!(!ui.fx.composite_page(&mut new, 4));
        }
    }
    #[test]
    fn common_transitions_settle_and_release_the_clock() {
        let mut ui = Ui {
            hot: 80,
            ..Default::default()
        };
        ui.warm(81);
        ui.released(20);
        ui.glide_light(20, 75);
        ui.animate(Instant::now() + Duration::from_secs(1));
        assert_eq!(
            (
                ui.hover(80),
                ui.hover(81),
                ui.pressure(20),
                ui.toggle_level(20),
                ui.light_level(75)
            ),
            (0, 100, 0, 100, 75)
        );
        assert!(!ui.fx.busy());
        let old = ui.route();
        ui.page = 5;
        ui.navigate(old);
        ui.animate(Instant::now() + Duration::from_secs(1));
        assert_eq!((ui.enter_y(), ui.nav_position()), (0, 282));
        assert!(!ui.fx.busy());
    }
    #[test]
    fn retarget_keeps_current_position_and_finishes() {
        let mut ui = Ui {
            limit: 240,
            ..Default::default()
        };
        ui.fx.scroll = Some(Track::new(0, 160, 180));
        let start = ui.fx.scroll.unwrap().start;
        ui.animate(start + Duration::from_millis(44));
        assert!(ui.offset > 0 && ui.offset < 160);
        let pos = ui.offset;
        ui.scroll_to(20);
        if ui.fx.scroll.is_some() {
            assert_eq!(ui.offset, pos);
        }
        ui.animate(Instant::now() + Duration::from_secs(1));
        assert_eq!(ui.offset, 20);
        assert!(!ui.fx.busy());
    }
    #[test]
    fn wheel_accumulates_and_clamps_in_store_and_settings() {
        for store in [false, true] {
            let mut ui = Ui {
                page: 3,
                store,
                limit: 300,
                ..Default::default()
            };
            for _ in 0..12 {
                ui.wheel(-10);
            }
            ui.animate(Instant::now() + Duration::from_secs(1));
            assert_eq!(ui.offset, if store { CARD_STEP } else { 68 });
            ui.wheel(-1200);
            ui.animate(Instant::now() + Duration::from_secs(1));
            assert_eq!(ui.offset, 300);
            ui.wheel(1200);
            ui.animate(Instant::now() + Duration::from_secs(1));
            assert_eq!(ui.offset, 0);
            assert!(!ui.fx.busy())
        }
    }
}
