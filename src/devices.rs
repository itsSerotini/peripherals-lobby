//! Device detection + battery readers. Each scan returns every supported device
//! currently reachable; anything known but not returned is "disconnected".
use crate::hid::{self, Device, HidInfo};
use crate::pslink::PsLink;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Mouse, Keyboard, Headset }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Conn { Rf24, PsLink }

impl Kind {
    pub fn code(self) -> &'static str { match self { Kind::Mouse => "m", Kind::Keyboard => "k", Kind::Headset => "h" } }
    pub fn from_code(s: &str) -> Kind { match s { "k" => Kind::Keyboard, "h" => Kind::Headset, _ => Kind::Mouse } }
}
impl Conn {
    pub fn code(self) -> &'static str { match self { Conn::Rf24 => "r", Conn::PsLink => "p" } }
    pub fn from_code(s: &str) -> Conn { if s == "p" { Conn::PsLink } else { Conn::Rf24 } }
}

pub enum Poll {
    /// Receiver present but the device did not answer (asleep / off).
    NoData,
    Value { level: u8, charging: bool },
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
const VIDS: [u16; 3] = [0x04F3, 0x3151, 0x249A];

pub fn scan(ps: &mut Option<PsLink>) -> Vec<Found> {
    let all = hid::enumerate(&VIDS);
    let mut out = Vec::new();
    playstation(ps, &mut out);
    monsgeek(&all, &mut out);
    xctech(&all, &mut out);
    solakaka(&all, &mut out); // slowest (passive, up to 7 s) — last
    out
}

/// Solakaka E9 Pro (receiver 04F3:E9AF). The receiver pushes report 0x04 on
/// usage page 0x000A about every 5 s: `04 01 02 12 <level> <charging> ...`
fn solakaka(all: &[HidInfo], out: &mut Vec<Found>) {
    let Some(info) = all.iter().find(|i| i.vid == 0x04F3 && i.usage_page == 0x000A && i.in_len >= 8) else { return };
    let mut poll = Poll::NoData;
    if let Some(dev) = Device::open(info) {
        let end = Instant::now() + Duration::from_secs(7);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            let Some(r) = dev.read(left.as_millis() as u32) else { break };
            if r.len() > 5 && r[0] == 0x04 && r[4] <= 100 {
                poll = Poll::Value { level: r[4], charging: r[5] != 0 };
                break;
            }
        }
    }
    out.push(Found {
        key: format!("rx:{:04X}:{:04X}", info.vid, info.pid), name: None,
        default_name: "Solakaka E9 Pro".into(), kind: Kind::Mouse, conn: Conn::Rf24, poll,
    });
}

/// MonsGeek / Akko keyboards (VID 3151, any PID: it changes between modes).
/// Feature report on FFFF:0002: send `F7` (bytes 1..=8 sum to 0xFF), then
/// GET_FEATURE returns `00 00 <level> ...`.
fn monsgeek(all: &[HidInfo], out: &mut Vec<Found>) {
    let Some(info) = all.iter().find(|i| i.vid == 0x3151 && i.usage_page == 0xFFFF && i.usage == 0x0002 && i.feat_len >= 9) else { return };
    let _bus = crate::kb::BUS.lock().unwrap_or_else(|e| e.into_inner());
    let mut poll = Poll::NoData;
    if let Some(dev) = Device::open(info) {
        let mut frame = vec![0u8; info.feat_len as usize];
        frame[1] = 0xF7;
        frame[8] = 0xFF - 0xF7;
        for _ in 0..2 {
            if dev.set_feature(&frame) {
                unsafe { hid::Sleep(60) };
                if let Some(b) = dev.get_feature(0) {
                    if b.len() > 2 && (1..=100).contains(&b[2]) {
                        poll = Poll::Value { level: b[2], charging: false };
                        break;
                    }
                }
            }
            unsafe { hid::Sleep(150) };
        }
    }
    out.push(Found {
        key: "rx:3151".into(), name: None,
        default_name: "MonsGeek FUN60".into(), kind: Kind::Keyboard, conn: Conn::Rf24, poll,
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
