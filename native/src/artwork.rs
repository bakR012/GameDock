//! Reuse artwork from the user's pre-migration library. Shortcut overlays never enter the dock.
use super::*;
use crate::bridge::{self, Entry};
use sha2::{Digest, Sha256};
use std::{fs, io::Cursor};
use unicode_normalization::UnicodeNormalization;

pub fn key(name: &str) -> String {
    let mut s = name.trim();
    for suffix in [" - Shortcut", " - اختصار", " (Shortcut)", " (اختصار)"] {
        if let Some(n) = s.strip_suffix(suffix) {
            s = n;
            break;
        }
    }
    if let Some((n, i)) = s.rsplit_once(" (")
        && i.strip_suffix(')')
            .is_some_and(|d| d.parse::<u32>().is_ok())
    {
        s = n
    }
    let n: String = s
        .replace(['™', '®'], "")
        .replace('+', " plus ")
        .nfkc()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect();
    match n.as_str() {
        "lol" => "leagueoflegends".into(),
        "tft" => "teamfighttactics".into(),
        _ => n,
    }
}
fn game_key(e: &Entry) -> String {
    if let Some(id) = e.steam() {
        format!("steam-{id}")
    } else {
        format!("title-{}", key(&e.name))
    }
}
pub fn filename(e: &Entry, local: bool) -> String {
    let mut k = game_key(e);
    if local {
        k.insert_str(0, "local-");
    }
    format!("{:X}.png", Sha256::digest(k.as_bytes()))
}
fn cache(e: &Entry, local: bool) -> PathBuf {
    bridge::root().join("GameIcons-v1").join(filename(e, local))
}
fn bytes(file: &Path) -> Option<Vec<u8>> {
    if !bridge::local_path(file) || file.metadata().ok()?.len() > 4_194_304 {
        return None;
    }
    fs::read(file).ok()
}
// The former dock chose the frame closest to 32px, then the highest colour depth.
fn closest_frame(raw: &[u8]) -> Option<Vec<u8>> {
    if raw.get(..4)? != [0, 0, 1, 0] {
        return None;
    }
    let count = u16::from_le_bytes(raw.get(4..6)?.try_into().ok()?) as usize;
    if !(2..=256).contains(&count) {
        return None;
    }
    let dir = raw.get(6..6 + 16 * count)?;
    let record = dir
        .as_chunks::<16>()
        .0
        .iter()
        .filter(|e| e[0] == e[1] && (e[0] == 0 || e[0] >= 16))
        .min_by_key(|e| {
            let size = if e[0] == 0 { 256 } else { e[0] as i32 };
            (
                (size - 32).abs(),
                std::cmp::Reverse(u16::from_le_bytes([e[6], e[7]])),
            )
        })?;
    let n = u32::from_le_bytes(record[8..12].try_into().ok()?) as usize;
    let start = u32::from_le_bytes(record[12..16].try_into().ok()?) as usize;
    let frame = raw.get(start..start.checked_add(n)?)?;
    let mut result = vec![0, 0, 1, 0, 1, 0];
    result.extend_from_slice(&record[..12]);
    result.extend_from_slice(&22u32.to_le_bytes());
    result.extend_from_slice(frame);
    Some(result)
}
fn decode(raw: &[u8]) -> Option<image::RgbaImage> {
    if let Some(frame) = closest_frame(raw)
        && let Some(img) = decode_image(&frame)
    {
        return Some(img);
    }
    decode_image(raw)
}
fn decode_image(raw: &[u8]) -> Option<image::RgbaImage> {
    let mut r = image::ImageReader::new(Cursor::new(raw))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(16 * 1024 * 1024);
    limits.max_image_height = Some(1536);
    limits.max_image_width = Some(1536);
    r.limits(limits);
    let i = r.decode().ok()?;
    if i.width() == 0 || i.height() == 0 {
        return None;
    }
    let icon = i
        .resize(32, 32, image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    let mut result = image::RgbaImage::new(32, 32);
    image::imageops::overlay(
        &mut result,
        &icon,
        ((32 - icon.width()) / 2) as i64,
        ((32 - icon.height()) / 2) as i64,
    );
    result.pixels().any(|v| v[3] > 32).then_some(result)
}
fn bgra(img: image::RgbaImage) -> Vec<u8> {
    let mut out = img.into_raw();
    for px in out.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        let a = px[3] as u16;
        for c in &mut px[..3] {
            *c = ((*c as u16 * a + 127) / 255) as u8
        }
    }
    out
}
pub fn mc() -> Vec<u8> {
    decode(include_bytes!("../../GameDock/Minecraft.png"))
        .map(bgra)
        .unwrap_or_default()
}
fn cached(e: &Entry, local: bool) -> Option<Vec<u8>> {
    let name = filename(e, local);
    ["GameIcons-v1", "Artwork"]
        .iter()
        .find_map(|dir| decode(&bytes(&bridge::root().join(dir).join(&name))?).map(bgra))
}
pub fn override_on(e: &Entry) -> bool {
    system_value(r"Software\GameDock\Artwork", &key(&e.name), 0) == 1
}
fn preferred(p: &Path) -> Option<Vec<u8>> {
    if !bridge::local_path(p) || !p.is_file() {
        return None;
    }
    match bridge::ext(p).as_str() {
        "ico" | "png" | "jpg" | "jpeg" => {
            if let Some(img) = bytes(p).and_then(|b| decode(&b)) {
                return Some(bgra(img));
            }
            if bridge::ext(p) != "ico" {
                return None;
            }
        }
        "exe" if !bridge::utility(p) => {}
        _ => return None,
    }
    let pixels = bridge::icon_bytes(&bridge::path(p));
    (pixels.len() == 4096 && pixels.as_chunks::<4>().0.iter().any(|v| v[3] > 64)).then_some(pixels)
}
pub fn find(e: &Entry) -> Vec<u8> {
    if override_on(e)
        && let Some(img) = cached(e, false)
    {
        return img;
    }
    if e.minecraft() {
        return mc();
    }
    if let Some(img) = e.icons.iter().find_map(|p| preferred(p)) {
        return img;
    }
    if let Some(img) = cached(e, true) {
        return img;
    }
    if let Some(img) = cached(e, false) {
        return img;
    }
    if !e.proof.is_empty()
        && let Some(img) = preferred(Path::new(&e.proof))
    {
        return img;
    }
    let dest = Path::new(&e.target);
    if e.id.starts_with("pin:") && bridge::local_path(dest) && dest.is_file() {
        return bridge::icon_bytes(&e.target);
    }
    if bridge::local_path(dest)
        && !matches!(bridge::ext(dest).as_str(), "url" | "lnk")
        && dest.exists()
    {
        return bridge::icon_bytes(&e.target);
    }
    Vec::new()
}
fn persist(p: &Path, im: &image::RgbaImage) -> Option<()> {
    fs::create_dir_all(p.parent()?).ok()?;
    let temp = p.with_extension(format!("{}.{}.new", std::process::id(), unsafe {
        GetCurrentThreadId()
    }));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .ok()?;
    let ok = im.write_to(&mut file, image::ImageFormat::Png).is_ok() && file.sync_all().is_ok();
    drop(file);
    if !ok || fs::rename(&temp, p).is_err() {
        let _ = fs::remove_file(temp);
        return None;
    }
    Some(())
}
fn from_steam(title: &str, id: Option<&str>) -> Option<image::RgbaImage> {
    let escaped = title
        .as_bytes()
        .iter()
        .map(|c| format!("%{c:02X}"))
        .collect::<String>();
    let raw = update::get(
        "steamcommunity.com",
        &format!("/actions/SearchApps/{escaped}"),
        196608,
    )?;
    let v: serde_json::Value = serde_json::from_slice(&raw).ok()?;
    for row in v.as_array()? {
        let Some(n) = row["name"].as_str() else {
            continue;
        };
        let app = row["appid"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| row["appid"].to_string());
        if app.parse::<u32>().is_err() || !id.map_or_else(|| key(n) == key(title), |i| i == app) {
            continue;
        }
        let Some((host, file)) = row["icon"]
            .as_str()
            .and_then(|s| s.strip_prefix("https://"))
            .and_then(|s| s.split_once('/'))
        else {
            continue;
        };
        if !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
            || !(host.ends_with(".steamstatic.com")
                || host.starts_with("steamcdn-") && host.ends_with(".akamaihd.net"))
        {
            continue;
        }
        let Some(icon) = ["community_assets/images", "steamcommunity/public/images"]
            .iter()
            .find_map(|prefix| file.strip_prefix(&format!("{prefix}/apps/{app}/")))
        else {
            continue;
        };
        let Some((hash, ext)) = icon.split_once('.') else {
            continue;
        };
        if hash.len() != 40
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
            || !matches!(ext, "jpg" | "png" | "ico")
        {
            continue;
        }
        if let Some(pic) = update::get(host, &format!("/{file}"), 2097152).and_then(|b| decode(&b))
        {
            return Some(pic);
        }
    }
    None
}
pub fn refresh(e: &Entry, manual: bool) -> bool {
    let dest = cache(e, false);
    let marker = dest.with_extension("png.retry");
    if !manual
        && marker
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|d| d.as_secs() < 86400)
    {
        return false;
    }
    if e.name.is_empty()
        || e.name.len() > 180
        || e.name.contains(['\\', '/', ':']) && e.steam().is_none()
    {
        return false;
    }
    let image = from_steam(&e.name, e.steam());
    if let Some(i) = image
        && persist(&dest, &i).is_some()
    {
        let _ = fs::remove_file(marker);
        if manual {
            set_override(e, true)
        }
        return true;
    }
    if !manual {
        let _ = fs::create_dir_all(dest.parent().unwrap());
        let _ = fs::write(marker, b"retry");
    }
    false
}
pub fn set_override(e: &Entry, active: bool) {
    if let Ok((k, _)) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .create_subkey(r"Software\GameDock\Artwork")
    {
        let _ = k.set_value(key(&e.name), &u32::from(active));
    }
}
pub static PAUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn fill_missing(games: &[Entry]) {
    if PAUSED.load(Ordering::Relaxed)
        || !preference("AutoDownloadIcons", true)
        || BUSY.load(Ordering::Acquire)
    {
        return;
    }
    let queue = games
        .iter()
        .filter(|e| e.image.is_empty() && e.can_search())
        .take(32)
        .cloned()
        .collect::<Vec<_>>();
    if queue.is_empty() || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    thread::spawn(move || {
        let mut any = false;
        for e in queue {
            if PAUSED.load(Ordering::Relaxed) || !preference("AutoDownloadIcons", true) {
                break;
            }
            any |= refresh(&e, false)
        }
        BUSY.store(false, Ordering::Release);
        if any {
            post(RESCAN)
        }
    });
}
