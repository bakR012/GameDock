//! GitHub releases. Never accept a download URL or command from release notes.
use super::*;
use sha2::{Digest, Sha256};
use std::sync::atomic::AtomicBool;
use windows_sys::Win32::Networking::WinHttp::*;
static BUSY: AtomicBool = AtomicBool::new(false);
struct Internet(HANDLE);
impl Drop for Internet {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn get(host: &str, path: &str, limit: usize) -> Option<Vec<u8>> {
    unsafe {
        let s = Internet(WinHttpOpen(
            wide("GameDock/1.14.1").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ));
        if s.0.is_null() || WinHttpSetTimeouts(s.0, 6000, 8000, 12000, 20000) == 0 {
            return None;
        }
        let c = Internet(WinHttpConnect(s.0, wide(host).as_ptr(), 443, 0));
        if c.0.is_null() {
            return None;
        }
        let r = Internet(WinHttpOpenRequest(
            c.0,
            wide("GET").as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        if r.0.is_null()
            || WinHttpSendRequest(r.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(r.0, null_mut()) == 0
        {
            return None;
        }
        let mut status = 0u32;
        if WinHttpQueryHeaders(
            r.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut 4,
            null_mut(),
        ) == 0
            || status != 200
        {
            return None;
        }
        let mut b = [0; 16384];
        let mut out = Vec::new();
        loop {
            let mut count = 0;
            if WinHttpReadData(r.0, b.as_mut_ptr().cast(), b.len() as u32, &mut count) == 0
                || out.len() + count as usize > limit
            {
                return None;
            }
            if count == 0 {
                return Some(out);
            }
            out.extend_from_slice(&b[..count as usize]);
        }
    }
}
fn version(v: &str) -> Option<[u32; 3]> {
    let mut a = v.split('.');
    let mut values = [0; 3];
    for val in &mut values {
        let n = a.next()?;
        *val = n.parse().ok()?;
        if val.to_string() != n {
            return None;
        }
    }
    a.next().is_none().then_some(values)
}
struct Build {
    tag: String,
    path: String,
    len: usize,
    hash: String,
}
fn latest() -> Option<Build> {
    let meta: serde_json::Value = serde_json::from_slice(&get(
        "api.github.com",
        "/repos/bakR012/GameDock/releases/latest",
        1_000_000,
    )?)
    .ok()?;
    if meta.get("prerelease")?.as_bool()? || meta.get("draft")?.as_bool()? {
        return None;
    }
    let tag = meta.get("tag_name")?.as_str()?.strip_prefix('v')?;
    version(tag)?;
    let name = format!("GameDock-Setup-{tag}.exe");
    let file = meta
        .get("assets")?
        .as_array()?
        .iter()
        .find(|a| a["name"] == name)?;
    let path = format!("/bakR012/GameDock/releases/download/v{tag}/{name}");
    let len = usize::try_from(file.get("size")?.as_u64()?).ok()?;
    if !(50000..=32_000_000).contains(&len)
        || file.get("browser_download_url")?.as_str()? != format!("https://github.com{path}")
    {
        return None;
    }
    let hash = file.get("digest")?.as_str()?.strip_prefix("sha256:")?;
    if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(Build {
        tag: tag.into(),
        path,
        len,
        hash: hash.into(),
    })
}
pub fn check() -> bool {
    latest().is_some()
}
fn apply(b: Build) -> Option<()> {
    let dir = PathBuf::from(reg_string(r"Software\GameDock\Installation", "Path")?);
    if !dir.is_absolute() || env::current_exe().ok()? != dir.join("GameDock.exe") {
        return None;
    }
    let exe = get("github.com", &b.path, b.len)?;
    if exe.len() != b.len || format!("{:x}", Sha256::digest(&exe)) != b.hash {
        return None;
    }
    unsafe {
        let mut id = zeroed();
        if CoCreateGuid(&mut id) < 0 {
            return None;
        }
        let token =
            std::slice::from_raw_parts((&id as *const windows_sys::core::GUID).cast::<u8>(), 16)
                .iter()
                .map(|x| format!("{x:02x}"))
                .collect::<String>();
        let p = dir.join(format!("GameDock-Update-{token}.exe"));
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&p)
            .ok()?;
        f.write_all(&exe).ok()?;
        f.sync_all().ok()?;
        drop(f);
        let mut birth = FILETIME::default();
        if GetProcessTimes(
            GetCurrentProcess(),
            &mut birth,
            &mut zeroed(),
            &mut zeroed(),
            &mut zeroed(),
        ) == 0
        {
            return None;
        }
        let ticks = 504911232000000000u64
            + ((birth.dwHighDateTime as u64) << 32)
            + birth.dwLowDateTime as u64;
        let ready = CreateEventW(
            null(),
            1,
            0,
            wide(&format!(r"Local\GameDock.Update.{token}.prepared")).as_ptr(),
        );
        if ready.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return None;
        }
        let success = std::process::Command::new(&p)
            .current_dir(dir)
            .args([
                "--update",
                &std::process::id().to_string(),
                &ticks.to_string(),
                &token,
            ])
            .spawn()
            .is_ok()
            && WaitForSingleObject(ready, 18000) == WAIT_OBJECT_0;
        CloseHandle(ready);
        if !success {
            let _ = std::fs::remove_file(&p);
            return None;
        }
        post(EXIT);
        Some(())
    }
}
fn request(manual: bool) {
    if BUSY.swap(true, Ordering::AcqRel) {
        panel::changed();
        return;
    }
    thread::spawn(move || {
        let en = preference("English", false);
        let error = || {
            panel::alert(
                null_mut(),
                if en {
                    "Could not verify or apply the update. Use Releases to download the installer."
                } else {
                    "تعذّر التحقق من التحديث أو تثبيته. افتح الإصدارات لتنزيل المثبّت."
                },
            )
        };
        match latest() {
            Some(b) if version(&b.tag) > version(env!("CARGO_PKG_VERSION")) => {
                post(NEW_VERSION);
                if manual {
                    let prompt = if en {
                        format!(
                            "Download and install GameDock {}? GameDock will restart.",
                            b.tag
                        )
                    } else {
                        format!("تنزيل وتثبيت GameDock {} وإعادة تشغيل التطبيق؟", b.tag)
                    };
                    if unsafe {
                        MessageBoxW(
                            null_mut(),
                            wide(&prompt).as_ptr(),
                            wide("GameDock").as_ptr(),
                            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                        )
                    } == IDYES
                        && apply(b).is_none()
                    {
                        error()
                    }
                }
            }
            Some(_) if manual => panel::alert(
                null_mut(),
                if en {
                    "GameDock is up to date."
                } else {
                    "لديك أحدث إصدار."
                },
            ),
            None if manual => error(),
            _ => (),
        }
        BUSY.store(false, Ordering::Release);
        panel::changed()
    });
}
pub fn auto() {
    if preference("CheckUpdatesAtStartup", true) {
        request(false)
    }
}
pub fn manual() {
    request(true)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_version() {
        for v in [
            "1.2",
            "1.2.3.4",
            "1.2.3/xx",
            "1.2.03",
            "1.2.3-beta",
            "v1.2.3",
        ] {
            assert_eq!(version(v), None)
        }
        assert!(version("1.14.10") > version("1.14.9"));
    }
}
