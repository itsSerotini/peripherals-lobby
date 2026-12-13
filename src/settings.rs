//! User preferences, stored in HKCU\Software\PeripheralsLobby.
use crate::i18n::{self, Lang};
use crate::win::*;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};

const APP: &str = "PeripheralsLobby";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP_KEY: &str = r"Software\PeripheralsLobby";

/// 0 = follow Windows, 1 = Português, 2 = English, 3 = Español.
static LANG: AtomicU8 = AtomicU8::new(0);
static POLL_SECS: AtomicU32 = AtomicU32::new(60);
/// 0 = no low-battery alert, otherwise the threshold in %.
static LOW_ALERT: AtomicU8 = AtomicU8::new(20);
static SHOW_DISCONNECTED: AtomicBool = AtomicBool::new(true);

pub const LANG_CHOICES: [(&str, u8); 4] = [("Auto", 0), ("Português", 1), ("English", 2), ("Español", 3)];
pub const POLL_CHOICES: [(&str, u32); 4] = [("30 s", 30), ("1 min", 60), ("5 min", 300), ("15 min", 900)];
pub const ALERT_CHOICES: [(&str, u8); 4] = [("Desligado", 0), ("10%", 10), ("20%", 20), ("30%", 30)];

fn apply_lang() {
    i18n::set(match LANG.load(Ordering::Relaxed) {
        1 => Lang::Pt,
        2 => Lang::En,
        3 => Lang::Es,
        _ => i18n::system_lang(),
    });
}

/// One-time copy of the settings saved under the app's old name (Battery Lobby).
fn migrate_from_old_name() {
    const OLD_KEY: &str = r"Software\BatteryLobby";
    if reg_get_dword(APP_KEY, "Migrated") == Some(1) { return; }
    for name in ["Devices", "E9Pro"] {
        if let Some(v) = reg_get_string(OLD_KEY, name) {
            if reg_get_string(APP_KEY, name).is_none() { reg_set_string(APP_KEY, name, &v); }
        }
    }
    for name in ["Language", "PollSeconds", "LowBatteryAlert", "ShowDisconnected", "AutoStartDisabled"] {
        if let Some(v) = reg_get_dword(OLD_KEY, name) {
            if reg_get_dword(APP_KEY, name).is_none() { reg_set_dword(APP_KEY, name, v); }
        }
    }
    // The old autostart entry points to an exe that no longer exists.
    reg_delete(RUN_KEY, "BatteryLobby");
    reg_set_dword(APP_KEY, "Migrated", 1);
}

pub fn load() {
    migrate_from_old_name();
    if let Some(v) = reg_get_dword(APP_KEY, "Language") { LANG.store((v as u8).min(3), Ordering::Relaxed); }
    if let Some(v) = reg_get_dword(APP_KEY, "PollSeconds") { POLL_SECS.store(v.clamp(15, 3600), Ordering::Relaxed); }
    if let Some(v) = reg_get_dword(APP_KEY, "LowBatteryAlert") { LOW_ALERT.store((v as u8).min(50), Ordering::Relaxed); }
    if let Some(v) = reg_get_dword(APP_KEY, "ShowDisconnected") { SHOW_DISCONNECTED.store(v != 0, Ordering::Relaxed); }
    apply_lang();
}

pub fn lang_choice() -> u8 { LANG.load(Ordering::Relaxed) }
pub fn set_lang_choice(v: u8) {
    LANG.store(v.min(3), Ordering::Relaxed);
    reg_set_dword(APP_KEY, "Language", v as u32);
    apply_lang();
}

pub fn poll_secs() -> u32 { POLL_SECS.load(Ordering::Relaxed) }
pub fn set_poll_secs(v: u32) {
    POLL_SECS.store(v, Ordering::Relaxed);
    reg_set_dword(APP_KEY, "PollSeconds", v);
}

pub fn low_alert() -> u8 { LOW_ALERT.load(Ordering::Relaxed) }
pub fn set_low_alert(v: u8) {
    LOW_ALERT.store(v, Ordering::Relaxed);
    reg_set_dword(APP_KEY, "LowBatteryAlert", v as u32);
}

pub fn show_disconnected() -> bool { SHOW_DISCONNECTED.load(Ordering::Relaxed) }
pub fn set_show_disconnected(v: bool) {
    SHOW_DISCONNECTED.store(v, Ordering::Relaxed);
    reg_set_dword(APP_KEY, "ShowDisconnected", v as u32);
}

fn exe_path() -> String {
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetModuleFileNameW(0, buf.as_mut_ptr(), buf.len() as u32) };
    String::from_utf16_lossy(&buf[..n as usize])
}

pub fn autostart_enabled() -> bool {
    reg_get_string(RUN_KEY, APP).is_some()
}

pub fn set_autostart(on: bool) {
    if on {
        reg_set_string(RUN_KEY, APP, &format!("\"{}\"", exe_path()));
        reg_set_dword(APP_KEY, "AutoStartDisabled", 0);
    } else {
        reg_delete(RUN_KEY, APP);
        reg_set_dword(APP_KEY, "AutoStartDisabled", 1);
    }
}

/// On launch: register autostart unless the user turned it off (also keeps the path current).
pub fn ensure_autostart() {
    if reg_get_dword(APP_KEY, "AutoStartDisabled") != Some(1) {
        set_autostart(true);
    }
}
