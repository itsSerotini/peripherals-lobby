//! Battery of PlayStation Link devices (PULSE Elite etc.) through Sony's own
//! `sony_pslink_api.dll`, which ships with the "PS Link Driver" in the DriverStore.
#![allow(non_snake_case, dead_code)]

use std::ffi::c_void;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
}

type FnU32Out = unsafe extern "C" fn(*mut u32) -> u32;
type FnU32 = unsafe extern "C" fn(u32) -> u32;
type FnGetDeviceList = unsafe extern "C" fn(u32, *mut DeviceInfo, usize, *mut usize) -> u32;
type FnOpenSession = unsafe extern "C" fn(*mut u32, DeviceInstanceId) -> u32;
type FnExec = unsafe extern "C" fn(u32, u32, *mut c_void, usize) -> u32;

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct DeviceInstanceId {
    pub uuid: [u8; 16],
    pub app_id: u32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct DeviceInfo {
    pub instance_id: DeviceInstanceId,
    pub device_type: u32,
    pub protocol_family: u32,
    pub vendor_id: u16,
    pub product_id: u16,
    pub uuid: [u8; 16],
    pub firmware_version: u16,
    pub is_connected_wirelessly: u8,
    pub is_connected_via_usb: u8,
    pub product_name: [u8; 64],
    pub is_blocked: u8,
}

#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
pub struct BatteryStatus {
    pub charge_state: u8, // 0 = on battery, 1 = charging, 2 = charged
    pub level: u8,
}

#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
pub struct SubdeviceStatus {
    pub is_present: u8,
    pub is_audio_enabled: u8,
    pub is_charging: u8,
    pub battery: BatteryStatus,
    pub firmware_version: u16,
    pub mic_available: u8,
}

#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
pub struct DeviceStatusData {
    pub timestamp: u64,
    pub device_type: u32,
    pub uuid: [u8; 16],
    pub battery: BatteryStatus,
    pub left: SubdeviceStatus,
    pub right: SubdeviceStatus,
    pub battery_level_case: u8,
    pub is_case_open: u8,
    pub mic_disabled: u8,
    pub mute_required: u8,
    pub powered_externally: u8,
    pub charging_battery: u8,
}

const SR_GET_DEVICE_STATUS: u32 = 0x0A;
const SR_GET_SIDETONE: u32 = 0x66;
const SR_SET_SIDETONE: u32 = 0x67;
const SR_GET_MIC_MUTE: u32 = 0x68;
const SR_SET_MIC_MUTE: u32 = 0x69;
const SR_GET_EQ_PRESET: u32 = 0x96;
const SR_SET_EQ_PRESET: u32 = 0x97;
const SR_GET_EQ_BANDS: u32 = 0x98;
const SR_SET_EQ_BANDS: u32 = 0x99;
const SR_GET_EQ_NAME: u32 = 0x9A;

/// Band gains are stored as 4-bit signed values (-8..=7); keep a symmetric range.
pub const EQ_MIN: i8 = -6;
pub const EQ_MAX: i8 = 6;
const SR_SET_EQ_NAME: u32 = 0x9B;

/// The three "Audio Mode" slots (3..=5) are repurposed. `gains: None` = the
/// user-editable slot. `device_name` is written to the headset (shows on PS5).
pub struct Mode {
    pub slot: u32,
    pub device_name: &'static str,
    pub label: &'static str,
    pub gains: Option<[i8; 5]>,
    pub hint: &'static str,
}

pub const MODES: [Mode; 3] = [
    Mode { slot: 3, device_name: "Volume+", label: "Volume+", gains: Some([EQ_MAX; 5]),
           hint: "Volume+: todas as faixas no máximo. Pode distorcer." },
    Mode { slot: 5, device_name: "Music", label: "Música", gains: Some([4, 2, -1, 2, 4]),
           hint: "Música: graves e agudos realçados." },
    Mode { slot: 4, device_name: "Custom", label: "Personalizar", gains: None, hint: "" },
];
pub const CUSTOM_PRESET: u32 = 4;

pub fn mode(slot: u32) -> Option<&'static Mode> {
    MODES.iter().find(|m| m.slot == slot)
}

#[derive(Clone, Default, Debug)]
pub struct HeadsetSettings {
    pub name: String,
    pub preset: u32,
    pub names: [String; 6],
    pub gains: [[i8; 5]; 6],
    pub sidetone: u8, // 0..=15
    pub mic_muted: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum AudioCmd {
    Read,
    Preset(u32),
    Bands(u32, [i8; 5]),
    Sidetone(u8),
    MicMute(bool),
    /// Write a repurposed slot's name (and fixed curve, if any), then activate it.
    Mode(u32),
}
// Device types that are adapters (no battery).
const DT_ADAPTER_A: u32 = 1;
const DT_ADAPTER_B: u32 = 2;

pub struct Reading {
    pub name: String,
    pub level: u8,
    pub charging: bool,
}

pub struct PsLink {
    get_device_list: FnGetDeviceList,
    open_session: FnOpenSession,
    close_session: FnU32,
    exec: FnExec,
    manager: u32,
}

fn find_dll() -> Option<std::path::PathBuf> {
    let repo = std::path::Path::new(r"C:\Windows\System32\DriverStore\FileRepository");
    let mut best: Option<(std::time::SystemTime, std::path::PathBuf)> = None;
    for e in std::fs::read_dir(repo).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if !name.starts_with("sony_pslink_drv.inf_") { continue; }
        let dll = e.path().join("sony_pslink_api.dll");
        if let Ok(m) = std::fs::metadata(&dll) {
            let t = m.modified().unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().map_or(true, |(bt, _)| t > *bt) {
                best = Some((t, dll));
            }
        }
    }
    best.map(|(_, p)| p)
}

impl PsLink {
    pub fn load() -> Option<PsLink> {
        let path = find_dll()?;
        let w: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain(Some(0)).collect();
        unsafe {
            let m = LoadLibraryW(w.as_ptr());
            if m.is_null() { return None; }
            let sym = |n: &[u8]| { let p = GetProcAddress(m, n.as_ptr()); (!p.is_null()).then_some(p) };
            let create: FnU32Out = std::mem::transmute(sym(b"PSLINKAPI_CreateDeviceManager\0")?);
            let mut s = PsLink {
                get_device_list: std::mem::transmute(sym(b"PSLINKAPI_GetDeviceList\0")?),
                open_session: std::mem::transmute(sym(b"PSLINKAPI_OpenSession\0")?),
                close_session: std::mem::transmute(sym(b"PSLINKAPI_CloseSession\0")?),
                exec: std::mem::transmute(sym(b"PSLINKAPI_ExecServiceRequest\0")?),
                manager: 0,
            };
            if create(&mut s.manager) != 0 { return None; }
            Some(s)
        }
    }

    pub fn devices(&self) -> Vec<DeviceInfo> {
        let mut buf: Vec<DeviceInfo> = vec![unsafe { std::mem::zeroed() }; 16];
        let mut n = 0usize;
        let st = unsafe { (self.get_device_list)(self.manager, buf.as_mut_ptr(), buf.len(), &mut n) };
        if st != 0 { return Vec::new(); }
        buf.truncate(n.min(16));
        buf
    }

    pub fn status(&self, dev: &DeviceInfo) -> Result<DeviceStatusData, u32> {
        unsafe {
            let mut sess = 0u32;
            let st = (self.open_session)(&mut sess, dev.instance_id);
            if st != 0 { return Err(st); }
            let mut data = DeviceStatusData::default();
            let st = (self.exec)(sess, SR_GET_DEVICE_STATUS, &mut data as *mut _ as *mut c_void, std::mem::size_of::<DeviceStatusData>());
            (self.close_session)(sess);
            if st != 0 { Err(st) } else { Ok(data) }
        }
    }

    /// Raw service request on one device (opens and closes a session).
    pub fn request(&self, dev: &DeviceInfo, req: u32, buf: &mut [u8]) -> Result<(), u32> {
        unsafe {
            let mut sess = 0u32;
            let st = (self.open_session)(&mut sess, dev.instance_id);
            if st != 0 { return Err(st); }
            let st = (self.exec)(sess, req, buf.as_mut_ptr() as *mut c_void, buf.len());
            (self.close_session)(sess);
            if st != 0 { Err(st) } else { Ok(()) }
        }
    }

    /// First connected, non-adapter device (the headset).
    pub fn headset(&self) -> Option<DeviceInfo> {
        self.devices().into_iter().find(|d| {
            let dt = d.device_type;
            dt != DT_ADAPTER_A && dt != DT_ADAPTER_B && (d.is_connected_wirelessly != 0 || d.is_connected_via_usb != 0)
        })
    }

    /// Reads EQ (active preset, names and 5 bands of all 6 presets), sidetone and mic mute.
    pub fn read_settings(&self) -> Option<HeadsetSettings> {
        let dev = self.headset()?;
        let mut s = HeadsetSettings { name: name_of(&dev), ..Default::default() };
        let mut b4 = [0u8; 4];
        self.request(&dev, SR_GET_EQ_PRESET, &mut b4).ok()?;
        s.preset = u32::from_le_bytes(b4).min(5);
        for p in 0..6u32 {
            let mut b = [0u8; 9];
            b[..4].copy_from_slice(&p.to_le_bytes());
            if self.request(&dev, SR_GET_EQ_BANDS, &mut b).is_ok() {
                for i in 0..5 { s.gains[p as usize][i] = b[4 + i] as i8; }
            }
            let mut n = [0u8; 68];
            n[..4].copy_from_slice(&p.to_le_bytes());
            if self.request(&dev, SR_GET_EQ_NAME, &mut n).is_ok() {
                let end = n[4..].iter().position(|&c| c == 0).unwrap_or(64);
                s.names[p as usize] = String::from_utf8_lossy(&n[4..4 + end]).into_owned();
            }
        }
        let mut b1 = [0u8; 1];
        if self.request(&dev, SR_GET_SIDETONE, &mut b1).is_ok() { s.sidetone = b1[0] & 0x0F; }
        if self.request(&dev, SR_GET_MIC_MUTE, &mut b1).is_ok() { s.mic_muted = b1[0] != 0; }
        Some(s)
    }

    pub fn apply(&self, cmd: &AudioCmd) -> bool {
        let Some(dev) = self.headset() else { return false };
        match *cmd {
            AudioCmd::Read => true,
            AudioCmd::Preset(p) => self.request(&dev, SR_SET_EQ_PRESET, &mut p.min(5).to_le_bytes()).is_ok(),
            AudioCmd::Bands(p, g) => {
                let mut b = [0u8; 9];
                b[..4].copy_from_slice(&p.min(5).to_le_bytes());
                for i in 0..5 { b[4 + i] = g[i].clamp(EQ_MIN, EQ_MAX) as u8; }
                self.request(&dev, SR_SET_EQ_BANDS, &mut b).is_ok()
            }
            AudioCmd::Sidetone(v) => self.request(&dev, SR_SET_SIDETONE, &mut [v.min(15)]).is_ok(),
            AudioCmd::MicMute(m) => self.request(&dev, SR_SET_MIC_MUTE, &mut [m as u8]).is_ok(),
            AudioCmd::Mode(slot) => {
                let Some(m) = mode(slot) else { return self.apply(&AudioCmd::Preset(slot)) };
                let mut n = [0u8; 68];
                n[..4].copy_from_slice(&slot.to_le_bytes());
                n[4..4 + m.device_name.len()].copy_from_slice(m.device_name.as_bytes());
                let named = self.request(&dev, SR_SET_EQ_NAME, &mut n).is_ok();
                let curve = m.gains.map_or(true, |g| self.apply(&AudioCmd::Bands(slot, g)));
                named && curve && self.apply(&AudioCmd::Preset(slot))
            }
        }
    }

    /// Battery of every connected wireless PS Link device (headsets, earbuds...).
    pub fn readings(&self) -> Vec<Reading> {
        let mut out = Vec::new();
        for d in self.devices() {
            let dt = d.device_type;
            if dt == DT_ADAPTER_A || dt == DT_ADAPTER_B { continue; }
            if d.is_connected_wirelessly == 0 && d.is_connected_via_usb == 0 { continue; }
            if let Ok(s) = self.status(&d) {
                let b = s.battery;
                out.push(Reading {
                    name: name_of(&d),
                    level: b.level.min(100),
                    // 1 = charging, 2 = full but still on the cable.
                    charging: b.charge_state == 1 || b.charge_state == 2
                        || s.charging_battery != 0 || s.powered_externally != 0,
                });
            }
        }
        out
    }
}

pub fn name_of(d: &DeviceInfo) -> String {
    let raw = d.product_name;
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    let s = String::from_utf8_lossy(&raw[..end]).trim().to_string();
    if s.is_empty() { "PlayStation headset".into() } else { s }
}
