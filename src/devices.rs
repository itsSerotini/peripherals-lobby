//! Device detection + battery readers. Each scan returns every supported device
//! currently reachable; anything known but not returned is "disconnected".
use crate::hid::{self, Device, HidInfo};
use crate::pslink::PsLink;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Mouse, Keyboard, Headset, Gamepad }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Conn { Rf24, PsLink, Usb }

impl Kind {
    pub fn code(self) -> &'static str { match self { Kind::Mouse => "m", Kind::Keyboard => "k", Kind::Headset => "h", Kind::Gamepad => "g" } }
    pub fn from_code(s: &str) -> Kind { match s { "k" => Kind::Keyboard, "h" => Kind::Headset, "g" => Kind::Gamepad, _ => Kind::Mouse } }
}
impl Conn {
    pub fn code(self) -> &'static str { match self { Conn::Rf24 => "r", Conn::PsLink => "p", Conn::Usb => "u" } }
    pub fn from_code(s: &str) -> Conn { match s { "p" => Conn::PsLink, "u" => Conn::Usb, _ => Conn::Rf24 } }
}

pub enum Poll {
    /// Receiver present but the device did not answer (asleep / off).
    NoData,
    Value { level: u8, charging: bool },
    /// Plugged in by cable (charging); the level is only known if the cable reports it.
    Usb { level: Option<u8> },
}

pub struct Found {
    pub key: String,
    pub name: Option<String>, // None = keep the stored name
    pub default_name: String,
    pub kind: Kind,
    pub conn: Conn,
    pub poll: Poll,
}

/// Vendor ids we know how to talk to (keeps enumeration cheap).
const VIDS: [u16; 4] = [0x04F3, 0x3151, 0x249A, crate::u2::VID];

pub fn scan(ps: &mut Option<PsLink>) -> Vec<Found> {
    let all = hid::enumerate(&VIDS);
    let mut out = Vec::new();
    playstation(ps, &mut out);
    monsgeek(&all, &mut out);
    xctech(&all, &mut out);
    ultimate(&all, &mut out);
    solakaka(&all, &mut out); // slowest (passive, up to 7 s) — last
    out
}

/// Solakaka E9 Pro: receiver 04F3:E9AF, or the mouse itself on the cable
/// (04F3:E9AE). Both push report 0x04 on usage page 0x000A about every 5 s:
/// `04 <linked> 02 <mode> <level> <charging> ...`. On the receiver `linked` is
/// 0 while the mouse isn't talking to it (cable, off, asleep): its level is stale.
pub const E9_RECEIVER: u16 = 0xE9AF;
pub const E9_WIRED: u16 = 0xE9AE;

fn read_e9_report(info: &HidInfo) -> Option<Vec<u8>> {
    let dev = Device::open(info)?;
    let end = Instant::now() + Duration::from_secs(7);
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        let r = dev.read(left.as_millis() as u32)?;
        if r.len() > 5 && r[0] == 0x04 && r[4] <= 100 { return Some(r); }
    }
    None
}

fn solakaka(all: &[HidInfo], out: &mut Vec<Found>) {
    let find = |pid: u16| all.iter().find(|i| i.vid == 0x04F3 && i.pid == pid && i.usage_page == 0x000A && i.in_len >= 8);
    let (conn, poll) = if find(E9_WIRED).is_some() {
        // On the cable the level is inflated by the charging voltage (it reads ~99%
        // whatever the charge), so it is not reported; only "charging".
        (Conn::Usb, Poll::Usb { level: None })
    } else if let Some(info) = find(E9_RECEIVER) {
        let poll = match read_e9_report(info) {
            Some(r) if r[1] != 0 => Poll::Value { level: r[4], charging: r[5] != 0 },
            _ => Poll::NoData,
        };
        (Conn::Rf24, poll)
    } else {
        return;
    };
    out.push(Found {
        key: "rx:04F3:E9AF".into(), name: None,
        default_name: "Solakaka E9 Pro".into(), kind: Kind::Mouse, conn, poll,
    });
}

/// MonsGeek / Akko keyboards (VID 3151, any PID: it changes between modes).
/// Feature report on FFFF:0002: send `F7` (bytes 1..=8 sum to 0xFF), then
/// GET_FEATURE returns `00 00 <level> ...`.
/// The keyboard can be reachable through its 2.4 GHz dongle and/or the USB
/// cable. Over the cable it answers directly but has no battery query, so it is
/// reported as charging (the panel keeps the last level read over 2.4 GHz).
fn monsgeek(all: &[HidInfo], out: &mut Vec<Found>) {
    if !all.iter().any(|i| i.vid == 0x3151 && i.usage_page == 0xFFFF && i.usage == 0x0002 && i.feat_len >= 65) { return; }
    let _bus = crate::kb::BUS.lock().unwrap_or_else(|e| e.into_inner());
    let paths = crate::kb::Kb::open_all();
    if paths.is_empty() { return; }
    let wired = paths.iter().any(|k| !k.is_dongle());
    let mut poll = Poll::NoData;
    if wired {
        poll = Poll::Usb { level: None };
    } else if let Some(s) = paths.iter().find_map(|k| k.status()) {
        if (1..=100).contains(&s.battery) {
            poll = Poll::Value { level: s.battery, charging: false };
        }
    }
    out.push(Found {
        key: "rx:3151".into(), name: None,
        default_name: "MonsGeek FUN60".into(), kind: Kind::Keyboard,
        conn: if wired { Conn::Usb } else { Conn::Rf24 }, poll,
    });
}

/// XCTECH receivers (249A:5C2F — Delux M500, AJAZZ, MEETION, Red Square...).
/// Output report `00 10` (device info); reply payload (after report id):
/// `10 <status> 01 <len> <model x4> .. [12]=charge(1 charging,2 full) [13]=level .. [31]=sum(4..=30)`
/// status 2 = mouse away (disconnected).
fn xctech(all: &[HidInfo], out: &mut Vec<Found>) {
    for info in all.iter().filter(|i| i.vid == 0x249A && i.in_len == 33 && i.out_len == 33) {
        let key = format!("rx:{:04X}:{:04X}", info.vid, info.pid);
        let mut poll = Poll::NoData;
        let mut name = None;
        let mut away = false;
        if let Some(dev) = Device::open(info) {
            'outer: for _ in 0..3 {
                if !dev.write(&[0x00, 0x10]) { continue; }
                let end = Instant::now() + Duration::from_millis(600);
                while let Some(left) = end.checked_duration_since(Instant::now()) {
                    let Some(r) = dev.read(left.as_millis() as u32) else { break };
                    if r.len() < 33 || r[1] != 0x10 { continue; }
                    let p = &r[1..];
                    if p[1] == 2 { away = true; break 'outer; }
                    let sum = p[4..31].iter().fold(0u8, |a, b| a.wrapping_add(*b));
                    if p[1] != 0 || p[3] == 0 || sum != p[31] || p[13] > 100 { continue; }
                    let model: String = p[4..8].iter().filter(|c| c.is_ascii_graphic()).map(|&c| c as char).collect();
                    if !model.is_empty() { name = Some(format!("Mouse {model}")); }
                    poll = Poll::Value { level: p[13], charging: p[12] == 1 };
                    break 'outer;
                }
            }
        }
        if away { continue; } // receiver says the mouse is gone
        out.push(Found { key, name, default_name: "Mouse 2.4 GHz".into(), kind: Kind::Mouse, conn: Conn::Rf24, poll });
    }
}

/// PlayStation Link devices (PULSE Elite...) via Sony's driver API. Only
/// devices actually connected to the adapter are returned.
fn playstation(ps: &mut Option<PsLink>, out: &mut Vec<Found>) {
    if ps.is_none() {
        *ps = PsLink::load();
    }
    let Some(p) = ps.as_ref() else { return };
    for r in p.readings() {
        out.push(Found {
            key: format!("pslink:{}", r.name),
            name: Some(r.name.clone()),
            default_name: r.name,
            kind: Kind::Headset,
            conn: Conn::PsLink,
            poll: Poll::Value { level: r.level, charging: r.charging },
        });
    }
}

/// 8BitDo Ultimate controller (see u2.rs): present as the XInput pad
/// (2DC8:3106) or, while a settings session runs, as 2DC8:3012. Battery comes
/// from XInput ("wired" on the cable).
pub const U2_KEY: &str = "pad:2DC8:3106";

fn ultimate(all: &[HidInfo], out: &mut Vec<Found>) {
    let Some(pid) = crate::u2::present(all) else { return };
    // No XInput battery query here: the scan runs on every device change
    // (also while the receiver is still starting) and the user saw the
    // receiver's driver fail after it; until that is ruled out, the scan only
    // looks at the HID list and never talks to the controller.
    let _ = pid;
    let (conn, poll) = (Conn::Rf24, Poll::NoData);
    out.push(Found {
        key: U2_KEY.into(), name: None,
        default_name: "8BitDo Ultimate".into(), kind: Kind::Gamepad, conn, poll,
    });
}
