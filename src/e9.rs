//! Solakaka E9 Pro settings (receiver 04F3:E9AF), protocol learned by
//! capturing the vendor app (tools/hidspy/e9pro-capture.log).
//!
//! Feature report id 06, 32 bytes, on the receiver's usage-page 0x000A collection:
//!   06 <cmd> <seq> <sub> <sum> <payload...>   sum = all other bytes, mod 256
//! The receiver acks with GET_FEATURE 06 -> `06 01`.
//! The mouse can't report its settings back, so the last values we wrote are
//! kept in the registry (seeded with the ones read from the vendor app).
use crate::hid::{self, Device};
use std::sync::atomic::{AtomicU8, Ordering};

const CMD_DPI: u8 = 0x02;
const CMD_POLL: u8 = 0x04;
const CMD_LOD: u8 = 0x05;
const CMD_POWER: u8 = 0x07;
const CMD_SENSOR: u8 = 0x08;
const CMD_LED: u8 = 0x06;

/// (label, effect code). Payload: 00 <code> 42 00 <R> <G> <B>; the colour is
/// used by the "fixed" effect (0x11).
pub const LED_MODES: [(&str, u8); 11] = [
    ("Desligado", 0x00), ("Fixo", 0x11), ("Espectro", 0x01), ("Respiração em cadeia", 0x02),
    ("Fluxo colorido", 0x03), ("Respiração", 0x04), ("Onda", 0x05), ("Chuva de meteoros", 0x06),
    ("Sobreposição", 0x07), ("Estrelas", 0x08), ("Explosão", 0x09),
];
pub const LED_FIXED: u8 = 0x11;
pub const LED_COLORS: [u32; 8] = [0xFF0000, 0xFF7A00, 0xFFD000, 0x00FF00, 0x00FFFF, 0x0050FF, 0xA000FF, 0xFFFFFF];

pub const LEVELS: usize = 6;
pub const DPI_MIN: u16 = 100;
pub const DPI_MAX: u16 = 12800; // keep within one byte (code 255)
pub const DPI_STEP: u16 = 50;
pub const SLEEP_MIN: u8 = 1;
pub const SLEEP_MAX: u8 = 30;

/// (label, Hz code). 125/1000/2000/4000/8000 were captured; 250/500 follow
/// the same USB-interval pattern (8, 4, 2, 1).
pub const POLLING: [(&str, u8); 7] = [
    ("125", 0x08), ("250", 0x04), ("500", 0x02), ("1000", 0x01),
    ("2000", 0x11), ("4000", 0x12), ("8000", 0x14),
];

#[derive(Clone, Debug, PartialEq)]
pub struct E9Settings {
    pub dpi: [u16; LEVELS],
    pub active: u8,
    pub mask: u8,
    pub polling: u8,
    pub lod_mm: u8,
    pub angle_snap: bool,
    pub motion_sync: bool,
    pub ripple: bool,
    pub sleep_min: u8,
    pub wake_on_move: bool,
    pub light_off_moving: bool,
    pub led_mode: u8,
    pub led_rgb: u32,
}

impl Default for E9Settings {
    /// Values read from the vendor app on 2026-12-13.
    fn default() -> Self {
        E9Settings {
            dpi: [800, 1200, 1600, 2400, 3200, 6400], active: 2, mask: 0x3F, polling: 0x12,
            lod_mm: 2, angle_snap: false, motion_sync: true, ripple: false,
            sleep_min: 20, wake_on_move: true, light_off_moving: true,
            led_mode: 0x00, led_rgb: 0x00FFFF,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Part { Dpi, Polling, Lod, Sensor, Power, Led }

const REG_KEY: &str = r"Software\PeripheralsLobby";

impl E9Settings {
    pub fn load() -> E9Settings {
        let mut s = E9Settings::default();
        let Some(txt) = crate::win::reg_get_string(REG_KEY, "E9Pro") else { return s };
        let v: Vec<u32> = txt.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if v.len() < 16 { return s; }
        for i in 0..LEVELS { s.dpi[i] = (v[i].min(u16::MAX as u32) as u16).clamp(DPI_MIN, DPI_MAX); }
        s.active = (v[6] as u8).min(LEVELS as u8 - 1);
        s.mask = v[7] as u8;
        s.polling = v[8] as u8;
        s.lod_mm = (v[9] as u8).clamp(1, 2);
        s.angle_snap = v[10] != 0;
        s.motion_sync = v[11] != 0;
        s.ripple = v[12] != 0;
        s.sleep_min = (v[13] as u8).clamp(SLEEP_MIN, SLEEP_MAX);
        s.wake_on_move = v[14] != 0;
        s.light_off_moving = v[15] != 0;
        if v.len() >= 18 {
            s.led_mode = v[16] as u8;
            s.led_rgb = v[17] & 0xFF_FFFF;
        }
        s
    }

    pub fn save(&self) {
        let d = self.dpi.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
        let txt = format!("{d},{},{},{},{},{},{},{},{},{},{},{},{}", self.active, self.mask, self.polling, self.lod_mm,
            self.angle_snap as u8, self.motion_sync as u8, self.ripple as u8, self.sleep_min,
            self.wake_on_move as u8, self.light_off_moving as u8, self.led_mode, self.led_rgb);
        crate::win::reg_set_string(REG_KEY, "E9Pro", &txt);
    }

    fn dpi_code(dpi: u16) -> u8 {
        ((dpi.clamp(DPI_MIN, DPI_MAX) / DPI_STEP) - 1) as u8
    }

    /// Frames (cmd, sub, payload) for one part of the settings.
    fn frames(&self, part: Part) -> Vec<(u8, u8, Vec<u8>)> {
        match part {
            Part::Dpi => {
                let mut p = vec![self.active, self.mask];
                for d in self.dpi { p.push(Self::dpi_code(d)); p.push(0); }
                // Sent twice by the vendor app (sub 02 and 12: X and Y axes).
                vec![(CMD_DPI, 0x02, p.clone()), (CMD_DPI, 0x12, p)]
            }
            Part::Polling => vec![(CMD_POLL, 0x01, vec![self.polling])],
            Part::Lod => vec![(CMD_LOD, 0x01, vec![self.lod_mm])],
            Part::Sensor => vec![(CMD_SENSOR, 0x01, vec![self.angle_snap as u8, self.motion_sync as u8, self.ripple as u8])],
            Part::Power => vec![(CMD_POWER, 0x01, vec![self.sleep_min, self.wake_on_move as u8, self.light_off_moving as u8])],
            Part::Led => {
                let c = self.led_rgb;
                vec![(CMD_LED, 0x01, vec![0x00, self.led_mode, 0x42, 0x00, (c >> 16) as u8, (c >> 8) as u8, c as u8])]
            }
        }
    }
}

static SEQ: AtomicU8 = AtomicU8::new(0x80);

fn config_device() -> Option<Device> {
    let all = hid::enumerate(&[0x04F3]);
    // Prefer the mouse on its cable (E9AE); otherwise go through the receiver (E9AF).
    let pick = |pid: u16| all.iter().find(|i| i.pid == pid && i.usage_page == 0x000A && i.feat_len > 0);
    let info = pick(0xE9AE).or_else(|| pick(0xE9AF))?;
    Device::open(info)
}

/// Send one part of the settings. Returns true when every frame was acked.
pub fn apply(s: &E9Settings, part: Part) -> bool {
    let Some(dev) = config_device() else { return false };
    let mut all_ok = true;
    for (cmd, sub, payload) in s.frames(part) {
        let mut f = [0u8; 32];
        f[0] = 0x06;
        f[1] = cmd;
        f[2] = SEQ.fetch_add(1, Ordering::Relaxed);
        f[3] = sub;
        f[5..5 + payload.len()].copy_from_slice(&payload);
        f[4] = f.iter().enumerate().filter(|(i, _)| *i != 4).fold(0u8, |a, (_, b)| a.wrapping_add(*b));
        let mut ok = false;
        for _ in 0..3 {
            if dev.set_feature_raw(&f) {
                unsafe { hid::Sleep(40) };
                let mut ack = [0u8; 32];
                ack[0] = 0x06;
                if dev.get_feature_raw(&mut ack) && ack[1] == 0x01 { ok = true; break; }
            }
            unsafe { hid::Sleep(80) };
        }
        all_ok &= ok;
    }
    all_ok
}
