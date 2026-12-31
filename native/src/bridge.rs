//! Local preferences, discovery and launch. Discovery runs on a COM worker.
use super::*;
#[path = "discovery.rs"]
mod discovery;
use std::{fs, io};
use windows::{
    Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ},
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{Interface, PCWSTR},
};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER as USER, HKEY_LOCAL_MACHINE as MACHINE};
pub const PREFS: &str = r"Software\GameDock";
pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub fn set(key: &str, n: u32) {
    if let Ok((k, _)) = RegKey::predef(USER).create_subkey(PREFS) {
        let _ = k.set_value(key, &n);
    }
}
pub fn list(sub: &str, key: &str) -> Vec<String> {
    RegKey::predef(USER)
        .open_subkey(sub)
        .and_then(|k| k.get_value(key))
        .unwrap_or_default()
}
pub fn put(sub: &str, key: &str, data: &[String]) {
    if let Ok((k, _)) = RegKey::predef(USER).create_subkey(sub) {
        let _ = k.set_value(key, &data.to_vec());
    }
}
pub fn string(key: &str, s: &str) {
    if let Ok((k, _)) = RegKey::predef(USER).create_subkey(PREFS) {
        let _ = k.set_value(key, &s);
    }
}
pub fn startup(on: bool) -> io::Result<()> {
    let (k, _) = RegKey::predef(USER).create_subkey(RUN)?;
    if on {
        k.set_value(
            "GameDock",
            &format!("\"{}\"", env::current_exe()?.display()),
        )
    } else {
        k.delete_value("GameDock")
    }
}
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
pub fn root() -> PathBuf {
    special(CSIDL_LOCAL_APPDATA).join("GameDock")
}
pub fn folder() -> Option<PathBuf> {
    let f = fs::read_to_string(root().join("folder.txt")).ok()?;
    let p = PathBuf::from(f.trim_start_matches('\u{feff}').trim());
    (p.is_absolute() && p.is_dir()).then_some(p)
}
pub fn order_key() -> String {
    if !preference("AutomaticGames", true)
        && let Some(f) = folder()
    {
        return path(&f);
    }
    "DetectedGames".into()
}
pub fn path(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
fn shortcut(target: &Path, args: &str, dest: &Path) -> windows::core::Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(PCWSTR(wide(&path(target)).as_ptr()))?;
        if !args.is_empty() {
            l.SetArguments(PCWSTR(wide(args).as_ptr()))?;
        }
        if let Some(dir) = target.parent() {
            l.SetWorkingDirectory(PCWSTR(wide(&path(dir)).as_ptr()))?;
        }
        l.cast::<IPersistFile>()?
            .Save(PCWSTR(wide(&path(dest)).as_ptr()), true)
    }
}

use crate::artwork::key;
pub fn local_path(p: &Path) -> bool {
    p.is_absolute()&&p.components().next().is_some_and(|c|matches!(c,std::path::Component::Prefix(a) if matches!(a.kind(),std::path::Prefix::Disk(_)|std::path::Prefix::VerbatimDisk(_))))
}
fn child(dir: &Path, sub: &str) -> Option<PathBuf> {
    let sub = Path::new(sub);
    if sub.components().any(|c| {
        !matches!(
            c,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    }) {
        return None;
    }
    let p = dir.join(sub);
    (local_path(&p) && p.is_file()).then_some(p)
}
pub fn utility(p: &Path) -> bool {
    let val = key(&title(p));
    matches!(
        val.as_str(),
        "steam"
            | "riotclientservices"
            | "epicgameslauncher"
            | "prismlauncher"
            | "multimc"
            | "minecraftlauncher"
            | "galaxyclient"
            | "battlenet"
            | "ubisoftconnect"
            | "upc"
            | "eadesktop"
            | "explorer"
            | "ankerlauncher"
            | "ankergameslauncher"
            | "install"
            | "installer"
            | "updater"
            | "dxsetup"
            | "setup"
            | "gamelaunchhelper"
            | "gamedock"
    ) || [
        "unins",
        "easyanticheat",
        "unitycrash",
        "crashreport",
        "crashhandler",
        "vcredist",
    ]
    .iter()
    .any(|s| val.starts_with(s))
}
fn engine(p: &Path) -> bool {
    if utility(p) || ext(p) != "exe" || !p.is_file() {
        return false;
    }
    let Some(dir) = p.parent() else { return false };
    let name = title(p);
    dir.join("UnityPlayer.dll").is_file() && dir.join(format!("{name}_Data")).is_dir()
        || p.with_extension("pck").is_file()
        || (name.to_lowercase().ends_with("-shipping")
            && path(p).to_lowercase().contains(r"\binaries\win"))
        || dir.join("Engine").is_dir()
            && files(dir).take(128).any(|d| {
                d.join(r"Binaries\Win64").is_dir()
                    && files(&d.join(r"Binaries\Win64"))
                        .any(|f| path(&f).to_lowercase().ends_with("shipping.exe"))
            })
}
fn trim16(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|x| *x == 0).unwrap_or(buf.len())])
}
#[derive(Default)]
struct Link {
    target: String,
    args: String,
    icon: String,
    steam: String,
}
fn link_data(p: &Path) -> Link {
    let mut item = Link::default();
    if ext(p) == "url" {
        if let Ok(b) = fs::read(p) {
            let raw = if b.starts_with(&[0xff, 0xfe]) {
                trim16(
                    &b[2..]
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|v| u16::from_le_bytes([v[0], v[1]]))
                        .collect::<Vec<_>>(),
                )
            } else {
                String::from_utf8_lossy(&b).into_owned()
            };
            for ln in raw.lines().take(80) {
                if let Some((k, v)) = ln.split_once('=') {
                    match k.trim().to_ascii_lowercase().as_str() {
                        "url" => item.target = v.trim().into(),
                        "iconfile" => item.icon = v.trim().into(),
                        _ => (),
                    }
                }
            }
            let target = item.target.to_ascii_lowercase();
            if let Some(n) = target
                .strip_prefix("steam://rungameid/")
                .or_else(|| target.strip_prefix("steam://run/"))
                && let Ok(id) = n.trim_end_matches('/').parse::<u32>()
            {
                item.steam = id.to_string();
            }
        }
    } else if ext(p) == "lnk" {
        unsafe {
            if let Ok(l) =
                CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER)
                && let Ok(file) = l.cast::<IPersistFile>()
                && file
                    .Load(PCWSTR(wide(&path(p)).as_ptr()), STGM_READ)
                    .is_ok()
            {
                let mut buf = [0u16; 4096];
                let mut ix = 0;
                if l.GetPath(&mut buf, null_mut(), 0).is_ok() {
                    item.target = trim16(&buf)
                }
                buf[0] = 0;
                if l.GetArguments(&mut buf).is_ok() {
                    item.args = trim16(&buf)
                }
                buf[0] = 0;
                if l.GetIconLocation(&mut buf, &mut ix).is_ok() {
                    item.icon = trim16(&buf)
                }
            }
        }
    } else {
        item.target = path(p)
    }
    item
}
fn link_icon(dir: &Path, s: &str) -> Option<PathBuf> {
    let mut buf = [0u16; 4096];
    let n = unsafe {
        windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW(
            wide(s.trim().trim_matches('"')).as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    };
    if n <= 1 || n > buf.len() as u32 {
        return None;
    }
    let f = dir.join(trim16(&buf));
    (local_path(&f)
        && matches!(ext(&f).as_str(), "png" | "ico" | "exe")
        && !utility(&f)
        && f.is_file())
    .then_some(f)
}
impl Entry {
    pub fn steam(&self) -> Option<&str> {
        if self.app_id.is_empty() {
            self.id.strip_prefix("steam-")
        } else {
            Some(&self.app_id)
        }
    }
    pub fn hidden_by(&self, h: &str) -> bool {
        h.eq_ignore_ascii_case(&self.id)
            || !self.id.starts_with("pin:")
                && (h
                    .strip_prefix("title:")
                    .is_some_and(|s| s == key(&self.name))
                    || !self.minecraft() && self.aliases.iter().any(|a| a.eq_ignore_ascii_case(h)))
    }
    fn managed(&self) -> bool {
        !self.id.starts_with("pin:")
            && !self.id.starts_with("local:")
            && self.id != "minecraft:choice"
    }
    fn reviewed(&self, known: &[String]) -> bool {
        known.is_empty() || !self.managed() || known.iter().any(|id| self.hidden_by(id))
    }
    fn league(&self) -> bool {
        let title = key(&self.name);
        if title == "teamfighttactics"
            || self.args.to_ascii_lowercase().contains("teamfighttactics")
        {
            return false;
        }
        title == "leagueoflegends"
            || self.id == "riot-league_of_legends"
            || self.aliases.iter().any(|id| id == "riot-league_of_legends")
            || self.args.split_whitespace().any(|a| {
                a.trim_matches('"')
                    .eq_ignore_ascii_case("--launch-product=league_of_legends")
            })
            || Path::new(&self.target)
                .file_name()
                .is_some_and(|f| f.eq_ignore_ascii_case("LeagueClient.exe"))
    }
    pub fn minecraft(&self) -> bool {
        self.id == "minecraft:choice"
            || self.id == "prism-minecraft"
            || key(&self.name) == "minecraft"
    }
    pub fn can_search(&self) -> bool {
        !self.minecraft()
            && (self.steam().is_some()
                || matches!(
                    self.id.split('-').next(),
                    Some("epic" | "riot" | "gog" | "xbox" | "uplay" | "anker")
                )
                || Path::new(&self.proof).is_file()
                    && ext(Path::new(&self.proof)) == "exe"
                    && !utility(Path::new(&self.proof)))
    }
}
fn value(f: &Path, k: &str) -> Option<String> {
    fs::read_to_string(f).ok()?.lines().find_map(|s| {
        s.trim()
            .split_once('=')
            .filter(|(a, _)| a.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.trim().to_string())
    })
}
pub fn launchers() -> Vec<(String, String)> {
    let mut out = vec![];
    let bases = [
        special(CSIDL_LOCAL_APPDATA).join("Programs"),
        special(CSIDL_PROGRAM_FILES),
        special(CSIDL_PROGRAM_FILESX86),
        special(CSIDL_APPDATA),
    ];
    for (name, sub) in [
        (
            "Minecraft Launcher",
            r"Minecraft Launcher\MinecraftLauncher.exe",
        ),
        ("Prism Launcher", r"PrismLauncher\prismlauncher.exe"),
        ("MultiMC", r"MultiMC\MultiMC.exe"),
        ("Lunar Client", r"lunarclient\Lunar Client.exe"),
        ("Modrinth App", r"Modrinth App\Modrinth App.exe"),
        ("TLauncher", r".minecraft\TLauncher.exe"),
        ("SKlauncher", r"SKlauncher\SKlauncher.exe"),
        ("CurseForge", r"CurseForge Windows\CurseForge.exe"),
    ] {
        for base in &bases {
            let p = base.join(sub);
            if local_path(&p) && p.is_file() {
                out.push((name.to_string(), path(&p)));
                break;
            }
        }
    }
    for dir in [
        special(CSIDL_PROGRAMS),
        special(CSIDL_COMMON_PROGRAMS),
        special(CSIDL_DESKTOPDIRECTORY),
    ] {
        for p in files(&dir).take(1024).filter(|p| ext(p) == "lnk") {
            let name = title(&p);
            if matches!(
                key(&name).as_str(),
                "minecraftlauncher"
                    | "prismlauncher"
                    | "lunarclient"
                    | "badlionclient"
                    | "tlauncher"
                    | "modrinthapp"
                    | "atlauncher"
                    | "multimc"
                    | "gdlauncher"
                    | "sklauncher"
                    | "curseforge"
                    | "techniclauncher"
                    | "featherlauncher"
            ) && !out.iter().any(|(n, _)| key(n) == key(&name))
            {
                out.push((name, path(&p)))
            }
        }
    }
    out
}
fn prism_args(exe: &Path) -> String {
    let local = exe.parent().unwrap_or(Path::new(""));
    let home = if local.join("prismlauncher.cfg").exists() {
        local.to_owned()
    } else {
        special(CSIDL_APPDATA).join("PrismLauncher")
    };
    let d = home.join(
        value(&home.join("prismlauncher.cfg"), "InstanceDir").unwrap_or_else(|| "instances".into()),
    );
    let mut args = format!("--dir \"{}\"", home.display());
    if preference("LastMinecraftProfile", false)
        && local_path(&d)
        && let Some((_, name)) = files(&d)
            .filter_map(|p| {
                let f = p.join("instance.cfg");
                let pack = json(&p.join("mmc-pack.json"))?;
                if !f.is_file()
                    || !pack["components"]
                        .as_array()?
                        .iter()
                        .any(|v| v["uid"] == "net.minecraft")
                {
                    return None;
                }
                Some((
                    value(&f, "lastLaunchTime")
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(0),
                    p.file_name()?.to_str()?.to_owned(),
                ))
            })
            .max_by_key(|v| v.0)
    {
        args.push_str(&format!(" --launch \"{name}\""));
    }
    args
}
fn link_name(name: &str) -> String {
    let name: String = name
        .chars()
        .take(100)
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim().trim_end_matches(['.', ' ']);
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if name.is_empty() {
        return "GameDock".into();
    }
    if matches!(stem.as_str(), "CON" | "NUL" | "PRN" | "AUX")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()))
    {
        format!("_{name}")
    } else {
        name.into()
    }
}
fn same_link(a: &Link, b: &Link) -> bool {
    !a.target.is_empty()
        && a.args == b.args
        && (a.target == b.target
            || (local_path(Path::new(&a.target)) && a.target.eq_ignore_ascii_case(&b.target)))
}

// Never give an existing user file to IPersistFile::Save. Only the final,
// complete shortcut is copied out, with Windows' fail-if-exists guarantee.
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn make_link(
    dest: &Path,
    name: &str,
    target: &str,
    args: &str,
    icon: Option<&Path>,
) -> io::Result<PathBuf> {
    let src = Path::new(target);
    let url = ["steam://", "com.epicgames.launcher://", "uplay://"]
        .iter()
        .any(|prefix| target.starts_with(prefix));
    if !local_path(dest)
        || !dest.is_dir()
        || target.chars().any(char::is_control)
        || (!url && (!local_path(src) || !src.exists()))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let copy = !url && src.is_file() && matches!(ext(src).as_str(), "lnk" | "url");
    if copy && src.parent() == Some(dest) {
        return Ok(src.to_owned());
    }
    if copy && src.metadata()?.len() > 1_048_576 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let extension = if url || (copy && ext(src) == "url") {
        "url"
    } else {
        "lnk"
    };
    let stem = link_name(name);
    let link = if copy {
        link_data(src)
    } else {
        Link {
            target: target.into(),
            args: args.into(),
            ..Default::default()
        }
    };
    // Repeated drops reuse the same target, including parameterized launchers.
    // Don't touch unrelated desktop files or search network destinations.
    for f in files(dest).take(4096) {
        if ext(&f) != extension
            || !f
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= 1_048_576)
        {
            continue;
        }
        if !title(&f).to_lowercase().starts_with(&stem.to_lowercase())
            && dest.file_name().is_none_or(|s| s != "Pinned")
        {
            continue;
        }
        if same_link(&link, &link_data(&f))
            || (copy && fs::read(src).is_ok_and(|b| fs::read(&f).is_ok_and(|other| b == other)))
        {
            return Ok(f);
        }
    }
    let scratch;
    let source = if copy {
        src
    } else {
        let id =
            unsafe { windows::Win32::System::Com::CoCreateGuid() }.map_err(io::Error::other)?;
        let temp = env::temp_dir().join(format!("GameDock-{id:?}.{extension}"));
        if url {
            let mut out = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)?;
            scratch = Scratch(temp);
            write!(out, "[InternetShortcut]\r\nURL={target}\r\n")?;
            if let Some(icon) = icon.filter(|p| local_path(p) && p.is_file() && path(p).is_ascii())
            {
                write!(out, "IconFile={}\r\nIconIndex=0\r\n", icon.display())?;
            }
        } else {
            scratch = Scratch(temp);
            shortcut(src, args, &scratch.0).map_err(io::Error::other)?;
        }
        &scratch.0
    };
    let source = wide(&path(source));
    for n in 0..1000 {
        let suffix = if n == 0 {
            String::new()
        } else {
            format!(" ({n})")
        };
        let out = dest.join(format!("{stem}{suffix}.{extension}"));
        if unsafe { CopyFileW(source.as_ptr(), wide(&path(&out)).as_ptr(), 1) } != 0 {
            return Ok(out);
        }
        let err = io::Error::last_os_error();
        if err.kind() != io::ErrorKind::AlreadyExists {
            return Err(err);
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

pub fn pin(p: &Path) -> io::Result<()> {
    if !p.is_absolute() || !p.exists() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let auto = preference("AutomaticGames", true);
    let dest = if auto {
        root().join("Pinned")
    } else {
        let dir = folder().ok_or(io::ErrorKind::NotFound)?;
        if dir == special(CSIDL_DESKTOPDIRECTORY) {
            root().join("DesktopDock")
        } else {
            dir
        }
    };
    fs::create_dir_all(&dest)?;
    let name = if p.is_dir() {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        title(p)
    };
    let file = if !auto && p.parent() == Some(&dest) {
        p.to_owned()
    } else {
        make_link(&dest, &name, &path(p), "", None)?
    };
    let name = file
        .file_name()
        .ok_or(io::ErrorKind::InvalidInput)?
        .to_string_lossy();
    let id = if auto {
        format!("pin:{name}")
    } else {
        name.into_owned()
    };
    let key = order_key();
    let hidden = r"Software\GameDock\Hidden";
    let mut entries = list(hidden, &key);
    let previous = entries.len();
    entries.retain(|s| !s.eq_ignore_ascii_case(&id));
    if entries.len() != previous {
        RegKey::predef(USER)
            .create_subkey(hidden)?
            .0
            .set_value(&key, &entries)?
    }
    Ok(())
}
#[derive(Default, Clone)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub target: String,
    pub args: String,
    pub proof: String,
    pub conflict: Option<String>,
    pub image: Vec<u8>,
    pub app_id: String,
    pub aliases: Vec<String>,
    pub icons: Vec<PathBuf>,
}
pub fn restore_to_desktop(entry: &Entry, point: POINT) -> io::Result<()> {
    if entry.conflict.is_some() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let icon = entry
        .icons
        .iter()
        .find(|p| local_path(p) && p.is_file())
        .map(PathBuf::as_path)
        .unwrap_or_else(|| Path::new(&entry.proof));
    let file = make_link(
        &special(CSIDL_DESKTOPDIRECTORY),
        &entry.name,
        &entry.target,
        &entry.args,
        Some(icon),
    )?;
    // Explorer owns its layout. A slow or restarted shell must not stall the
    // dock or remove the shortcut when it cannot position a new item.
    let _ = thread::Builder::new()
        .name("dock-desktop".into())
        .spawn(move || unsafe {
            if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0 {
                let _ = place_on_desktop(&file, point);
                CoUninitialize();
            }
        });
    Ok(())
}
fn desktop_view() -> windows::core::Result<windows::Win32::UI::Shell::IShellView> {
    use windows::Win32::{
        System::{
            Com::{CLSCTX_LOCAL_SERVER, IServiceProvider},
            Variant::VARIANT,
        },
        UI::Shell::{
            IShellBrowser, IShellWindows, SID_STopLevelBrowser, SWC_DESKTOP, SWFO_NEEDDISPATCH,
            ShellWindows,
        },
    };
    unsafe {
        let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let loc = VARIANT::from(CSIDL_DESKTOP as i32);
        let mut hwnd = 0;
        let dispatch = shell.FindWindowSW(
            &loc,
            &VARIANT::default(),
            SWC_DESKTOP,
            &mut hwnd,
            SWFO_NEEDDISPATCH,
        )?;
        let browser: IShellBrowser = dispatch
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        browser.QueryActiveShellView()
    }
}
fn place_on_desktop(file: &Path, mut point: POINT) -> windows::core::Result<()> {
    use windows::Win32::{
        Foundation::POINT as ShellPoint,
        UI::Shell::{
            FWF_AUTOARRANGE, IFolderView2, ILFindLastID, SHParseDisplayName, SVSI_POSITIONITEM,
        },
    };
    unsafe {
        let view = desktop_view()?;
        let folder: IFolderView2 = view.cast()?;
        if folder.GetCurrentFolderFlags()? & FWF_AUTOARRANGE.0 as u32 != 0 {
            return Ok(());
        }
        let host = view.GetWindow()?.0;
        let icons = FindWindowExW(host, null_mut(), wide("SysListView32").as_ptr(), null());
        if ScreenToClient(if icons.is_null() { host } else { icons }, &mut point) == 0 {
            return Ok(());
        }
        let mut spacing = ShellPoint::default();
        let _ = folder.GetSpacing(&mut spacing);
        let p = ShellPoint {
            x: (point.x - spacing.x / 2).max(0),
            y: (point.y - spacing.y / 3).max(0),
        };
        let mut absolute = null_mut();
        SHParseDisplayName(
            PCWSTR(wide(&path(file)).as_ptr()),
            None,
            &mut absolute,
            0,
            None,
        )?;
        if !absolute.is_null() {
            let item = ILFindLastID(absolute).cast_const();
            // The filesystem notification and the actual list-view insertion
            // can arrive on different Explorer threads.
            for delay in [0, 50, 120, 250, 420] {
                thread::sleep(Duration::from_millis(delay));
                if folder.GetItemPosition(item).is_ok() {
                    let _ = folder.SelectAndPositionItems(
                        1,
                        &item,
                        Some(&p),
                        SVSI_POSITIONITEM.0 as u32,
                    );
                    break;
                }
            }
            CoTaskMemFree(absolute.cast());
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct Library {
    pub games: Vec<Entry>,
    pub matches: Vec<Game>,
    pub watch: Vec<String>,
    pub update: bool,
}
pub fn icon_bytes(source: &str) -> Vec<u8> {
    let Some(i) = icon(source) else {
        return Vec::new();
    };
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return vec![];
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 32,
                biHeight: -32,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut result = vec![];
        if !bmp.is_null() {
            let old = SelectObject(dc, bmp);
            if DrawIconEx(dc, 0, 0, i.0, 32, 32, 0, null_mut(), DI_NORMAL) != 0 {
                GdiFlush();
                result = std::slice::from_raw_parts(bits.cast::<u8>(), 4096).to_vec();
                if result.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
                    for p in result.as_chunks_mut::<4>().0 {
                        if p[..3] != [0; 3] {
                            p[3] = 255;
                        }
                    }
                }
            }
            SelectObject(dc, old);
            DeleteObject(bmp);
        }
        DeleteDC(dc);
        result
    }
}
fn json(file: &Path) -> Option<serde_json::Value> {
    if file.metadata().ok()?.len() > 4 * 1024 * 1024 {
        return None;
    }
    let s = fs::read_to_string(file).ok()?;
    serde_json::from_str(s.trim_start_matches('\u{feff}')).ok()
}
fn files(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
}
pub fn ext(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn title(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}
impl Library {
    fn watch(&mut self, d: &Path) {
        if d.is_dir() && !self.watch.contains(&path(d)) {
            self.watch.push(path(d));
        }
    }
    fn add(&mut self, e: Entry) {
        if e.name.is_empty()
            || e.target.is_empty()
            || self.games.iter().any(|x| x.id.eq_ignore_ascii_case(&e.id))
        {
            return;
        }
        if e.proof.to_lowercase().ends_with(".exe") {
            self.matches.push(Game {
                name: e.name.clone(),
                target: e.proof.clone(),
                directory: None,
            })
        }
        self.games.push(e)
    }
    fn shortcuts(&mut self, d: &Path, prefix: &str, selective: bool) {
        if !local_path(d) {
            return;
        }
        self.watch(d);
        let pin = prefix == "pin:";
        let manual = prefix.is_empty();
        for p in files(d).take(4096) {
            let ty = ext(&p);
            let file_name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if !manual && !matches!(ty.as_str(), "lnk" | "url" | "exe") {
                continue;
            }
            if matches!(ty.as_str(), "lnk" | "url")
                && p.metadata().ok().is_none_or(|m| m.len() > 1048576)
            {
                continue;
            }
            let attr = unsafe { GetFileAttributesW(wide(&path(&p)).as_ptr()) };
            if attr == u32::MAX || attr & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0 {
                continue;
            }
            let mut name = title(&p);
            let info = link_data(&p);
            let resolved = Path::new(&info.target);
            // Automatic scans process installed Steam manifests before desktop and pinned URLs.
            if !manual
                && !info.steam.is_empty()
                && !self
                    .games
                    .iter()
                    .any(|g| g.id == format!("steam-{}", info.steam))
            {
                continue;
            }
            if !pin && info.args.is_empty() && utility(resolved) {
                continue;
            }
            let exe = ext(resolved) == "exe" && local_path(resolved);
            if (pin || manual) && ty == "lnk" && local_path(resolved) && !resolved.exists() {
                continue;
            }
            if exe
                && matches!(key(&title(resolved)).as_str(), "multimc" | "prismlauncher")
                && info.args.contains("launch")
            {
                name = "Minecraft".into()
            }
            let mut id = format!("{prefix}{file_name}");
            let mut icon = link_icon(d, &info.icon);
            let normalized = key(&name);
            let mut conflict = None;
            if key(&title(resolved)) == "ankerlauncher"
                && let Some(id) = info.args.strip_prefix("--launch-game=")
                && let Some(f) = icon.as_ref()
            {
                let alt = title(f);
                if key(&alt) != normalized
                    && files(d)
                        .filter(|s| ext(s) == "lnk" && key(&title(s)) == key(&alt))
                        .any(|q| {
                            let link = link_data(&q);
                            link.target.eq_ignore_ascii_case(&info.target) && link.args == info.args
                        })
                {
                    conflict = Some(alt);
                    icon = None;
                } else if !manual
                    && !pin
                    && let Some(e) = self
                        .games
                        .iter_mut()
                        .find(|e| e.id == format!("anker-{id}") && key(&e.name) == normalized)
                {
                    e.icons.insert(0, f.clone());
                    e.aliases.push(id.into());
                    continue;
                }
            }

            if !manual && !pin {
                let steam_id = format!("steam-{}", info.steam);
                let existing = self.games.iter_mut().find(|e| {
                    e.id == steam_id
                        || key(&e.name) == normalized
                        || exe
                            && !utility(resolved)
                            && info.args.is_empty()
                            && e.proof.eq_ignore_ascii_case(&info.target)
                            && e.args.is_empty()
                });
                if let Some(e) = existing {
                    if let Some(f) = icon {
                        e.icons.insert(0, f);
                    }
                    e.aliases.push(id);
                    if exe {
                        e.aliases.push(format!("{} {}", info.target, info.args));
                    }
                    continue;
                }
                let game_link = ty == "lnk"
                    && local_path(resolved)
                    && resolved.is_file()
                    && ((prefix == "folder:"
                        && !selective
                        && (!utility(resolved) || !info.args.is_empty()))
                        || (key(&title(resolved)) == "riotclientservices"
                            && info.args.contains("--launch-product=")));
                if !game_link && (!exe || !engine(resolved) || selective && ty == "exe") {
                    continue;
                }
                if conflict.is_none() {
                    id = format!("{} {}", info.target, info.args);
                }
            }
            let proof = if exe && !utility(resolved) && info.args.is_empty()
                || manual && ty != "url" && ty != "lnk"
            {
                info.target.clone()
            } else {
                String::new()
            };
            let mut e = Entry {
                id,
                name,
                target: path(&p),
                proof,
                conflict,
                app_id: info.steam,
                icons: icon.into_iter().collect(),
                ..Default::default()
            };
            if pin && (!e.proof.is_empty() || e.steam().is_some()) {
                e.aliases.push(format!("{} {}", info.target, info.args));
            }
            self.add(e);
        }
    }
    fn loose(&mut self, dir: &Path, depth: u32, budget: &mut usize) {
        if !local_path(dir) || !dir.is_dir() || *budget == 0 {
            return;
        }
        if depth == 2 {
            self.watch(dir)
        }
        for sub in files(dir).take(2048) {
            if *budget == 0 {
                break;
            }
            if !sub.is_dir()
                || sub
                    .file_name()
                    .is_none_or(|s| s.to_string_lossy().starts_with('.'))
                || unsafe { GetFileAttributesW(wide(&path(&sub)).as_ptr()) }
                    & FILE_ATTRIBUTE_REPARSE_POINT
                    != 0
            {
                continue;
            }
            *budget -= 1;
            if let Some(f) = files(&sub).take(500).find(|f| engine(f)) {
                let exe = path(&f);
                self.add(Entry {
                    id: format!("loose:{exe}"),
                    name: title(&f),
                    target: exe.clone(),
                    proof: exe,
                    ..Default::default()
                });
            } else if depth > 1 {
                self.loose(&sub, depth - 1, budget)
            }
        }
    }
    fn external(&mut self) {
        let dir = special(CSIDL_APPDATA).join("net.ankergames.launcher");
        self.watch(&dir);
        if let Some(doc) = json(&dir.join("library.json"))
            && let Some(games) = doc["games"].as_object()
        {
            for (id, v) in games {
                let (Some(base), Some(name)) = (v["root"].as_str(), v["title"].as_str()) else {
                    continue;
                };
                let base = Path::new(base.trim_start_matches(r"\\?\"));
                if !local_path(base) || !base.join(".anker-installation.json").is_file() {
                    continue;
                }
                let opts = std::iter::once(&v["executable"])
                    .chain(v["launch_options"].as_array().into_iter().flatten())
                    .filter_map(|n| n.as_str())
                    .filter(|n| n.to_lowercase().ends_with(".exe"))
                    .collect::<Vec<_>>();
                if let Some(f) = std::iter::once(base.to_owned())
                    .chain(files(base).take(64))
                    .find_map(|d| opts.iter().find_map(|o| child(&d, o)))
                {
                    self.add(Entry {
                        id: format!("anker-{id}"),
                        name: name.into(),
                        target: path(&f),
                        proof: path(&f),
                        ..Default::default()
                    });
                }
            }
        }
        let mut budget = 400;
        let profile = special(CSIDL_PROFILE);
        for dir in [profile.join("Games"), profile.join("Downloads")] {
            self.loose(&dir, 2, &mut budget)
        }
        for ch in b'C'..=b'Z' {
            let root = format!("{}:\\", ch as char);
            if unsafe { GetDriveTypeW(wide(&root).as_ptr()) } == 3 {
                self.loose(&Path::new(&root).join("Games"), 2, &mut budget)
            }
        }
    }
    fn merge(&mut self, auto: bool, order: &[String], hidden: &[String]) {
        let mut games: Vec<Entry> = vec![];
        self.games.sort_by_key(|e| {
            if e.id == "minecraft:choice" {
                0
            } else if e.id.starts_with("pin:") {
                1
            } else if e.id.starts_with("anker-") {
                3
            } else if e.id.starts_with("loose:") {
                4
            } else {
                2
            }
        });
        let mut titles = std::collections::HashMap::<String, usize>::new();
        for mut e in self.games.drain(..) {
            let k = key(&e.name);
            if let Some(index) = titles
                .get(&k)
                .copied()
                .filter(|_| !e.id.starts_with("pin:"))
                .or_else(|| {
                    games.iter().position(|a| {
                        a.id == "minecraft:choice" && e.minecraft()
                            || auto
                                && !e.id.starts_with("pin:")
                                && ((key(&a.name) == k && !k.is_empty())
                                    || a.steam().is_some() && a.steam() == e.steam()
                                    || (!e.proof.is_empty()
                                        && e.proof.eq_ignore_ascii_case(&a.proof)
                                        && e.args == a.args))
                    })
                })
            {
                if auto && !k.is_empty() {
                    titles.insert(k, index);
                }
                let a = &mut games[index];
                a.aliases.push(e.id);
                a.aliases.append(&mut e.aliases);
                a.icons.append(&mut e.icons);
                if a.app_id.is_empty() {
                    a.app_id = e.app_id
                }
                continue;
            }
            if auto && !k.is_empty() {
                titles.entry(k).or_insert(games.len());
            }
            games.push(e)
        }
        games.retain(|g| !hidden.iter().any(|h| g.hidden_by(h)));
        games.sort_by_cached_key(|g| {
            (
                order
                    .iter()
                    .position(|id| {
                        id.eq_ignore_ascii_case(&g.id)
                            || g.aliases.iter().any(|n| n.eq_ignore_ascii_case(id))
                    })
                    .unwrap_or(usize::MAX),
                if g.id == "minecraft:choice" {
                    2
                } else {
                    g.id.starts_with("pin:") as u8
                },
                g.name.to_lowercase(),
            )
        });
        self.games = games;
    }
    fn launchers(&mut self) {
        let common = special(CSIDL_COMMON_APPDATA);
        let steam = reg_string(r"Software\Valve\Steam", "SteamPath")
            .map(PathBuf::from)
            .unwrap_or_else(|| special(CSIDL_PROGRAM_FILESX86).join("Steam"));
        self.watch(&steam.join("steamapps"));
        self.watch(&steam.join("appcache"));
        let games = library::scan(Some(steam.clone()));
        let records = steam::installed(&steam, &games);
        for g in games.into_iter().filter(|g| g.directory.is_some()) {
            let id = g.target.rsplit('/').next().unwrap_or_default();
            let dir = g.directory.as_ref().unwrap();
            if let Some(p) = dir.parent().and_then(Path::parent) {
                self.watch(p)
            }
            let data = records.get(id);
            if data.is_some_and(|r| !r.kind.is_empty() && !r.kind.eq_ignore_ascii_case("game"))
                || matches!(id, "431960" | "228980")
            {
                continue;
            }
            let proof = data
                .and_then(|rec| {
                    rec.launches
                        .iter()
                        .filter_map(|p| child(dir, p))
                        .find(|p| ext(p) == "exe" && !utility(p))
                })
                .or_else(|| library::steam_icon_source(&g).filter(|p| !utility(p)));
            let proof = proof
                .or_else(|| child(dir, r"ShooterGame\Binaries\Win64\ArkAscended.exe"))
                .or_else(|| discovery::find_game(dir, true, 4, &mut 56))
                .or_else(|| files(dir).take(600).find(|p| discovery::playable(p)));
            if proof.is_none() {
                continue;
            }
            let mut icons = vec![];
            if let Some(rec) = data
                && !rec.icon.is_empty()
            {
                icons.push(steam.join("steam/games").join(format!("{}.ico", rec.icon)))
            }
            icons.extend(
                files(&steam.join("appcache/librarycache").join(id)).filter(|p| ext(p) == "ico"),
            );
            self.add(Entry {
                id: format!("steam-{id}"),
                name: g.name.clone(),
                target: g.target.clone(),
                proof: proof.as_deref().map(path).unwrap_or_default(),
                icons,
                ..Default::default()
            });
            self.matches.push(g);
        }
        let riot = common.join("Riot Games");
        self.watch(&riot.join("Metadata"));
        if let Some(config) = json(&riot.join("RiotClientInstalls.json"))
            && let Some(client) = config["rc_default"].as_str()
            && Path::new(client).is_file()
            && client
                .replace('/', "\\")
                .to_lowercase()
                .ends_with(r"\riotclientservices.exe")
        {
            for (id, name, bin) in [
                (
                    "league_of_legends",
                    "League of Legends",
                    r"Game\League of Legends.exe",
                ),
                (
                    "valorant",
                    "VALORANT",
                    r"ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe",
                ),
                ("teamfighttactics", "Teamfight Tactics", "TFTClient.exe"),
                ("bacon", "Legends of Runeterra", "LoR.exe"),
                ("lion", "2XKO", "2XKO.exe"),
            ] {
                let f = riot.join(format!(
                    r"Metadata\{id}.live\{id}.live.product_settings.yaml"
                ));
                if let Ok(raw) = fs::read_to_string(&f)
                    && let Some(s) = raw
                        .lines()
                        .find_map(|l| l.strip_prefix("product_install_full_path:"))
                {
                    let base = PathBuf::from(s.trim().trim_matches('"'));
                    let mut proof = base.join(bin);
                    if !proof.exists() {
                        proof = base.join("live").join(bin)
                    }
                    if proof.is_file() {
                        self.add(Entry {
                            id: format!("riot-{id}"),
                            icons: vec![f.with_file_name(format!("{id}.live.ico"))],
                            name: name.into(),
                            target: client.into(),
                            args: format!("--launch-product={id} --launch-patchline=live"),
                            proof: path(&proof),
                            ..Default::default()
                        })
                    }
                }
            }
        }
        let epic = common.join(r"Epic\EpicGamesLauncher\Data\Manifests");
        self.watch(&epic);
        for p in files(&epic).filter(|p| ext(p) == "item") {
            let Some(v) = json(&p) else { continue };
            if v["bIsIncompleteInstall"] == true || v["bIsApplication"] == false {
                continue;
            }
            let (Some(app), Some(dir), Some(exe), Some(name)) = (
                v["AppName"].as_str(),
                v["InstallLocation"].as_str(),
                v["LaunchExecutable"].as_str(),
                v["DisplayName"].as_str(),
            ) else {
                continue;
            };
            let Some(f) = child(Path::new(dir), exe) else {
                continue;
            };
            if !f.is_file()
                || !app
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
            {
                continue;
            }
            self.add(Entry {
                id: format!("epic-{app}"),
                name: name.into(),
                target: format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true"),
                proof: path(&f),
                ..Default::default()
            })
        }
        for drive in b'C'..=b'Z' {
            let root = format!("{}:\\", drive as char);
            if unsafe { GetDriveTypeW(wide(&root).as_ptr()) } != 3 {
                continue;
            }
            let dir = PathBuf::from(root).join("XboxGames");
            self.watch(&dir);
            for g in files(&dir) {
                let content = g.join("Content");
                let launch = content.join("gamelaunchhelper.exe");
                if launch.is_file() && content.join("MicrosoftGame.config").exists() {
                    let proof = files(&content)
                        .find(|p| discovery::playable(p))
                        .unwrap_or_else(|| launch.clone());
                    let name = g
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    self.add(Entry {
                        id: format!("xbox-{name}"),
                        aliases: if title(&g) == name {
                            vec![]
                        } else {
                            vec![format!("xbox-{}", title(&g))]
                        },
                        name,
                        target: path(&launch),
                        proof: path(&proof),
                        ..Default::default()
                    })
                }
            }
        }
        for (base, prefix) in [
            (r"SOFTWARE\WOW6432Node\GOG.com\Games", "gog"),
            (r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs", "uplay"),
        ] {
            if let Ok(key) = RegKey::predef(MACHINE).open_subkey(base) {
                for id in key.enum_keys().flatten().take(1024) {
                    let Ok(k) = key.open_subkey(&id) else {
                        continue;
                    };
                    let proof = if prefix == "gog" {
                        k.get_value::<String, _>("exe").map(PathBuf::from).ok()
                    } else {
                        k.get_value::<String, _>("InstallDir").ok().and_then(|s| {
                            let dir = Path::new(&s);
                            if !local_path(dir) {
                                return None;
                            }
                            discovery::find_game(dir, true, 4, &mut 56)
                                .or_else(|| files(dir).take(600).find(|p| discovery::playable(p)))
                        })
                    };
                    if let Some(p) = proof
                        && local_path(&p)
                        && ext(&p) == "exe"
                        && !utility(&p)
                        && p.is_file()
                        && id.chars().all(|c| c.is_ascii_digit())
                    {
                        let name = k
                            .get_value::<String, _>("gameName")
                            .unwrap_or_else(|_| title(&p));
                        self.add(Entry {
                            id: format!("{prefix}-{id}"),
                            name,
                            target: if prefix == "gog" {
                                path(&p)
                            } else {
                                format!("uplay://launch/{id}/0")
                            },
                            proof: path(&p),
                            ..Default::default()
                        });
                    }
                }
            }
        }
        self.external();
        self.more_sources()
    }
    fn minecraft_entry(&mut self, auto: bool) {
        let selected = list(PREFS, "MinecraftLauncher");
        let mc = selected.get(1).cloned().or_else(|| {
            if !auto {
                return None;
            }
            launchers()
                .into_iter()
                .find(|(n, _)| n == "Prism Launcher")
                .map(|(_, p)| p)
        });
        if let Some(target) = mc {
            let exe = Path::new(&target);
            let args = if key(&title(exe)) == "prismlauncher" && ext(exe) == "exe" {
                prism_args(exe)
            } else {
                String::new()
            };
            self.add(Entry {
                id: if selected.len() == 2 {
                    "minecraft:choice"
                } else {
                    "prism-minecraft"
                }
                .into(),
                name: "Minecraft".into(),
                proof: target.clone(),
                target,
                args,
                ..Default::default()
            })
        }
    }
    pub fn load() -> io::Result<Self> {
        Self::scan(preference("AutomaticGames", true), false)
    }
    pub fn review(auto: bool) -> io::Result<Vec<(Entry, bool)>> {
        let name = if auto {
            "DetectedGames".to_string()
        } else {
            order_key()
        };
        let hidden = list(r"Software\GameDock\Hidden", &name);
        let mut games: Vec<_> = Self::scan(auto, true)?
            .games
            .into_iter()
            .filter(|g| {
                g.managed() || hidden.iter().any(|h| g.hidden_by(h)) || !g.aliases.is_empty()
            })
            .map(|mut g| {
                if g.image.len() != 4096 {
                    g.image = initial(&g.name);
                }
                let on = !hidden.iter().any(|h| g.hidden_by(h));
                (g, on)
            })
            .collect();
        let known = list(PREFS, "ReviewedGames");
        games.sort_by_key(|(g, on)| (g.reviewed(&known), !*on));
        Ok(games)
    }
    fn merge_review(rows: &[(Entry, bool)], hidden: &mut Vec<String>, known: &mut Vec<String>) {
        if known.is_empty() {
            known.push("reviewed:v1".into());
        }
        for (game, on) in rows {
            if game.managed() && !game.reviewed(known) {
                known.push(game.id.clone());
            }
            hidden.retain(|h| !game.hidden_by(h));
            if !on {
                hidden.push(game.id.clone());
                if game.managed() && !game.minecraft() && !key(&game.name).is_empty() {
                    hidden.push(format!("title:{}", key(&game.name)));
                }
            }
        }
    }
    pub fn accept(rows: &[(Entry, bool)], auto: bool) -> io::Result<()> {
        if !auto {
            let name = order_key();
            let mut hidden = list(r"Software\GameDock\Hidden", &name);
            for (g, on) in rows {
                hidden.retain(|id| !g.hidden_by(id));
                if !on {
                    hidden.push(g.id.clone());
                }
            }
            return RegKey::predef(USER)
                .create_subkey(r"Software\GameDock\Hidden")?
                .0
                .set_value(&name, &hidden);
        }
        let mut hidden = list(r"Software\GameDock\Hidden", "DetectedGames");
        let mut known = list(PREFS, "ReviewedGames");
        Self::merge_review(rows, &mut hidden, &mut known);
        let (prefs, _) = RegKey::predef(USER).create_subkey(PREFS)?;
        prefs
            .create_subkey("Hidden")?
            .0
            .set_value("DetectedGames", &hidden)?;
        prefs.set_value("ReviewedGames", &known)?;
        prefs.set_value("AutomaticGames", &1u32)
    }
    fn scan(auto: bool, review: bool) -> io::Result<Self> {
        let com = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0 };
        let mut s = Self::default();
        let name = if auto {
            "DetectedGames".into()
        } else {
            order_key()
        };
        if auto {
            s.launchers();
            for p in [
                special(CSIDL_DESKTOPDIRECTORY),
                special(CSIDL_COMMON_DESKTOPDIRECTORY),
                special(CSIDL_PROGRAMS).join("Riot Games"),
                special(CSIDL_COMMON_PROGRAMS).join("Riot Games"),
            ] {
                s.shortcuts(&p, "desktop:", true);
            }
            s.shortcuts(&root().join("DesktopDock"), "local:", false);
            s.shortcuts(&root().join("Pinned"), "pin:", false);
        }
        if let Some(dir) = folder() {
            if !auto && dir == special(CSIDL_DESKTOPDIRECTORY) {
                s.shortcuts(&root().join("DesktopDock"), "", false)
            }
            s.shortcuts(
                &dir,
                if auto { "folder:" } else { "" },
                auto && dir == special(CSIDL_DESKTOPDIRECTORY),
            );
        }
        s.minecraft_entry(auto);
        let hidden = list(r"Software\GameDock\Hidden", &name);
        let order = list(r"Software\GameDock\Order", &name);
        s.merge(auto, &order, if review { &[] } else { &hidden });
        if auto && !review {
            let known = list(PREFS, "ReviewedGames");
            s.games.retain(|g| g.reviewed(&known));
        }
        for e in &mut s.games {
            e.image = artwork::find(e);
        }
        if com {
            unsafe { CoUninitialize() }
        }
        Ok(s)
    }
    pub fn reorder(&mut self, from: usize, to: usize) {
        if from >= self.games.len() || to >= self.games.len() {
            return;
        }
        let g = self.games.remove(from);
        self.games.insert(to, g);
        let mut order = self.games.iter().map(|g| g.id.clone()).collect::<Vec<_>>();
        for previous in list(r"Software\GameDock\Order", &order_key()) {
            if !order.iter().any(|id| previous.eq_ignore_ascii_case(id)) {
                order.push(previous)
            }
        }
        put(r"Software\GameDock\Order", &order_key(), &order)
    }
    pub fn hide(&self, i: usize) {
        if let Some(e) = self.games.get(i) {
            let key = order_key();
            let mut names = list(r"Software\GameDock\Hidden", &key);
            if !names.contains(&e.id) {
                names.push(e.id.clone());
            }
            if preference("AutomaticGames", true) && !e.id.starts_with("pin:") && !e.minecraft() {
                let title = format!("title:{}", artwork::key(&e.name));
                if !names.contains(&title) {
                    names.push(title)
                }
            }
            put(r"Software\GameDock\Hidden", &key, &names);
        }
    }
}

pub fn repair(p: &Path, replacement: &Path) -> io::Result<()> {
    let ty = ext(p);
    if !matches!(ty.as_str(), "lnk" | "url")
        || !local_path(p)
        || !p.is_file()
        || !replacement.exists()
        || !local_path(replacement)
        || ty == "url" && ext(replacement) != "url"
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if p == replacement {
        return Ok(());
    }
    let nonce = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let tmp = p.with_file_name(format!(".GameDock-{nonce}.{ty}"));
    let backup = root().join("ShortcutBackup");
    fs::create_dir_all(&backup)?;
    let saved = backup.join(format!("{nonce}.{ty}"));
    fs::copy(p, saved)?;
    let reset = || -> windows::core::Result<()> {
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file = l.cast::<IPersistFile>()?;
            file.Load(PCWSTR(wide(&path(p)).as_ptr()), STGM_READ)?;
            let old = link_data(p);
            let mut dir = [0u16; 4096];
            let _ = l.GetWorkingDirectory(&mut dir);
            let current = trim16(&dir);
            if (current.is_empty() || Path::new(&old.target).parent() == Some(Path::new(&current)))
                && let Some(d) = replacement.parent()
            {
                l.SetWorkingDirectory(PCWSTR(wide(&path(d)).as_ptr()))?;
            }
            l.SetPath(PCWSTR(wide(&path(replacement)).as_ptr()))?;
            file.Save(PCWSTR(wide(&path(&tmp)).as_ptr()), true)
        }
    };
    let result = if ty == ext(replacement) {
        fs::copy(replacement, &tmp).map(|_| ())
    } else {
        reset().map_err(io::Error::other)
    }
    .and_then(|_| fs::rename(&tmp, p));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub fn initial(name: &str) -> Vec<u8> {
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return vec![];
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 32,
                biHeight: -32,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut ptr = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        let mut bytes = vec![];
        if !bitmap.is_null() {
            let old = SelectObject(dc, bitmap);
            let font = CreateFontW(
                -19,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                4,
                0,
                wide("Segoe UI").as_ptr(),
            );
            let prev = SelectObject(dc, font);
            std::ptr::write_bytes(ptr.cast::<u8>(), 0, 4096);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, 0xffffff);
            let s = name.chars().next().unwrap_or('?').to_string();
            DrawTextW(
                dc,
                wide(&s).as_ptr(),
                -1,
                &mut RECT {
                    left: 0,
                    top: 0,
                    right: 32,
                    bottom: 32,
                },
                DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX,
            );
            GdiFlush();
            bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), 4096).to_vec();
            for b in bytes.as_chunks_mut::<4>().0 {
                b[3] = b[1]
            }
            SelectObject(dc, prev);
            SelectObject(dc, old);
            DeleteObject(font);
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        bytes
    }
}

const LEAGUE_APPS: &str = "LeagueCompanions";
pub fn companion(p: &Path) -> Option<Entry> {
    read_companion(p, true)
}
fn read_companion(p: &Path, load_image: bool) -> Option<Entry> {
    if !local_path(p) || !matches!(ext(p).as_str(), "exe" | "lnk") || !p.is_file() {
        return None;
    }
    let link = if ext(p) == "lnk" {
        link_data(p)
    } else {
        Link {
            target: path(p),
            ..Default::default()
        }
    };
    let exe = Path::new(&link.target);
    if !local_path(exe)
        || ext(exe) != "exe"
        || !exe.is_file()
        || exe.file_name()?.eq_ignore_ascii_case("GameDock.exe")
    {
        return None;
    }
    let name = p.file_stem()?.to_string_lossy().into_owned();
    let mut image = Vec::new();
    if load_image {
        image = icon_bytes(&path(p));
        if image.is_empty() {
            image = icon_bytes(&link.target);
        }
    }
    Some(Entry {
        id: path(p),
        name,
        target: link.target,
        args: link.args,
        image,
        ..Default::default()
    })
}
pub fn companions() -> Vec<(Entry, bool)> {
    list(PREFS, LEAGUE_APPS)
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|id| {
            let p = Path::new(&id);
            let item = companion(p).unwrap_or_else(|| Entry {
                name: p
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                id: id.clone(),
                ..Default::default()
            });
            (item, true)
        })
        .collect()
}
pub fn companion_choices() -> Vec<(Entry, bool)> {
    let mut rows = companions();
    discovery::suggest(&mut rows);
    rows
}
pub fn save_companions(rows: &[(Entry, bool)]) -> io::Result<()> {
    let chosen = rows
        .iter()
        .filter(|(_, on)| *on)
        .map(|(e, _)| e.id.clone())
        .collect::<Vec<_>>();
    RegKey::predef(USER)
        .create_subkey(PREFS)?
        .0
        .set_value(LEAGUE_APPS, &chosen)
}
fn running_exes() -> Vec<String> {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    let mut running = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap != INVALID_HANDLE_VALUE {
            let mut e: PROCESSENTRY32W = zeroed();
            e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snap, &mut e);
            while more != 0 {
                running.push(trim16(&e.szExeFile));
                more = Process32NextW(snap, &mut e);
            }
            CloseHandle(snap);
        }
    }
    running
}
// Use the desktop shell's normal Open action so a new launcher belongs to
// the desktop session. Keep file, parameters and working directory separate.
fn desktop_open(file: &str, args: &str, dir: &str) -> windows::core::Result<()> {
    use windows::{
        Win32::{
            System::Variant::VARIANT,
            UI::Shell::{IShellDispatch2, IShellFolderViewDual, SVGIO_BACKGROUND},
        },
        core::BSTR,
    };
    let optional = |value: &str| {
        if value.is_empty() {
            VARIANT::default()
        } else {
            VARIANT::from(value)
        }
    };
    unsafe {
        let folder: IShellFolderViewDual = desktop_view()?.GetItemObject(SVGIO_BACKGROUND)?;
        let shell: IShellDispatch2 = folder.Application()?.cast()?;
        shell.ShellExecute(
            &BSTR::from(file),
            &optional(args),
            &optional(dir),
            &VARIANT::from("open"),
            &VARIANT::from(SW_SHOWNORMAL),
        )
    }
}
fn open_item(hwnd: HWND, file: &str, args: &str, dir: &str) -> bool {
    if file.is_empty() || [file, args, dir].iter().any(|s| s.contains('\0')) {
        return false;
    }
    if desktop_open(file, args, dir).is_ok() {
        return true;
    }
    // Non-Explorer desktops and shell restarts still support ShellExecute.
    let working = (!dir.is_empty()).then(|| wide(dir));
    unsafe {
        ShellExecuteW(
            hwnd,
            wide("open").as_ptr(),
            wide(file).as_ptr(),
            wide(args).as_ptr(),
            working.as_ref().map_or(null(), |d| d.as_ptr()),
            SW_SHOWNORMAL,
        ) as usize
            > 32
    }
}
fn companion_running(app: &Entry, running: &[String]) -> bool {
    let exe = Path::new(&app.target).file_name().unwrap_or_default();
    let blitz = exe.eq_ignore_ascii_case("Blitz.exe")
        || (exe.eq_ignore_ascii_case("Update.exe")
            && app.args.to_ascii_lowercase().contains("blitz.exe"));
    running.iter().any(|s| {
        (blitz && s.eq_ignore_ascii_case("Blitz.exe"))
            || (app.args.is_empty() && exe.eq_ignore_ascii_case(s))
    })
}
fn start_companions() {
    static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let Ok(mut last) = LAST.lock() else { return };
    if last.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
        return;
    }
    *last = Some(Instant::now());
    thread::spawn(|| unsafe {
        if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return;
        }
        let apps = list(PREFS, LEAGUE_APPS);
        if !apps.is_empty() {
            for _ in 0..8 {
                thread::sleep(Duration::from_millis(300));
                if running_exes()
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case("LeagueClient.exe"))
                {
                    break;
                }
            }
            let mut opened = Vec::<(String, String)>::new();
            for (i, file) in apps.into_iter().enumerate() {
                if i > 0 {
                    thread::sleep(Duration::from_millis(350));
                }
                let running = running_exes();
                let Some(app) = read_companion(Path::new(&file), false) else {
                    continue;
                };
                if companion_running(&app, &running)
                    || opened.iter().any(|(exe, args)| {
                        exe.eq_ignore_ascii_case(&app.target) && args == &app.args
                    })
                {
                    continue;
                }
                // Open the explicitly chosen shortcut itself to preserve its working directory.
                let dir = Path::new(&app.target)
                    .parent()
                    .map(path)
                    .unwrap_or_default();
                if open_item(null_mut(), &app.id, "", &dir) {
                    opened.push((app.target, app.args));
                }
            }
        }
        CoUninitialize();
    });
}
pub fn launch(hwnd: HWND, g: &Entry) -> bool {
    if g.conflict.is_some() || g.target.is_empty() {
        return false;
    }
    let working = Path::new(&g.target)
        .parent()
        .filter(|p| p.is_absolute())
        .map(path)
        .unwrap_or_default();
    let opened = open_item(hwnd, &g.target, &g.args, &working);
    if opened && g.league() {
        start_companions()
    }
    opened
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn companion_dedupes_blitz_without_skipping_other_shortcut_profiles() {
        let running = vec!["BLITZ.exe".to_owned(), "Update.exe".to_owned()];
        let mut app = Entry {
            target: r"C:\Apps\Blitz.exe".into(),
            args: "--hidden".into(),
            ..Default::default()
        };
        assert!(companion_running(&app, &running));
        app.target = r"C:\Apps\Update.exe".into();
        app.args = "--processStart Blitz.exe".into();
        assert!(companion_running(&app, &running));
        app.args = "--processStart SomethingElse.exe".into();
        assert!(!companion_running(&app, &running));
        assert!(!open_item(null_mut(), "", "", ""));
    }
    #[test]
    fn review_updates_only_decisions_for_listed_games() {
        let a = Entry {
            id: "epic:A".into(),
            name: "Game A".into(),
            aliases: vec!["old:A".into()],
            ..Default::default()
        };
        let b = Entry {
            id: "epic:B".into(),
            name: "Game B".into(),
            ..Default::default()
        };
        let mut known = vec![];
        let mut hidden = vec!["pin:unchanged".into(), "old:A".into(), "uninstalled".into()];
        Library::merge_review(
            &[(a.clone(), true), (b.clone(), false)],
            &mut hidden,
            &mut known,
        );
        assert_eq!(
            hidden,
            vec!["pin:unchanged", "uninstalled", "epic:B", "title:gameb"]
        );
        assert!(a.reviewed(&known) && b.reviewed(&known));
        assert!(
            !Entry {
                id: "new:C".into(),
                ..Default::default()
            }
            .reviewed(&known)
        );
        Library::merge_review(&[(b, true)], &mut hidden, &mut known);
        assert_eq!(hidden, vec!["pin:unchanged", "uninstalled"]);
        assert_eq!(known.len(), 3);
    }
    #[test]
    fn hidden_pin_merged_with_steam_can_be_restored() {
        let game = Entry {
            id: "pin:ARK.lnk".into(),
            name: "ARK: Survival Ascended".into(),
            aliases: vec!["steam-2399830".into()],
            ..Default::default()
        };
        let mut hidden = vec![game.id.clone(), "pin:unrelated".into()];
        Library::merge_review(&[(game, true)], &mut hidden, &mut vec![]);
        assert_eq!(hidden, ["pin:unrelated"])
    }
    #[test]
    fn review_pins_aliases_and_future_games() {
        let mut g = Entry {
            id: "new".into(),
            name: "Game B".into(),
            aliases: vec!["steam:42".into()],
            ..Default::default()
        };
        assert!(g.reviewed(&[]));
        assert!(!g.reviewed(&["reviewed:v1".into()]));
        assert!(g.reviewed(&["Steam:42".into()]));
        assert!(g.hidden_by("title:gameb"));
        g.id = "pin:chosen".into();
        assert!(!g.hidden_by("title:gameb") && g.reviewed(&["reviewed:v1".into()]));
    }
    #[test]
    fn league_companions_never_follow_other_riot_games() {
        let mut g = Entry {
            args: "--launch-product=league_of_legends --launch-patchline=live".into(),
            ..Default::default()
        };
        assert!(g.league());
        g.name = "Teamfight Tactics".into();
        assert!(!g.league());
        g.args = "--launch-product=valorant".into();
        g.name = "VALORANT".into();
        assert!(!g.league());
        g.name = "League of Legends".into();
        assert!(g.league());
    }
    #[test]
    fn safe_shortcut_names_preserve_localized_titles() {
        assert_eq!(
            link_name("ARK: Survival/Ascended."),
            "ARK_ Survival_Ascended"
        );
        assert_eq!(link_name("  ألعابي  "), "ألعابي");
        assert_eq!(link_name(".."), "GameDock");
        assert_eq!(link_name("NUL.txt"), "_NUL.txt");
        assert_eq!(link_name("com1"), "_com1");
        assert!(!link_name("../escape").contains('/'));
    }
    #[test]
    fn pin_identity_keeps_launcher_arguments_and_distinguishes_urls() {
        let link = |target: &str, args: &str| Link {
            target: target.into(),
            args: args.into(),
            ..Default::default()
        };
        let game = link(r"C:\Games\Client.exe", "--launch A");
        assert!(same_link(
            &game,
            &link(r"c:\Games\client.exe", "--launch A")
        ));
        assert!(!same_link(
            &game,
            &link(r"C:\Games\Client.exe", "--launch B")
        ));
        assert!(!same_link(
            &link("steam://rungameid/10", ""),
            &link("steam://rungameid/11", "")
        ));
        assert!(!same_link(&Link::default(), &Link::default()));
    }
    #[test]
    fn merges_old_pins_order_and_hidden() {
        let mut d = Library::default();
        for (id, name, app) in [
            ("steam-12", "One", ""),
            ("local:1", "One", ""),
            ("pin:a.lnk", "Other", "12"),
            ("epic-two", "Two", ""),
            ("riot-three", "Three", ""),
        ] {
            d.add(Entry {
                id: id.into(),
                name: name.into(),
                target: name.into(),
                app_id: app.into(),
                ..Default::default()
            })
        }
        d.merge(true, &["steam-12".into()], &["title:three".into()]);
        assert_eq!(
            d.games.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["pin:a.lnk", "epic-two"]
        )
    }
    #[test]
    fn retained_pins_and_shared_launchers() {
        let mut d = Library::default();
        for (id, name, args) in [
            ("riot-a", "Game A", "--game=a"),
            ("riot-b", "Game B", "--game=b"),
            ("pin:file.lnk", "File", ""),
            ("pin:file (2).lnk", "File (2)", ""),
        ] {
            d.add(Entry {
                id: id.into(),
                name: name.into(),
                target: r"C:\Games\Client.exe".into(),
                args: args.into(),
                ..Default::default()
            })
        }
        d.merge(
            true,
            &["riot-b".into(), "riot-a".into()],
            &["pin:file.lnk".into()],
        );
        assert_eq!(
            d.games.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["riot-b", "riot-a", "pin:file (2).lnk"]
        )
    }
    #[test]
    fn manual_files_keep_distinct_names_and_order() {
        let mut d = Library::default();
        for name in ["One.lnk", "One.url", "Two.lnk"] {
            d.add(Entry {
                id: name.into(),
                name: title(Path::new(name)),
                target: name.into(),
                ..Default::default()
            })
        }
        d.merge(false, &["One.url".into()], &["two.lnk".into()]);
        assert_eq!(
            d.games.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["One.url", "One.lnk"]
        )
    }
}
