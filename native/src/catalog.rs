//! The store shows the published animation, independently of the user's library and preferences.
use super::*;
use windows::core::{IUnknown, Interface};

const GIF: &[u8] = include_bytes!("../../docs/images/black-hole.gif");
const RATE: u32 = 24;
const BACKDROP: u32 = 0xff0e0b17;
pub(super) const TIMER: usize = 10;

pub(super) struct Film {
    image: *mut GpImage,
    // GDI+ reads the stream lazily. Drop the image before releasing its backing stream.
    _stream: IUnknown,
    count: u32,
    started: Instant,
    frame: u32,
    running: bool,
}

impl Drop for Film {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.image);
        }
    }
}

impl Film {
    fn open() -> Option<Self> {
        unsafe {
            let raw = SHCreateMemStream(GIF.as_ptr(), GIF.len() as u32);
            if raw.is_null() {
                return None;
            }
            let stream = IUnknown::from_raw(raw);
            let mut image = null_mut();
            if GdipLoadImageFromStream(raw, &mut image) != 0 || image.is_null() {
                return None;
            }
            let mut film = Self {
                image,
                _stream: stream,
                count: 0,
                started: Instant::now(),
                frame: 0,
                running: false,
            };
            if GdipImageGetFrameCount(image, &FrameDimensionTime, &mut film.count) != 0
                || film.count == 0
            {
                return None;
            }
            Some(film)
        }
    }

    fn draw(&self, pixels: &mut [u32], w: i32, h: i32) {
        let mut target = null_mut();
        let mut g = null_mut();
        unsafe {
            if GdipImageSelectActiveFrame(self.image, &FrameDimensionTime, self.frame) != 0
                || GdipCreateBitmapFromScan0(
                    w,
                    h,
                    4 * w,
                    0x26200a,
                    pixels.as_mut_ptr().cast(),
                    &mut target,
                ) != 0
            {
                return;
            }
            if GdipGetImageGraphicsContext(target.cast(), &mut g) == 0 {
                GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                GdipSetInterpolationMode(g, InterpolationModeHighQualityBilinear);
                let width = u16::from_le_bytes([GIF[6], GIF[7]]) as i32;
                let height = u16::from_le_bytes([GIF[8], GIF[9]]) as i32;
                let dw = w.min((h * width + height / 2) / height);
                let dh = h.min((w * height + width / 2) / width);
                GdipDrawImageRectI(g, self.image, (w - dw) / 2, (h - dh) / 2, dw, dh);
                GdipDeleteGraphics(g);
            }
            GdipDisposeImage(target.cast());
        }
    }
}

impl Ui {
    pub(super) fn catalog_pixels(&mut self, w: i32, h: i32) -> Vec<u32> {
        let mut pixels = vec![BACKDROP; (w * h) as usize];
        if self.film.is_none() {
            self.film = Film::open();
        }
        if let Some(film) = &self.film {
            film.draw(&mut pixels, w, h);
        }
        if w == 586 {
            let card = self.card();
            preview_corners(w, h, |i, coverage| {
                pixels[i] = 0xff000000 | mix(card, pixels[i], coverage)
            });
        }
        pixels
    }

    pub(super) fn film_rect(&self) -> Option<RECT> {
        if self.page != 3 {
            return None;
        }
        if !self.store {
            return (self.preview_row.is_some() && self.scene == 3).then(|| self.preview_rect());
        }
        let (y, _) = self.film_slot?;
        let left = self.dim(self.x(221, SAMPLE_W));
        let top = self.dim(y).max(self.dim(STORE_TOP));
        let bottom = (self.dim(y) + self.dim(SAMPLE_H)).min(self.dim(STORE_BOTTOM));
        (top < bottom).then_some(RECT {
            left,
            top,
            right: left + self.dim(SAMPLE_W),
            bottom,
        })
    }

    pub(super) fn sync_film(&mut self, hwnd: HWND, visible: bool) {
        let on = visible && self.film_rect().is_some() && bar::animations();
        if let Some(film) = &mut self.film {
            if on != film.running {
                unsafe {
                    if on {
                        film.running = SetTimer(hwnd, TIMER, (1000 + RATE / 2) / RATE, None) != 0;
                    } else {
                        KillTimer(hwnd, TIMER);
                        film.running = false;
                    }
                }
            }
            if self.page != 3 || (!self.store && !(self.scene == 3 && self.preview_row.is_some())) {
                self.film = None;
            }
        }
    }

    pub(super) fn advance_film(&mut self, hwnd: HWND) {
        if let Some(rect) = self.film_rect()
            && let Some(film) = &mut self.film
            && film.running
        {
            let next = (film.started.elapsed().as_millis() * RATE as u128 / 1000
                % film.count as u128) as u32;
            if next != film.frame {
                film.frame = next;
                self.samples.retain(|s| s.id != 3);
                unsafe {
                    InvalidateRect(hwnd, &rect, 0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn store_repaints_only_the_visible_movie_and_suspends_it_on_exit() {
        let _graphics = GraphicsToken::new();
        unsafe {
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW,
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
            for (en, scale) in [(true, 96), (false, 144)] {
                let mut ui = Ui {
                    page: 3,
                    store: true,
                    en,
                    scale,
                    owned: [true; themes::CATALOG.len()],
                    ..Default::default()
                };
                let mut s = PanelSurface::new(ui.dim(WIDTH), ui.dim(HEIGHT)).unwrap();
                s.paint(&mut ui, None);
                ui.sync_film(h, true);
                let rect = ui.film_rect().unwrap();
                let film = ui.film.as_mut().unwrap();
                assert_eq!(film.running, bar::animations());
                film.started = Instant::now() - Duration::from_secs(1);
                if film.running {
                    let before =
                        std::slice::from_raw_parts(s.pixels, (s.w * s.h) as usize).to_vec();
                    ui.advance_film(h);
                    s.paint(&mut ui, Some(rect));
                    let after = std::slice::from_raw_parts(s.pixels, before.len());
                    let mut changed = 0;
                    for (index, (a, b)) in before.iter().zip(after).enumerate() {
                        if a != b {
                            let (x, y) = (index as i32 % s.w, index as i32 / s.w);
                            assert!(
                                (rect.left..rect.right).contains(&x)
                                    && (rect.top..rect.bottom).contains(&y)
                            );
                            changed += 1;
                        }
                    }
                    assert!(changed > 100);
                }
                ui.sync_film(h, false);
                assert!(!ui.film.as_ref().unwrap().running);
                ui.film_slot = Some((STORE_TOP - SAMPLE_H, 0));
                assert!(ui.film_rect().is_none());
                ui.film_slot = Some((STORE_TOP - 15, 0));
                assert_eq!(ui.film_rect().unwrap().top, ui.dim(STORE_TOP));
                ui.pick_theme(0);
                ui.sync_film(h, true);
                assert!(ui.film.is_none());
            }
            DestroyWindow(h);
        }
    }
    #[test]
    fn store_uses_the_same_animation_for_every_library() {
        let _graphics = GraphicsToken::new();
        let mut ui = Ui {
            page: 3,
            scene: 3,
            preview_row: Some(STORE_CARD),
            ..Default::default()
        };
        let first = ui.preview_pixels(SAMPLE_W, SAMPLE_H);
        assert!(first.iter().any(|&c| (c >> 16) & 255 > 220));
        ui.owned.fill(true);
        ui.tint = 0x0088ff;
        assert_eq!(first, ui.preview_pixels(SAMPLE_W, SAMPLE_H));
        let film = ui.film.as_mut().unwrap();
        assert!(film.count > 24);
        film.frame = 24;
        assert_ne!(first, ui.preview_pixels(SAMPLE_W, SAMPLE_H));
        assert!(ui.orbit_view.is_none());
    }
}
