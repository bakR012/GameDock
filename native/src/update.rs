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
pub(crate) fn get(host: &str, path: &str, limit: usize) -> Option<Vec<u8>> {
    unsafe {
        let s = Internet(WinHttpOpen(
            wide("GameDock/1.15.9").as_ptr(),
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
// Signed distributions pin the publisher at compile time. No key material is embedded.
fn trusted_setup(path: &Path) -> bool {
    let Some(pin) = option_env!("GAMEDOCK_SIGNER") else {
        return true;
    };
    if pin.len() != 40 || !pin.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    system_ps().and_then(|mut cmd|cmd.env("GD_SETUP_FILE",path).env("GD_SETUP_PIN",pin)
        .arg(r#"$ErrorActionPreference='Stop';$s=Get-AuthenticodeSignature -LiteralPath $env:GD_SETUP_FILE;if($s.Status -ne 'Valid' -or $s.SignerCertificate.Thumbprint -ne $env:GD_SETUP_PIN -or !$s.TimeStamperCertificate){exit 1};exit 0"#)
        .status().ok()).is_some_and(|s|s.success())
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
        use std::os::windows::fs::OpenOptionsExt;
        let guard = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&p)
            .ok()?;
        if std::fs::read(&p).ok()? != exe || !trusted_setup(&p) {
            drop(guard);
            let _ = std::fs::remove_file(&p);
            return None;
        }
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
            .is_ok();
        drop(guard);
        let success = success && WaitForSingleObject(ready, 18000) == WAIT_OBJECT_0;
        CloseHandle(ready);
        if !success {
            let _ = std::fs::remove_file(&p);
            return None;
        }
        post(EXIT);
        Some(())
    }
}

#[derive(Clone, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Current,
    Available(String),
    Applying(String),
    Failed,
}
static STATE: std::sync::Mutex<State> = std::sync::Mutex::new(State::Idle);
pub fn status() -> State {
    STATE.lock().unwrap().clone()
}
fn set_state(s: State) {
    *STATE.lock().unwrap() = s;
    panel::changed()
}
pub fn notify() -> bool {
    if let State::Available(tag) = status() {
        return preference("CheckUpdatesAtStartup", true)
            && reg_string(bridge::PREFS, "DeferredUpdate").as_deref() != Some(tag.as_str());
    }
    false
}
pub const APP_ID: &str = "bakR012.GameDock";
static ALERTING: AtomicBool = AtomicBool::new(false);
pub fn blocked() -> bool {
    system_value(
        r"Software\Microsoft\Windows\CurrentVersion\PushNotifications",
        "ToastEnabled",
        1,
    ) == 0
        || system_value(
            &format!(r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{APP_ID}"),
            "Enabled",
            1,
        ) == 0
}
fn balloon(tag: &str) -> bool {
    unsafe {
        let mut d: NOTIFYICONDATAW = zeroed();
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = dock();
        d.uID = 1;
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
        for (v, c) in d
            .szInfoTitle
            .iter_mut()
            .zip(format!("GameDock {tag}").encode_utf16())
        {
            *v = c;
        }
        let msg = if preference("English", false) {
            "Update available. Open About to update."
        } else {
            "يتوفر تحديث جديد. افتح «عن التطبيق» للتحديث."
        };
        for (v, c) in d.szInfo.iter_mut().zip(msg.encode_utf16()) {
            *v = c;
        }
        Shell_NotifyIconW(NIM_MODIFY, &d) != 0
    }
}
fn notification(
    tag: &str,
    en: bool,
    test: bool,
) -> windows::core::Result<windows::UI::Notifications::ToastNotification> {
    use windows::{
        Data::Xml::Dom::XmlDocument, UI::Notifications::ToastNotification, core::HSTRING,
    };
    let (title, body) = match (test, en) {
        (true, true) => ("GameDock", "Test notification received."),
        (true, false) => ("GameDock", "وصل إشعار التجربة بنجاح."),
        (false, true) => ("New version available", "Open GameDock → About to update."),
        (false, false) => ("إصدار جديد متاح", "افتح GameDock ثم «عن التطبيق» للتحديث."),
    };
    let doc = XmlDocument::new()?;
    let (action, label) = if test {
        (String::new(), String::new())
    } else {
        version(tag).ok_or_else(windows::core::Error::empty)?;
        (
            format!(
                " activationType=\"protocol\" launch=\"https://github.com/bakR012/GameDock/releases/tag/v{tag}\""
            ),
            format!("<text>GameDock {tag}</text>"),
        )
    };
    doc.LoadXml(&HSTRING::from(format!("<toast{action}><visual><binding template=\"ToastGeneric\"><text>{title}</text>{label}<text>{body}</text></binding></visual></toast>")))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    toast.SetTag(&HSTRING::from(if test { "test" } else { "update" }))?;
    Ok(toast)
}
fn deliver(tag: &str, test: bool) -> windows::core::Result<u32> {
    use windows::{
        UI::Notifications::{NotificationSetting, ToastNotificationManager as Manager},
        core::HSTRING,
    };
    let id = HSTRING::from(APP_ID);
    let sender = Manager::CreateToastNotifierWithId(&id)?;
    if sender
        .Setting()
        .is_ok_and(|s| s != NotificationSetting::Enabled)
    {
        return Ok(3);
    }
    let toast = notification(tag, preference("English", false), test)?;
    sender.Show(&toast)?;
    // Windows may accept a toast without putting it in Notification Center.
    for delay in [450, 1100] {
        thread::sleep(Duration::from_millis(delay));
        let Ok(history) = Manager::History().and_then(|h| h.GetHistoryWithId(&id)) else {
            break;
        };
        for item in history {
            if item.Tag().ok() == toast.Tag().ok()
                && (test
                    || item
                        .Content()?
                        .GetXml()?
                        .to_string()
                        .contains(&format!("GameDock {tag}")))
            {
                return Ok(2);
            }
        }
    }
    Ok(4)
}
#[link(name = "runtimeobject")]
unsafe extern "system" {
    fn RoInitialize(kind: u32) -> i32;
    fn RoUninitialize();
}
fn dispatch(tag: String) {
    if blocked() || ALERTING.swap(true, Ordering::AcqRel) {
        return;
    }
    thread::spawn(move || {
        let result = unsafe {
            if RoInitialize(1) >= 0 {
                let r = deliver(&tag, false).unwrap_or_else(|e| {
                    bridge::set("LastNotificationError", e.code().0 as u32);
                    5
                });
                RoUninitialize();
                r
            } else {
                5
            }
        };
        if result == 2 || (result == 5 && notify() && !blocked() && balloon(&tag)) {
            bridge::string("LastToastVersion", &tag)
        } else if result == 4 {
            // One retry on the next check at most, even across restarts.
            if reg_string(bridge::PREFS, "ToastAttempt").as_deref() == Some(&tag) {
                bridge::string("ToastRetryUsed", &tag)
            } else {
                bridge::string("ToastAttempt", &tag)
            }
        }
        ALERTING.store(false, Ordering::Release)
    });
}
pub fn announce() {
    if let State::Available(tag) = status()
        && version(&tag).is_some()
        && notify()
        && !["LastToastVersion", "ToastRetryUsed"]
            .iter()
            .any(|k| reg_string(bridge::PREFS, k).as_deref() == Some(&tag))
    {
        dispatch(tag)
    }
}
// Exercise WinRT on a dedicated STA outside the parallel GDI test harness.
// Do not register an app ID or dispatch test notifications to the user.
pub fn check_toasts() -> bool {
    unsafe {
        if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return false;
        }
        let ok = [(true, "New version available"), (false, "إصدار جديد متاح")]
            .into_iter()
            .all(|(en, expected)| {
                notification(env!("CARGO_PKG_VERSION"), en, false)
                    .and_then(|n| n.Content())
                    .and_then(|c| c.GetXml())
                    .is_ok_and(|xml| {
                        let s = xml.to_string();
                        s.contains(expected)
                            && s.contains(env!("CARGO_PKG_VERSION"))
                            && s.contains("activationType")
                            && notification("", en, true)
                                .is_ok_and(|t| t.Tag().is_ok_and(|v| v == "test"))
                    })
            });
        CoUninitialize();
        ok
    }
}
pub fn later() {
    if let State::Available(tag) = status() {
        bridge::string("DeferredUpdate", &tag);
        post(NEW_VERSION)
    }
}
fn request(manual: bool) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    if manual {
        set_state(State::Checking)
    }
    thread::spawn(move || {
        match latest() {
            Some(b) if version(&b.tag) > version(env!("CARGO_PKG_VERSION")) => {
                set_state(State::Available(b.tag));
                post(NEW_VERSION)
            }
            Some(_) => {
                set_state(if manual { State::Current } else { State::Idle });
                post(NEW_VERSION)
            }
            None if manual => set_state(State::Failed),
            None => (),
        }
        BUSY.store(false, Ordering::Release);
    });
}
pub fn install() {
    let State::Available(tag) = status() else {
        return;
    };
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    set_state(State::Applying(tag.clone()));
    thread::spawn(move || {
        if latest()
            .filter(|b| b.tag == tag && version(&b.tag) > version(env!("CARGO_PKG_VERSION")))
            .and_then(apply)
            .is_none()
        {
            set_state(State::Failed)
        }
        BUSY.store(false, Ordering::Release);
    });
}
pub fn auto() {
    if preference("CheckUpdatesAtStartup", true) {
        if let Ok((key, _)) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .create_subkey(format!(r"Software\Classes\AppUserModelId\{APP_ID}"))
        {
            let _ = key.set_value("ShowInSettings", &1u32);
            let _ = key.set_value("DisplayName", &"GameDock");
        }
    }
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
        assert!(version("1.15.9") > version("1.15.7"));
    }
}
