//! Optional independent frame monitor. Its pipe carries only a PID and two
//! integers per poll. The installer pins this executable at build time.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle, process::CommandExt},
    process::{Child, Command, Stdio},
};
use windows_sys::Win32::System::Pipes::PeekNamedPipe;

pub(super) struct Session(Child);

impl Session {
    pub(super) fn open() -> Option<Self> {
        let pin = option_env!("GAMEDOCK_FRAMES_HASH")?;
        let path = env::current_exe()
            .ok()?
            .with_file_name("GameDock-Frames.exe");
        if !path.is_file() || path.is_symlink() {
            return None;
        }
        let mut file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&path)
            .ok()?;
        if file.metadata().ok()?.len() > 2_000_000 {
            return None;
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).ok()?;
        if format!("{:x}", Sha256::digest(bytes)) != pin {
            return None;
        }
        let c = Command::new(&path)
            .current_dir(path.parent()?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .spawn()
            .ok()?;
        Some(Self(c))
    }
    pub(super) fn poll(&mut self, pid: u32, cancelled: &AtomicBool) -> Option<(f64, u64)> {
        let sent = Instant::now();
        self.0.stdin.as_mut()?.write_all(&pid.to_le_bytes()).ok()?;
        reply(self.0.stdout.as_mut()?, sent, cancelled)
    }
}

fn reply(
    out: &mut (impl Read + AsRawHandle),
    sent: Instant,
    cancelled: &AtomicBool,
) -> Option<(f64, u64)> {
    let mut buf = [0u8; 8];
    // A stopped vendor service must never hold up the UI or an update.
    loop {
        let mut ready = 0;
        if cancelled.load(Ordering::Acquire)
            || unsafe {
                PeekNamedPipe(
                    out.as_raw_handle(),
                    null_mut(),
                    0,
                    null_mut(),
                    &mut ready,
                    null_mut(),
                )
            } == 0
            || sent.elapsed() > Duration::from_secs(5)
        {
            return None;
        }
        if ready >= 8 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    out.read_exact(&mut buf).ok()?;
    let fps = u32::from_le_bytes(buf[..4].try_into().ok()?);
    let age = u32::from_le_bytes(buf[4..].try_into().ok()?);
    Some((
        fps as f64,
        u64::from(age) + sent.elapsed().as_millis() as u64,
    ))
}
impl Drop for Session {
    fn drop(&mut self) {
        self.0.stdin.take();
        for _ in 0..20 {
            if self.0.try_wait().ok().flatten().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_reply_can_be_cancelled_before_shutdown_deadline() {
        let (mut rx, mut tx) = std::io::pipe().unwrap();
        tx.write_all(&60u32.to_le_bytes()).unwrap();
        let stopped = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(25));
                stopped.store(true, Ordering::Release);
            });
            let start = Instant::now();
            assert_eq!(reply(&mut rx, start, &stopped), None);
            assert!(stopped.load(Ordering::Acquire));
            assert!(start.elapsed() < Duration::from_millis(700));
        });
    }

    #[test]
    fn complete_reply_decodes_rate_and_includes_poll_age() {
        let (mut rx, mut tx) = std::io::pipe().unwrap();
        tx.write_all(&120u32.to_le_bytes()).unwrap();
        tx.write_all(&9u32.to_le_bytes()).unwrap();
        let (fps, age) = reply(&mut rx, Instant::now(), &AtomicBool::new(false)).unwrap();
        assert_eq!(fps, 120.);
        assert!(age >= 9);
    }
}
