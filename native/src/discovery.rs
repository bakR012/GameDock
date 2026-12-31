//! Extra local discovery. Folder names are hints. Only launchable files become entries.
use super::*;
fn directory(p: &Path) -> bool {
    local_path(p)
        && unsafe { GetFileAttributesW(wide(&path(p)).as_ptr()) }
            & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
            == FILE_ATTRIBUTE_DIRECTORY
}
pub(super) fn playable(p: &Path) -> bool {
    if ext(p) != "exe" || utility(p) || !p.is_file() {
        return false;
    }
    let stem = title(p);
    let name = stem.to_lowercase();
    if matches!(
        key(&name).as_str(),
        "server"
            | "helper"
            | "config"
            | "configurator"
            | "settings"
            | "dxwebsetup"
            | "dxcpl"
            | "unitycrashhandler64"
            | "crashpadhandler"
            | "uninstall"
            | "unins000"
            | "ue4prereqsetupx64"
            | "vcredistx64"
            | "vcredistx86"
    ) || stem.ends_with("Server")
        || name.ends_with("_server")
        || name.ends_with("-server")
        || name.ends_with(" dedicated server")
    {
        return false;
    }
    ![
        "redist",
        "unins",
        "crashhandler",
        "crashreport",
        "crashpad",
        "crashsender",
        "dedicatedserver",
        "launcherhelper",
        "diagnostic",
        "updater",
        "reporter",
        "anticheat",
        "eac_launcher",
        "support",
        "vc_redist",
        "prereq",
        "setup",
        "installer",
        "benchmark",
        "webhelper",
        "unrealcef",
        "unitycrash",
        "bootstrapper",
        "ealink",
        "bugreport",
        "activation",
        "dxdiag",
    ]
    .iter()
    .any(|x| name.contains(x))
}
pub(super) fn find_game(
    dir: &Path,
    trusted: bool,
    depth: u8,
    budget: &mut usize,
) -> Option<PathBuf> {
    if *budget == 0 || !directory(dir) {
        return None;
    }
    *budget -= 1;
    // Use the directory enumeration's type information. A version such as 1.2.3
    // is a valid directory name, and probing every asset separately is expensive.
    let mut dirs = Vec::new();
    let mut exes = Vec::new();
    let mut gog = false;
    for entry in fs::read_dir(dir).ok()?.take(600).flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let p = entry.path();
        if kind.is_dir() && depth > 0 {
            if !entry.file_name().to_string_lossy().starts_with('.') {
                dirs.push(p);
            }
        } else if kind.is_file() {
            match ext(&p).as_str() {
                "exe" if playable(&p) => exes.push(p),
                "info" if title(&p).starts_with("goggame-") => gog = true,
                _ => {}
            }
        }
    }
    let folder = key(&dir.file_name()?.to_string_lossy());
    exes.sort_by_cached_key(|p| {
        let n = key(&title(p));
        (n != folder, !n.ends_with("shipping"), n, p.clone())
    });
    // A shared DLL is evidence about the folder, not every executable in it.
    // Prefer a game-specific engine signature before using a folder-wide hint.
    if let Some(p) = exes.iter().find(|p| {
        engine(p) || key(&title(p)) == "arkascended" || trusted && key(&title(p)) == folder
    }) {
        return Some(p.clone());
    }
    let marker = !exes.is_empty()
        && (gog
            || dir.join("steam_api64.dll").is_file()
            || dir.join("steam_api.dll").is_file()
            || dir.join("data.win").is_file()
            || dir.join("renpy").is_dir() && dir.join("game").is_dir());
    if marker && (exes.len() == 1 || key(&title(&exes[0])) == folder) {
        return exes.into_iter().next();
    }
    if depth > 0 {
        dirs.sort_by_cached_key(|p| {
            !matches!(
                key(&title(p)).as_str(),
                "shootergame"
                    | "binaries"
                    | "win64"
                    | "win32"
                    | "bin"
                    | "x64"
                    | "retail"
                    | "retail64"
                    | "game"
            )
        });
        for d in dirs {
            if *budget == 0 {
                break;
            }
            if matches!(
                key(&title(&d)).as_str(),
                "redist"
                    | "engine"
                    | "support"
                    | "data"
                    | "content"
                    | "plugins"
                    | "movies"
                    | "audio"
                    | "assets"
                    | "extras"
                    | "mods"
                    | "installer"
                    | "logs"
                    | "cache"
                    | "saved"
            ) {
                continue;
            }
            if let Some(p) = find_game(&d, trusted, depth - 1, budget) {
                return Some(p);
            }
        }
    }
    if marker || trusted && exes.len() == 1 {
        return exes.into_iter().next();
    }
    None
}
fn menu_links(dir: &Path, depth: u8, remaining: &mut usize, out: &mut Vec<PathBuf>) {
    if *remaining == 0 || !directory(dir) {
        return;
    }
    *remaining -= 1;
    for p in files(dir).take(1024) {
        if out.len() >= 3000 {
            break;
        }
        if ext(&p) == "lnk" {
            out.push(p)
        } else if depth > 0 && p.is_dir() {
            menu_links(&p, depth - 1, remaining, out)
        }
    }
}
fn menus() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for id in [CSIDL_PROGRAMS, CSIDL_COMMON_PROGRAMS] {
        menu_links(&special(id), 3, &mut 450, &mut out)
    }
    out
}
fn game_root(p: &Path) -> bool {
    p.components().any(|c| {
        matches!(
            c.as_os_str().to_string_lossy().to_lowercase().as_str(),
            "ea games"
                | "origin games"
                | "gog games"
                | "epic games"
                | "ubisoft game launcher"
                | "rockstar games"
                | "battle.net games"
                | "hoyoplay"
                | "hoyoverse"
                | "wargaming.net"
                | "amazon games"
                | "itch apps"
                | "blizzard games"
                | "my games"
                | "games"
                | "jagex launcher"
        )
    })
}
impl Library {
    // Read installed Windows titles only. Never run commands or arguments
    // from a launcher database, or add missing, remote or out-of-tree files.
    fn legendary_installs(&mut self, dir: &Path) {
        if !directory(dir) {
            return;
        }
        self.watch(dir);
        let Some(serde_json::Value::Object(games)) = json(&dir.join("installed.json")) else {
            return;
        };
        for game in games.values().take(4096) {
            if game["is_dlc"] == true
                || game["needs_verification"] == true
                || game["platform"]
                    .as_str()
                    .is_some_and(|s| !s.eq_ignore_ascii_case("Windows"))
            {
                continue;
            }
            let (Some(name), Some(root), Some(exe)) = (
                game["title"].as_str(),
                game["install_path"].as_str(),
                game["executable"].as_str(),
            ) else {
                continue;
            };
            let root = Path::new(root);
            if name.trim().is_empty()
                || name.chars().any(char::is_control)
                || !local_path(root)
                || root.parent().is_none()
                || root
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
                || exe.contains([':', '\0'])
                || !directory(root)
            {
                continue;
            }
            let Some(file) = child(root, exe) else {
                continue;
            };
            if !playable(&file) {
                continue;
            }
            let (Ok(base), Ok(resolved)) = (root.canonicalize(), file.canonicalize()) else {
                continue;
            };
            if local_path(&resolved) && resolved.starts_with(base) {
                self.extra_game(name.trim().to_owned(), file, None);
            }
        }
    }
    fn extra_game(&mut self, name: String, exe: PathBuf, link: Option<PathBuf>) {
        let proof = path(&exe);
        let normalized = key(&name);
        if name.is_empty()
            || !playable(&exe)
            || self
                .games
                .iter()
                .any(|g| g.proof.eq_ignore_ascii_case(&proof) || key(&g.name) == normalized)
        {
            return;
        }
        self.add(Entry {
            id: format!("loose:{proof}"),
            name,
            target: link.as_deref().map(path).unwrap_or_else(|| proof.clone()),
            proof,
            ..Default::default()
        })
    }
    pub(super) fn more_sources(&mut self) {
        self.legendary_installs(&special(CSIDL_APPDATA).join("heroic/legendaryConfig/legendary"));
        self.legendary_installs(&special(CSIDL_PROFILE).join(".config/legendary"));
        let mut budget = 1400;
        let mut roots = vec![
            special(CSIDL_LOCAL_APPDATA).join("itch/apps"),
            special(CSIDL_APPDATA).join("itch/apps"),
            special(CSIDL_PROFILE).join("Games"),
        ];
        for ch in b'A'..=b'Z' {
            let root = PathBuf::from(format!("{}:\\", ch as char));
            if unsafe { GetDriveTypeW(wide(&path(&root)).as_ptr()) } != 3 {
                continue;
            }
            for base in [
                &root,
                &root.join("Program Files"),
                &root.join("Program Files (x86)"),
            ] {
                for sub in [
                    "Games",
                    "EA Games",
                    "Origin Games",
                    "GOG Games",
                    "Epic Games",
                    "Rockstar Games",
                    "Ubisoft/Ubisoft Game Launcher/games",
                    "Amazon Games/Library",
                    "HoYoPlay/games",
                    "Blizzard Games",
                    "Battle.net Games",
                    "itch/apps",
                    "Riot Games",
                    "Wargaming.net/Games",
                    "Honkai Star Rail",
                    "Genshin Impact",
                    "Zenless Zone Zero",
                ] {
                    let d = base.join(sub);
                    if directory(&d) {
                        roots.push(d)
                    }
                }
                for game in [
                    "Overwatch",
                    "World of Warcraft",
                    "Diablo IV",
                    "Diablo III",
                    "Hearthstone",
                    "StarCraft II",
                    "Heroes of the Storm",
                    "Warcraft III",
                    "Call of Duty",
                ] {
                    let dir = base.join(game);
                    if directory(&dir)
                        && let Some(exe) = find_game(&dir, true, 3, &mut 36)
                    {
                        self.extra_game(game.to_owned(), exe, None)
                    }
                }
            }
        }
        for (hive, sub) in [
            (USER, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
            (
                MACHINE,
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            ),
            (
                MACHINE,
                r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            ),
        ] {
            let Ok(k) = RegKey::predef(hive).open_subkey(sub) else {
                continue;
            };
            for id in k.enum_keys().flatten().take(2400) {
                let Ok(item) = k.open_subkey(&id) else {
                    continue;
                };
                let (Ok(dir), Ok(name)) = (
                    item.get_value::<String, _>("InstallLocation"),
                    item.get_value::<String, _>("DisplayName"),
                ) else {
                    continue;
                };
                let dir = Path::new(dir.trim_matches('"'));
                if !directory(dir)
                    || dir.components().count() < 3
                    || id.starts_with("Steam App ")
                    || name.to_lowercase().contains("launcher")
                {
                    continue;
                }
                let strong = game_root(dir)
                    || dir.join("__Installer").is_dir()
                    || dir.join(".build.info").is_file();
                if !strong
                    && !dir.join("UnityPlayer.dll").exists()
                    && !dir.join("Engine").exists()
                    && !dir.join("steam_api64.dll").exists()
                    && !dir.join("data.win").exists()
                {
                    continue;
                }
                if let Some(p) = find_game(dir, strong, 3, &mut 40) {
                    self.extra_game(name, p, None)
                }
            }
        }
        for d in roots {
            if !directory(&d) {
                continue;
            }
            self.watch(&d);
            for sub in files(&d).take(512) {
                if budget == 0 {
                    break;
                }
                if let Some(exe) = find_game(&sub, false, 4, &mut budget) {
                    let name = if key(&title(&exe)) == "arkascended" {
                        "ARK: Survival Ascended".into()
                    } else {
                        sub.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    };
                    self.extra_game(name, exe, None);
                }
            }
        }
        for p in menus() {
            let name = title(&p);
            if utility(&p) || name.to_ascii_lowercase().contains("uninstall") {
                continue;
            }
            let l = link_data(&p);
            let exe = PathBuf::from(l.target);
            if !local_path(&exe) || !playable(&exe) || !engine(&exe) && !game_root(&exe) {
                continue;
            }
            self.extra_game(name, exe, Some(p))
        }
    }
}
fn known_tool(p: &Path) -> bool {
    let name = key(&title(p));
    matches!(
        name.as_str(),
        "blitz"
            | "blitzgg"
            | "opgg"
            | "opggdesktop"
            | "mobalytics"
            | "mobalyticsdesktop"
            | "ugg"
            | "porofessor"
            | "porofessorgg"
            | "facecheck"
            | "leagueofgraphs"
            | "metasrc"
            | "itero"
            | "zar"
            | "lolalytics"
            | "deceive"
            | "mimic"
            | "outplayed"
            | "lolwiz"
            | "leaguetracker"
            | "insights"
            | "insightsgg"
    )
}
pub(super) fn suggest(rows: &mut Vec<(Entry, bool)>) {
    let mut links = menus();
    for id in [CSIDL_DESKTOPDIRECTORY, CSIDL_COMMON_DESKTOPDIRECTORY] {
        links.extend(files(&special(id)).take(600).filter(|p| ext(p) == "lnk"))
    }
    for root in [
        special(CSIDL_LOCAL_APPDATA),
        special(CSIDL_PROGRAM_FILES),
        special(CSIDL_PROGRAM_FILESX86),
    ] {
        for base in [&root, &root.join("Programs")] {
            for n in [
                "Blitz",
                "OP.GG",
                "Mobalytics",
                "Mobalytics Desktop",
                "U.GG",
                "Porofessor",
                "Facecheck",
                "Deceive",
                "Zar",
                "Itero",
            ] {
                links.extend(files(&base.join(n)).take(100).filter(|p| ext(p) == "exe"))
            }
        }
    }
    for p in links {
        if !known_tool(&p) {
            continue;
        }
        if let Some(e) = companion(&p)
            && !rows.iter().any(|(a, _)| {
                key(&a.name) == key(&e.name)
                    || a.target.eq_ignore_ascii_case(&e.target) && a.args == e.args
            })
        {
            rows.push((e, false))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn helper_binaries_do_not_mask_games_with_similar_names() {
        let root = env::temp_dir().join(format!("gd-helper-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        for (name, expected) in [
            ("CrashBandicoot.exe", true),
            ("Observer.exe", true),
            ("CrashReporter.exe", false),
            ("GameServer.exe", false),
            ("World_server.exe", false),
            ("Helper.exe", false),
            ("Configurator.exe", false),
        ] {
            let file = root.join(name);
            fs::write(&file, []).unwrap();
            assert_eq!(playable(&file), expected, "{name}");
            fs::remove_file(file).unwrap();
        }
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn versioned_directories_and_specific_engine_evidence() {
        let root = env::temp_dir().join(format!("gd-dotted-{}", std::process::id()));
        let dir = root.join("Release.2.1");
        fs::create_dir_all(&dir).unwrap();
        let game = dir.join("Observer.exe");
        for file in [
            "AViewer.exe",
            "Observer.exe",
            "Observer.pck",
            "steam_api64.dll",
        ] {
            fs::write(dir.join(file), []).unwrap();
        }
        assert_eq!(find_game(&root, false, 3, &mut 1), None);
        assert_eq!(find_game(&root, false, 3, &mut 2), Some(game));
        for file in [
            "AViewer.exe",
            "Observer.exe",
            "Observer.pck",
            "steam_api64.dll",
        ] {
            fs::remove_file(dir.join(file)).unwrap();
        }
        fs::remove_dir(dir).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn legendary_ignores_dlc_stale_and_unsafe_entries() {
        let root = env::temp_dir().join(format!("gd-legendary-{}", std::process::id()));
        let dir = root.join("Games");
        fs::create_dir_all(&dir).unwrap();
        for name in [
            "Game.exe",
            "DLC.exe",
            "Mac.exe",
            "Helper.exe",
            "Unready.exe",
        ] {
            fs::write(dir.join(name), []).unwrap();
        }
        fs::write(root.join("Outside.exe"), []).unwrap();
        let manifest = root.join("installed.json");
        let data = serde_json::json!({
            "a": {"title":"لعبة 2.0","install_path":dir,"executable":"Game.exe","launch_parameters":"--ignored"},
            "b": {"title":"Copy","install_path":dir,"executable":"Game.exe"},
            "c": {"title":"DLC","is_dlc":true,"install_path":dir,"executable":"DLC.exe"},
            "d": {"title":"Stale","install_path":dir,"executable":"Missing.exe"},
            "e": {"title":"Other","install_path":dir,"executable":"../Outside.exe"},
            "f": {"title":"Other","install_path":dir,"executable":root.join("Outside.exe")},
            "g": {"title":"Helper","install_path":dir,"executable":"Helper.exe"},
            "h": {"title":"Mac","install_path":dir,"platform":"Mac","executable":"Mac.exe"},
            "i": {"title":"Unready","install_path":dir,"needs_verification":true,"executable":"Unready.exe"}
        });
        fs::write(&manifest, data.to_string()).unwrap();
        let mut library = Library::default();
        library.legendary_installs(&root);
        library.legendary_installs(&root);
        assert_eq!(library.games.len(), 1);
        assert_eq!(library.games[0].name, "لعبة 2.0");
        assert!(library.games[0].args.is_empty());
        assert_eq!(library.watch.len(), 1);
        for name in [
            "Game.exe",
            "DLC.exe",
            "Mac.exe",
            "Helper.exe",
            "Unready.exe",
        ] {
            fs::remove_file(dir.join(name)).unwrap();
        }
        let mut fresh = Library::default();
        fresh.legendary_installs(&root);
        assert!(fresh.games.is_empty());
        fs::remove_file(manifest).unwrap();
        fs::remove_file(root.join("Outside.exe")).unwrap();
        fs::remove_dir(dir).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn nested_game_proof_and_leftovers() {
        let root = env::temp_dir().join(format!("gd-ark-{}", std::process::id()));
        let dir = root.join("ShooterGame/Binaries/Win64");
        fs::create_dir_all(&dir).unwrap();
        let stale = dir.join("CrashReportClient.exe");
        fs::write(&stale, b"").unwrap();
        assert!(find_game(&root, true, 4, &mut 25).is_none());
        let game = dir.join("ArkAscended.exe");
        fs::write(&game, b"fixture").unwrap();
        assert_eq!(find_game(&root, false, 4, &mut 25), Some(game.clone()));
        fs::remove_file(game).unwrap();
        fs::remove_file(stale).unwrap();
        for d in dir.ancestors().take(4) {
            fs::remove_dir(d).unwrap()
        }
    }
    #[test]
    fn league_suggestions_match_only_companion_names() {
        for s in [
            "OP.GG.lnk",
            "Blitz.exe",
            "Porofessor.gg.lnk",
            "U.GG.lnk",
            "Mobalytics Desktop.exe",
        ] {
            assert!(known_tool(Path::new(s)), "{s}")
        }
        assert!(!known_tool(Path::new("Blitz Setup.exe")));
    }
}
