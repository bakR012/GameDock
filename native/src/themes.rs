//! Signed, data-only theme packs. Sales, authoring and signing stay outside this repository.
use super::*;
use crate::license_net::secure;
use ed25519_dalek::{Signature, VerifyingKey};
use std::{fs, io::Cursor};
pub struct Listing {
    pub title: &'static str,
    pub description: [&'static str; 2],
    pub price: &'static str,
    url: &'static str,
}
// Index is the stable theme ID used by settings, previews and signed licences.
pub const CATALOG: &[Listing] = &[
    Listing {
        title: "Standard",
        description: [
            "Windows colours or your own gradient",
            "ألوان ويندوز أو تدرّج من اختيارك",
        ],
        price: "",
        url: "",
    },
    Listing {
        title: "AquaDrift",
        description: [
            "A living ocean or freshwater river",
            "حوض متحرّك ببيئة بحرية أو نهرية",
        ],
        price: "$1.99",
        url: "https://bakr012.itch.io/gamedock-aquadrift",
    },
    Listing {
        title: "Pixel Forge",
        description: [
            "Pixel art with metallic finishes",
            "خانات بكسل بلمسات معدنية",
        ],
        price: "$1.00",
        url: "https://bakr012.itch.io/gamedock-pixel-forge",
    },
    Listing {
        title: "Black Hole",
        description: [
            "Orbit your games around a glowing pixel disk",
            "ألعابك في مدار من البكسلات المتوهّجة",
        ],
        price: "$4.99",
        url: "https://bakr012.itch.io/gamedock-black-hole",
    },
    Listing {
        title: "Snowcap",
        description: [
            "A soft layer of fresh snow",
            "طبقة خفيفة من الثلج على الشريط",
        ],
        price: "",
        url: "",
    },
];
pub fn purchase_url(id: u32) -> Option<&'static str> {
    let entry = CATALOG.get(id as usize)?;
    let slug = entry.url.strip_prefix("https://bakr012.itch.io/")?;
    (!entry.price.is_empty()
        && !slug.is_empty()
        && slug
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c == b'-' || c.is_ascii_digit()))
    .then_some(entry.url)
}
pub fn ownership() -> ([bool; CATALOG.len()], Option<u64>) {
    let mut next_expiry = None;
    let flags = std::array::from_fn(|i| {
        let Some((_, end)) = owned(i as u32) else {
            return false;
        };
        if end != 0 {
            next_expiry = Some(end.min(next_expiry.unwrap_or(end)));
        }
        true
    });
    (flags, next_expiry)
}
#[derive(Default)]
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub pixels: Vec<u32>,
}
impl Image {
    pub fn decode(input: &[u8]) -> Option<Self> {
        let mut decoder = png::Decoder::new(Cursor::new(input));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().ok()?;
        let meta = reader.info();
        if meta.width > 1600 || meta.height > 1600 {
            return None;
        }
        let mut buf = vec![0; reader.output_buffer_size()?];
        let o = reader.next_frame(&mut buf).ok()?;
        let stride = match o.color_type {
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
            _ => return None,
        };
        let px = buf[..o.buffer_size()]
            .chunks_exact(stride)
            .map(|v| {
                let a = if stride == 4 { v[3] as u32 } else { 255 };
                let chan = |n: usize| v[n] as u32 * a / 255;
                a << 24 | chan(0) << 16 | chan(1) << 8 | chan(2)
            })
            .collect();
        Some(Self {
            w: o.width as i32,
            h: o.height as i32,
            pixels: px,
        })
    }
    pub fn at(&self, x: i32, y: i32) -> u32 {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return 0;
        }
        self.pixels[(y * self.w + x) as usize]
    }
}
#[derive(Default)]
pub enum Skin {
    #[default]
    Standard,
    Snow,
    Aqua(Image),
    Forge([u32; 15]),
    Orbit(bar::orbit::Palette),
}
pub(crate) fn read_pack(bytes: &[u8]) -> Option<(u32, Skin)> {
    if bytes.len() <= 72 || bytes.len() > 2_000_000 || &bytes[..7] != b"GDTHM01" {
        return None;
    }
    let (body, sig) = bytes.split_at(bytes.len() - 64);
    VerifyingKey::from_bytes(&issuer::PUBLIC_KEY)
        .ok()?
        .verify_strict(body, &Signature::from_slice(sig).ok()?)
        .ok()?;
    match body[7] {
        1 => {
            let img = Image::decode(&body[8..])?;
            if img.w != 768 || img.h != 1072 {
                return None;
            }
            Some((1, Skin::Aqua(img)))
        }
        2 => {
            let cols: [String; 15] = serde_json::from_slice(&body[8..]).ok()?;
            let mut rgb = [0; 15];
            for (i, s) in cols.iter().enumerate() {
                if s.len() != 7 {
                    return None;
                }
                rgb[i] = u32::from_str_radix(s.strip_prefix('#')?, 16).ok()? | 0xff000000;
            }
            Some((2, Skin::Forge(rgb)))
        }
        3 => bar::orbit::Palette::decode(&body[8..]).map(|p| (3, Skin::Orbit(p))),
        _ => None,
    }
}
fn local(id: u32) -> PathBuf {
    bridge::root().join("Themes").join(format!("{id}.dat"))
}
fn bounded(file: &Path) -> Option<Vec<u8>> {
    if file.metadata().ok()?.len() > 2_100_000 {
        return None;
    }
    fs::read(file).ok()
}
pub fn load(id: u32) -> Option<Skin> {
    owned(id).map(|x| x.0)
}
// End of 28 Feb 2027 in Kuwait. This free promotion is local, independent of paid licenses.
pub const WINTER_END: u64 = 1_803_848_400;
pub fn winter_remaining() -> u64 {
    WINTER_END.saturating_sub(license_net::now())
}
fn save_winter(now: u64, save: impl FnOnce() -> bool) -> bool {
    now < WINTER_END && save()
}
pub fn claim_winter() -> bool {
    save_winter(license_net::now(), || {
        bridge::set("SnowcapWinter2026", 1);
        preference("SnowcapWinter2026", false)
    })
}
#[test]
fn free_winter_claim_stops_at_kuwait_midnight_and_keeps_existing_claims() {
    let mut claimed = false;
    assert!(save_winter(WINTER_END - 1, || {
        claimed = true;
        true
    }));
    assert!(!save_winter(WINTER_END, || panic!(
        "expired offer must not write"
    )));
    assert!(claimed);
    assert!(!save_winter(WINTER_END - 5, || false));
    assert_eq!(purchase_url(4), None);
}
pub fn owned(id: u32) -> Option<(Skin, u64)> {
    if id == 4 {
        return preference("SnowcapWinter2026", false).then_some((Skin::Snow, 0));
    }
    imported(id)
        .map(|s| (s, 0))
        .or_else(|| crate::license::load(id))
}
fn imported(id: u32) -> Option<Skin> {
    if id == 0 {
        return Some(Skin::Standard);
    }
    let (tag, skin) = read_pack(&secure(&bounded(&local(id))?, false)?)?;
    (id == tag).then_some(skin)
}
pub fn import(file: &Path) -> Option<u32> {
    let bytes = bounded(file)?;
    let (id, _) = read_pack(&bytes)?;
    let encrypted = secure(&bytes, true)?;
    let dest = local(id);
    fs::create_dir_all(dest.parent()?).ok()?;
    let tmp = dest.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .ok()?;
    f.write_all(&encrypted).ok()?;
    f.sync_all().ok()?;
    drop(f);
    if fs::rename(&tmp, &dest).is_err() {
        let _ = fs::remove_file(tmp);
        return None;
    }
    load(id)?;
    Some(id)
}
pub fn self_check(file: &Path, expected: u32) -> bool {
    let Some(mut b) = bounded(file) else {
        return false;
    };
    if read_pack(&b).is_none_or(|v| v.0 != expected) {
        return false;
    }
    if secure(&b, true).and_then(|s| secure(&s, false)).as_ref() != Some(&b) {
        return false;
    }
    b[8] ^= 1;
    read_pack(&b).is_none()
}
pub fn preview(id: u32, v: u32, p: u32) -> Option<Image> {
    let png: &[u8] = match (id, v, p) {
        (1, 0, 0) => include_bytes!("../../GameDock/Catalog/sample-1-0-0.png"),
        (1, 0, 1) => include_bytes!("../../GameDock/Catalog/sample-1-0-1.png"),
        (1, 0, 2) => include_bytes!("../../GameDock/Catalog/sample-1-0-2.png"),
        (1, 1, 0) => include_bytes!("../../GameDock/Catalog/sample-1-1-0.png"),
        (1, 1, 1) => include_bytes!("../../GameDock/Catalog/sample-1-1-1.png"),
        (1, 1, 2) => include_bytes!("../../GameDock/Catalog/sample-1-1-2.png"),
        (2, 0, 0) => include_bytes!("../../GameDock/Catalog/sample-2-0-0.png"),
        (2, 0, 1) => include_bytes!("../../GameDock/Catalog/sample-2-0-1.png"),
        (2, 0, 2) => include_bytes!("../../GameDock/Catalog/sample-2-0-2.png"),
        (2, 1, 0) => include_bytes!("../../GameDock/Catalog/sample-2-1-0.png"),
        (2, 1, 1) => include_bytes!("../../GameDock/Catalog/sample-2-1-1.png"),
        (2, 1, 2) => include_bytes!("../../GameDock/Catalog/sample-2-1-2.png"),
        (2, 2, 0) => include_bytes!("../../GameDock/Catalog/sample-2-2-0.png"),
        (2, 2, 1) => include_bytes!("../../GameDock/Catalog/sample-2-2-1.png"),
        (2, 2, 2) => include_bytes!("../../GameDock/Catalog/sample-2-2-2.png"),
        _ => return None,
    };
    let mut preview = Image::decode(png)?;
    if id == 2 {
        for (i, pixel) in preview.pixels.iter_mut().enumerate() {
            let x = i as i32 % preview.w;
            *pixel = bar::polish_stamp(*pixel, x % 44, i as i32 / preview.w, v as usize, x >= 44);
        }
    }
    Some(preview)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn purchase_targets_and_prices() {
        assert!(purchase_url(0).is_none());
        assert!(purchase_url(u32::MAX).is_none());
        for (id, slug, price) in [
            (1, "gamedock-aquadrift", "$1.99"),
            (2, "gamedock-pixel-forge", "$1.00"),
            (3, "gamedock-black-hole", "$4.99"),
        ] {
            assert_eq!(
                purchase_url(id).unwrap(),
                format!("https://bakr012.itch.io/{slug}")
            );
            assert_eq!(CATALOG[id as usize].price, price);
        }
    }
    #[test]
    fn previews() {
        for id in 1..=2 {
            for v in 0..=id {
                for p in 0..3 {
                    let img = preview(id, v, p).unwrap();
                    assert_eq!(img.w, if id == 1 { 468 } else { 88 })
                }
            }
        }
    }
    #[test]
    fn no_unsigned_data() {
        let mut b = vec![0; 200];
        b[..7].copy_from_slice(b"GDTHM01");
        b[7] = 1;
        assert!(read_pack(&b).is_none());
    }
}
