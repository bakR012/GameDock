//! Local preferences, discovery and launch. Discovery runs on a COM worker.
use super::*;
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
fn folder() -> Option<PathBuf> {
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
pub fn shortcut(target: &Path, dest: &Path) -> windows::core::Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(PCWSTR(wide(&path(target)).as_ptr()))?;
        if let Some(dir) = target.parent() {
            l.SetWorkingDirectory(PCWSTR(wide(&path(dir)).as_ptr()))?;
        }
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
pub fn pin(p: &Path) -> io::Result<()> {
    if !p.is_absolute() || !p.exists() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let dest = if preference("AutomaticGames", true) {
        root().join("Pinned")
    } else {
        folder().ok_or(io::ErrorKind::NotFound)?
    };
    fs::create_dir_all(&dest)?;
    let stem = p.file_stem().unwrap_or_default().to_string_lossy();
    for i in 0..100 {
        let suffix = if i == 0 {
            String::new()
        } else {
            format!(" ({i})")
        };
        let f = dest.join(format!("{stem}{suffix}.lnk"));
        if f.exists() {
            continue;
        }
        return shortcut(p, &f).map_err(io::Error::other);
    }
    Err(io::ErrorKind::AlreadyExists.into())
}
#[derive(Default, Clone)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub target: String,
    pub args: String,
    pub proof: String,
    pub image: Vec<u8>,
}
#[derive(Default)]
pub struct Library {
    pub games: Vec<Entry>,
    pub matches: Vec<Game>,
    pub watch: Vec<String>,
    pub update: bool,
}
fn icon_bytes(source: &str) -> Vec<u8> {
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
                if result.chunks_exact(4).all(|p| p[3] == 0) {
                    for p in result.chunks_exact_mut(4) {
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
fn ext(p: &Path) -> String {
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
        if !d.is_absolute() {
            return;
        }
        self.watch(d);
        for p in files(d).take(4096) {
            let ty = ext(&p);
            if !matches!(ty.as_str(), "lnk" | "exe" | "url") || !p.is_file() {
                continue;
            }
            let proof = if ty == "lnk" {
                resolve(&p).unwrap_or_default()
            } else {
                p.clone()
            };
            let lower = path(&proof).to_lowercase();
            let name = title(&p);
            if name.to_lowercase().starts_with("gamedock") {
                continue;
            }
            if selective {
                if !library::known_game(&proof, &[])
                    && !lower.contains(r"\games\")
                    && !lower.contains(r"\xboxgames\")
                    && !lower.contains("minecraft")
                {
                    continue;
                }
                if self.games.iter().any(|g| {
                    g.name.eq_ignore_ascii_case(&name) || g.proof.eq_ignore_ascii_case(&lower)
                }) {
                    continue;
                }
            }
            let id = format!(
                "{}{}",
                prefix,
                p.file_name().unwrap_or_default().to_string_lossy()
            );
            self.add(Entry {
                id,
                name,
                target: path(&p),
                proof: path(&proof),
                ..Default::default()
            })
        }
    }
    fn launchers(&mut self) {
        let common = special(CSIDL_COMMON_APPDATA);
        let steam = reg_string(r"Software\Valve\Steam", "SteamPath")
            .map(PathBuf::from)
            .unwrap_or_else(|| special(CSIDL_PROGRAM_FILESX86).join("Steam"));
        self.watch(&steam.join("steamapps"));
        for g in library::scan(Some(steam.clone()))
            .into_iter()
            .filter(|g| g.directory.is_some())
        {
            let id = g.target.rsplit('/').next().unwrap_or_default();
            let dir = g.directory.as_ref().unwrap();
            if let Some(p) = dir.parent().and_then(Path::parent) {
                self.watch(p)
            }
            let mut proof = library::steam_icon_source(&g);
            if proof.is_none() {
                proof = files(dir)
                    .find(|p| ext(p) == "exe" && !title(p).to_lowercase().contains("unins"));
            }
            let steam_icon = steam.join("appcache/librarycache").join(id);
            let image = files(&steam_icon)
                .find(|p| ext(p) == "ico")
                .map(|p| icon_bytes(&path(&p)))
                .unwrap_or_default();
            self.add(Entry {
                id: format!("steam-{id}"),
                name: g.name.clone(),
                target: g.target.clone(),
                proof: proof.as_deref().map(path).unwrap_or_default(),
                image,
                ..Default::default()
            });
            self.matches.push(g);
        }
        let riot = common.join("Riot Games");
        self.watch(&riot.join("Metadata"));
        if let Some(config) = json(&riot.join("RiotClientInstalls.json"))
            && let Some(client) = config["rc_default"].as_str()
            && Path::new(client).is_file()
            && client.to_lowercase().ends_with(r"\riotclientservices.exe")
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
                if let Ok(raw) = fs::read_to_string(f)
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
            let f = Path::new(dir).join(exe);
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
                        .find(|p| ext(p) == "exe" && p != &launch)
                        .unwrap_or_else(|| launch.clone());
                    self.add(Entry {
                        id: format!("xbox-{}", title(&g)),
                        name: title(&g),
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
                        k.get_value::<String, _>("InstallDir")
                            .ok()
                            .and_then(|s| files(Path::new(&s)).find(|p| ext(p) == "exe"))
                    };
                    if let Some(p) = proof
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
        let selected = list(PREFS, "MinecraftLauncher");
        let mc = selected
            .get(1)
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .or_else(|| {
                [
                    special(CSIDL_LOCAL_APPDATA).join("Programs"),
                    special(CSIDL_PROGRAM_FILES),
                    special(CSIDL_PROGRAM_FILESX86),
                ]
                .into_iter()
                .flat_map(|dir| {
                    [
                        dir.join(r"PrismLauncher\prismlauncher.exe"),
                        dir.join(r"Minecraft Launcher\MinecraftLauncher.exe"),
                    ]
                })
                .find(|p| p.is_file())
            });
        if let Some(exe) = mc {
            let args = if preference("LastMinecraftProfile", false)
                && title(&exe).eq_ignore_ascii_case("prismlauncher")
            {
                files(&special(CSIDL_APPDATA).join(r"PrismLauncher\instances"))
                    .filter(|p| p.join("mmc-pack.json").exists())
                    .max_by_key(|p| {
                        p.join("instance.cfg")
                            .metadata()
                            .and_then(|m| m.modified())
                            .ok()
                    })
                    .and_then(|p| {
                        p.file_name()
                            .map(|s| format!("--launch \"{}\"", s.to_string_lossy()))
                    })
                    .unwrap_or_default()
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
                target: path(&exe),
                proof: path(&exe),
                args,
                ..Default::default()
            })
        }
    }
    pub fn load() -> io::Result<Self> {
        let com = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0 };
        let mut s = Self::default();
        let name = order_key();
        let auto = preference("AutomaticGames", true);
        if auto {
            s.shortcuts(&root().join("Pinned"), "pin:", false);
            s.launchers();
            for p in [
                special(CSIDL_DESKTOPDIRECTORY),
                special(CSIDL_COMMON_DESKTOPDIRECTORY),
            ] {
                s.shortcuts(&p, "desktop:", true);
            }
            s.shortcuts(&root().join("DesktopDock"), "local:", false);
        }
        if let Some(dir) = folder() {
            s.shortcuts(
                &dir,
                if auto { "folder:" } else { "" },
                auto && dir == special(CSIDL_DESKTOPDIRECTORY),
            );
        }
        let hidden = list(r"Software\GameDock\Hidden", &name);
        let order = list(r"Software\GameDock\Order", &name);
        s.games
            .retain(|g| !hidden.iter().any(|h| h.eq_ignore_ascii_case(&g.id)));
        s.games.sort_by_cached_key(|g| {
            (
                order
                    .iter()
                    .position(|id| id.eq_ignore_ascii_case(&g.id))
                    .unwrap_or(usize::MAX),
                g.name.to_lowercase(),
            )
        });
        for g in s.games.iter_mut().take(512) {
            if g.image.is_empty() {
                let src = if Path::new(&g.proof).is_file() {
                    &g.proof
                } else {
                    &g.target
                };
                if Path::new(src).is_file() {
                    g.image = icon_bytes(src)
                }
            }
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
        let order = self.games.iter().map(|g| g.id.clone()).collect::<Vec<_>>();
        put(r"Software\GameDock\Order", &order_key(), &order)
    }
    pub fn hide(&self, i: usize) {
        if let Some(e) = self.games.get(i) {
            let key = order_key();
            let mut names = list(r"Software\GameDock\Hidden", &key);
            names.push(e.id.clone());
            put(r"Software\GameDock\Hidden", &key, &names);
        }
    }
}
pub fn launch(hwnd: HWND, g: &Entry) -> bool {
    if g.target.is_empty() {
        return false;
    }
    let target = wide(&g.target);
    let args = wide(&g.args);
    let working = Path::new(&g.target)
        .parent()
        .filter(|p| p.is_absolute())
        .map(|d| wide(&d.to_string_lossy()));
    unsafe {
        ShellExecuteW(
            hwnd,
            wide("open").as_ptr(),
            target.as_ptr(),
            args.as_ptr(),
            working.as_ref().map_or(null(), |d| d.as_ptr()),
            SW_SHOWNORMAL,
        ) as usize
            > 32
    }
}
