//! Small, bounded protocol over inherited pipes. No persisted launch manifest.
use super::*;
use std::os::windows::process::CommandExt;
use std::{
    io::{self, Read},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
pub fn helper() -> Command {
    let mut c = Command::new(
        env::current_exe()
            .expect("exe")
            .with_file_name("GameDock.Desktop.exe"),
    );
    c.creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    c
}
pub fn field(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(&(s.len() as u32).to_le_bytes());
    buf.extend_from_slice(s.as_bytes());
}
#[derive(Default)]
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
    pub watch: Vec<String>,
    pub matches: Vec<Game>,
    pub update: bool,
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn count(r: &mut impl Read, max: usize) -> io::Result<usize> {
    let mut v = [0; 4];
    r.read_exact(&mut v)?;
    let n = u32::from_le_bytes(v) as usize;
    if n > max { Err(invalid()) } else { Ok(n) }
}
fn string(r: &mut impl Read) -> io::Result<String> {
    let mut data = vec![0; count(r, 131072)?];
    r.read_exact(&mut data)?;
    String::from_utf8(data)
        .ok()
        .filter(|s| !s.contains('\0'))
        .ok_or_else(invalid)
}
impl Library {
    pub fn read(mut input: impl Read) -> io::Result<Self> {
        let r = &mut input;
        if count(r, u32::MAX as usize)? != 0x31444752 {
            return Err(invalid());
        }
        let mut result = Self::default();
        for _ in 0..count(r, 60)? {
            result.watch.push(string(r)?);
        }
        for _ in 0..count(r, 512)? {
            result.matches.push(Game {
                name: String::new(),
                target: string(r)?,
                directory: None,
            });
        }
        result.update = count(r, 1)? != 0;
        for _ in 0..count(r, 20000)? {
            let mut item = Entry {
                id: string(r)?,
                name: string(r)?,
                target: string(r)?,
                args: string(r)?,
                proof: string(r)?,
                ..Default::default()
            };
            let size = count(r, 4096)?;
            if size != 0 && size != 4096 {
                return Err(invalid());
            }
            item.image.resize(size, 0);
            r.read_exact(&mut item.image)?;
            for exe in [&item.proof, &item.target] {
                if exe.to_ascii_lowercase().ends_with(".exe") {
                    result.matches.push(Game {
                        name: item.name.clone(),
                        target: exe.clone(),
                        directory: None,
                    });
                }
            }
            result.games.push(item);
        }
        for game in
            library::scan(reg_string(r"Software\Valve\Steam", "SteamPath").map(PathBuf::from))
                .into_iter()
                .filter(|g| g.directory.is_some())
        {
            if let Some(exe) = library::steam_icon_source(&game) {
                result.matches.push(Game {
                    name: game.name.clone(),
                    target: exe.to_string_lossy().into_owned(),
                    directory: None,
                });
            }
            result.matches.push(game);
        }
        Ok(result)
    }
    pub fn load() -> io::Result<Self> {
        let mut child = helper().arg("--snapshot").stdout(Stdio::piped()).spawn()?;
        let output = child.stdout.take().ok_or_else(invalid)?;
        let reader = thread::spawn(move || Self::read(output.take(32 * 1024 * 1024)));
        let start = Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                if !status.success() {
                    return Err(invalid());
                }
                return reader.join().map_err(|_| invalid())?;
            }
            if start.elapsed() > Duration::from_secs(25) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(Duration::from_millis(40));
        }
    }
}
pub fn action(args: &[&str], input: &[u8]) -> io::Result<std::process::Child> {
    let mut child = helper().args(args).stdin(Stdio::piped()).spawn()?;
    child.stdin.take().ok_or_else(invalid)?.write_all(input)?;
    Ok(child)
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protocol_rejects_partial_or_oversize_input() {
        for b in [vec![], vec![0; 50], vec![255; 120]] {
            assert!(Library::read(&b[..]).is_err());
        }
        let mut buf = vec![];
        for value in [0x31444752u32, 0, 0, 1, 1] {
            buf.extend(value.to_le_bytes())
        }
        for s in ["steam-1", "تجربة", "steam://rungameid/1", "", ""] {
            field(&mut buf, s)
        }
        buf.extend(0u32.to_le_bytes());
        let data = Library::read(&buf[..]).unwrap();
        assert!(data.update);
        assert_eq!(data.games[0].name, "تجربة");
        buf.pop();
        assert!(Library::read(&buf[..]).is_err());
    }
}
