//! Black Hole. A small, layered pixel renderer, shared by the native dock and the
//! settings view. Geometry is rebuilt only on a style / scale change.
use super::*;
use std::f32::consts::{PI, TAU};

pub(crate) const WIDTH: i32 = 568;
pub(crate) const HEIGHT: i32 = 190;
const HALF: f32 = WIDTH as f32 * 0.5;
const MID: f32 = 99.;
const R: f32 = 264.;
const CORE: f32 = 0.14;
const MAX: usize = 24;
const TABLE: usize = 1024;
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Palette {
    version: u8,
    ramps: [[u32; 7]; 5],
}
impl Palette {
    pub(crate) fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > 2048 {
            return None;
        }
        let p: Self = serde_json::from_slice(bytes).ok()?;
        (p.version == 1 && p.ramps.iter().flatten().all(|c| *c <= 0xffffff)).then_some(p)
    }
    fn sample() -> Self {
        Self {
            version: 1,
            ramps: [[
                0x1c0d19, 0x571e1b, 0xab3e17, 0xed7726, 0xffb243, 0xffdf90, 0xfff8df,
            ]; 5],
        }
    }
}
pub(crate) const COLORS: [u32; 5] = [0xffaa52, 0xbf89ff, 0x63d5ff, 0xff626a, 0x5ceaba];
pub(crate) const HALOS: [u32; 5] = [0xa0b9ff, 0xffcd89, 0xc590ff, 0x71f7ea, 0xe5efff];

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Style {
    pub palette: usize,
    pub halo: usize,
    pub scale: usize,
    pub tilt: usize,
    pub depth: usize,
    pub icons: usize,
    pub density: usize,
    pub speed: usize,
    pub glow: usize,
    pub grain: usize,
    pub motion: bool,
    pub drift: bool,
    pub trails: bool,
    pub sparks: bool,
    pub reverse: bool,
    pub top: bool,
    pub side: usize,
    pub screen: usize,
    #[serde(skip)]
    pub visible: usize,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            palette: 0,
            halo: 0,
            scale: 2,
            tilt: 3,
            depth: 2,
            icons: 2,
            density: 1,
            speed: 2,
            glow: 2,
            grain: 1,
            motion: true,
            drift: false,
            trails: true,
            sparks: true,
            reverse: false,
            top: false,
            side: 1,
            screen: 0,
            visible: 12,
        }
    }
}
impl Style {
    pub(crate) fn valid(self) -> bool {
        [
            self.palette,
            self.halo,
            self.scale,
            self.tilt,
            self.depth,
            self.icons,
            self.speed,
            self.glow,
        ]
        .iter()
        .all(|&i| i < 5)
            && self.density < 4
            && self.grain < 3
            && self.side < 3
    }
    fn incline(self) -> f32 {
        [-0.095, 0., 0.054, 0.11, 0.16][self.tilt]
    }
    fn amplitude(self) -> f32 {
        [0.124, 0.155, 0.19, 0.213, 0.236][self.depth]
    }
    fn diameter(self) -> f32 {
        [25., 30., 35., 40., 45.][self.icons]
    }
    pub fn accent(self) -> u32 {
        COLORS[self.palette]
    }
    fn sign(self) -> f32 {
        if self.reverse { -1. } else { 1. }
    }
    pub fn size(self) -> f32 {
        [0.66, 0.82, 1., 1.17, 1.38][self.scale]
    }
    fn max_front(self) -> f32 {
        [5.45, 7.1, 9.15, 11.1][self.density]
    }
    fn rate(self) -> f32 {
        [0.4, 0.7, 1., 1.5, 2.25][self.speed]
    }
}

// Exact common period prevents displacement jitter after days of uptime.
fn cycle_rate(speed: f32) -> f32 {
    (speed * 64.).round() / 64.
}
fn sat(v: f32) -> f32 {
    v.clamp(0., 1.)
}
fn smooth(x: f32) -> f32 {
    let a = sat(x);
    a * a * (3. - 2. * a)
}
fn bell(x: f32) -> f32 {
    (-x * x).exp()
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let w = (sat(t) * 256.) as u32;
    let part = |n: u32| (((a >> n & 255) * (256 - w) + (b >> n & 255) * w) >> 8) << n;
    part(0) | part(8) | part(16) | part(24)
}
fn seed(mut i: u32) -> f32 {
    i ^= i >> 16;
    i = i.wrapping_mul(0x7feb352d);
    i ^= i >> 15;
    i = i.wrapping_mul(0x846ca68b);
    ((i ^ (i >> 16)) >> 8) as f32 / 16_777_216.
}
fn ink(ramp: [u32; 7], level: f32) -> u32 {
    let f = sat(level) * 6.;
    let i = (f as usize).min(5);
    mix(ramp[i], ramp[i + 1], f - i as f32)
}

// Distinct rear, lensed underside and foreground images of the same disk.
// Each texel records its radial band and phase, not a frame of an animation.
struct Plasma {
    // The largest grid has fewer than 2^24 pixels. Retain the exact
    // 8-bit alpha previously calculated on every frame in the high byte.
    slot_alpha: u32,
    radiance: f32,
    rate: f32,
    phase: f32,
    stripe: f32,
    scatter: f32,
}
struct Lens {
    base: Vec<u32>,
    fields: Vec<Plasma>,
    tones: [u32; 256],
    wave: [f32; TABLE],
    width: i32,
    height: i32,
    factor: f32,
}
impl Lens {
    fn shared(style: Style, pack: Palette) -> std::rc::Rc<Self> {
        use std::rc::{Rc, Weak};
        type Key = (usize, usize, usize, [u32; 7]);
        thread_local! {
            static LAST: RefCell<Option<(Key,Weak<Lens>)>> = const { RefCell::new(None) };
        }
        // All dock surfaces on this thread use the same geometry, including
        // monitors with different DPI. Do not keep it alive after a theme switch.
        let key = (
            style.tilt,
            style.grain,
            style.glow,
            pack.ramps[style.palette],
        );
        LAST.with(|slot| {
            if let Some((stored, weak)) = slot.borrow().as_ref()
                && *stored == key
                && let Some(lens) = weak.upgrade()
            {
                return lens;
            }
            let lens = Rc::new(Self::new(style, pack));
            slot.replace(Some((key, Rc::downgrade(&lens))));
            lens
        })
    }
    fn new(style: Style, pack: Palette) -> Self {
        let width = [532, 384, 284][style.grain];
        let factor = width as f32 / WIDTH as f32;
        let height = (HEIGHT as f32 * factor).round() as i32;
        assert!(width * height < 1 << 24);
        let mut base = vec![0; (width * height) as usize];
        let mut fields = Vec::with_capacity((width * height / 5) as usize);
        let intensity = [0.18, 0.55, 0.90, 1.28, 1.75][style.glow];
        let pal = pack.ramps[style.palette];
        for j in 0..height {
            for i in 0..width {
                let slot = (j * width + i) as usize;
                let x = ((i as f32 + 0.5) / factor - HALF) / R;
                let v = ((j as f32 + 0.5) / factor - MID) / R;
                let dist = x.hypot(v);
                let y = v + style.incline() * x;
                let a = x.abs();
                let edge =
                    smooth((1.005 - a) * 10.) * smooth(((height - 1 - j).min(j)) as f32 * 0.14);
                if edge <= 0. {
                    continue;
                }
                let grain = seed(slot as u32) - 0.5;
                let bias = if (i + j) % 2 == 0 { 0.5 } else { -0.5 };
                let dither = bias * 0.77 + grain * 0.73;
                // Away from the singularity the two sides become a thin tilted ellipse.
                // Bend the far side into a broad arch; the near side crosses the shadow.
                let warp = (0.196 * bell((x + 0.01) * 3.32)
                    + 0.024 * bell(x * 4.1) * (x * 7.4).powi(2))
                    * smooth((0.63 - a) * 7.);
                // The inner image bends toward the horizon faster than the outer
                // filaments. Both sides meet tangentially at the tips.
                let inner = warp * smooth((0.436 - a) * 6.9);
                let rear_y = (-y - inner) / (0.125 + warp - inner);
                let back = if rear_y >= 0. { x.hypot(rear_y) } else { 2. };
                let front = if y >= 0. { x.hypot(y / 0.111) } else { 2. };
                let under = (x * 0.94).hypot((v - 0.012) * 1.065);
                let tint = 0.56 - 0.37 * (3.7 * x + 0.13).tanh();
                // Compress weaker light into a transparent coloured fringe, no opaque plate.
                let glow = (0.56 * bell((dist - 0.224) * 8.5)
                    + 0.44 * bell((dist - 0.272) * 17.)
                    + bell(y * 10.) * 0.8
                    + 0.65 * bell((y + warp + 0.068) * 15.))
                    * intensity
                    * edge;
                let fog = sat(glow * (0.29 + 0.3 * tint) + dither * 0.017);
                let mut px = if fog > 0.025 {
                    rgba(
                        ink(pal, 0.08 + 0.31 * tint * sat(glow)),
                        (fog * 168.) as u32,
                    )
                } else {
                    0
                };
                if dist < 0.234 {
                    let dark = smooth((0.234 - dist) / 0.104);
                    px = over(rgba(0x080612, (dark * 175.) as u32), px);
                }
                if dist < CORE + 0.01 {
                    let rim = smooth((CORE + 0.01 - dist) * 100.);
                    px = over(rgba(ink(pal, 0.28 + tint * 0.42), (rim * 162.) as u32), px);
                    if dist < CORE + 0.002 {
                        px = over(
                            rgba(
                                0x010107,
                                (sat((CORE - dist) * R * factor + 0.62) * 255.) as u32,
                            ),
                            px,
                        );
                    }
                }
                // Keep the empty space between the disk and its icons draggable.
                if px == 0 && x * x + (y / 0.192).powi(2) < 0.95 {
                    px = 0x01000000
                }
                base[slot] = px;
                let front_edge = front + dither * 0.034;
                let back_edge = back + dither * 0.039;
                let bottom = under + dither * 0.010;
                let (r, az, mut power, alpha, frag) = if (0.188..1.01).contains(&front_edge) {
                    let z = (front_edge - 0.188) / 0.822;
                    (
                        z,
                        (y / 0.111).atan2(x),
                        1.00,
                        smooth(z * 27.) * smooth((1. - z) * 4.7),
                        1.,
                    )
                } else if (0.222..1.01).contains(&back_edge) {
                    let z = (back_edge - 0.222) / 0.788;
                    (
                        z,
                        (-rear_y).atan2(x),
                        0.947,
                        smooth(z * 19.) * smooth((1. - z) * 5.),
                        0.91,
                    )
                } else if v > 0.026 && (0.168..0.266).contains(&bottom) {
                    let z = (bottom - 0.168) / 0.098;
                    (
                        z,
                        v.atan2(x),
                        0.72,
                        smooth(z * 7.) * smooth((1. - z) * 4.4) * smooth((v - 0.026) * 13.),
                        0.69,
                    )
                } else if (dist - CORE).abs() < 0.004 && v > 0. && x < 0.11 {
                    (0.25, v.atan2(x), 1.18, 0.84, 0.44)
                } else {
                    continue;
                };
                let outward = sat(1. - r);
                let alpha = sat(alpha * 1.42 + dither * (1. - alpha) * 0.59) * edge;
                if alpha < 0.03 {
                    continue;
                }
                // Radial turbulence: bands stay in the orbital plane as material advances.
                let freq = r + 0.010 * (az * 5. + r * 6.).sin() + grain * 0.008;
                let filament = 0.046 * (freq * 67. + (r * 9.).sin()).sin()
                    + 0.025 * (freq * 142.).sin()
                    + 0.065 * (freq * 34.).cos()
                    + grain * 0.041
                    + 0.105 * bell((freq - 0.43) * 18.)
                    - 0.14 * bell((freq - 0.59) * 20.)
                    + 0.074 * bell((freq - 0.72) * 24.)
                    - 0.135 * bell((freq - 0.82) * 29.);
                let hot = smooth((-x + 0.04) * 2.65) * smooth((x + 1.) * 4.);
                power *= 0.126
                    + 0.401 * tint
                    + 0.252 * outward
                    + 0.138 * hot
                    + 0.112 * bell((r - 0.18) * 4.)
                    + 0.053 * (intensity - 0.9)
                    + filament;
                fields.push(Plasma {
                    slot_alpha: slot as u32 | (((alpha * 255.) as u32) << 24),
                    radiance: power,
                    rate: cycle_rate((1.25 - 0.84 * r) * frag),
                    phase: az - 2.5 * r,
                    stripe: freq * 32.,
                    scatter: grain,
                });
            }
        }
        Self {
            base,
            fields,
            width,
            height,
            factor,
            tones: std::array::from_fn(|i| ink(pal, i as f32 / 255.)),
            wave: std::array::from_fn(|i| (i as f32 * TAU / TABLE as f32).sin()),
        }
    }
    #[inline]
    fn sine(&self, a: f32) -> f32 {
        self.wave[((a * (TABLE as f32 / TAU)) as i32 as usize) & (TABLE - 1)]
    }
    fn colorize(&self, buf: &mut [u32], t: f32, burst: f32) {
        for p in &self.fields {
            let a = p.phase - t * p.rate;
            let cloud = self.sine(a * 3. + p.stripe * 0.44);
            let thread = self.sine(a * 9. + p.stripe + cloud * 0.7 + p.scatter * 0.33);
            let ray = self.sine(a * 2. + 1.2);
            let fleck = self.sine(a * 23. + p.stripe * 2. + p.scatter * 1.3);
            let glint = sat((thread * 0.69 + fleck * 0.31 - 0.67) * 3.0);
            let light = p.radiance
                + 0.062 * cloud
                + thread * 0.056
                + fleck * 0.039
                + glint * glint * (0.14 + 0.25 * burst)
                + 0.112 * burst * ray.max(0.);
            // Compact knots of light travel along two of the brighter bands.
            let knot = sat((self.sine(2. * p.phase - 2. * t) - 0.955) * 22.);
            let band =
                sat(1. - (p.stripe - 6.5).abs() * 0.69) + sat(1. - (p.stripe - 13.4).abs() * 1.08);
            let light = light + band * knot * (0.24 + burst * 0.28);
            let idx = (p.slot_alpha & 0xffffff) as usize;
            let color = self.tones[(sat(light) * 255.) as usize];
            buf[idx] = over(rgba(color, p.slot_alpha >> 24), buf[idx]);
        }
    }
}

// Draw in the same coarse grid as the plasma. Stars only appear on impulse.
fn stamp(px: &mut [u32], w: i32, x: i32, y: i32, c: u32, opacity: f32) {
    if x < 0 || x >= w || y < 0 || opacity <= 0. {
        return;
    }
    if let Some(p) = px.get_mut((y * w + x) as usize) {
        *p = over(rgba(c, (sat(opacity) * 255.) as u32), *p);
    }
}
fn flare(px: &mut [u32], w: i32, x: i32, y: i32, c: u32, size: i32, opacity: f32) {
    for i in 1..=size {
        let f = opacity * (1. - i as f32 / (size + 1) as f32);
        for (dx, dy) in [(i, 0), (-i, 0), (0, i), (0, -i)] {
            stamp(px, w, x + dx, y + dy, c, f);
        }
    }
    stamp(px, w, x, y, 0xffffff, opacity);
}
#[derive(Clone, Copy)]
struct Wake {
    time: f32,
    phase: f32,
    burst: f32,
    energy: f32,
    sweep: f32,
}
impl Lens {
    fn wake(&self, px: &mut [u32], style: Style, motion: Wake, front: bool) {
        let Wake {
            time,
            phase,
            burst,
            energy,
            sweep,
        } = motion;
        let color = HALOS[style.halo];
        let cx = HALF * self.factor;
        let cy = MID * self.factor;
        let unit = R * self.factor;
        let w = self.width;
        if style.trails {
            // Each ray has a fast white tip, tapering fragments and a trailing companion.
            for k in 0..24 {
                if (k < 4) != front {
                    continue;
                }
                let rng = seed(k * 7711 + 31);
                let range = if front {
                    0.162 + rng * 0.062
                } else {
                    0.266 + 0.063 * rng
                };
                let alpha = (if front {
                    0.06 + burst * 0.58
                } else {
                    0.5 + burst * 0.57 + energy * 0.18
                }) * sweep.abs();
                let a = phase * cycle_rate(1.7 + 0.8 * rng) + k as f32 * 2.4;
                let len = (0.22 + 0.58 * seed(k * 17) + burst * 0.80) * unit * range;
                let n = (len * 1.35).ceil() as i32;
                for l in 0..=n {
                    let t = l as f32 / n as f32;
                    let b = a - t * len / (range * unit) * sweep;
                    let radius = range * (1. + t * (0.015 + 0.09 * burst));
                    let x = radius * self.sine(b + PI * 0.5) * if front { 1. } else { 1.28 };
                    let y = radius * self.sine(b) * if front { 1. } else { 0.98 };
                    if y + x * style.incline() > -0.097 && y + x * style.incline() < 0.115 {
                        continue;
                    }
                    let fade = sat((1. - t) * 1.3) * (0.68 + 0.32 * self.sine(t * 25. + a));
                    let glow = if l < 3 {
                        mix(color, 0xffffff, 0.86)
                    } else {
                        color
                    };
                    let u = (cx + x * unit) as i32;
                    let v = (cy + y * unit) as i32;
                    stamp(px, w, u, v, glow, alpha * fade);
                    if !front && k % 4 == 1 {
                        stamp(px, w, u, v + 1, color, 0.46 * alpha * fade);
                        stamp(px, w, u, v - 1, color, 0.18 * alpha * fade);
                    }
                    if l == 0 && k % 3 == 1 {
                        flare(px, w, u, v, glow, if burst > 0.3 { 3 } else { 1 }, alpha);
                    }
                }
            }
        }
        if front && style.sparks && burst > 0.01 {
            for i in 0..94 {
                let t = seed(i * 317 + 2);
                let a = seed(i * 129 + 9) * TAU + phase * cycle_rate(0.37 + t);
                let b = 0.3 + 0.69 * t;
                let x = self.sine(a + PI * 0.5) * b;
                let y = self.sine(a) * (0.175 + 0.14 * seed(i * 29)) - x * style.incline();
                let o = burst
                    * smooth((0.32 - y.abs()) * 17.)
                    * sat(0.42 + 0.65 * self.sine(time * 5. + t * 68.));
                let c = if i % 3 == 0 { style.accent() } else { color };
                let u = (cx + x * unit) as i32;
                let v = (cy + y * unit) as i32;
                flare(px, w, u, v, c, if i % 6 == 1 { 2 } else { 0 }, o);
            }
        }
    }
}

#[derive(Default, Clone, Copy, Debug)]
struct Body {
    index: usize,
    x: f32,
    y: f32,
    depth: f32,
    size: f32,
    opacity: f32,
    focus: f32,
}
impl Body {
    fn contains(self, x: f32, y: f32) -> bool {
        let r = self.size * 0.55 + 2. + self.focus * 5.;
        self.depth >= 0. && self.opacity > 0.42 && (x - self.x).abs() < r && (y - self.y).abs() < r
    }
}
fn signed_distance(a: f64, n: usize) -> f64 {
    let len = n.max(1) as f64;
    (a + len * 0.5).rem_euclid(len) - len * 0.5
}
fn project(style: Style, count: usize, index: usize, distance: f32, focus: f32) -> Body {
    // The front has more arc length. The back is compressed and converges behind
    // the shadow. Extra entries spend their time occluded, never duplicated.
    let span = [0.312, 0.37, 0.407, 0.45][style.density];
    let half = if count == 3 {
        (count as f32 * span).max(1.035)
    } else {
        (count as f32 * span).min(
            style
                .max_front()
                .min(style.visible.clamp(1, 24) as f32 + 0.1)
                * 0.5,
        )
    };
    let returning = distance.abs() > half;
    let back = (count as f32 * 0.5 - half).clamp(0.01, 3.2);
    let q = if returning {
        sat(1. - (distance.abs() - half) / back)
    } else {
        sat(distance.abs() / half.max(0.01))
    };
    // Widen the spacing at each end only for busy orbits. The furthest
    // foreground icon always remains selectable, even at the largest size.
    let spread = sat((half - 3.55) * 0.32 + (style.diameter() - 35.).max(0.) * 0.016);
    let curved = q * (1.42 - q * q * (0.34 + 0.08 * q * q));
    let x = (curved + (q - curved) * spread) * distance.signum();
    let z = (0.5 * PI * q).cos() * if returning { -1. } else { 1. };
    let shy = smooth((-z) * 3.5);
    let orbit = x * 0.951;
    let mut y = z * style.amplitude() * (1. - 0.13 * shy) - orbit * style.incline()
        + 0.024 * (1. - z) * smooth(1. + z * 6.);
    let fade = if returning {
        smooth((x.abs() - 0.45) * 2.7)
    } else {
        1.
    };
    let scale = 0.74 + 0.26 * z - 0.06 * shy;
    let width = style.diameter() * (4. / half.max(4.)).sqrt();
    let size = width * scale * (1. + focus * 0.31);
    y -= (focus * 8.) / R;
    y = y.min((HEIGHT as f32 - MID - size * 0.52 - 3.) / R);
    Body {
        index,
        x: HALF + orbit * R,
        y: MID + y * R,
        depth: z,
        size,
        opacity: fade * (1. - shy * 0.72),
        focus,
    }
}
fn mul_blend(a: u32, b: u32, v: u32) -> u32 {
    let parts = |x: u32, y: u32| ((x & 0xff00ff) * (256 - v) + (y & 0xff00ff) * v) >> 8 & 0xff00ff;
    parts(a, b) | (parts(a >> 8, b >> 8) << 8)
}
pub(super) fn sample(raw: &[u8], x: f32, y: f32) -> u32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let at = |i: i32, j: i32| {
        if !(0..32).contains(&i) || !(0..32).contains(&j) {
            return 0;
        }
        let p = ((j * 32 + i) * 4) as usize;
        u32::from_le_bytes(raw[p..p + 4].try_into().unwrap())
    };
    let u = ((x - ix as f32) * 256.) as u32;
    let v = ((y - iy as f32) * 256.) as u32;
    mul_blend(
        mul_blend(at(ix, iy), at(ix + 1, iy), u),
        mul_blend(at(ix, iy + 1), at(ix + 1, iy + 1), u),
        v,
    )
}
fn draw_body(c: &mut Canvas, raw: &[u8], b: Body, style: Style, t: f32) {
    if raw.len() != 4096 || b.opacity <= 0.01 {
        return;
    }
    let s = c.w as f32 / WIDTH as f32;
    let x = b.x * s;
    let y = b.y * s;
    let d = b.size * s;
    let f = b.focus;
    let opacity = b.opacity;
    let l = (x - d * 0.5).floor() as i32;
    let top = (y - d * 0.5).floor() as i32;
    let a = (d * 0.96).ceil() as i32;
    let accent = style.accent();
    let glow = 0.97;
    for j in (y as i32 - a).max(0)..(y as i32 + a).min(c.h) {
        for i in (x as i32 - a).max(0)..(x as i32 + a).min(c.w) {
            let dx = (i as f32 + 0.5 - x) / d;
            let dy = (j as f32 + 0.5 - y) / d;
            let r = dx * dx + dy * dy;
            let bg = &mut c.pixels[(j * c.w + i) as usize];
            let shadow = sat(1. - (r - dy * 0.12) * 1.68);
            if shadow > 0. {
                *bg = over(
                    rgba(0x04020b, (shadow * shadow * 227. * opacity) as u32),
                    *bg,
                )
            }
            if f > 0. && r < 0.82 {
                let glow = sat(1. - r * 1.21) * glow;
                *bg = over(rgba(accent, (f * glow * glow * 180.) as u32), *bg);
            }
        }
    }
    // Premultiplied sampling preserves the original icon, including its silhouette.
    for j in (top - 1).max(0)..(top + d.ceil() as i32 + 2).min(c.h) {
        for i in (l - 1).max(0)..(l + d.ceil() as i32 + 2).min(c.w) {
            let u = ((i as f32 + 0.5 - x) / d + 0.5) * 32. - 0.5;
            let v = ((j as f32 + 0.5 - y) / d + 0.5) * 32. - 0.5;
            let mut fg = sample(raw, u, v);
            // Slightly soften square game tiles, leaving alpha-cut silhouettes intact.
            let edge = ((u - 15.5).abs() - 11.5)
                .max(0.)
                .hypot(((v - 15.5).abs() - 11.5).max(0.));
            if edge > 3.5 {
                fg = alpha(fg, (sat(4.5 - edge) * 255.) as u32)
            }
            if fg == 0 {
                continue;
            }
            let pixel = &mut c.pixels[(j * c.w + i) as usize];
            let fg = if opacity < 1.0 {
                alpha(fg, (opacity * 255.) as u32)
            } else {
                fg
            };
            *pixel = over(fg, *pixel);
        }
    }
    if f > 0.02 {
        let color = mix(accent, 0xffffff, 0.51);
        for k in 0..2 {
            let n = (3.2 * d).ceil() as i32;
            for j in 0..n {
                let q = j as f32 / n as f32;
                let a = t * 2.4 + PI * k as f32 - 2.25 * q;
                let u = (x + d * 0.65 * a.cos()) as i32;
                let v = (y + d * 0.65 * a.sin()) as i32;
                stamp(&mut c.pixels, c.w, u, v, color, f * (1. - q) * 0.85);
                stamp(&mut c.pixels, c.w, u, v + 1, accent, f * (1. - q) * 0.38);
                if j == 0 {
                    flare(&mut c.pixels, c.w, u, v, color, (s * 2.4).round() as i32, f)
                }
            }
        }
    }
}

struct Scene {
    palette: Palette,
    style: Style,
    lens: std::rc::Rc<Lens>,
    buf: Vec<u32>,
    canvas: Canvas,
    // Camera measured in library slots. Periodic renormalization prevents
    // precision loss when the wheel is spun for hours.
    camera: f64,
    target: f64,
    velocity: f64,
    phase: f32,
    age: f32,
    burst: f32,
    boost: f32,
    heat: f32,
    resting: f32,
    sweep: f32,
    hover: Option<usize>,
    focus: Vec<f32>,
    visible: Vec<Body>,
    initials: std::collections::HashMap<String, Vec<u8>>,
}
impl Scene {
    #[cfg(test)]
    fn new(style: Style, count: usize, width: i32) -> Self {
        Self::with_palette(style, count, width, Palette::sample())
    }
    fn with_palette(style: Style, count: usize, width: i32, palette: Palette) -> Self {
        let lens = Lens::shared(style, palette);
        let buf = lens.base.clone();
        let height = (width * HEIGHT + WIDTH / 2) / WIDTH;
        let center = if count == 2 {
            0.5
        } else {
            (count.min(7) / 2) as f64
        };
        let mut s = Self {
            style,
            lens,
            palette,
            buf,
            canvas: Canvas {
                pixels: vec![0; (width * height) as usize],
                w: width,
                h: height,
            },
            camera: center,
            target: center,
            velocity: 0.,
            phase: 0.,
            age: 0.,
            burst: 0.,
            boost: 0.,
            heat: 0.,
            resting: 0.,
            sweep: style.sign(),
            hover: None,
            focus: vec![0.; count],
            visible: Vec::with_capacity(MAX),
            initials: Default::default(),
        };
        s.project();
        s
    }
    fn configure(&mut self, style: Style, width: i32) {
        if self.style.tilt != style.tilt
            || self.style.palette != style.palette
            || self.style.grain != style.grain
            || self.style.glow != style.glow
        {
            self.lens = Lens::shared(style, self.palette);
            self.buf.resize(self.lens.base.len(), 0);
        }
        self.style = style;
        if self.canvas.w != width {
            self.canvas.w = width;
            self.canvas.h = (width * HEIGHT + WIDTH / 2) / WIDTH;
            self.canvas
                .pixels
                .resize((self.canvas.w * self.canvas.h) as usize, 0)
        }
        self.project()
    }
    fn project(&mut self) {
        self.visible.clear();
        let n = self.focus.len();
        if n == 0 {
            return;
        }
        let start = self.camera.round() as i64 - (n.min(MAX) / 2) as i64;
        for k in 0..n.min(MAX) {
            let id = (start + k as i64).rem_euclid(n as i64) as usize;
            let delta = signed_distance(id as f64 - self.camera, n) as f32;
            let limit = self.style.visible.clamp(1, MAX);
            let mut b = project(self.style, n, id, delta, self.focus[id]);
            if limit < n {
                // Crossfade at the two ends while scrolling. At rest the extra
                // slot for even limits lies on the positive side of the arc.
                let bias = if limit.is_multiple_of(2) { 0.5 } else { 0. };
                b.opacity *= smooth(0.5 * (limit as f32 + 1.) - (delta - bias).abs());
            }
            if b.opacity > 0.01 {
                self.visible.push(b)
            }
        }
        self.visible
            .sort_unstable_by(|a, b| a.depth.total_cmp(&b.depth));
    }
    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        self.visible
            .iter()
            .rev()
            .find(|b| b.contains(x, y))
            .map(|b| b.index)
    }
    fn wheel(&mut self, steps: f64) {
        let n = self.focus.len();
        let dir = self.style.sign() as f64;
        self.resting = 1.15;
        self.hover = None;
        if n > 1 {
            self.target += steps * dir;
            // Retain the destination for large trackpad deltas, without a long tail.
            if (self.target - self.camera).abs() > n as f64 + 4. {
                self.target = self.camera + (self.target - self.camera) % (n as f64);
            }
        }
        self.boost = (self.boost + steps as f32 * dir as f32 * 3.95).clamp(-10., 10.);
        self.burst = (self.burst + 0.69 * steps.abs() as f32).min(1.);
    }
    fn settle(&mut self) {
        if self.focus.len() > 1 {
            self.target = self.target.round();
        }
    }
    fn moving(&self) -> bool {
        (self.target - self.camera).abs() > 0.0001 || self.velocity.abs() > 0.001
    }
    fn advance(&mut self, dt: f32, hot: bool, animations: bool) {
        let dt = dt.clamp(0., 0.075);
        let n = self.focus.len();
        let flow = self.style.motion && animations;
        self.resting = (self.resting - dt).max(0.);
        if flow && self.style.drift && !hot && self.resting == 0. && n > 1 {
            self.target += dt as f64 * 0.36 * self.style.rate() as f64 * self.style.sign() as f64;
        }
        let prev = self.camera;
        if !animations || !self.moving() {
            self.camera = self.target;
            self.velocity = 0.;
        } else {
            let w = 16.0;
            let delta = self.camera - self.target;
            let h = dt as f64;
            let impulse = self.velocity + w * delta;
            let decay = (-w * h).exp();
            self.camera = self.target + (delta + impulse * h) * decay;
            self.velocity = (self.velocity - w * impulse * h) * decay;
        }
        let travel = (self.camera - prev) as f32;
        if n > 0 && (self.camera < 0. || self.camera >= n as f64) {
            let whole = (self.camera / n as f64).floor() * n as f64;
            self.camera -= whole;
            self.target -= whole
        }
        if animations {
            self.age = (self.age + dt) % (5. * TAU);
            let normal = if flow {
                self.style.rate() * self.style.sign() * 0.54
            } else {
                0.
            };
            let spin = dt * (normal + self.boost) + travel * 0.36;
            self.phase = (self.phase + spin) % (64. * TAU);
            let direction = if spin.abs() < 0.00001 {
                self.sweep
            } else {
                spin.signum()
            };
            self.sweep += (direction - self.sweep) * (1. - (-dt * 18.).exp());
            self.boost *= (-dt * 4.35).exp();
            self.burst *= (-dt * 2.66).exp();
        } else {
            self.boost = 0.;
            self.burst = 0.;
        }
        let k = if animations {
            1. - (-dt * 18.).exp()
        } else {
            1.
        };
        self.heat += ((hot as u8 as f32) - self.heat) * k;
        for (i, v) in self.focus.iter_mut().enumerate() {
            let target = if Some(i) == self.hover { 1. } else { 0. };
            *v += (target - *v) * k;
            if (target - *v).abs() < 0.002 {
                *v = target
            }
        }
        self.project();
    }
    fn render(&mut self, data: &bridge::Library) {
        let style = self.style;
        let lens = &self.lens;
        self.buf.copy_from_slice(&lens.base);
        let motion = Wake {
            time: self.age,
            phase: self.phase,
            burst: self.burst,
            energy: self.heat,
            sweep: self.sweep,
        };
        lens.wake(&mut self.buf, style, motion, false);
        lens.colorize(&mut self.buf, self.phase, self.burst);
        lens.wake(&mut self.buf, style, motion, true);
        let c = &mut self.canvas;
        c.pixels.fill(0);
        let mut draw = |c: &mut Canvas, b: Body| {
            if let Some(e) = data.games.get(b.index) {
                let pixels = if e.image.len() == 4096 {
                    &e.image
                } else {
                    if self.initials.len() >= 2 * MAX {
                        self.initials.clear();
                    }
                    if !self.initials.contains_key(&e.name) {
                        self.initials
                            .insert(e.name.clone(), bridge::initial(&e.name));
                    }
                    &self.initials[&e.name]
                };
                draw_body(c, pixels, b, style, self.age)
            }
        };
        for &b in &self.visible {
            if b.depth < 0. {
                draw(c, b)
            }
        }
        // A pair of stable sampling grids keeps pixel edges sharp while icons
        // move with subpixel precision. Rear icons pass behind opaque plasma.
        for y in 0..c.h {
            let row = (y * lens.height / c.h) * lens.width;
            let dest = &mut c.pixels[(y * c.w) as usize..((y + 1) * c.w) as usize];
            for (x, p) in dest.iter_mut().enumerate() {
                let fg = self.buf[(row + (x as i32 * lens.width / c.w)) as usize];
                if fg != 0 {
                    *p = if *p == 0 { fg } else { over(fg, *p) }
                }
            }
        }
        for &b in &self.visible {
            if b.depth >= 0. {
                draw(c, b)
            } else if b.depth > -0.2 {
                // Recede gradually into the disk at the two tangent points.
                draw(
                    c,
                    Body {
                        opacity: b.opacity * smooth(1. + 5. * b.depth),
                        ..b
                    },
                )
            }
        }
    }
}

// Settings are local preferences only. A verified pack is always required
// before the desktop renderer can be attached to a Bar.
impl Style {
    pub(crate) fn load() -> Self {
        let mut s = reg_string(bridge::PREFS, "BlackHoleStyle")
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .filter(|s| s.valid())
            .unwrap_or_default();
        s.scale = setting("DockSize", 2).min(4) as usize;
        s.visible = MAX;
        s
    }
    pub(crate) fn save(self) {
        if self.valid()
            && let Ok(raw) = serde_json::to_string(&self)
        {
            bridge::string("BlackHoleStyle", &raw);
        }
    }
}
pub(crate) struct Live {
    scene: Scene,
    last: Instant,
    surface: RefCell<panel::orbit_ui::DockSurface>,
}
impl Live {
    pub(crate) fn new(s: Style, n: usize, width: i32, pack: Option<Palette>) -> Self {
        let scene = Scene::with_palette(s, n, width, pack.unwrap_or_else(Palette::sample));
        Self {
            scene,
            last: Instant::now(),
            surface: RefCell::default(),
        }
    }
    pub(crate) fn update(&mut self, s: Style, n: usize, width: i32) {
        if n != self.scene.focus.len() {
            self.scene.focus = vec![0.; n];
            self.scene.hover = None;
            self.scene.target = self.scene.camera.round().rem_euclid(n.max(1) as f64);
            self.scene.camera = self.scene.target;
            self.scene.velocity = 0.;
        }
        self.scene.configure(s, width);
    }
    pub(crate) fn frame(&self) -> (&[u32], i32, i32) {
        let c = &self.scene.canvas;
        (&c.pixels, c.w, c.h)
    }
    pub(crate) fn preview_moving(&self) -> bool {
        let s = &self.scene;
        s.moving()
            || s.burst > 0.008
            || s.focus.iter().any(|f| *f > 0. && *f < 1.)
            || (s.heat > 0.002 && s.heat < 0.998)
    }
    pub(crate) fn settle(&mut self) {
        self.scene.settle()
    }
    pub(crate) fn spin(&mut self, delta: f64) {
        self.scene.wheel(delta)
    }
    fn logical(&self, p: POINT) -> (f32, f32) {
        let c = &self.scene.canvas;
        (
            p.x as f32 * WIDTH as f32 / c.w as f32,
            p.y as f32 * HEIGHT as f32 / c.h as f32,
        )
    }
    pub(super) fn hit(&self, p: POINT) -> i32 {
        let (x, y) = self.logical(p);
        if (x - HALF).hypot(y - MID) < CORE * R * 0.74 {
            return -1;
        }
        if self.scene.velocity.abs() > 1.8 {
            return -2;
        }
        self.scene.hit(x, y).map_or(-2, |i| i as i32)
    }
    pub(crate) fn step(
        &mut self,
        data: &bridge::Library,
        cursor: Option<POINT>,
        animate: bool,
        drag: bool,
    ) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        let hover = cursor
            .filter(|_| !drag)
            .map(|p| self.hit(p))
            .filter(|i| *i >= 0)
            .map(|i| i as usize);
        self.scene.hover = hover;
        self.scene
            .advance(elapsed, cursor.is_some() || drag, animate);
        self.scene.render(data);
    }
    pub(super) fn show(&self, hwnd: HWND) {
        let (pixels, w, h) = self.frame();
        if !hwnd.is_null() {
            self.surface.borrow_mut().show(hwnd, w, h, pixels);
        }
    }
    pub(super) fn gap(&self, p: POINT) -> usize {
        let (x, _) = self.logical(p);
        self.scene
            .visible
            .iter()
            .rev()
            .filter(|b| b.depth >= 0.)
            .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
            .map_or(0, |b| b.index + usize::from(x > b.x))
    }
}
impl Bar {
    pub(crate) fn orbital(&self) -> bool {
        self.orbit.is_some()
    }
    pub(crate) fn idle_orbit(&self) -> bool {
        self.anim && self.orbit.as_ref().is_some_and(|v| v.scene.style.motion)
    }
    pub(crate) fn spin_orbit(&mut self, delta: i32) {
        if let Some(live) = &mut self.orbit {
            live.spin(-(delta as f64) * WIDTH as f64 / self.width.max(1) as f64 / 78.);
        }
    }
    pub(crate) fn align_orbit(&mut self) {
        if let Some(live) = &mut self.orbit {
            live.scene.settle()
        }
    }
    pub(crate) fn orbit_step(&mut self, data: &bridge::Library) -> bool {
        let Some(live) = &mut self.orbit else {
            return false;
        };
        let mut p = POINT::default();
        let hot = unsafe {
            GetCursorPos(&mut p) != 0
                && WindowFromPoint(p) == self.hwnd
                && ScreenToClient(self.hwnd, &mut p) != 0
        };
        live.step(data, hot.then_some(p), self.anim, self.pointer.is_some());
        if let Some(gap) = self.gap {
            let scene = &mut live.scene;
            if let Some(b) = scene
                .visible
                .iter()
                .find(|b| b.index == gap && b.depth >= 0.)
            {
                let c = &mut scene.canvas;
                let k = c.w as f32 / WIDTH as f32;
                let x = ((b.x - b.size * 0.67) * k) as i32;
                let y = (b.y * k) as i32;
                for dy in -12..=12 {
                    stamp(&mut c.pixels, c.w, x, y + dy, scene.style.accent(), 1.);
                }
            }
        }
        live.show(self.hwnd);
        let s = &live.scene;
        (s.moving() && (!s.style.drift || s.resting > 0. || hot || s.velocity.abs() > 1.))
            || s.burst > 0.008
            || s.focus.iter().any(|f| *f > 0. && *f < 1.)
    }
    pub(super) fn fit_orbit(
        &mut self,
        data: &bridge::Library,
        area: RECT,
        pack: Palette,
        offscreen: bool,
    ) {
        let s = Style::load();
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.clamp(96, 288);
        let w = ((WIDTH as f32 * s.size() * dpi as f32 / 96.).round() as i32)
            .min(area.right - area.left - 12)
            .min((area.bottom - area.top - 12) * WIDTH / HEIGHT)
            .clamp(96, 2400);
        let n = data.games.len();
        self.step = 1;
        self.first = 0;
        self.count = 0;
        self.pointer = None;
        self.gap = None;
        self.edge_scroll = None;
        self.scroll_last = None;
        self.lift_start = None;
        self.mark_start = None;
        self.hover = -2;
        self.tooltips(data);
        if let Some(live) = &mut self.orbit
            && live.scene.palette == pack
        {
            live.update(s, n, w)
        } else {
            self.orbit = Some(Box::new(Live::new(s, n, w, Some(pack))));
        }
        self.width = w;
        self.height = self.orbit.as_ref().unwrap().scene.canvas.h;
        let pos = counter::position::DockPosition::load();
        let POINT { x, y } = pos.point(area, w, self.height, 5);
        self.track_bottom(pos, POINT { x, y }, offscreen);
        unsafe {
            SetWindowPos(
                self.hwnd,
                if preference("AlwaysOnTop", false) {
                    HWND_TOPMOST
                } else {
                    HWND_BOTTOM
                },
                if offscreen { -12000 } else { x },
                if offscreen { -12000 } else { y },
                w,
                self.height,
                self.placement_flags(),
            );
        }
        self.orbit_step(data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monitors_share_only_identical_geometry_and_release_it() {
        use std::rc::Rc;
        let style = Style::default();
        let left = Scene::new(style, 10, 568);
        let mut right = Scene::new(style, 10, 852);
        let weak = Rc::downgrade(&left.lens);
        assert!(Rc::ptr_eq(&left.lens, &right.lens));
        assert_eq!(std::mem::size_of::<Plasma>(), 24);
        assert_ne!(left.buf.as_ptr(), right.buf.as_ptr());
        right.configure(
            Style {
                grain: (style.grain + 1) % 3,
                ..style
            },
            852,
        );
        assert!(!Rc::ptr_eq(&left.lens, &right.lens));
        drop(left);
        assert!(weak.upgrade().is_none());
        let other = Rc::downgrade(&right.lens);
        drop(right);
        assert!(other.upgrade().is_none());
    }
    #[test]
    fn icon_limit_and_saved_motion_survive_a_restart() {
        for visible in 1..=MAX {
            let style = Style {
                visible,
                drift: true,
                side: 2,
                reverse: true,
                palette: 4,
                ..Default::default()
            };
            let raw = serde_json::to_string(&style).unwrap();
            let mut restored: Style = serde_json::from_str(&raw).unwrap();
            // The shared size and count are restored by the host.
            restored.visible = visible;
            assert_eq!(style, restored);
            let sc = Scene::new(restored, 50, WIDTH);
            assert!(!sc.visible.is_empty() && sc.visible.len() <= visible);
        }
    }
    #[test]
    fn orbit_every_game_reaches_the_front_once_per_turn() {
        for n in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 14, 21, 28, 73, 500] {
            let mut sc = Scene::new(Style::default(), n, WIDTH);
            for id in 0..n {
                sc.camera = id as f64;
                sc.project();
                let front = *sc.visible.last().unwrap();
                assert_eq!(front.index, id);
                assert_eq!(sc.hit(front.x, front.y), Some(id));
                assert_eq!(sc.hit(HALF, MID), None);
                assert!(
                    sc.visible
                        .iter()
                        .enumerate()
                        .all(|(j, b)| sc.visible[..j].iter().all(|a| a.index != b.index))
                );
                for b in sc.visible.iter().filter(|b| b.depth < 0.) {
                    assert!(!b.contains(b.x, b.y));
                }
            }
        }
    }
    #[test]
    fn orbit_each_foreground_target_is_selectable() {
        for n in [2, 3, 5, 7, 10, 14, 52] {
            let mut sc = Scene::new(Style::default(), n, WIDTH);
            for tilt in 0..5 {
                for density in 0..4 {
                    for icons in [2, 4] {
                        sc.style = Style {
                            tilt,
                            density,
                            icons,
                            depth: 0,
                            ..Style::default()
                        };
                        for step in 0..100 {
                            sc.camera = step as f64 / 100.;
                            sc.project();
                            for b in &sc.visible {
                                if b.depth > 0.01 {
                                    assert_eq!(
                                        sc.hit(b.x, b.y),
                                        Some(b.index),
                                        "n={n} tilt={tilt} density={density} icons={icons} {b:?}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn orbit_all_scales_stay_inside_the_canvas() {
        for n in [1, 2, 3, 6, 11, 18, 44] {
            for tilt in 0..5 {
                for depth in [0, 2, 4] {
                    for density in 0..4 {
                        let s = Style {
                            depth,
                            tilt,
                            icons: 4,
                            density,
                            ..Style::default()
                        };
                        for i in -800..=800 {
                            let delta = i as f32 / 100.;
                            if delta.abs() > 0.5 * n as f32 {
                                continue;
                            }
                            for f in [0., 1.] {
                                let b = project(s, n, 0, delta, f);
                                let r = b.size / 2.;
                                assert!(
                                    b.x >= r
                                        && b.x + r <= WIDTH as f32
                                        && b.y >= r
                                        && b.y + r <= HEIGHT as f32,
                                    "{s:?} {b:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn orbit_wheel_springs_half_turn_and_wrap() {
        let mut sc = Scene::new(Style::default(), 10, WIDTH);
        for amount in [1., 5., 19., -41., -1., -10., 20.] {
            let at = sc.camera;
            sc.wheel(amount);
            for _ in 0..200 {
                sc.advance(1. / 120., false, true)
            }
            assert!(!sc.moving());
            assert!((sc.camera - (at + amount).rem_euclid(10.)).abs() < 0.001);
            assert!(sc.burst < 0.02)
        }
        sc.style.reverse = true;
        let at = sc.camera;
        sc.wheel(1.);
        sc.advance(0.02, true, false);
        assert_eq!(sc.camera, (at - 1.).rem_euclid(10.));
        assert_eq!(sc.burst, 0.);
    }
    #[test]
    fn orbit_drift_pauses_for_pointer_and_reduced_motion() {
        let mut sc = Scene::new(
            Style {
                drift: true,
                ..Style::default()
            },
            9,
            WIDTH,
        );
        sc.advance(0.02, false, true);
        let at = sc.target;
        for _ in 0..80 {
            sc.advance(0.02, true, true)
        }
        assert_eq!(sc.camera, at);
        sc.advance(0.02, false, false);
        assert_eq!(sc.camera, at);
        sc.advance(0.02, false, true);
        assert!(sc.camera > at);
    }
    #[test]
    fn orbit_pixels_are_premultiplied_and_no_backplate() {
        let data = bridge::Library::default();
        let mut sc = Scene::new(Style::default(), 0, WIDTH);
        for palette in 0..5 {
            sc.configure(
                Style {
                    palette,
                    grain: palette % 3,
                    tilt: palette,
                    glow: palette,
                    ..Style::default()
                },
                WIDTH,
            );
            sc.wheel(1.);
            sc.advance(0.04, true, true);
            sc.render(&data);
            assert_eq!(sc.canvas.pixels[0], 0);
            let center = sc.canvas.pixels[(MID as i32 * WIDTH + HALF as i32) as usize];
            assert_eq!(center >> 24, 255);
            for &argb in &sc.canvas.pixels {
                assert!(
                    [0, 8, 16]
                        .into_iter()
                        .all(|k| ((argb >> k) & 255u32) <= (argb >> 24))
                );
            }
        }
    }
}
