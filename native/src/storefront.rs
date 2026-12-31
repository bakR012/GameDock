//! Pixel storefront drawn at the dock's logical resolution. Reuse the last
//! frame while the user scrolls, changes themes or moves around the panel.
use super::*;
const H: i32 = 78;
#[derive(Clone, Copy, PartialEq, Eq)]
struct Frame {
    accent: u32,
    bg: u32,
    en: bool,
    hover: u32,
    press: i32,
    glint: i32,
}
#[derive(Default)]
pub(super) struct Banner {
    key: Option<Frame>,
    pixels: Vec<u32>,
}

struct Palette {
    ink: u32,
    secondary: u32,
    title_tint: u32,
    face: u32,
    deep: u32,
    bright: u32,
}
impl Frame {
    fn palette(self) -> Palette {
        let a = self.accent;
        Palette {
            ink: 0xf5f6fa,
            secondary: mix(0xe2e7ed, a, 21),
            title_tint: mix(a, 0xffffff, self.hover * 16 / 100),
            face: mix(0x10131a, a, 10),
            deep: mix(0x080b11, a, 6),
            bright: mix(0xf1f5ff, a, 35),
        }
    }
}
impl Banner {
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        debug_assert!(x >= 0 && x + w <= W && y >= 0 && y + h <= H);
        for row in y..y + h {
            let i = (row * W + x) as usize;
            self.pixels[i..i + w as usize].fill(color);
        }
    }
    fn backdrop(&mut self, f: Frame, p: &Palette) {
        for y in 0..H {
            for x in 0..W {
                let d = (x - 449) * (x - 449) + 5 * (y - 40) * (y - 40);
                let strength = (100 - d / 180).clamp(0, 100) as u32;
                let c = mix(p.face, p.deep, ((y * 28) / H) as u32);
                self.pixels[(y * W + x) as usize] =
                    mix(c, f.accent, strength * (10 + f.hover / 12) / 100);
            }
        }
    }
    fn round(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        for j in 0..h {
            let dy = (r - j.min(h - 1 - j) - 1).max(0);
            let left = r - ((r * r - dy * dy) as f32).sqrt().round() as i32;
            self.rect(x + left, y + j, w - 2 * left, 1, c);
        }
    }
    // Miniature dock showing three of GameDock's finishes. The centre tile
    // lifts on hover, like an icon on the actual dock.
    fn dock(&mut self, f: Frame, p: &Palette) {
        let y = 17 + f.press;
        self.round(383, y + 3, 148, 46, 12, p.deep);
        self.round(383, y, 148, 46, 12, mix(p.deep, f.accent, 62));
        self.round(384, y + 1, 146, 44, 11, mix(p.deep, f.accent, 12));
        let mid = 22 + f.press;
        let x = 394;
        // Water, a two-tone fish and a frond.
        self.round(x, mid, 36, 36, 8, 0x075772);
        for j in 0..32 {
            let inset = if !(3..29).contains(&j) { 4 } else { 2 };
            self.rect(
                x + inset,
                mid + 2 + j,
                36 - 2 * inset,
                1,
                mix(0x58d9ed, 0x023465, (j * 100 / 32) as u32),
            );
        }
        for (a, b) in [(9, 6), (16, 8), (24, 4)] {
            self.rect(x + a, mid + b, 2, 2, 0xc1faf8);
        }
        for i in 0..4 {
            self.rect(x + 7 + 2 * (i % 2), mid + 28 - i * 3, 3, 4, 0x5bdeb6);
            self.rect(x + 26 - 2 * (i % 2), mid + 30 - i * 2, 3, 3, 0x32b5a7);
        }
        let k = (f.hover / 30) as i32;
        self.rect(x + 6 + k, mid + 13, 4, 8, 0xff884c);
        self.round(x + 10 + k, mid + 13, 15, 8, 3, 0xffa34e);
        self.rect(x + 16 + k, mid + 13, 3, 8, 0xfff8e6);
        self.rect(x + 21 + k, mid + 15, 2, 2, p.deep);
        // Brushed metal with clipped pixel corners.
        let x = 485;
        for (d, c) in [
            (0, 0x091422),
            (2, 0x57727a),
            (3, 0xbaf8df),
            (5, 0x365964),
            (7, 0x18232e),
        ] {
            self.round(x + d, mid + d, 36 - d * 2, 36 - d * 2, (7 - d).max(1), c)
        }
        self.rect(x + 8, mid + 8, 20, 2, 0x2a404c);
        self.rect(x + 15, mid + 30, 6, 3, 0x83f5da);
        self.rect(x + 17, mid + 29, 2, 5, 0xeefff5);
        // The luminous disk remains warm against every system accent.
        let up = (f.hover / 18) as i32;
        let y = mid - 2 - up;
        self.round(435, y + 2, 44, 40, 9, p.deep);
        self.round(435, y, 44, 40, 9, mix(f.accent, p.bright, f.hover / 2));
        self.round(437, y + 2, 40, 36, 8, 0x0e0b16);
        for j in -14i32..=14 {
            for i in -18i32..=18 {
                let yy = j + i / 6;
                let d = i * i + yy * yy;
                let disk = if yy < 0 {
                    (d - 81).abs() < 24
                } else {
                    (d - 49).abs() < 14
                };
                let ring = (yy - 2).abs() * 12 + i.abs() <= 26;
                if disk || ring {
                    let c = if ring && yy == 2 {
                        0xfff7cc
                    } else if i < 0 {
                        0xffc15a
                    } else {
                        0xef6c2b
                    };
                    self.rect(457 + i, y + 20 + j, 1, 1, c);
                }
            }
        }
        self.round(451, 61, 12, 2, 1, f.accent);
    }
    fn shop(&mut self, f: Frame, p: &Palette) {
        let ink = p.deep;
        let timber = mix(0x252a38, f.accent, 26);
        let metal = mix(0x101720, f.accent, 55);
        let trim = f.accent;
        let light = mix(0xffcb86, 0xffedc0, f.hover);
        let y = 22 + f.press - (f.hover / 33) as i32;
        // Stoop, panelling and mullioned glass.
        self.rect(23, 67, 79, 4, ink);
        self.rect(28, 64, 69, 4, metal);
        self.rect(32, 31, 61, 34, ink);
        self.rect(35, 33, 55, 29, timber);
        self.rect(38, 36, 29, 22, ink);
        for x in [40, 49, 58] {
            self.rect(x, 38, 7, 17, light);
            self.rect(x, 38, 7, 5, 0xffeaaa);
            self.rect(x, 50, 7, 5, 0xf68848);
        }
        self.rect(39, 44, 26, 2, timber);
        self.rect(36, 56, 32, 3, trim);
        self.rect(43, 51, 5, 4, metal);
        self.rect(52, 52, 7, 3, 0xbf5051);
        self.rect(69, 36, 19, 28, ink);
        self.rect(71, 38, 15, 24, light);
        let door = 15 - (f.hover / 10) as i32;
        self.rect(71, 38, door, 24, metal);
        self.rect(72, 40, door - 2, 12, light);
        self.rect(70 + door - 3, 54, 3, 2, 0xffd591);
        self.rect(67, 63, 22, 2, 0xffdb9b);
        // Striped awning with the GameDock mark on the shop sign.
        self.rect(29, y - 3, 67, 8, ink);
        self.rect(31, y - 1, 63, 5, metal);
        self.rect(26, y + 9, 73, 8, ink);
        for i in 0..7 {
            let x = 27 + 10 * i;
            let (a, b) = if i % 2 == 0 {
                (trim, metal)
            } else {
                (0xfffdf6, 0xcdd6db)
            };
            for j in 0..5 {
                let skew = (3 - i) * (4 - j) / 4;
                self.rect(x + skew, y + 1 + j * 2, 10, 2, a);
            }
            self.rect(x, y + 10, 10, 3, b);
            self.rect(x + 1, y + 13, 8, 2, b);
        }
        self.rect(32, y, 60, 2, p.bright);
        self.round(44, y - 14, 36, 16, 3, ink);
        self.round(46, y - 12, 32, 12, 2, metal);
        for x in [55, 63] {
            self.round(x, y - 11, 7, 7, 2, 0xffffff);
            self.rect(x + 3, y - 8, 2, 2, metal);
        }
        self.rect(55, y - 3, 15, 2, 0xffffff);
    }
    fn title(&mut self, f: Frame, p: &Palette) {
        let glyphs = [
            [31, 4, 4, 4, 4, 4, 4],
            [17, 17, 17, 31, 17, 17, 17],
            [31, 16, 16, 30, 16, 16, 31],
            [17, 27, 21, 21, 17, 17, 17],
            [15, 16, 16, 14, 1, 1, 30],
            [14, 17, 17, 17, 17, 17, 14],
            [30, 17, 17, 30, 20, 18, 17],
        ];
        for (i, g) in [0, 1, 2, 3, 2, 7, 4, 0, 5, 6, 2].into_iter().enumerate() {
            if g == 7 {
                continue;
            }
            for (j, row) in glyphs[g].iter().enumerate() {
                for k in 0..5 {
                    if row & (16 >> k) != 0 {
                        let x = 126 + i as i32 * 18 + k * 3;
                        let y = 16 + j as i32 * 3 + f.press;
                        let c = if i < 5 { p.ink } else { p.title_tint };
                        let hi = (34 - (x - f.glint).abs()).max(0) as u32;
                        self.rect(x, y + 2, 3, 3, p.deep);
                        self.rect(x, y, 3, 3, mix(c, 0xffffff, hi * 2));
                    }
                }
            }
        }
    }
    fn frame(&mut self, f: Frame, p: &Palette) {
        let trim = mix(p.deep, f.accent, 78 + f.hover * 22 / 100);
        for y in 0..H {
            for x in 0..W {
                let u = x.min(W - 1 - x);
                let v = y.min(H - 1 - y);
                if u >= 15 && v >= 15 {
                    continue;
                }
                let dx = (15 - u).max(0);
                let dy = (15 - v).max(0);
                let edge = 15.5 - (((dx * dx + dy * dy) as f32).sqrt());
                let i = (y * W + x) as usize;
                let shine = (80 - (x - f.glint + y / 2).abs()).max(0) as u32;
                let edge_color = mix(trim, p.bright, shine);
                let cover = |z: f32| (100. * z.clamp(0., 1.)).round() as u32;
                let base = mix(edge_color, self.pixels[i], cover(edge - 1.9));
                self.pixels[i] = mix(f.bg, base, cover(edge));
            }
        }
    }
    fn paint(&mut self, f: Frame, p: &Palette) {
        if self.key == Some(f) {
            return;
        }
        self.pixels.resize((W * H) as usize, 0);
        self.backdrop(f, p);
        self.dock(f, p);
        self.shop(f, p);
        if f.en {
            self.title(f, p);
        }
        self.frame(f, p);
        if !f.en {
            for row in self.pixels.as_chunks_mut::<{ W as usize }>().0 {
                row.reverse();
            }
        }
        self.key = Some(f);
    }
}

impl Ui {
    pub(super) fn store_banner(&mut self, dc: HDC) {
        let heat = self.hover(53).max(if self.focus == 53 { 100 } else { 0 });
        let dy = (self.pressure(53) * 2 / 100) as i32;
        let f = Frame {
            bg: self.bg(),
            en: self.en,
            accent: self.accent,
            hover: heat,
            press: dy,
            glint: self.fx.store_glint().unwrap_or(45 + heat as i32 * 5),
        };
        let p = f.palette();
        self.banner.paint(f, &p);
        let left = self.x(X, W);
        bitmap(
            dc,
            self.dim(left),
            self.dim(BANNER_Y),
            self.dim(left + W) - self.dim(left),
            self.dim(BANNER_Y + H) - self.dim(BANNER_Y),
            W,
            H,
            &self.banner.pixels,
        );
        if !self.en {
            self.text(
                dc,
                [X + 126, BANNER_Y + 5 + dy, 225, 36],
                "متجر المظاهر",
                23,
                true,
                p.title_tint,
                false,
            );
        }
        self.text(
            dc,
            [X + 126, BANNER_Y + 41 + dy, 253, 24],
            self.t(
                "Browse free and premium themes",
                "تصفّح المظاهر المجانية والمدفوعة",
            ),
            14,
            false,
            p.secondary,
            false,
        );
        let x = X + 548;
        let y = BANNER_Y + 18 + dy;
        self.box_at(dc, x - 2, y - 2, 46, 46, 23, p.deep);
        self.box_at(dc, x, y, 42, 42, 21, mix(self.accent, 0xffffff, heat / 3));
        self.text(
            dc,
            [x - 1 + (heat / 28) as i32, y, 42, 42],
            if self.en { "\u{e72a}" } else { "\u{e72b}" },
            18,
            true,
            0x261f32,
            true,
        );
        self.spot(53, [X, BANNER_Y, W, H]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn storefront_follows_accent_and_mirrors_the_scene() {
        let mut banner = Banner::default();
        let mut f = Frame {
            accent: 0x5aafec,
            bg: 0x131321,
            en: true,
            hover: 0,
            press: 0,
            glint: 46,
        };
        banner.paint(f, &f.palette());
        let original = banner.pixels.clone();
        assert_eq!(original[0], f.bg);
        f.en = false;
        banner.paint(f, &f.palette());
        for y in 0..H {
            for x in 0..120 {
                assert_eq!(
                    original[(y * W + x) as usize],
                    banner.pixels[(y * W + W - x - 1) as usize]
                );
            }
        }
        f.en = true;
        f.accent = 0xabdf74;
        banner.paint(f, &f.palette());
        let i = (32 * W + 360) as usize;
        assert_ne!(banner.pixels[i], original[i]);
        for hover in 0..=100 {
            f.hover = hover;
            f.press = (hover % 3) as i32;
            banner.paint(f, &f.palette());
            assert_eq!(banner.pixels[0], f.bg);
        }
    }
}
