//! 8BitDo Ultimate controller (2.4 GHz / Bluetooth model, "Ultimate wireless
//! Controller for PC"). Protocol captured with tools/hidspy from 8BitDo
//! Ultimate Software 2.16 (`D:\Software 8bitdo`), see `Ultimate2_4Advance`.
//!
//! Normal mode: XInput gamepad (2DC8:3106). Settings live in a vendor HID mode
//! (2DC8:3012) the controller only enters after a "knock" of tiny XInput
//! rumble values; while in it the controller does not work as a gamepad, so
//! every exchange is a short session: knock -> 3012 -> read/write -> exit.
//!
//! Output report 0x81 (64 bytes), replies in input report 0x02:
//! - `81 05 00 21 01` info -> `02 22 CC 00 00 00 <pid lo> <pid hi> <ver>`
//! - `81 11 04 07 00 00` begin, `81 11 04 07 00 01` end (then `81 05 00 51 02`
//!   switches back to XInput; the controller re-enumerates as 3106)
//! - `81 <0x11+n> 04 <op> 00 00 00 <n> 00 00 00 <total:u32> <offset:u32> [data]`
//!   op 02 = read n bytes, 01 = write n bytes (n <= 45). Reply
//!   `02 04 04 00 <op> 00 <n> 00 00 00 <total:u32> <offset:u32> <data...>` (data at 18).
//! - `81 11 04 06 00 15` commit (saves to flash) -> `02 04 04 00 06`.
//!
//! The config record is 0x674 bytes (`custom_config_record_t`, 3 profiles).
//! The firmware does not check `crc_value` (it stores a save counter there).
#![allow(dead_code)]
use crate::hid::{self, Device, HidInfo};
use std::time::{Duration, Instant};

pub const VID: u16 = 0x2DC8;
/// XInput mode ("8BitDo Ultimate wireless Controller for PC").
pub const PID_XINPUT: u16 = 0x3106;
/// Vendor config mode.
pub const PID_CONFIG: u16 = 0x3012;
/// Config mode reached through the 2.4 GHz receiver ("RR"); the vendor app
/// treats it exactly like 3012 (`findUltimateDevice`: PID_Ultimate2_4RR).
pub const PID_CONFIG_RR: u16 = 0x3013;

pub fn is_config(pid: u16) -> bool { pid == PID_CONFIG || pid == PID_CONFIG_RR }

pub const CFG_LEN: usize = 0x674;
const CHUNK: usize = 0x2D;
/// Marks a profile section as valid (unused profiles are all 0xFF).
pub const FLAG: u32 = 0x2020_0911;

// Offsets inside the record (profile `s` = 0..3).
const O_CUR_SLOT: usize = 18;
fn o_rumble(s: usize) -> usize { 116 + 12 * s } // flag u32, f32 left, f32 right
fn o_joy(s: usize) -> usize { 152 + 8 * s } // flag u32, (start,end) left, (start,end) right; 0..=128
fn o_trig(s: usize) -> usize { 176 + 8 * s } // flag u32, (start,end) LT, (start,end) RT; 0..=255
fn o_feat(s: usize) -> usize { 200 + 8 * s } // flag u32, feature bits u32
fn o_map(s: usize) -> usize { 224 + 84 * s } // flag u32, 20 x u32 (output bitmask per input)
fn o_macro(s: usize) -> usize { 476 + 392 * s }

pub const STICK_MAX: u8 = 128;
pub const TRIG_MAX: u8 = 255;
pub const RUMBLE_STEPS: u8 = 5;

/// Physical inputs, in record order (`MAP_KEY_E`, then the two back paddles).
pub const INPUTS: [&str; 20] = [
    "A", "B", "X", "Y", "LB", "RB", "LT", "RT", "L3", "R3",
    "View", "Menu", "★", "Home", "↑", "↓", "←", "→", "P1", "P2",
];

/// Outputs a button can be mapped to (label, bit). Bit 0 = no output.
pub const OUTPUTS: [(&str, u32); 19] = [
    ("A", 0x2000), ("B", 0x1000), ("X", 0x10), ("Y", 0x20),
    ("LB", 0x400), ("RB", 0x800), ("LT", 0x4000), ("RT", 0x8000),
    ("L3", 0x2), ("R3", 0x4), ("View", 0x8), ("Menu", 0x1),
    ("★", 0x10000), ("Home", 0x20000),
    ("↑", 0x200), ("↓", 0x100), ("←", 0x80), ("→", 0x40),
    ("—", 0),
];

/// Factory mapping of input `i` (each button outputs itself; paddles unset).
pub fn default_output(i: usize) -> u32 {
    if i < 18 { OUTPUTS[i].1 } else { 0 }
}

pub fn output_label(bits: u32) -> String {
    if bits == 0 { return "—".into(); }
    let names: Vec<&str> = OUTPUTS.iter().filter(|o| o.1 != 0 && bits & o.1 == o.1).map(|o| o.0).collect();
    if names.is_empty() { format!("0x{bits:X}") } else { names.join("+") }
}

#[derive(Clone)]
pub struct Config {
    pub raw: Vec<u8>,
}

impl Config {
    fn u32(&self, o: usize) -> u32 { u32::from_le_bytes(self.raw[o..o + 4].try_into().unwrap()) }
    fn set_u32(&mut self, o: usize, v: u32) { self.raw[o..o + 4].copy_from_slice(&v.to_le_bytes()); }
    fn f32(&self, o: usize) -> f32 { f32::from_bits(self.u32(o)) }

    /// Profile being edited: the active one if valid, else profile 1.
    pub fn slot(&self) -> usize {
        let s = u16::from_le_bytes([self.raw[O_CUR_SLOT], self.raw[O_CUR_SLOT + 1]]) as usize;
        if s < 3 && self.u32(o_map(s)) == FLAG { s } else { 0 }
    }

    pub fn key(&self, s: usize, i: usize) -> u32 { self.u32(o_map(s) + 4 + 4 * i) }
    pub fn set_key(&mut self, s: usize, i: usize, bits: u32) {
        self.set_u32(o_map(s), FLAG);
        self.set_u32(o_map(s) + 4 + 4 * i, bits);
    }

    /// (start, end) of a trigger (0 = LT, 1 = RT), 0..=255.
    pub fn trigger(&self, s: usize, side: usize) -> (u8, u8) {
        let o = o_trig(s) + 4 + 2 * side;
        (self.raw[o], self.raw[o + 1])
    }
    pub fn set_trigger(&mut self, s: usize, side: usize, v: (u8, u8)) {
        self.set_u32(o_trig(s), FLAG);
        let o = o_trig(s) + 4 + 2 * side;
        self.raw[o] = v.0;
        self.raw[o + 1] = v.1;
    }

    /// (start, end) of a stick (0 = left, 1 = right), 0..=128.
    pub fn stick(&self, s: usize, side: usize) -> (u8, u8) {
        let o = o_joy(s) + 4 + 2 * side;
        (self.raw[o].min(STICK_MAX), self.raw[o + 1].min(STICK_MAX))
    }
    pub fn set_stick(&mut self, s: usize, side: usize, v: (u8, u8)) {
        self.set_u32(o_joy(s), FLAG);
        let o = o_joy(s) + 4 + 2 * side;
        self.raw[o] = v.0.min(STICK_MAX);
        self.raw[o + 1] = v.1.min(STICK_MAX);
    }

    /// Rumble strength 0..=5 of each motor (stored as a 0..1 float).
    pub fn rumble(&self, s: usize, side: usize) -> u8 {
        let f = self.f32(o_rumble(s) + 4 + 4 * side);
        if f.is_finite() { (f.clamp(0.0, 1.0) * RUMBLE_STEPS as f32).round() as u8 } else { RUMBLE_STEPS }
    }
    pub fn set_rumble(&mut self, s: usize, side: usize, level: u8) {
        self.set_u32(o_rumble(s), FLAG);
        let f = level.min(RUMBLE_STEPS) as f32 / RUMBLE_STEPS as f32;
        self.set_u32(o_rumble(s) + 4 + 4 * side, f.to_bits());
    }

    /// Factory values for the editable parts of profile `s`.
    pub fn reset_slot(&mut self, s: usize) {
        for i in 0..20 { self.set_key(s, i, default_output(i)); }
        for side in 0..2 {
            self.set_trigger(s, side, (0, TRIG_MAX));
            self.set_stick(s, side, (0, STICK_MAX));
            self.set_rumble(s, side, RUMBLE_STEPS);
        }
    }
}

// ---------------------------------------------------------------- XInput

#[repr(C)]
#[derive(Default)]
struct XState { packet: u32, buttons: u16, lt: u8, rt: u8, lx: i16, ly: i16, rx: i16, ry: i16 }

#[repr(C)]
struct XVibration { left: u16, right: u16 }

#[repr(C)]
#[derive(Default)]
struct XBattery { kind: u8, level: u8 }

#[link(name = "xinput")]
extern "system" {
    fn XInputGetState(i: u32, s: *mut XState) -> u32;
    fn XInputSetState(i: u32, v: *mut XVibration) -> u32;
    fn XInputGetBatteryInformation(i: u32, dev: u8, b: *mut XBattery) -> u32;
}

fn xinput_slots() -> Vec<u32> {
    (0..4).filter(|&i| {
        let mut s = XState::default();
        unsafe { XInputGetState(i, &mut s) == 0 }
    }).collect()
}

fn sleep(ms: u32) { unsafe { hid::Sleep(ms) } }

/// Rumble pattern that switches the controller into config mode (sent three
/// times, as the vendor app does). The values are tiny: barely felt, and
/// ignored by other controllers.
fn knock(slot: u32) {
    const SEQ: [(u16, u16); 7] = [(0, 0), (0, 0), (393, 0), (0, 393), (393, 393), (1441, 393), (0, 0)];
    for _ in 0..3 {
        for (l, r) in SEQ {
            let mut v = XVibration { left: l, right: r };
            unsafe { XInputSetState(slot, &mut v) };
            sleep(15);
        }
        sleep(300);
    }
}

/// Knock every connected XInput pad (only 8BitDo pads react).
pub fn knock_all() {
    for s in xinput_slots() { knock(s); }
}

pub enum Battery {
    Wired,
    Level(u8),
    Unknown,
}

/// Battery as reported by XInput. With several XInput pads connected the slot
/// can't be tied to this controller, so only a lone pad is trusted.
pub fn battery() -> Battery {
    let slots = xinput_slots();
    if slots.len() != 1 { return Battery::Unknown; }
    let mut b = XBattery::default();
    if unsafe { XInputGetBatteryInformation(slots[0], 0, &mut b) } != 0 { return Battery::Unknown; }
    match b.kind {
        1 => Battery::Wired,
        2 | 3 => Battery::Level(match b.level { 0 => 5, 1 => 30, 2 => 65, _ => 100 }),
        _ => Battery::Unknown,
    }
}

// ---------------------------------------------------------------- HID session

/// Which mode the controller is currently enumerated in, if present.
pub fn present(all: &[HidInfo]) -> Option<u16> {
    all.iter().find(|i| i.vid == VID && (i.pid == PID_XINPUT || is_config(i.pid))).map(|i| i.pid)
}

fn config_iface() -> Option<HidInfo> {
    hid::enumerate(&[VID]).into_iter().find(|i| is_config(i.pid) && i.out_len >= 64 && i.in_len >= 19)
}

pub struct Session {
    dev: Device,
}

fn cmd(head: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; 64];
    b[..head.len()].copy_from_slice(head);
    b
}

fn xfer_head(op: u8, n: usize, off: usize) -> Vec<u8> {
    let total = (CFG_LEN as u32).to_le_bytes();
    let o = (off as u32).to_le_bytes();
    vec![0x81, 0x11 + n as u8, 0x04, op, 0, 0, 0, n as u8, 0, 0, 0,
        total[0], total[1], total[2], total[3], o[0], o[1], o[2], o[3]]
}

impl Session {
    /// Put the controller in config mode (if needed) and open it.
    pub fn open() -> Option<Session> {
        let info = match config_iface() {
            Some(i) => i,
            None => {
                let slots = xinput_slots();
                if slots.is_empty() { return None; }
                for s in slots { knock(s); }
                let end = Instant::now() + Duration::from_secs(6);
                loop {
                    if let Some(i) = config_iface() { break i; }
                    if Instant::now() > end { return None; }
                    sleep(200);
                }
            }
        };
        sleep(300); // let the new interface settle
        let dev = Device::open(&info)?;
        let s = Session { dev };
        s.request(&cmd(&[0x81, 0x11, 0x04, 0x07, 0x00, 0x00]), |r| r[1] == 0x04 && r[4] == 0x07, 300);
        Some(s)
    }

    /// Write `c` and wait for the reply matching `ok` (input report 0x02).
    fn request(&self, c: &[u8], ok: impl Fn(&[u8]) -> bool, ms: u64) -> Option<Vec<u8>> {
        for _ in 0..3 {
            if !self.dev.write(c) { continue; }
            let end = Instant::now() + Duration::from_millis(ms);
            while let Some(left) = end.checked_duration_since(Instant::now()) {
                let Some(r) = self.dev.read(left.as_millis().max(1) as u32) else { break };
                if r.len() >= 8 && r[0] == 0x02 && ok(&r) { return Some(r); }
            }
        }
        None
    }

    pub fn info(&self) -> Option<(u16, u8)> {
        let r = self.request(&cmd(&[0x81, 0x05, 0x00, 0x21, 0x01]), |r| r[1] == 0x22, 500)?;
        Some((u16::from_le_bytes([r[6], r[7]]), r[8]))
    }

    pub fn read_config(&self) -> Option<Config> {
        let mut raw = vec![0u8; CFG_LEN];
        let mut off = 0;
        while off < CFG_LEN {
            let n = CHUNK.min(CFG_LEN - off);
            let want = off as u32;
            let r = self.request(&cmd(&xfer_head(0x02, n, off)),
                |r| r.len() >= 18 + n && r[1] == 0x04 && r[4] == 0x02 && u32::from_le_bytes(r[14..18].try_into().unwrap()) == want, 500)?;
            raw[off..off + n].copy_from_slice(&r[18..18 + n]);
            off += n;
        }
        Some(Config { raw })
    }

    pub fn write_config(&self, c: &Config) -> bool {
        let mut off = 0;
        while off < CFG_LEN {
            let n = CHUNK.min(CFG_LEN - off);
            let mut b = xfer_head(0x01, n, off);
            b.extend_from_slice(&c.raw[off..off + n]);
            let want = off as u32;
            let ok = self.request(&cmd(&b),
                |r| r.len() >= 18 && r[1] == 0x04 && r[4] == 0x01 && u32::from_le_bytes(r[14..18].try_into().unwrap()) == want, 500);
            if ok.is_none() { return false; }
            off += n;
        }
        self.request(&cmd(&[0x81, 0x11, 0x04, 0x06, 0x00, 0x15]), |r| r[1] == 0x04 && r[4] == 0x06, 1500).is_some()
    }

    /// Leave config mode: the controller goes back to XInput.
    pub fn close(self) {
        self.dev.write(&cmd(&[0x81, 0x11, 0x04, 0x07, 0x00, 0x01]));
        sleep(15);
        self.dev.write(&cmd(&[0x81, 0x05, 0x00, 0x51, 0x02]));
        drop(self.dev);
        // Wait for the gamepad to come back so the next session (or game) finds it.
        let end = Instant::now() + Duration::from_secs(4);
        while Instant::now() < end && config_iface().is_some() { sleep(200); }
    }
}

// ---------------------------------------------------------------- settings thread API

pub enum U2Cmd {
    Read,
    Write(Config),
}

pub enum U2Event {
    Ready(Config),
    Saved,
    Failed,
    NotFound,
}

/// One whole session per command (the controller is not a gamepad meanwhile).
pub fn handle(cmd: U2Cmd) -> U2Event {
    let Some(s) = Session::open() else { return U2Event::NotFound };
    let ev = match cmd {
        U2Cmd::Read => match s.read_config() { Some(c) => U2Event::Ready(c), None => U2Event::Failed },
        U2Cmd::Write(c) => if s.write_config(&c) { U2Event::Saved } else { U2Event::Failed },
    };
    s.close();
    ev
}
