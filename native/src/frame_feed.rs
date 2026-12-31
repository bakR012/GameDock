//! Optional, read-only RTSS v2 published counters. No installation, linking,
//! hooks or access to game memory. Only inspect process IDs and frame timing.
use super::*;
use windows_sys::Win32::System::{Memory::*, SystemInformation::GetTickCount};

const HEADER: usize = 20;
const MIN_ENTRY: usize = 280;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct Layout {
    offset: usize,
    stride: usize,
    count: usize,
}
impl Layout {
    fn parse([signature, version, stride, offset, count]: [u32; 5]) -> Option<Self> {
        if signature != u32::from_be_bytes(*b"RTSS")
            || version >> 16 != 2
            || !(1..=1024).contains(&count)
            || !(MIN_ENTRY as u32..=1024 * 1024).contains(&stride)
            || offset < HEADER as u32
            || offset % 4 != 0
            || stride % 4 != 0
        {
            return None;
        }
        let layout = Self {
            offset: offset as usize,
            stride: stride as usize,
            count: count as usize,
        };
        (layout.length() <= 64 * 1024 * 1024).then_some(layout)
    }
    fn length(self) -> usize {
        self.offset + (self.count - 1) * self.stride + MIN_ENTRY
    }
}

fn rate(start: u32, end: u32, frames: u32, now: u32) -> Option<u32> {
    let elapsed = end.wrapping_sub(start);
    if !(50..=3000).contains(&elapsed) || now.wrapping_sub(end) > 1600 || frames == 0 {
        return None;
    }
    let fps = (u64::from(frames) * 1000 + u64::from(elapsed / 2)) / u64::from(elapsed);
    (1..=10000).contains(&fps).then_some(fps as u32)
}

fn sample(
    layout: Layout,
    pid: u32,
    now: u32,
    max_age: u32,
    word: impl Fn(usize) -> u32,
) -> Option<u32> {
    let mut newest = None;
    for i in 0..layout.count {
        let entry = layout.offset + i * layout.stride;
        if word(entry) != pid {
            continue;
        }
        let end = word(entry + 272);
        let start = word(entry + 268);
        let frames = word(entry + 276);
        // A replacement swap chain may publish another entry for the same
        // process. Ignore stale or changing rows and never add them together.
        if let Some(fps) = rate(start, end, frames, now)
            && word(entry + 268) == start
            && word(entry + 276) == frames
            && word(entry + 272) == end
            && word(entry) == pid
        {
            let age = now.wrapping_sub(end);
            if age <= max_age && newest.is_none_or(|(best, _)| age < best) {
                newest = Some((age, fps));
            }
        }
    }
    newest.map(|(_, fps)| fps)
}

struct Mapping(HANDLE);
impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
struct View(MEMORY_MAPPED_VIEW_ADDRESS, usize);
impl Drop for View {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.0);
        }
    }
}
impl View {
    fn open(map: &Mapping, len: usize) -> Option<Self> {
        let view = unsafe { MapViewOfFile(map.0, FILE_MAP_READ, 0, 0, len) };
        (!view.Value.is_null()).then(|| Self(view, len))
    }
    fn word(&self, offset: usize) -> u32 {
        assert!(offset <= self.1 - 4 && offset.is_multiple_of(4));
        // The producer can overwrite a sample while the view is mapped.
        unsafe { self.0.Value.cast::<u32>().add(offset / 4).read_volatile() }
    }
    fn layout(&self) -> Option<Layout> {
        Layout::parse(std::array::from_fn(|i| self.word(i * 4)))
    }
}
#[derive(Default)]
pub(super) struct Reader {
    retry: Option<Instant>,
}
impl Reader {
    pub(super) fn read(&mut self, pid: u32, focused_for: Duration) -> Option<u32> {
        let now = Instant::now();
        if pid == 0 || self.retry.is_some_and(|at| now < at) {
            return None;
        }
        self.retry = Some(now + Duration::from_secs(5));
        let handle =
            unsafe { OpenFileMappingW(FILE_MAP_READ, 0, wide("RTSSSharedMemoryV2").as_ptr()) };
        if handle.is_null() {
            return None;
        }
        let map = Mapping(handle);
        let layout = View::open(&map, HEADER)?.layout()?;
        let view = View::open(&map, layout.length())?;
        if view.layout()? != layout {
            return None;
        }
        // A quick Alt+Tab can leave a valid-looking row for the same PID.
        // Compare durations, not absolute ticks (GetTickCount wraps).
        let max_age = u32::try_from(focused_for.as_millis()).unwrap_or(u32::MAX);
        let result = sample(layout, pid, unsafe { GetTickCount() }, max_age, |off| {
            view.word(off)
        });
        self.retry = result
            .is_none()
            .then_some(now + Duration::from_millis(if max_age < 1600 { 200 } else { 1000 }));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_only_current_pid_with_recent_consistent_frame_times() {
        let mut data = [0u32; 160];
        let layout = Layout::parse([0x52545353, 0x20015, 288, 32, 2]).unwrap();
        data[8] = 8;
        data[80] = 9;
        data[147] = 1500;
        data[148] = 2000;
        data[149] = 72;
        let read = |i: usize| data[i / 4];
        assert_eq!(sample(layout, 9, 2040, 2000, read), Some(144));
        assert_eq!(sample(layout, 7, 2040, 2000, read), None);
        assert_eq!(sample(layout, 9, 4000, 2000, read), None);
        assert_eq!(rate(u32::MAX - 499, 500, 60, 510), Some(60));
        assert_eq!(rate(1, 1, 10, 3), None);
    }
    #[test]
    fn returning_to_same_pid_requires_a_new_sample_even_across_tick_wrap() {
        let layout = Layout::parse([0x52545353, 0x20015, 288, 32, 1]).unwrap();
        let mut data = [0u32; 80];
        data[8] = 7;
        data[75..78].copy_from_slice(&[u32::MAX - 699, u32::MAX - 199, 60]);
        assert_eq!(sample(layout, 7, 400, 500, |i| data[i / 4]), None);
        assert_eq!(sample(layout, 7, 400, 700, |i| data[i / 4]), Some(120));
        data[75..78].copy_from_slice(&[100, 400, 18]);
        assert_eq!(sample(layout, 7, 410, 510, |i| data[i / 4]), Some(60));
    }
    #[test]
    fn a_stale_or_older_row_cannot_hide_a_new_reading_for_the_same_process() {
        let layout = Layout::parse([0x52545353, 0x20015, 288, 32, 2]).unwrap();
        let mut data = [0u32; 160];
        data[8] = 7;
        data[80] = 7;
        data[75..78].copy_from_slice(&[500, 1000, 15]);
        data[147..150].copy_from_slice(&[2400, 2900, 60]);
        assert_eq!(sample(layout, 7, 3000, 2000, |i| data[i / 4]), Some(120));
        data[75..78].copy_from_slice(&[2000, 2500, 15]);
        assert_eq!(sample(layout, 7, 3000, 2000, |i| data[i / 4]), Some(120));
        data[75..78].copy_from_slice(&[2490, 2990, 30]);
        assert_eq!(sample(layout, 7, 3000, 2000, |i| data[i / 4]), Some(60));
    }
    #[test]
    fn rejects_invalid_shared_layout_before_reading_entries() {
        for (stride, offset, count) in [
            (0, 32, 1),
            (288, 1, 1),
            (288, 32, u32::MAX),
            (288, u32::MAX - 3, 1),
            (1048576, 32, 100),
        ] {
            assert!(Layout::parse([0x52545353, 0x20015, stride, offset, count]).is_none());
        }
        assert!(Layout::parse([0, 0x20015, 288, 32, 1]).is_none());
    }
}
