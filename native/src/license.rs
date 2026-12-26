//! Optional signed theme activations. The dock never contacts the service on launch.
mod keys;
mod prompt;
pub use prompt::{check, show};

use crate::{bridge, grant_public, license_net as net, themes};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::Aead};
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use keys::Account;
use net::{hash, now, wide};
use serde::Deserialize;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Fail {
    Key,
    Network,
    Invalid,
    Expired,
    Taken,
    Owned,
    Limit,
    Receipt,
    Save,
    Denied,
}
type Result<T> = std::result::Result<T, Fail>;
fn error<T>(e: Fail) -> Result<T> {
    Err(e)
}

#[derive(Deserialize)]
struct Envelope {
    receipt: String,
    signature: String,
    package: String,
}
#[derive(Deserialize)]
struct Receipt {
    id: String,
    device: String,
    package_id: u32,
    started: u64,
    ends: u64,
    sha: String,
    wrapped: String,
}
struct Grant {
    receipt: Receipt,
    data: Vec<u8>,
}
fn parse_code(input: &str) -> Result<(String, u32)> {
    let c = net::canonical(input);
    for (prefix, mask) in [("AQUA", 1), ("PIXEL", 2), ("PASS", 3)] {
        if let Some(s) = c.strip_prefix(prefix)
            && s.len() == 25
            && s.bytes()
                .all(|b| b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789".contains(&b))
        {
            return Ok((c, mask));
        }
    }
    Err(Fail::Invalid)
}
fn valid_at(start: u64, end: u64, t: u64) -> bool {
    start > 0 && start <= t.saturating_add(300) && (end == 0 || (end > start && t < end))
}
fn read(raw: &[u8], id: &str, device: &str) -> Result<Grant> {
    if raw.len() > 2_000_000 {
        return Err(Fail::Receipt);
    }
    let env: Envelope = serde_json::from_slice(raw).map_err(|_| Fail::Receipt)?;
    if env.signature.len() != 128 || !env.signature.is_ascii() {
        return Err(Fail::Receipt);
    }
    let mut sig = [0; 64];
    for (i, x) in sig.iter_mut().enumerate() {
        *x = u8::from_str_radix(&env.signature[i * 2..i * 2 + 2], 16).map_err(|_| Fail::Receipt)?;
    }
    let verifier =
        VerifyingKey::from_bytes(&grant_public::RECEIPT_KEY).map_err(|_| Fail::Receipt)?;
    verifier
        .verify_strict(
            format!("GameDock/receipt/2\n{}", env.receipt).as_bytes(),
            &Signature::from_bytes(&sig),
        )
        .map_err(|_| Fail::Receipt)?;
    let receipt: Receipt = serde_json::from_str(&env.receipt).map_err(|_| Fail::Receipt)?;
    if receipt.id != id || receipt.device != device || !(1..=3).contains(&receipt.package_id) {
        return Err(Fail::Receipt);
    }
    if !valid_at(receipt.started, receipt.ends, now()) {
        return Err(Fail::Expired);
    }
    let data = STANDARD.decode(env.package).map_err(|_| Fail::Receipt)?;
    if data.len() < 32 || hash(&data) != receipt.sha {
        return Err(Fail::Receipt);
    }
    Ok(Grant { receipt, data })
}
fn unpack(grant: &Grant, key: &Account, wanted: u32) -> Result<themes::Skin> {
    let r = &grant.receipt;
    if !matches!(wanted, 1 | 2) || wanted & r.package_id == 0 {
        return Err(Fail::Receipt);
    }
    let secret = key.open_message(&r.wrapped, 32)?;
    let cipher = Aes256Gcm::new_from_slice(&secret).map_err(|_| Fail::Key)?;
    let (iv, data) = grant.data.split_at(12);
    let plain = Zeroizing::new(
        cipher
            .decrypt(Nonce::from_slice(iv), data)
            .map_err(|_| Fail::Receipt)?,
    );
    if plain.len() < 4 {
        return Err(Fail::Receipt);
    }
    let n = u32::from_le_bytes(plain[..4].try_into().unwrap()) as usize;
    if n > plain.len() - 4 {
        return Err(Fail::Receipt);
    }
    let (a, b) = plain[4..].split_at(n);
    let mut selected = None;
    for (id, bytes) in [(1, a), (2, b)] {
        if r.package_id & id == 0 {
            if !bytes.is_empty() {
                return Err(Fail::Receipt);
            }
            continue;
        }
        let (tag, skin) = themes::read_pack(bytes).ok_or(Fail::Receipt)?;
        if id != tag {
            return Err(Fail::Receipt);
        }
        if wanted == id {
            selected = Some(skin);
        }
    }
    selected.ok_or(Fail::Receipt)
}
fn folder() -> PathBuf {
    bridge::root().join("Licenses")
}
fn binding(n: &str) -> String {
    hash(format!("GameDock/Windows/2:{n}"))
}
fn saved(path: &Path, id: &str, device: &str) -> Option<Grant> {
    if path.metadata().ok()?.len() > 2_100_000 {
        return None;
    }
    let raw = net::secure(&fs::read(path).ok()?, false)?;
    read(&raw, id, device).ok()
}
pub fn load(id: u32) -> Option<(themes::Skin, u64)> {
    if !matches!(id, 1 | 2) {
        return None;
    }
    let entries = fs::read_dir(folder()).ok()?;
    let key = Account::open().ok()?;
    let device = binding(&key.modulus().ok()?);
    let mut current: Option<(themes::Skin, u64)> = None;
    for file in entries.flatten() {
        let path = file.path();
        if path.extension().and_then(|s| s.to_str()) != Some("gdv") {
            continue;
        }
        let Some(name) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| s.len() == 64)
        else {
            continue;
        };
        let Some(grant) = saved(&path, name, &device) else {
            continue;
        };
        let end = grant.receipt.ends;
        if grant.receipt.package_id & id == 0
            || (end > 0 && current.as_ref().is_some_and(|(_, e)| *e >= end))
        {
            continue;
        }
        if let Ok(skin) = unpack(&grant, &key, id) {
            if end == 0 {
                return Some((skin, 0));
            }
            current = Some((skin, end));
        }
    }
    current
}
fn store(root: &Path, id: &str, raw: &[u8], device: &str) -> Result<()> {
    fs::create_dir_all(root).map_err(|_| Fail::Save)?;
    let dest = root.join(format!("{id}.gdv"));
    let tmp = root.join(format!("{id}.{}.tmp", std::process::id()));
    let encrypted = net::secure(raw, true).ok_or(Fail::Save)?;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|_| Fail::Save)?;
    let result = (|| {
        f.write_all(&encrypted)
            .and_then(|_| f.sync_all())
            .map_err(|_| Fail::Save)?;
        drop(f);
        saved(&tmp, id, device).ok_or(Fail::Save)?;
        fs::rename(&tmp, &dest).map_err(|_| Fail::Save)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
fn claim(root: &Path, key: &Account, input: &str, owned: u32) -> Result<u32> {
    let (code, mask) = parse_code(input)?;
    let id = net::digest(&code);
    let n = key.modulus()?;
    let device = binding(&n);
    let body = Zeroizing::new(serde_json::json!({"code":code,"n":n,"owned":owned}).to_string());
    let (status, raw) = net::post("/v2/activate", &body).ok_or(Fail::Network)?;
    match status {
        200 => (),
        400 | 404 => return Err(Fail::Invalid),
        409 => return Err(Fail::Taken),
        410 => return Err(Fail::Expired),
        412 => return Err(Fail::Owned),
        403 => return Err(Fail::Denied),
        429 => return Err(Fail::Limit),
        _ => return Err(Fail::Network),
    }
    let grant = read(&raw, &id, &device)?;
    if grant.receipt.package_id != mask {
        return Err(Fail::Receipt);
    }
    let apply = if mask & 1 == 1 && (owned & 1 == 0 || mask == 1) {
        1
    } else {
        2
    };
    unpack(&grant, key, apply)?;
    store(root, &id, &raw, &device)?;
    Ok(apply)
}
fn activate(input: &str) -> Result<u32> {
    let (_, mask) = parse_code(input)?;
    let mut owned = 0;
    for i in [1, 2] {
        if themes::owned(i).is_some_and(|(_, end)| end == 0) {
            owned |= i
        }
    }
    if mask & owned == mask {
        return Err(Fail::Owned);
    }
    let path = folder();
    fs::create_dir_all(&path).map_err(|_| Fail::Save)?;
    claim(&path, &Account::open()?, input, owned)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_codes() {
        let s = "aqua-abcde-fghjk-lmnpq-rstuv-wxyz2";
        assert_eq!(parse_code(s).unwrap().1, 1);
        assert_eq!(net::digest(s), net::digest(&net::canonical(s)));
        assert_eq!(parse_code(&s.replace("aqua", "PIXEL")).unwrap().1, 2);
        assert!(parse_code(&s.replace("abc", "a0c")).is_err());
        assert!(parse_code("").is_err());
    }
    #[test]
    fn expiry_inclusive_start_exclusive_end() {
        assert!(valid_at(100, 200, 100));
        assert!(valid_at(100, 200, 199));
        assert!(!valid_at(100, 200, 200));
        assert!(!valid_at(800, 0, 100));
        assert!(valid_at(100, 0, 8_000_000_000));
    }
    #[test]
    fn reject_unsigned() {
        assert!(read(br#"{"receipt":"{}","signature":"","package":""}"#, "", "").is_err());
    }
    #[test]
    #[ignore = "Needs a disposable fixture from the loopback test server"]
    fn local_activation() {
        let c = std::env::var("GAMEDOCK_TEST_FIXTURE").unwrap();
        let root = std::env::temp_dir().join(format!("gamedock-demo-{}", std::process::id()));
        let key = Account::ephemeral().unwrap();
        let device = binding(&key.modulus().unwrap());
        let id = net::digest(&c);
        assert_eq!(claim(&root, &key, &c, 0), Ok(1));
        let p = root.join(format!("{id}.gdv"));
        let grant = saved(&p, &id, &device).unwrap();
        assert!(matches!(unpack(&grant, &key, 1), Ok(themes::Skin::Aqua(_))));
        assert!(matches!(
            unpack(&grant, &key, 2),
            Ok(themes::Skin::Forge(_))
        ));
        assert!(saved(&p, &id, "other").is_none());
        assert!(saved(&p, &"0".repeat(64), &device).is_none());
        assert!(unpack(&grant, &Account::ephemeral().unwrap(), 1).is_err());
        assert_eq!(claim(&root, &key, &c, 0), Ok(1));
        assert_eq!(
            claim(&root, &Account::ephemeral().unwrap(), &c, 0),
            Err(Fail::Taken)
        );
        let mut raw = net::secure(&fs::read(&p).unwrap(), false).unwrap();
        let pos = raw.len() - 10;
        raw[pos] ^= 1;
        assert!(read(&raw, &id, &device).is_err());
        fs::remove_file(p).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
