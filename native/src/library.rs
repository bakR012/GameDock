use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub const PAGE: usize = 12;
#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub name: String,
    pub target: String,
    pub directory: Option<PathBuf>,
}

#[cfg(test)]
pub fn offset(start: usize, n: usize, down: bool) -> usize {
    let last = n.saturating_sub(1) / PAGE * PAGE;
    if down {
        start.saturating_add(PAGE).min(last)
    } else {
        start.saturating_sub(PAGE).min(last)
    }
}

fn read_items(directory: &Path, entries: &mut Vec<Game>) {
    let Ok(files) = fs::read_dir(directory) else {
        return;
    };
    for f in files.flatten() {
        let path = f.path();
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "exe" | "lnk" | "url") || !path.is_file() {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let target = path.to_string_lossy().into_owned();
        if !entries
            .iter()
            .any(|g| g.target.eq_ignore_ascii_case(&target))
        {
            entries.push(Game {
                name: name.to_owned(),
                target,
                directory: None,
            });
        }
    }
}

fn vdf<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let mut parts = line.trim().split('"');
        if !parts.next()?.is_empty() || !parts.next()?.eq_ignore_ascii_case(key) {
            return None;
        }
        parts.next()?;
        parts.next()
    })
}

fn steam_game(text: &str, library: &Path) -> Option<Game> {
    let id = vdf(text, "appid")?.parse::<u32>().ok()?;
    if let Some(state) = vdf(text, "StateFlags").and_then(|n| n.parse::<u32>().ok())
        && (state & 4 == 0 || state & 2049 != 0)
    {
        return None;
    }
    let name = vdf(text, "name")?.trim();
    let install = vdf(text, "installdir")?;
    if id == 0
        || name.is_empty()
        || install.is_empty()
        || install.contains(['/', '\\', ':'])
        || matches!(install, "." | "..")
        || id == 228980
    {
        return None;
    }
    Some(Game {
        name: name.to_owned(),
        target: format!("steam://rungameid/{id}"),
        directory: Some(library.join("common").join(install)),
    })
}

// Probe at most two local files on the visible page. Only the Steam URI launches.
pub fn steam_icon_source(game: &Game) -> Option<PathBuf> {
    let dir = game.directory.as_ref()?;
    let stem = dir.file_name()?.to_str()?;
    [stem, &game.name].into_iter().find_map(|name| {
        if name.is_empty() || name.contains(['/', '\\', ':']) || name.chars().any(char::is_control)
        {
            return None;
        }
        let path = dir.join(format!("{name}.exe"));
        path.symlink_metadata().ok()?.is_file().then_some(path)
    })
}

#[test]
fn icon_is_local_and_optional() {
    let root = env::temp_dir().join(format!("GameDock-icon-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let g = Game {
        name: "Title".into(),
        target: String::new(),
        directory: Some(root.clone()),
    };
    let exe = root.join("Title.exe");
    assert_eq!(steam_icon_source(&g), None);
    fs::write(&exe, []).unwrap();
    assert_eq!(steam_icon_source(&g), Some(exe.clone()));
    fs::remove_file(exe).unwrap();
    fs::remove_dir(root).unwrap();
}

pub fn scan(steam: Option<PathBuf>) -> Vec<Game> {
    let mut games = Vec::new();
    if let Some(dir) = env::var_os("LOCALAPPDATA") {
        let root = PathBuf::from(dir).join("GameDock");
        read_items(&root.join("Pinned"), &mut games);
        if let Ok(value) = fs::read_to_string(root.join("folder.txt")) {
            let path = Path::new(value.trim_start_matches('\u{feff}').trim());
            if path.is_absolute() {
                read_items(path, &mut games)
            }
        }
    }
    if let Some(root) = steam {
        let mut libraries = vec![root.join("steamapps")];
        if let Ok(vdf_file) = fs::read_to_string(libraries[0].join("libraryfolders.vdf")) {
            for line in vdf_file.lines() {
                if let Some(raw) = vdf(line, "path") {
                    let dir = PathBuf::from(raw.replace("\\\\", "\\")).join("steamapps");
                    if dir.is_absolute() && !libraries.contains(&dir) {
                        libraries.push(dir)
                    }
                }
            }
        }
        for drive in b'A'..=b'Z' {
            let base = PathBuf::from(format!("{}:\\", drive as char));
            if unsafe {
                windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(
                    super::wide(&base.to_string_lossy()).as_ptr(),
                )
            } == 3
            {
                for sub in [
                    "SteamLibrary/steamapps",
                    "Steam/steamapps",
                    "Games/Steam/steamapps",
                    "Program Files (x86)/Steam/steamapps",
                    "SteamGames/steamapps",
                    "Games/SteamLibrary/steamapps",
                ] {
                    let dir = base.join(sub);
                    if dir.is_dir() && !libraries.contains(&dir) {
                        libraries.push(dir)
                    }
                }
            }
        }
        for library in libraries {
            let Ok(files) = fs::read_dir(&library) else {
                continue;
            };
            for file in files.flatten() {
                let name = file.file_name();
                let name = name.to_string_lossy();
                if !name.starts_with("appmanifest_")
                    || !name.ends_with(".acf")
                    || file.metadata().map_or(true, |m| m.len() > 1024 * 1024)
                {
                    continue;
                }
                let Ok(text) = fs::read_to_string(file.path()) else {
                    continue;
                };
                if let Some(game) = steam_game(&text, &library)
                    && !games.iter().any(|g| g.target == game.target)
                    && game.directory.as_ref().is_some_and(|d| d.is_dir())
                {
                    games.push(game);
                }
            }
        }
    }
    games.sort_by_cached_key(|g| g.name.to_lowercase());
    games
}

pub fn known_game(exe: &Path, games: &[Game]) -> bool {
    let filename = exe
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if matches!(
        filename.as_str(),
        "chrome.exe"
            | "msedge.exe"
            | "firefox.exe"
            | "steam.exe"
            | "explorer.exe"
            | "vlc.exe"
            | "gamebar.exe"
            | "epicgameslauncher.exe"
            | "riotclientservices.exe"
            | "riotclientux.exe"
            | "leagueclient.exe"
            | "leagueclientux.exe"
            | "leagueclientuxrender.exe"
            | "steamwebhelper.exe"
            | "discord.exe"
            | "minecraftlauncher.exe"
            | "prismlauncher.exe"
            | "msedgewebview2.exe"
    ) {
        return false;
    }
    if matches!(
        filename.as_str(),
        "arkascended.exe"
            | "valorant-win64-shipping.exe"
            | "league of legends.exe"
            | "fortniteclient-win64-shipping.exe"
            | "cs2.exe"
            | "minecraft.windows.exe"
            | "shootergame.exe"
            | "dota2.exe"
            | "overwatch.exe"
            | "eldenring.exe"
            | "gta5.exe"
            | "gta5_enhanced.exe"
            | "r5apex.exe"
    ) {
        return true;
    }
    let path = exe.to_string_lossy().to_lowercase();
    games.iter().any(|g| {
        g.target.eq_ignore_ascii_case(&path)
            || g.directory
                .as_ref()
                .is_some_and(|d| Path::new(&path).starts_with(d.to_string_lossy().to_lowercase()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_pages() {
        for n in [0, 1, 11, 12, 13, 100, 1000] {
            let mut i = 0;
            for _ in 0..100 {
                i = offset(i, n, true);
                assert!(i < n || i == 0);
                assert_eq!(i % 12, 0)
            }
            assert!(n.saturating_sub(i) <= 12);
            for _ in 0..100 {
                i = offset(i, n, false);
            }
            assert_eq!(i, 0);
        }
    }
    #[test]
    fn reject_untrusted_protocols() {
        for id in ["42;run", "https://example.org", "", "-1", "0"] {
            assert!(
                steam_game(
                    &format!("\"appid\" \"{id}\"\n\"name\" \"Game\"\n\"installdir\" \"ok\""),
                    Path::new("C:\\Games")
                )
                .is_none()
            )
        }
    }
    #[test]
    fn game_detection() {
        let row = steam_game(
            "\"appid\" \"1172470\"\n\"name\" \"اختبار\"\n\"installdir\" \"Example\"",
            Path::new("C:\\Steam"),
        )
        .unwrap();
        assert_eq!(row.target, "steam://rungameid/1172470");
        let games = [row];
        assert!(known_game(
            Path::new("c:\\Steam\\common\\example\\bin\\Title.exe"),
            &games
        ));
        assert!(!known_game(
            Path::new("c:\\Steam\\common\\example2\\Title.exe"),
            &games
        ));
        assert!(!known_game(
            Path::new("c:\\Steam\\common\\example\\chrome.exe"),
            &games
        ));
        assert!(known_game(Path::new("C:\\Ark\\ArkAscended.exe"), &[]));
    }
    #[test]
    fn shortcuts_without_mutating_pins() {
        let dir = env::temp_dir().join(format!("gd-pins-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut list = Vec::new();
        for item in [
            "Alpha.lnk",
            "Beta.URL",
            "One.exe",
            "Skipped.cmd",
            "Skipped.ps1",
        ] {
            fs::write(dir.join(item), "").unwrap();
        }
        read_items(&dir, &mut list);
        read_items(&dir, &mut list);
        assert_eq!(list.len(), 3);
        for item in [
            "Alpha.lnk",
            "Beta.URL",
            "One.exe",
            "Skipped.cmd",
            "Skipped.ps1",
        ] {
            fs::remove_file(dir.join(item)).unwrap()
        }
        fs::remove_dir(dir).unwrap();
    }
}
