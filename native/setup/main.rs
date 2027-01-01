#![windows_subsystem = "windows"]
#[path = "../src/language.rs"]
mod language;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, Write},
    mem::zeroed,
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Com::*, Threading::*},
    UI::{Shell::*, WindowsAndMessaging::*},
};
use winreg::{RegKey, RegValue, enums::HKEY_CURRENT_USER};
const BIN: &[u8] = include_bytes!(env!("GAMEDOCK_PAYLOAD"));
const APP: &str = "GameDock.exe";
#[cfg(feature = "monitor")]
const MONITOR: &str = "GameDock-Frames.exe";
#[cfg(feature = "monitor")]
const SENSOR: &[u8] = include_bytes!(env!("GAMEDOCK_FRAMES_EXE"));
const UN: &str = "GameDock-Uninstall.exe";
const INSTALL: &str = r"Software\GameDock\Installation";
const ARP: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\GameDock";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VERSION: &str = env!("CARGO_PKG_VERSION");
type Result<T> = io::Result<T>;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
use windows::{
    Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ},
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{Interface, PCWSTR},
};
pub fn special(id: u32) -> PathBuf {
    let mut s = [0; 260];
    if unsafe { SHGetFolderPathW(null_mut(), id as i32, null_mut(), 0, s.as_mut_ptr()) } == 0 {
        PathBuf::from(String::from_utf16_lossy(
            &s[..s.iter().position(|c| *c == 0).unwrap_or(260)],
        ))
    } else {
        PathBuf::new()
    }
}
pub fn path(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
use windows::Win32::{
    Foundation::PROPERTYKEY,
    System::{Com::StructuredStorage::*, Variant::VT_LPWSTR},
    UI::Shell::PropertiesSystem::IPropertyStore,
};
const ID: &str = "bakR012.GameDock";
const APP_KEY: PROPERTYKEY = PROPERTYKEY {
    fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};
const ACTIVATOR: PROPERTYKEY = PROPERTYKEY { pid: 26, ..APP_KEY };
const TOAST_ID: windows::core::GUID =
    windows::core::GUID::from_u128(0x4586934f_8c65_491a_828b_65b08b6a70bb);
fn identify(link: &IShellLinkW) -> windows::core::Result<()> {
    let store = link.cast::<IPropertyStore>()?;
    unsafe {
        let mut text = PROPVARIANT::default();
        PropVariantChangeType(
            &mut text,
            &PROPVARIANT::from(ID),
            PROPVAR_CHANGE_FLAGS(0),
            VT_LPWSTR,
        )?;
        store.SetValue(&APP_KEY, &text)?;
        // Protocol toasts use a stable stub CLSID so Windows can keep them in history.
        store.SetValue(&ACTIVATOR, &InitPropVariantFromCLSID(&TOAST_ID)?)?;
        store.Commit()
    }
}
fn check_identity(dir: &Path, exe: &Path) -> windows::core::Result<bool> {
    let file = dir.join("GameDock.lnk");
    shortcut(exe, &file)?;
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.cast::<IPersistFile>()?
            .Load(PCWSTR(wide(&path(&file)).as_ptr()), STGM_READ)?;
        let props = l.cast::<IPropertyStore>()?;
        let id = props.GetValue(&APP_KEY)?;
        let cls = props.GetValue(&ACTIVATOR)?;
        Ok(id.to_string() == ID && cls.vt() == windows::Win32::System::Variant::VT_CLSID)
    }
}
pub fn shortcut(target: &Path, dest: &Path) -> windows::core::Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(PCWSTR(wide(&path(target)).as_ptr()))?;
        if let Some(dir) = target.parent() {
            l.SetWorkingDirectory(PCWSTR(wide(&path(dir)).as_ptr()))?;
        }
        identify(&l)?;
        l.cast::<IPersistFile>()?
            .Save(PCWSTR(wide(&path(dest)).as_ptr()), true)
    }
}
fn resolve(f: &Path) -> Option<PathBuf> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>()
            .ok()?
            .Load(PCWSTR(wide(&path(f)).as_ptr()), STGM_READ)
            .ok()?;
        let mut name = [0u16; 4096];
        l.GetPath(&mut name, null_mut(), 0).ok()?;
        let p = PathBuf::from(String::from_utf16_lossy(
            &name[..name.iter().position(|x| *x == 0)?],
        ));
        (p.is_absolute() && p.exists()).then_some(p)
    }
}
fn user() -> RegKey {
    RegKey::predef(HKEY_CURRENT_USER)
}
fn get(sub: &str, name: &str) -> Option<String> {
    user().open_subkey(sub).ok()?.get_value(name).ok()
}
fn en() -> bool {
    language::current().english
}
fn t<'a>(a: &'a str, b: &'a str) -> &'a str {
    if en() { a } else { b }
}
fn msg(text: &str, style: u32) -> i32 {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            wide("GameDock 1.16.2").as_ptr(),
            style | MB_SETFOREGROUND,
        )
    }
}
fn ensure(ok: bool) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other(
            "GameDock could not verify the installation or startup.",
        ))
    }
}
fn registered() -> Option<PathBuf> {
    get(INSTALL, "Path")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.parent().is_some())
}
fn uid() -> String {
    let id = unsafe {
        let mut v = zeroed();
        assert!(CoCreateGuid(&mut v) >= 0);
        v
    };
    format!(
        "{:08x}{:04x}{:04x}{:016x}",
        id.data1,
        id.data2,
        id.data3,
        u64::from_be_bytes(id.data4)
    )
}
struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn running() -> bool {
    unsafe {
        let h = OpenMutexW(0x100000, 0, wide(r"Local\GameDock.FolderDock.1").as_ptr());
        if h.is_null() {
            return GetLastError() != ERROR_FILE_NOT_FOUND;
        }
        CloseHandle(h);
        true
    }
}
fn signal(token: &str, phase: &str) -> Vec<u16> {
    wide(&format!(r"Local\GameDock.Update.{token}.{phase}"))
}
fn parent(args: &[String], dir: &Path) -> Result<Handle> {
    let pid = args[2].parse::<u32>().unwrap_or_default();
    let born = args[3].parse::<u64>().unwrap_or_default();
    let token = &args[4];
    ensure(token.len() == 32 && token.bytes().all(|v| v.is_ascii_hexdigit()))?;
    unsafe {
        let proc = Handle(OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | 0x100000,
            0,
            pid,
        ));
        ensure(!proc.0.is_null())?;
        let mut birth = FILETIME::default();
        let mut name = [0; 4096];
        let mut n = name.len() as u32;
        ensure(
            GetProcessTimes(
                proc.0,
                &mut birth,
                &mut zeroed(),
                &mut zeroed(),
                &mut zeroed(),
            ) != 0
                && QueryFullProcessImageNameW(proc.0, 0, name.as_mut_ptr(), &mut n) != 0,
        )?;
        ensure(
            born == 504911232000000000u64
                + ((birth.dwHighDateTime as u64) << 32)
                + birth.dwLowDateTime as u64,
        )?;
        let p = PathBuf::from(String::from_utf16_lossy(&name[..n as usize]));
        ensure(p == dir.join(APP) || p == dir.join("GameDock.Desktop.exe"))?;
        Ok(proc)
    }
}
#[derive(Default)]
struct Transaction {
    files: Vec<(PathBuf, Option<PathBuf>)>,
    values: Vec<(&'static str, &'static str, Option<RegValue<'static>>)>,
    done: bool,
}
impl Transaction {
    fn stage(&mut self, path: &Path) -> Result<()> {
        let backup = if path.try_exists()? {
            ensure(path.is_file() && !path.is_symlink())?;
            let b = path.with_extension(format!("{}.bak", uid()));
            fs::rename(path, &b)?;
            Some(b)
        } else {
            None
        };
        self.files.push((path.to_owned(), backup));
        Ok(())
    }
    fn replace(&mut self, path: &Path, bytes: &[u8]) -> Result<()> {
        self.stage(path)?;
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)?;
        f.write_all(bytes)?;
        f.sync_all()
    }
    fn value(
        &mut self,
        sub: &'static str,
        key: &'static str,
        v: impl winreg::types::ToRegValue,
    ) -> Result<()> {
        let (k, _) = user().create_subkey(sub)?;
        self.values.push((sub, key, k.get_raw_value(key).ok()));
        k.set_value(key, &v)
    }
    fn link(&mut self, place: u32, app: &Path) -> Result<()> {
        let p = special(place).join("GameDock.lnk");
        if !p.is_absolute() || p.exists() && resolve(&p).is_none_or(|v| v != app) {
            return Ok(());
        }
        self.stage(&p)?;
        shortcut(app, &p).map_err(|e| io::Error::other(e.to_string()))
    }
    fn register(&mut self, dir: &Path, fresh: bool) -> Result<()> {
        let app = dir.join(APP);
        if fresh {
            let choice = language::current();
            if choice.first_run {
                self.value(language::PREFS, "English", u32::from(choice.english))?;
            }
        }
        self.value(INSTALL, "Path", path(dir))?;
        for (k, s) in [
            (
                "QuietUninstallString",
                format!("\"{}\" --uninstall --silent", dir.join(UN).display()),
            ),
            ("DisplayName", "GameDock".into()),
            ("DisplayVersion", VERSION.into()),
            ("Publisher", "bakR".into()),
            ("InstallLocation", path(dir)),
            ("DisplayIcon", format!("\"{}\",0", app.display())),
            (
                "UninstallString",
                format!("\"{}\" --uninstall", dir.join(UN).display()),
            ),
        ] {
            self.value(ARP, k, s)?;
        }
        self.link(CSIDL_PROGRAMS, &app)?;
        if fresh {
            self.link(CSIDL_DESKTOPDIRECTORY, &app)?
        }
        Ok(())
    }
}
impl Drop for Transaction {
    fn drop(&mut self) {
        if !self.done {
            for (sub, key, old) in self.values.iter().rev() {
                if let Ok((k, _)) = user().create_subkey(sub) {
                    if let Some(v) = old {
                        let _ = k.set_raw_value(key, v);
                    } else {
                        let _ = k.delete_value(key);
                    }
                }
            }
        }
        for (path, backup) in self.files.iter().rev() {
            if self.done {
                if let Some(old) = backup {
                    let _ = fs::remove_file(old);
                }
            } else {
                let _ = fs::remove_file(path);
                if let Some(old) = backup {
                    let _ = fs::rename(old, path);
                }
            }
        }
    }
}
fn loaded(dir: &Path, token: &str, event: &Handle) -> Result<()> {
    let mut child = Command::new(dir.join(APP))
        .args(["--update-ready", token])
        .current_dir(dir)
        .spawn()?;
    for _ in 0..450 {
        if unsafe { WaitForSingleObject(event.0, 100) } == WAIT_OBJECT_0 {
            return Ok(());
        }
        if child.try_wait()?.is_some() {
            return ensure(false);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    ensure(false)
}
fn deploy(dir: &Path, args: &[String], fresh: bool) -> Result<()> {
    let auto = args.len() == 5 && args[1] == "--update";
    let token = if auto { args[4].clone() } else { uid() };
    let setup = env::current_exe()?;
    ensure(setup != dir.join(UN))?;
    let helper = fs::read(&setup)?;
    fs::create_dir_all(dir)?;
    ensure(!dir.is_symlink() && (!fresh || !(dir.join(APP).exists() || dir.join(UN).exists())))?;
    let event = unsafe {
        let e = Handle(CreateEventW(
            null(),
            1,
            0,
            signal(&token, "loaded").as_ptr(),
        ));
        ensure(!e.0.is_null() && GetLastError() != ERROR_ALREADY_EXISTS)?;
        e
    };
    if auto {
        let proc = parent(args, dir)?;
        unsafe {
            let ready = Handle(OpenEventW(
                EVENT_MODIFY_STATE,
                0,
                signal(&token, "prepared").as_ptr(),
            ));
            ensure(
                !ready.0.is_null()
                    && SetEvent(ready.0) != 0
                    && WaitForSingleObject(proc.0, 25000) == WAIT_OBJECT_0,
            )?;
        }
        for _ in 0..80 {
            if !running() {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    ensure(!running())?;
    let mut tx = Transaction::default();
    #[cfg(feature = "monitor")]
    {
        let path = dir.join(MONITOR);
        ensure(!fresh || !path.try_exists()?)?;
        tx.replace(&path, SENSOR)?;
        ensure(fs::read(&path)? == SENSOR)?;
    }
    tx.replace(&dir.join(APP), BIN)?;
    tx.replace(&dir.join(UN), &helper)?;
    tx.register(dir, fresh)?;
    if silent(args) {
        ensure(fs::read(dir.join(APP))? == BIN)?;
    } else {
        loaded(dir, &token, &event)?;
    }
    tx.done = true;
    let legacy = dir.join("GameDock.Desktop.exe");
    if legacy.metadata().is_ok_and(|m| m.len() == 1027584)
        && fs::read(&legacy).is_ok_and(|b| {
            format!("{:X}", Sha256::digest(b))
                == "37F6AE3DD2D44476F7D5EB2CA8B3D0B3C3EC1661E40B7A89706D6C86157F54D5"
        })
    {
        let _ = fs::remove_file(legacy);
    }
    if auto && setup == dir.join(format!("GameDock-Update-{token}.exe")) {
        let _ = retire(&setup);
    }
    Ok(())
}
fn retire(p: &Path) -> Result<()> {
    let temp = env::temp_dir().join(format!("GameDock-{}.tmp", uid()));
    fs::rename(p, &temp)?;
    // The OS can clear the retired image with other temporary files.
    Ok(())
}
fn quiet_flag(s: &str) -> bool {
    ["--silent", "/silent", "/s", "/quiet"]
        .iter()
        .any(|v| s.eq_ignore_ascii_case(v))
}
fn silent(args: &[String]) -> bool {
    matches!(args.get(1..),Some([flag]) if quiet_flag(flag))
        || matches!(args.get(1..),Some([cmd, flag]) if cmd == "--uninstall" && quiet_flag(flag))
}
fn uninstall(dir: &Path, quiet: bool) -> Result<()> {
    let app = dir.join(APP);
    let helper = dir.join(UN);
    ensure(
        env::current_exe()? == helper
            && get(ARP, "InstallLocation").map(PathBuf::from).as_deref() == Some(dir),
    )?;
    if !quiet
        && msg(
            t(
                "Uninstall GameDock? Your games, settings and themes will be kept.",
                "إزالة GameDock مع الاحتفاظ بالألعاب والإعدادات والمظاهر؟",
            ),
            MB_YESNO | MB_DEFBUTTON2,
        ) != IDYES
    {
        return Ok(());
    }
    ensure(!running() && fs::read(&app)? == BIN)?;
    for id in [CSIDL_PROGRAMS, CSIDL_DESKTOPDIRECTORY] {
        let l = special(id).join("GameDock.lnk");
        if l.is_absolute() && resolve(&l).as_ref() == Some(&app) {
            let _ = fs::remove_file(l);
        }
    }
    #[cfg(feature = "monitor")]
    {
        let path = dir.join(MONITOR);
        if path.try_exists()? && !path.is_symlink() && fs::read(&path)? == SENSOR {
            fs::remove_file(path)?;
        }
    }
    fs::remove_file(&app)?;
    if get(RUN, "GameDock").is_some_and(|v| v.trim_matches('"') == path(&app)) {
        let _ = user().create_subkey(RUN)?.0.delete_value("GameDock");
    }
    user().create_subkey(INSTALL)?.0.delete_value("Path")?;
    let _ = user().delete_subkey(r"Software\Classes\AppUserModelId\bakR012.GameDock");
    user().delete_subkey(ARP)?;
    retire(&helper)?;
    let _ = fs::remove_dir(dir);
    Ok(())
}
fn check() -> Result<()> {
    for (flags, expected) in [
        (vec!["setup"], false),
        (vec!["setup", "--silent"], true),
        (vec!["setup", "/S"], true),
        (vec!["setup", "--SILENT"], true),
        (vec!["setup", "--uninstall", "/quiet"], true),
        (vec!["setup", "--uninstall"], false),
        (vec!["setup", "--uninstall", "--silent"], true),
        (vec!["setup", "--silent", "unexpected"], false),
        (vec!["setup", "--update", "--silent"], false),
    ] {
        ensure(silent(&flags.into_iter().map(String::from).collect::<Vec<_>>()) == expected)?;
    }
    let dir = env::current_dir()?.join(uid());
    fs::create_dir(&dir)?;
    let p = dir.join(APP);
    fs::write(&p, b"old app")?;
    {
        let mut tx = Transaction::default();
        tx.replace(&p, BIN)?;
        #[cfg(feature = "monitor")]
        {
            tx.replace(&dir.join(MONITOR), SENSOR)?;
            ensure(fs::read(dir.join(MONITOR))? == SENSOR)?;
        }
        ensure(fs::read(&p)? == BIN)?;
    }
    #[cfg(feature = "monitor")]
    ensure(!dir.join(MONITOR).exists())?;
    ensure(fs::read(&p)? == b"old app")?;
    {
        let mut tx = Transaction::default();
        tx.replace(&p, BIN)?;
        tx.done = true;
    }
    ensure(fs::read(&p)? == BIN)?;
    ensure(check_identity(&dir, &p).unwrap_or(false))?;
    let status = Command::new(&p).arg("--check").current_dir(&dir).status()?;
    ensure(status.success() && dir.join("native-metrics.csv").is_file())
}
fn run(args: &[String]) -> Result<()> {
    let arg = args.get(1).map_or("", String::as_str);
    let gate = unsafe {
        let g = Handle(CreateMutexW(
            null(),
            0,
            wide(r"Local\GameDock.Setup").as_ptr(),
        ));
        ensure(!g.0.is_null() && GetLastError() != ERROR_ALREADY_EXISTS)?;
        g
    };
    if arg != "--update" && running() {
        ensure(!silent(args))?;
        msg(
            t(
                "Exit GameDock from the tray or dock menu, then run Setup again.",
                "أغلق GameDock من قائمة الشريط ثم أعد تشغيل المثبّت.",
            ),
            MB_OK | MB_ICONINFORMATION,
        );
        return Ok(());
    }
    let previous = registered();
    let fresh = previous.is_none();
    let dir = previous.unwrap_or_else(|| {
        special(CSIDL_LOCAL_APPDATA)
            .join("Programs")
            .join("GameDock")
    });
    ensure(dir.is_absolute() && dir.parent().is_some())?;
    match arg {
        "--uninstall" if !fresh && (args.len() == 2 || silent(args)) => {
            return uninstall(&dir, silent(args));
        }
        _ if args.len() == 2 && silent(args) => {}
        "--update" if !fresh && args.len() == 5 => {
            let _ = parent(args, &dir)?;
        }
        "" => {
            if msg(
                &format!(
                    "{}\n\n{}",
                    t(
                        "Install and start GameDock 1.16.2 for this user?",
                        "تثبيت وتشغيل GameDock 1.16.2 لهذا المستخدم؟"
                    ),
                    dir.display()
                ),
                MB_YESNO | MB_ICONQUESTION,
            ) != IDYES
            {
                return Ok(());
            }
        }
        _ => return ensure(false),
    }
    let result = deploy(&dir, args, fresh);
    if result.is_err() && arg == "--update" && !running() && dir.join(APP).is_file() {
        let _ = Command::new(dir.join(APP))
            .arg("--update-failed")
            .current_dir(&dir)
            .spawn();
    }
    drop(gate);
    result
}
fn main() {
    let args: Vec<_> = env::args().collect();
    // Reject malformed quiet invocations before even the running-app dialog.
    if args.iter().skip(1).any(|s| quiet_flag(s)) && !silent(&args) {
        std::process::exit(1);
    }
    if args.get(1).is_some_and(|v| v == "--test-install") {
        unsafe {
            if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
                std::process::exit(6)
            }
        }
        let ok = check().is_ok();
        unsafe {
            CoUninitialize();
        }
        std::process::exit(if ok { 0 } else { 6 })
    }
    unsafe {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
    }
    if let Err(e) = run(&args) {
        if silent(&args) {
            std::process::exit(1);
        }
        msg(
            &format!(
                "{}\n\n{}",
                t(
                    "Setup could not finish. Exit GameDock and try again.",
                    "تعذّر إكمال العملية. أغلق GameDock وأعد المحاولة."
                ),
                e
            ),
            MB_ICONERROR | MB_OK,
        );
        std::process::exit(1)
    }
    unsafe {
        CoUninitialize();
    }
}
