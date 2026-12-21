//! Read only the Steam records for installed app IDs, without loading the whole database.
use super::*;
use std::{
    collections::{HashMap, HashSet},
    io::{self, BufRead, BufReader, Cursor, Read, Seek, SeekFrom},
};
#[derive(Default)]
pub struct Record {
    pub kind: String,
    pub icon: String,
    pub launches: Vec<String>,
}
fn word(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}
fn string(r: &mut impl BufRead) -> Option<String> {
    let mut buf = Vec::new();
    r.take(1_048_576).read_until(0, &mut buf).ok()?;
    if buf.pop() != Some(0) {
        return None;
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}
fn parse(data: &[u8], keys: &[String]) -> Option<Record> {
    let mut rec = Record::default();
    let mut path: Vec<String> = Vec::new();
    let mut r = Cursor::new(data);
    while (r.position() as usize) < data.len() {
        let mut ty = [0];
        r.read_exact(&mut ty).ok()?;
        let ty = ty[0];
        if ty == 8 {
            if path.pop().is_none() {
                break;
            }
            continue;
        }
        let key = if keys.is_empty() {
            string(&mut r)?
        } else {
            keys.get(word(&mut r).ok()? as usize)?.clone()
        };
        match ty {
            0 => {
                if path.len() > 64 {
                    return None;
                }
                path.push(key)
            }
            1 => {
                let v = string(&mut r)?;
                if path.len() == 2 && path[0] == "appinfo" && path[1] == "common" {
                    if key == "type" {
                        rec.kind = v
                    } else if key == "clienticon"
                        && v.len() == 40
                        && v.bytes().all(|b| b.is_ascii_hexdigit())
                    {
                        rec.icon = v
                    }
                } else if path.len() == 4
                    && path[1] == "config"
                    && path[2] == "launch"
                    && key == "executable"
                {
                    rec.launches.push(v)
                }
            }
            2 | 3 | 4 | 6 => r.set_position(r.position() + 4),
            7 | 10 => r.set_position(r.position() + 8),
            _ => return None,
        }
    }
    Some(rec)
}
pub fn installed(root: &Path, games: &[Game]) -> HashMap<String, Record> {
    let mut out = HashMap::new();
    let mut need: HashSet<u32> = games
        .iter()
        .filter_map(|g| g.target.strip_prefix("steam://rungameid/")?.parse().ok())
        .collect();
    let _ = (|| -> Option<()> {
        if need.is_empty() {
            return None;
        }
        let f = std::fs::File::open(root.join("appcache/appinfo.vdf")).ok()?;
        let n = f.metadata().ok()?.len();
        let mut r = BufReader::new(f);
        let version = word(&mut r).ok()?;
        if !(0x07564427..=0x07564429).contains(&version) {
            return None;
        }
        word(&mut r).ok()?;
        let mut keys = vec![];
        if version == 0x07564429 {
            let mut buff = [0; 8];
            r.read_exact(&mut buff).ok()?;
            let off = u64::from_le_bytes(buff);
            if off < 16 || off > n.saturating_sub(4) || n - off > 16 * 1024 * 1024 {
                return None;
            }
            r.seek(SeekFrom::Start(off)).ok()?;
            let count = word(&mut r).ok()?;
            if count > 300_000 {
                return None;
            }
            for _ in 0..count {
                keys.push(string(&mut r)?);
            }
            r.seek(SeekFrom::Start(16)).ok()?;
        }
        let header = if version == 0x07564427 { 40 } else { 60 };
        while !need.is_empty() {
            let app = word(&mut r).ok()?;
            if app == 0 {
                break;
            }
            let len = word(&mut r).ok()? as u64;
            let end = r.stream_position().ok()?.checked_add(len)?;
            if end > n || len < header {
                break;
            }
            if need.remove(&app) && len <= 8_388_608 {
                r.seek_relative(header as i64).ok()?;
                let mut buf = vec![0u8; (len - header) as usize];
                r.read_exact(&mut buf).ok()?;
                if let Some(rec) = parse(&buf, &keys) {
                    out.insert(app.to_string(), rec);
                }
            } else {
                r.seek_relative(len as i64).ok()?
            }
        }
        Some(())
    })();
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_kind_and_launch() {
        let bytes=b"\0appinfo\0\0common\0\x01type\0Game\0\x08\0config\0\0launch\0\x000\0\x01executable\0bin/game.exe\0\x08\x08\x08\x08\x08";
        let r = parse(bytes, &[]).unwrap();
        assert_eq!(r.kind, "Game");
        assert_eq!(r.launches, ["bin/game.exe"]);
        assert!(parse(&bytes[..7], &[]).is_none());
    }
}
