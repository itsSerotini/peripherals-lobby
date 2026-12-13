//! MonsGeek / Akko keyboards on RongYuan RY5088 firmware (FUN60 family),
//! protocol taken from the MonsGeek Driver v4 (Electron) sources.
//!
//! Vendor collection FFFF:0002, feature report id 0, 64-byte payload.
//! Commands: byte 0 = command, checksum "Bit7" -> byte 7 = 0xFF - sum(0..=6),
//! "Bit8" -> byte 8 = 0xFF - sum(0..=7).
//! Through the 2.4 GHz dongle every exchange is wrapped:
//!   F7 (status) until "can send" -> F6 0A (talk to keyboard) -> command
//!   -> F7 until "can read" -> FC -> GET_FEATURE.
#![allow(dead_code)]
use crate::hid::{self, Device};
use std::sync::Mutex;

/// One conversation at a time with the dongle (battery poll vs. settings page).
pub static BUS: Mutex<()> = Mutex::new(());

pub const CMD_SET_LEDPARAM: u8 = 0x07;
pub const CMD_GET_LEDPARAM: u8 = 0x87;
pub const CMD_SET_FN: u8 = 0x10;
pub const CMD_GET_FN: u8 = 0x90;
pub const CMD_GET_INFOR: u8 = 0x8F;

#[derive(Clone, Copy)]
pub enum Chk { Bit7, Bit8 }

/// F7 status from the dongle.
#[derive(Debug, Default, Clone, Copy)]
pub struct DongleStatus {
    pub can_read: bool,
    pub battery: u8,
    pub online: bool,
    pub can_send: bool,
    pub kind: u8,
}

pub struct Kb {
    dev: Device,
    dongle: bool,
    selected: bool,
}

fn sleep(ms: u32) { unsafe { hid::Sleep(ms) } }

impl Kb {
    /// Every reachable path to the keyboard (USB cable and/or 2.4 GHz dongle).
    pub fn open_all() -> Vec<Kb> {
        hid::enumerate(&[0x3151]).iter()
            .filter(|i| i.usage_page == 0xFFFF && i.usage == 0x0002 && i.feat_len >= 65)
            .filter_map(Kb::from_info)
            .collect()
    }

    /// Prefer the cable: it answers directly and never sleeps.
    pub fn open() -> Option<Kb> {
        let mut all = Kb::open_all();
        let i = all.iter().position(|k| !k.dongle).unwrap_or(0);
        (!all.is_empty()).then(|| all.swap_remove(i))
    }

    pub fn from_info(info: &hid::HidInfo) -> Option<Kb> {
        let dev = Device::open(info)?;
        let mut kb = Kb { dev, dongle: false, selected: false };
        // Only the dongle answers F7; a wired keyboard just echoes it.
        kb.dongle = kb.status().map_or(false, |s| s.kind != 0);
        Some(kb)
    }

    pub fn is_dongle(&self) -> bool { self.dongle }

    fn encode(cmd: &[u8], chk: Chk) -> Vec<u8> {
        let mut f = vec![0u8; 65]; // [0] = report id
        f[1..1 + cmd.len().min(64)].copy_from_slice(&cmd[..cmd.len().min(64)]);
        match chk {
            Chk::Bit7 => { let s = f[1..8].iter().fold(0u8, |a, b| a.wrapping_add(*b)); f[8] = 0xFF - s; }
            Chk::Bit8 => { let s = f[1..9].iter().fold(0u8, |a, b| a.wrapping_add(*b)); f[9] = 0xFF - s; }
        }
        f
    }

    /// Dongle-local request: send and poll until the reply replaces the echo.
    fn dongle_raw(&self, cmd: &[u8]) -> Option<Vec<u8>> {
        let f = Self::encode(cmd, Chk::Bit7);
        if !self.dev.set_feature_raw(&f) { return None; }
        for _ in 0..40 {
            sleep(10);
            let mut r = vec![0u8; 65];
            if self.dev.get_feature_raw(&mut r) && r[1] != cmd[0] { return Some(r[1..].to_vec()); }
        }
        None
    }

    pub fn status(&self) -> Option<DongleStatus> {
        let r = self.dongle_raw(&[0xF7])?;
        Some(DongleStatus { can_read: r[0] == 1, battery: r[1], online: r[3] == 0, can_send: r[5] == 1, kind: r[6] })
    }

    /// Wait (up to `ms`) until the keyboard is online and the dongle accepts a command.
    fn wait_send(&mut self, ms: u32) -> bool {
        if !self.dongle { return true; }
        let mut waited = 0;
        loop {
            if let Some(s) = self.status() {
                if s.can_send && s.online {
                    if !self.selected {
                        let mut v = vec![0u8; 65];
                        v[1] = 0xF6;
                        v[2] = 0x0A;
                        self.dev.set_feature_raw(&v);
                        sleep(10);
                        self.selected = true;
                    }
                    return true;
                }
            }
            if waited >= ms { return false; }
            sleep(100);
            waited += 100;
        }
    }

    /// True when the keyboard answers (always true when wired).
    pub fn online(&self) -> bool {
        !self.dongle || self.status().map_or(false, |s| s.online)
    }

    /// Wait up to `ms` for the keyboard to wake up.
    pub fn wait_online(&self, ms: u32) -> bool {
        let mut waited = 0;
        while !self.online() {
            if waited >= ms { return false; }
            sleep(200);
            waited += 200;
        }
        true
    }

    pub fn send(&mut self, cmd: &[u8], chk: Chk) -> bool {
        if !self.wait_send(3000) { return false; }
        self.dev.set_feature_raw(&Self::encode(cmd, chk))
    }

    /// Send a command and read its 64-byte reply.
    pub fn query(&mut self, cmd: &[u8]) -> Option<Vec<u8>> {
        if !self.send(cmd, Chk::Bit7) { return None; }
        if self.dongle {
            let mut ok = false;
            for _ in 0..20 {
                sleep(50);
                if self.status().map_or(false, |s| s.can_read) { ok = true; break; }
            }
            if !ok { return None; }
            let mut v = vec![0u8; 65];
            v[1] = 0xFC;
            self.dev.set_feature_raw(&v);
            sleep(10);
        } else {
            sleep(50);
        }
        let mut r = vec![0u8; 65];
        self.dev.get_feature_raw(&mut r).then(|| r[1..].to_vec())
    }

    // ---------------------------------------------------------- features

    pub fn device_id(&mut self) -> Option<u32> {
        let r = self.query(&[CMD_GET_INFOR])?;
        (r[0] == CMD_GET_INFOR).then(|| u32::from_le_bytes([r[1], r[2], r[3], r[4]]))
    }

    /// Whole Fn matrix of one layer (128 keys x 4 bytes). `os`: 0 = Windows.
    pub fn read_fn(&mut self, os: u8, layer: u8) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(512);
        for chunk in 0..8u8 {
            let r = self.query(&[CMD_GET_FN, os, layer, 0xFF, chunk])?;
            out.extend_from_slice(&r[..64]);
        }
        Some(out)
    }

    /// Change one key of an Fn layer.
    pub fn write_fn_key(&mut self, os: u8, layer: u8, index: u8, action: [u8; 4]) -> bool {
        let mut c = [0u8; 12];
        c[0] = CMD_SET_FN;
        c[1] = os;
        c[2] = layer;
        c[3] = index;
        c[8..12].copy_from_slice(&action);
        self.send(&c, Chk::Bit7)
    }

    /// The firmware keeps two Windows Fn layers; keep them identical.
    pub fn write_fn_both(&mut self, index: u8, action: [u8; 4]) -> bool {
        // The firmware commits each write to flash: give it time between packets.
        (0..2u8).all(|layer| { let r = self.write_fn_key(0, layer, index, action); sleep(150); r })
    }

    pub fn read_led(&mut self) -> Option<Led> {
        let r = self.query(&[CMD_GET_LEDPARAM])?;
        (r[0] == CMD_GET_LEDPARAM).then(|| Led { mode: r[1], speed_raw: r[2], bright: r[3], flags: r[4], rgb: [r[5], r[6], r[7]] })
    }

    pub fn write_led(&mut self, l: &Led) -> bool {
        let c = [CMD_SET_LEDPARAM, l.mode, l.speed_raw, l.bright, l.flags, l.rgb[0], l.rgb[1], l.rgb[2]];
        self.send(&c, Chk::Bit8)
    }
}

/// Settings-page requests, handled on their own thread.
#[derive(Clone, Debug)]
pub enum KbCmd { Read, SetFn(u8, [u8; 4]), SetFnMany(Vec<(u8, [u8; 4])>), SetLed(Led) }

/// What the settings thread reports back to the UI.
#[derive(Clone, Debug)]
pub enum KbEvent {
    /// Keyboard asleep: waiting for a key press.
    Asleep,
    Ready { fnmap: Vec<[u8; 4]>, led: Led },
    Saved,
    Failed,
}

/// Run one request. `notify` is called with intermediate events (e.g. Asleep).
pub fn handle(cmd: KbCmd, notify: &dyn Fn(KbEvent)) -> KbEvent {
    let _bus = BUS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut k) = Kb::open() else { return KbEvent::Failed };
    if !k.online() {
        notify(KbEvent::Asleep);
        if !k.wait_online(60_000) { return KbEvent::Failed; }
    }
    let is_write = !matches!(cmd, KbCmd::Read);
    let ev = run(&mut k, cmd);
    // Like the vendor driver (vendorSleep): let the keyboard finish saving.
    if is_write { sleep(1000); }
    ev
}

fn run(k: &mut Kb, cmd: KbCmd) -> KbEvent {
    match cmd {
        KbCmd::Read => {
            let (Some(m), Some(led)) = (k.read_fn(0, 0), k.read_led()) else { return KbEvent::Failed };
            KbEvent::Ready { fnmap: m.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect(), led }
        }
        KbCmd::SetFn(index, action) => {
            if k.write_fn_both(index, action) { KbEvent::Saved } else { KbEvent::Failed }
        }
        KbCmd::SetFnMany(list) => {
            let ok = list.iter().all(|&(index, action)| k.write_fn_both(index, action));
            if ok { KbEvent::Saved } else { KbEvent::Failed }
        }
        KbCmd::SetLed(l) => if k.write_led(&l) { KbEvent::Saved } else { KbEvent::Failed },
    }
}

/// LED parameters as stored by the keyboard.
/// speed_raw = 4 - speed (0..=4); flags = option << 4 | (8 = rainbow / 7 = colour).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Led {
    pub mode: u8,
    pub speed_raw: u8,
    pub bright: u8,
    pub flags: u8,
    pub rgb: [u8; 3],
}
