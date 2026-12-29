//! Hardware brightness is optional. The UI never waits for a monitor or WMI.
//! The worker exits after inactivity and only restores explicitly saved values.
use crate::{panel, screens, wide};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    mem::size_of,
    ptr::{null, null_mut},
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};
use windows::{
    Win32::System::{
        Com::{
            CLSCTX_INPROC_SERVER, CoCreateInstance, CoSetProxyBlanket, EOAC_NONE,
            RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
        },
        Ole::{
            SafeArrayGetDim, SafeArrayGetElement, SafeArrayGetElemsize, SafeArrayGetLBound,
            SafeArrayGetUBound,
        },
        Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
        Variant::{VARIANT, VT_ARRAY, VT_BSTR, VT_UI1},
        Wmi::{
            IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_CONNECT_USE_MAX_WAIT,
            WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_FLAG_RETURN_WBEM_COMPLETE,
            WbemLocator,
        },
    },
    core::{BSTR, PCWSTR, w},
};
use windows_sys::Win32::{
    Devices::Display::{
        DestroyPhysicalMonitor, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply, PHYSICAL_MONITOR,
        SetMonitorBrightness, SetVCPFeature,
    },
    Foundation::HANDLE,
    Graphics::Gdi::{
        DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICEW, EnumDisplayDevicesW, HMONITOR,
        MONITOR_DEFAULTTONULL, MonitorFromRect,
    },
    System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME,
};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
};

const PREFS: &str = r"Software\GameDock\Brightness";
const QUIET: Duration = Duration::from_secs(20);
const THROTTLE: Duration = Duration::from_millis(45);

#[derive(Clone)]
pub struct Display {
    pub id: String,
    // Presentation only. Device commands and saved levels use the stable id.
    pub number: String,
    pub name: String,
    pub percent: Option<u32>,
    pub busy: bool,
    pub failed: bool,
}

#[derive(Clone, Copy)]
struct Scan {
    when: Instant,
    restore: bool,
    retry: bool,
}

struct State {
    rows: Vec<Display>,
    scan: Option<Scan>,
    discovering: bool,
    // Sliders can send hundreds of requests per second. Only the latest matters.
    pending: BTreeMap<String, u32>,
    running: bool,
    started: bool,
    stopped: bool,
}
static STATE: Mutex<State> = Mutex::new(State {
    rows: Vec::new(),
    scan: None,
    discovering: false,
    pending: BTreeMap::new(),
    running: false,
    started: false,
    stopped: false,
});
static CHANGED: Condvar = Condvar::new();

fn wake(state: &mut State) {
    if state.stopped {
        return;
    }
    if !state.running {
        state.running = std::thread::Builder::new()
            .name("monitor brightness".into())
            .spawn(worker)
            .is_ok();
    }
    CHANGED.notify_one();
}

pub fn scanning() -> bool {
    let s = STATE.lock().unwrap();
    s.scan.is_some() || s.discovering
}
pub fn list() -> Vec<Display> {
    STATE.lock().unwrap().rows.clone()
}

fn schedule(restore: bool, delay: Duration) {
    let mut state = STATE.lock().unwrap();
    if !state.started || state.stopped {
        return;
    }
    let restore = restore || state.scan.is_some_and(|s| s.restore);
    state.scan = Some(Scan {
        when: Instant::now() + delay,
        restore,
        retry: restore,
    });
    wake(&mut state);
}

fn has_saved_values() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(PREFS)
        .is_ok_and(|key| key.enum_values().next().is_some())
}

pub fn start() {
    STATE.lock().unwrap().started = true;
    if has_saved_values() {
        schedule(true, Duration::from_millis(1100));
    }
}

pub fn resume() {
    if has_saved_values() || !STATE.lock().unwrap().rows.is_empty() {
        schedule(true, Duration::from_millis(1300));
    }
}

pub fn refresh() {
    schedule(false, Duration::ZERO);
}

pub fn set(id: &str, percent: u32) {
    let mut state = STATE.lock().unwrap();
    if !state.started || state.stopped {
        return;
    }
    let Some(row) = state
        .rows
        .iter_mut()
        .find(|r| r.id == id && r.percent.is_some())
    else {
        return;
    };
    let percent = percent.min(100);
    if row.busy && row.percent == Some(percent) {
        return;
    }
    row.percent = Some(percent);
    row.busy = true;
    row.failed = false;
    state.pending.insert(id.to_owned(), percent);
    if let Some(scan) = &mut state.scan {
        scan.when = Instant::now();
    }
    wake(&mut state);
}

pub fn stop() {
    let mut state = STATE.lock().unwrap();
    state.stopped = true;
    CHANGED.notify_one();
}

enum Work {
    Discover(Scan),
    Write(BTreeMap<String, u32>),
}

fn take_work(next_write: Instant, empty: bool) -> Option<Work> {
    let idle = Instant::now() + QUIET;
    let mut state = STATE.lock().unwrap();
    loop {
        let now = Instant::now();
        if state.stopped || (now >= idle && state.pending.is_empty() && state.scan.is_none()) {
            state.running = false;
            return None;
        }
        if let Some(scan) = state.scan
            && scan.when <= now
        {
            state.scan = None;
            state.discovering = true;
            return Some(Work::Discover(scan));
        }
        let mut until = state.scan.map_or(idle, |s| s.when);
        if !state.pending.is_empty() && state.scan.is_none() {
            if empty {
                // The previous worker released its handles while the page stayed open.
                state.discovering = true;
                return Some(Work::Discover(Scan {
                    when: now,
                    restore: false,
                    retry: false,
                }));
            }
            if next_write <= now {
                return Some(Work::Write(std::mem::take(&mut state.pending)));
            }
            until = next_write;
        }
        state = CHANGED
            .wait_timeout(state, until.saturating_duration_since(now))
            .unwrap()
            .0;
    }
}

fn save(id: &str, value: u32) -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(PREFS)
        .and_then(|(key, _)| key.set_value(id, &value))
        .is_ok()
}

fn restore(devices: &mut [Device]) -> bool {
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(PREFS) else {
        return false;
    };
    let mut retry = devices.is_empty();
    for device in devices {
        let id = &device.row.id;
        if !device.persistent || STATE.lock().unwrap().pending.contains_key(id) {
            continue;
        }
        if let Ok(value) = key.get_value::<u32, _>(id).or_else(|_| {
            // A duplicate-serial pair may now have just one cable connected.
            key.get_value::<u32, _>(digest(&device.instance))
        }) && value <= 100
            && device.row.percent != Some(value)
        {
            retry |= !device.apply(value);
        }
    }
    retry
}

fn publish(devices: &[Device]) {
    let mut state = STATE.lock().unwrap();
    state.discovering = false;
    state.pending.retain(|id, _| {
        devices
            .iter()
            .any(|d| d.row.id == *id && d.row.percent.is_some())
    });
    state.rows = devices
        .iter()
        .map(|d| {
            let mut row = d.row.clone();
            if let Some(value) = state.pending.get(&row.id) {
                row.percent = Some(*value);
                row.busy = true;
                row.failed = false;
            }
            row
        })
        .collect();
    drop(state);
    panel::changed();
}

fn worker() {
    let initialized = unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) >= 0 };
    let mut devices = Vec::new();
    let mut next_write = Instant::now();
    while let Some(work) = take_work(next_write, devices.is_empty()) {
        match work {
            Work::Discover(scan) => {
                devices.clear();
                devices = discover(initialized);
                if scan.restore && restore(&mut devices) && scan.retry {
                    // A USB-C hub can finish powering up after WM_DISPLAYCHANGE.
                    let mut state = STATE.lock().unwrap();
                    if state.scan.is_none() && state.pending.is_empty() {
                        state.scan = Some(Scan {
                            when: Instant::now() + Duration::from_secs(4),
                            retry: false,
                            ..scan
                        });
                    }
                }
            }
            Work::Write(pending) => {
                next_write = Instant::now() + THROTTLE;
                for (id, value) in pending {
                    if let Some(device) = devices.iter_mut().find(|d| d.row.id == id)
                        && device.apply(value)
                        && device.persistent
                        && !save(&id, device.row.percent.unwrap_or(value))
                    {
                        device.row.failed = true;
                    }
                }
            }
        }
        publish(&devices);
    }
    drop(devices);
    if initialized {
        unsafe { CoUninitialize() }
    }
}

struct Device {
    row: Display,
    source: Source,
    persistent: bool,
    instance: String,
}

enum Source {
    Ddc(Physical, Range, Option<u8>),
    Laptop(IWbemServices, BSTR, Vec<u8>),
    Unsupported,
}

impl Device {
    fn apply(&mut self, percent: u32) -> bool {
        let result = match &self.source {
            Source::Unsupported => return false,
            Source::Ddc(handle, range, code) => {
                let raw = range.raw(percent);
                let write = || unsafe {
                    if let Some(code) = code {
                        SetVCPFeature(handle.0, *code, raw)
                    } else {
                        SetMonitorBrightness(handle.0, raw)
                    }
                };
                let ok = write() != 0 || {
                    std::thread::sleep(Duration::from_millis(85));
                    let state = STATE.lock().unwrap();
                    let current = !state.stopped
                        && state.scan.is_none()
                        && !state.pending.contains_key(&self.row.id);
                    drop(state);
                    current && write() != 0
                };
                ok.then_some(range.percent(raw))
            }
            Source::Laptop(service, path, levels) => {
                let level = nearest(percent, levels);
                write_wmi(service, path, level).map(|()| level as u32)
            }
        };
        self.row.failed = result.is_none();
        if let Some(value) = result {
            self.row.percent = Some(value);
        }
        result.is_some()
    }
}

struct Physical(HANDLE);
impl Drop for Physical {
    fn drop(&mut self) {
        unsafe {
            DestroyPhysicalMonitor(self.0);
        }
    }
}

#[derive(Clone, Copy)]
struct Range {
    low: u32,
    high: u32,
}
impl Range {
    fn checked(low: u32, actual: u32, high: u32) -> Option<Self> {
        (low < high && high <= u16::MAX as u32 && (low..=high).contains(&actual))
            .then_some(Self { low, high })
    }
    fn raw(self, percent: u32) -> u32 {
        self.low + ((self.high - self.low) * percent.min(100) + 50) / 100
    }
    fn percent(self, raw: u32) -> u32 {
        let span = self.high - self.low;
        ((raw - self.low) * 100 + span / 2) / span
    }
}

fn probe(handle: Physical) -> Option<(Source, u32)> {
    // On a cold start, some monitors NAK the first two requests. Avoid treating a
    // transient failure as an unsupported display. Never poll once idle.
    for wait in [0, 85, 180] {
        if wait != 0 {
            std::thread::sleep(Duration::from_millis(wait));
            if STATE.lock().unwrap().stopped {
                break;
            }
        }
        let (mut low, mut actual, mut high) = (0, 0, 0);
        unsafe {
            if GetMonitorBrightness(handle.0, &mut low, &mut actual, &mut high) != 0
                && let Some(range) = Range::checked(low, actual, high)
            {
                return Some((Source::Ddc(handle, range, None), range.percent(actual)));
            }
            // Some displays advertise no high-level capabilities but return a valid
            // luminance or brightness range via MCCS.
            for code in [0x10, 0x13] {
                if code == 0x13 && wait != 180 {
                    continue;
                }
                let mut kind = 0;
                if GetVCPFeatureAndVCPFeatureReply(
                    handle.0,
                    code,
                    &mut kind,
                    &mut actual,
                    &mut high,
                ) != 0
                    && kind == 1
                    && let Some(range) = Range::checked(0, actual, high)
                {
                    return Some((
                        Source::Ddc(handle, range, Some(code)),
                        range.percent(actual),
                    ));
                }
            }
        }
    }
    None
}

fn handles(monitor: HMONITOR) -> Vec<(Physical, String)> {
    let mut n = 0;
    unsafe {
        if monitor.is_null()
            || GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut n) == 0
            || !(1..=64).contains(&n)
        {
            return Vec::new();
        }
        let mut entries = vec![PHYSICAL_MONITOR::default(); n as usize];
        if GetPhysicalMonitorsFromHMONITOR(monitor, n, entries.as_mut_ptr()) == 0 {
            return Vec::new();
        }
        entries
            .into_iter()
            .filter_map(|entry| {
                let raw = entry.hPhysicalMonitor;
                let label = entry.szPhysicalMonitorDescription;
                (!raw.is_null()).then(|| (Physical(raw), text(&label)))
            })
            .collect()
    }
}

fn text(value: &[u16]) -> String {
    let end = value.iter().position(|&c| c == 0).unwrap_or(value.len());
    String::from_utf16_lossy(&value[..end]).trim().to_owned()
}

fn instance_path(path: &str) -> Option<String> {
    let mut parts = path.strip_prefix(r"\\?\")?.split('#');
    if !parts.next()?.eq_ignore_ascii_case("display") {
        return None;
    }
    let model = parts.next()?;
    let port = parts.next()?;
    if [model, port]
        .iter()
        .any(|s| s.is_empty() || s.contains('\\'))
    {
        return None;
    }
    Some(format!(r"DISPLAY\{model}\{port}").to_ascii_uppercase())
}

fn interfaces(name: &str) -> Vec<String> {
    let mut result = Vec::new();
    let name = wide(name);
    for i in 0..64 {
        let mut d = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        if unsafe { EnumDisplayDevicesW(name.as_ptr(), i, &mut d, EDD_GET_DEVICE_INTERFACE_NAME) }
            == 0
        {
            break;
        }
        if d.StateFlags & DISPLAY_DEVICE_ACTIVE != 0
            && let Some(instance) = instance_path(&text(&d.DeviceID))
        {
            result.push(instance)
        }
    }
    result
}

fn edid_descriptor(data: &[u8], kind: u8) -> Option<String> {
    let item = data
        .get(54..126)?
        .as_chunks::<18>()
        .0
        .iter()
        .find(|b| b[..4] == [0, 0, 0, kind])?;
    let label = String::from_utf8_lossy(&item[5..])
        .trim_matches(['\0', ' ', '\r', '\n'])
        .to_owned();
    (!label.is_empty() && label.bytes().all(|c| (32..=126).contains(&c))).then_some(label)
}

fn digest(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

fn identity(instance: &str, edid: &[u8]) -> String {
    if edid.len() >= 128 && edid[..8] == [0, 255, 255, 255, 255, 255, 255, 0] {
        let serial = edid_descriptor(edid, 0xff).filter(|s| s.chars().any(|c| c != '0'));
        let number = u32::from_le_bytes([edid[12], edid[13], edid[14], edid[15]]);
        if serial.is_some() || !matches!(number, 0 | u32::MAX) {
            return digest(&format!(
                "{:?}-{number}-{}",
                &edid[8..12],
                serial.unwrap_or_default()
            ));
        }
    }
    digest(instance)
}

fn discover(com: bool) -> Vec<Device> {
    let mut out = Vec::new();
    for screen in screens() {
        let names = interfaces(&screen.name);
        let monitor = unsafe { MonitorFromRect(&screen.bounds, MONITOR_DEFAULTTONULL) };
        let mut physical = handles(monitor);
        if physical.is_empty() && !monitor.is_null() {
            std::thread::sleep(Duration::from_millis(100));
            physical = handles(monitor);
        }
        let mut physical = physical.into_iter();
        let count = physical.len().max(names.len()).max(1);
        let number = screen.name.trim_start_matches(r"\\.\DISPLAY");
        for i in 0..count {
            let instance = names.get(i).cloned().unwrap_or_default();
            let edid = RegKey::predef(HKEY_LOCAL_MACHINE)
                .open_subkey(format!(
                    r"SYSTEM\CurrentControlSet\Enum\{instance}\Device Parameters"
                ))
                .and_then(|key| key.get_raw_value("EDID"))
                .map(|v| v.bytes)
                .unwrap_or_default();
            let monitor = physical.next();
            let fallback = monitor
                .as_ref()
                .map(|x| x.1.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Display");
            let model = edid_descriptor(&edid, 0xfc).unwrap_or_else(|| fallback.to_owned());
            let label = if count > 1 {
                format!("{number}.{}", i + 1)
            } else {
                number.to_owned()
            };
            // An ephemeral GDI number must never restore a different display's saved value.
            let persistent = !instance.is_empty();
            let id = if persistent {
                identity(&instance, &edid)
            } else {
                digest(&format!("{label} · {model}"))
            };
            let measured = monitor.and_then(|(h, _)| probe(h));
            let (source, percent) =
                measured.map_or((Source::Unsupported, None), |(s, n)| (s, Some(n)));
            out.push(Device {
                row: Display {
                    id,
                    number: label,
                    name: model,
                    percent,
                    busy: false,
                    failed: false,
                },
                source,
                persistent,
                instance,
            });
        }
    }
    // Identical panels sometimes share the vendor's placeholder serial number.
    let ids: Vec<_> = out
        .iter()
        .map(|d| (d.row.id.clone(), d.instance.clone()))
        .collect();
    for (i, d) in out.iter_mut().enumerate() {
        if ids.iter().filter(|(id, _)| *id == d.row.id).count() > 1 {
            if ids
                .iter()
                .filter(|(_, instance)| *instance == d.instance)
                .count()
                > 1
            {
                d.persistent = false;
                d.row.id = digest(&format!("{}-{i}", d.instance));
            } else {
                d.row.id = digest(&d.instance)
            }
        }
    }
    if com && out.iter().any(|d| d.row.percent.is_none() && d.persistent) {
        attach_wmi(&mut out)
    }
    // EnumDisplayMonitors returns desktop order, which can be 2, 1.
    out.sort_by_key(|d| display_order(&d.row.number));
    out
}
fn display_order(label: &str) -> (u32, u32) {
    let (screen, panel) = label.split_once('.').unwrap_or((label, "0"));
    (
        screen.parse().unwrap_or(u32::MAX),
        panel.parse().unwrap_or(0),
    )
}
fn service() -> Option<IWbemServices> {
    unsafe {
        let locator: IWbemLocator =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let blank = BSTR::default();
        let services = locator
            .ConnectServer(
                &BSTR::from(r"ROOT\WMI"),
                &blank,
                &blank,
                &blank,
                WBEM_FLAG_CONNECT_USE_MAX_WAIT.0,
                &blank,
                None,
            )
            .ok()?;
        CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .ok()?;
        Some(services)
    }
}

fn query(services: &IWbemServices, statement: &str) -> Vec<IWbemClassObject> {
    let mut result = Vec::new();
    unsafe {
        let Ok(cursor) = services.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(statement),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        ) else {
            return result;
        };
        while result.len() < 64 {
            let mut obj = [None];
            let mut count = 0;
            if cursor.Next(800, &mut obj, &mut count).is_err() || count != 1 {
                break;
            }
            let Some(item) = obj[0].take() else { break };
            result.push(item);
        }
    }
    result
}

fn property(obj: &IWbemClassObject, name: PCWSTR) -> Option<VARIANT> {
    let mut v = VARIANT::default();
    unsafe {
        obj.Get(name, 0, &mut v, None, None).ok()?;
    }
    Some(v)
}

fn string_property(obj: &IWbemClassObject, name: PCWSTR) -> Option<BSTR> {
    let v = property(obj, name)?;
    if v.vt() != VT_BSTR {
        return None;
    }
    // The variant owns the string. Clone before the variant is released.
    let s: &BSTR = unsafe { &v.Anonymous.Anonymous.Anonymous.bstrVal };
    Some(s.clone())
}

fn levels(obj: &IWbemClassObject) -> Option<Vec<u8>> {
    let v = property(obj, w!("Level"))?;
    if v.vt() != (VT_ARRAY | VT_UI1) {
        return None;
    }
    unsafe {
        let array = v.Anonymous.Anonymous.Anonymous.parray;
        if array.is_null() || SafeArrayGetDim(array) != 1 || SafeArrayGetElemsize(array) != 1 {
            return None;
        }
        let lo = SafeArrayGetLBound(array, 1).ok()?;
        let hi = SafeArrayGetUBound(array, 1).ok()?;
        if !(0..=255).contains(&hi.checked_sub(lo)?) {
            return None;
        }
        let mut values = Vec::new();
        for i in lo..=hi {
            let mut level = 0u8;
            SafeArrayGetElement(array, &i, (&mut level as *mut u8).cast()).ok()?;
            if level <= 100 {
                values.push(level)
            }
        }
        Some(values)
    }
}

fn nearest(value: u32, levels: &[u8]) -> u8 {
    let value = value.min(100) as u8;
    levels
        .iter()
        .copied()
        .min_by_key(|n| n.abs_diff(value))
        .unwrap_or(value)
}

fn instance_matches(instance: &str, name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    !instance.is_empty()
        && (name == instance
            || name
                .strip_prefix(instance)
                .and_then(|suffix| suffix.strip_prefix('_'))
                .is_some_and(|suffix| {
                    !suffix.is_empty() && suffix.bytes().all(|c| c.is_ascii_digit())
                }))
}

fn attach_wmi(devices: &mut [Device]) {
    let Some(services) = service() else { return };
    let panels = query(
        &services,
        "SELECT * FROM WmiMonitorBrightness WHERE Active=TRUE",
    );
    if panels.is_empty() {
        return;
    }
    let methods = query(
        &services,
        "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE",
    );
    for obj in panels {
        let Some(name) = string_property(&obj, w!("InstanceName")) else {
            continue;
        };
        let Some(device) = devices
            .iter_mut()
            .find(|d| d.row.percent.is_none() && instance_matches(&d.instance, &name.to_string()))
        else {
            continue;
        };
        let Some(value) = property(&obj, w!("CurrentBrightness"))
            .and_then(|v| u32::try_from(&v).ok())
            .filter(|v| *v <= 100)
        else {
            continue;
        };
        let Some(path) = methods
            .iter()
            .find(|item| string_property(item, w!("InstanceName")).as_ref() == Some(&name))
            .and_then(|item| string_property(item, w!("__RELPATH")))
        else {
            continue;
        };
        device.source = Source::Laptop(services.clone(), path, levels(&obj).unwrap_or_default());
        device.row.percent = Some(value);
    }
}

fn write_wmi(services: &IWbemServices, path: &BSTR, level: u8) -> Option<()> {
    unsafe {
        let mut class = None;
        services
            .GetObject(
                &BSTR::from("WmiMonitorBrightnessMethods"),
                WBEM_FLAG_RETURN_WBEM_COMPLETE,
                None,
                Some(&mut class),
                None,
            )
            .ok()?;
        let mut sig = None;
        class?
            .GetMethod(w!("WmiSetBrightness"), 0, &mut sig, null_mut())
            .ok()?;
        let params = sig?.SpawnInstance(0).ok()?;
        params.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0).ok()?;
        params
            .Put(w!("Brightness"), 0, &VARIANT::from(level), 0)
            .ok()?;
        let mut result = None;
        services
            .ExecMethod(
                path,
                &BSTR::from("WmiSetBrightness"),
                WBEM_FLAG_RETURN_WBEM_COMPLETE,
                None,
                &params,
                Some(&mut result),
                None,
            )
            .ok()?;
        let code = property(&result?, w!("ReturnValue"))?;
        (u32::try_from(&code).ok()? == 0).then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges_and_laptop_levels() {
        assert!(Range::checked(0, 0, 0).is_none());
        assert!(Range::checked(5, 6, 4).is_none());
        assert!(Range::checked(0, 200, 100).is_none());
        let range = Range::checked(10, 100, 210).unwrap();
        for pct in 0..=100 {
            assert_eq!(range.percent(range.raw(pct)), pct)
        }
        assert_eq!(range.raw(110), 210);
        assert_eq!(nearest(47, &[0, 20, 40, 60, 80, 100]), 40);
        assert_eq!(nearest(65, &[]), 65);
    }
    #[test]
    fn device_identity_survives_reordering() {
        let path = instance_path(r"\\?\DISPLAY#ABC1234#4&0&UID1#{guid}").unwrap();
        assert_eq!(path, r"DISPLAY\ABC1234\4&0&UID1");
        assert!(instance_matches(&path, r"DISPLAY\ABC1234\4&0&UID1_0"));
        assert!(!instance_matches(&path, r"DISPLAY\ABC1234\4&0&UID10_0"));
        assert_ne!(identity(&path, &[]), identity("other", &[]));
        let mut edid = [0u8; 128];
        edid[1..7].fill(255);
        edid[12] = 1;
        edid[57] = 0xfc;
        edid[59..65].copy_from_slice(b"Test 1");
        assert_eq!(edid_descriptor(&edid, 0xfc).as_deref(), Some("Test 1"));
        assert_eq!(identity(&path, &edid), identity("other", &edid));
        let before = identity(&path, &edid);
        edid[12] = 2;
        assert_ne!(identity(&path, &edid), before);
    }
    #[test]
    fn screens_follow_windows_numbers_including_mirrored_panels() {
        let mut ids = ["2.1", "10", "2.2", "1", "2.10"];
        ids.sort_by_key(|s| display_order(s));
        assert_eq!(ids, ["1", "2.1", "2.2", "2.10", "10"]);
    }
    #[test]
    #[ignore = "read-only diagnostic requiring physical display access"]
    fn probe_hardware() {
        let initialized = unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) >= 0 };
        let devices = discover(initialized);
        for d in &devices {
            let source = match d.source {
                Source::Ddc(_, _, _) => "DDC",
                Source::Laptop(..) => "WMI",
                Source::Unsupported => "unsupported",
            };
            println!(
                "{} · {} {source} level {:?}, stable identity {}",
                d.row.number, d.row.name, d.row.percent, d.persistent
            );
        }
        drop(devices);
        if initialized {
            unsafe { CoUninitialize() }
        }
    }
}
