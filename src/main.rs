//! Peripherals Lobby â€” one tray icon with the battery of every 2.4 GHz device.
#![windows_subsystem = "windows"]

mod devices;
mod e9;
mod flyout;
mod gfx;
mod hid;
mod icon;
mod kb;
mod kbmap;
mod i18n;
mod settings;
mod u2;

use i18n::t;
mod pslink;
mod win;

use devices::{Conn, Found, Kind, Poll};
use flyout::{Row, RowState};
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use win::*;

const APP_KEY: &str = r"Software\PeripheralsLobby";
const TRAY_UID: u32 = 1;
const MAX_PILLS: usize = 4;

const WM_TRAY: u32 = 0x8000 + 1; // WM_APP + 1
const WM_UPDATE: u32 = 0x8000 + 2;
const WM_DEVICECHANGE: u32 = 0x0219;
const WM_POWERBROADCAST: u32 = 0x0218;
const WM_SETTINGCHANGE: u32 = 0x001A;
const WM_DPICHANGED: u32 = 0x02E0;
const WM_DESTROY: u32 = 0x0002;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;

const ID_REFRESH: usize = 1;
const ID_SETTINGS: usize = 2;
const ID_EXIT: usize = 3;
/// Settings changed in the panel (language, filters...): redraw the tray.
const WM_RESYNC: u32 = 0x8000 + 5;

#[derive(PartialEq)]
enum Status { Loading, Connected, Disconnected }

struct Entry {
    key: String,
    name: String,
    kind: Kind,
    conn: Conn,
    status: Status,
    level: Option<u8>, // last known level (kept while disconnected)
    charging: bool,
    at: String,        // local time of the last good reading
    stale: bool,       // connected, but no fresh reading this time
    warned: bool,
}

struct Ui {
    hwnd: HWND,
    entries: Vec<Entry>,
    taskbar_created: u32,
    hicon: HICON,
    added: bool,
    updated: String,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}
static HWND_G: AtomicIsize = AtomicIsize::new(0);
static SCAN: Mutex<Option<Vec<Found>>> = Mutex::new(None);
static REFRESH: OnceLock<Sender<()>> = OnceLock::new();
static AUDIO: OnceLock<Sender<pslink::AudioCmd>> = OnceLock::new();
static HEADSET: Mutex<Option<Option<pslink::HeadsetSettings>>> = Mutex::new(None);
const WM_HEADSET: u32 = 0x8000 + 3;

fn now_hhmm() -> String {
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t) };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

fn settings_changed() {
    unsafe { PostMessageW(HWND_G.load(Ordering::Relaxed), WM_RESYNC, 0, 0) };
}

fn light_taskbar() -> bool {
    reg_get_dword(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "SystemUsesLightTheme") == Some(1)
}

// ---------------------------------------------------------------- persistence
// HKCU\Software\PeripheralsLobby\Devices: one line per device,
// key \t kind \t conn \t name \t last level \t last time

fn load_known() -> Vec<Entry> {
    let Some(s) = reg_get_string(APP_KEY, "Devices") else { return Vec::new() };
    s.lines().filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 4 || f[0].is_empty() { return None; }
        // Older builds saved the E9 Pro on its cable as a separate device.
        if f[0] == "rx:04F3:E9AE" { return None; }
        Some(Entry {
            key: f[0].into(), kind: Kind::from_code(f[1]), conn: Conn::from_code(f[2]), name: f[3].into(),
            status: Status::Loading,
            level: f.get(4).and_then(|v| v.parse().ok()),
            at: f.get(5).unwrap_or(&"").to_string(),
            charging: false, stale: false, warned: false,
        })
    }).collect()
}

fn save_known(entries: &[Entry]) {
    let s: Vec<String> = entries.iter().map(|e| format!("{}\t{}\t{}\t{}\t{}\t{}",
        e.key, e.kind.code(), e.conn.code(), e.name.replace(['\t', '\n'], " "),
        e.level.map(|l| l.to_string()).unwrap_or_default(), e.at)).collect();
    reg_set_string(APP_KEY, "Devices", &s.join("\n"));
}

// ---------------------------------------------------------------- worker

fn worker(rx: std::sync::mpsc::Receiver<()>) {
    let mut ps = None;
    loop {
        let found = devices::scan(&mut ps);
        *SCAN.lock().unwrap() = Some(found);
        unsafe { PostMessageW(HWND_G.load(Ordering::Relaxed), WM_UPDATE, 0, 0) };

        // Sleep until the next poll or an explicit refresh; coalesce bursts
        // (e.g. several WM_DEVICECHANGE in a row).
        if rx.recv_timeout(Duration::from_secs(settings::poll_secs() as u64)).is_ok() {
            std::thread::sleep(Duration::from_millis(1500));
            while rx.try_recv().is_ok() {}
        }
    }
}

/// Headset settings thread: applies changes and reads settings on demand, so
/// the UI never waits for the (slow) battery scan.
fn audio_worker(rx: std::sync::mpsc::Receiver<pslink::AudioCmd>) {
    let mut ps: Option<pslink::PsLink> = None;
    while let Ok(cmd) = rx.recv() {
        if ps.is_none() { ps = pslink::PsLink::load(); }
        let Some(p) = ps.as_ref() else {
            *HEADSET.lock().unwrap() = Some(None);
            unsafe { PostMessageW(HWND_G.load(Ordering::Relaxed), WM_HEADSET, 0, 0) };
            continue;
        };
        let ok = p.apply(&cmd);
        // Writes are shown optimistically; only re-read on demand or on failure
        // (some values, like mic mute, take a moment to read back).
        if matches!(cmd, pslink::AudioCmd::Read) || !ok {
            *HEADSET.lock().unwrap() = Some(p.read_settings());
            unsafe { PostMessageW(HWND_G.load(Ordering::Relaxed), WM_HEADSET, 0, 0) };
        }
    }
}

static KB_TX: OnceLock<Sender<kb::KbCmd>> = OnceLock::new();
static KB_EVENTS: Mutex<Vec<kb::KbEvent>> = Mutex::new(Vec::new());
const WM_KB: u32 = 0x8000 + 4;

fn post_kb(ev: kb::KbEvent) {
    KB_EVENTS.lock().unwrap().push(ev);
    unsafe { PostMessageW(HWND_G.load(Ordering::Relaxed), WM_KB, 0, 0) };
}

/// Keyboard settings thread (reads/writes the FUN60 through its dongle).
fn kb_worker(rx: std::sync::mpsc::Receiver<kb::KbCmd>) {
    while let Ok(cmd) = rx.recv() {
        let ev = kb::handle(cmd, &post_kb);
        post_kb(ev);
    }
}

fn send_kb(cmd: kb::KbCmd) {
    if let Some(tx) = KB_TX.get() {
        let _ = tx.send(cmd);
    }
}

static U2_TX: OnceLock<Sender<u2::U2Cmd>> = OnceLock::new();
static U2_EVENTS: Mutex<Vec<u2::U2Event>> = Mutex::new(Vec::new());
const WM_U2: u32 = 0x8000 + 6;

/// 8BitDo controller settings thread. Each command is a whole config-mode
/// session (a few seconds without the gamepad), so queued writes are merged:
/// only the newest config is sent.
fn u2_worker(rx: std::sync::mpsc::Receiver<u2::U2Cmd>) {
    while let Ok(mut cmd) = rx.recv() {
        if matches!(cmd, u2::U2Cmd::Write(_)) {
            std::thread::sleep(Duration::from_millis(400)); // let quick clicks pile up
            while let Ok(next) = rx.try_recv() { cmd = next; }
        }
        let ev = u2::handle(cmd);
        U2_EVENTS.lock().unwrap().push(ev);
        unsafe { PostMessageW(HWND_G.load(Ordering::Relaxed), WM_U2, 0, 0) };
    }
}

fn send_u2(cmd: u2::U2Cmd) {
    if let Some(tx) = U2_TX.get() {
        let _ = tx.send(cmd);
    }
}

static E9_TX: OnceLock<Sender<(e9::E9Settings, e9::Part)>> = OnceLock::new();

/// Mouse settings thread: sends each change and saves it (the mouse can't be read back).
fn e9_worker(rx: std::sync::mpsc::Receiver<(e9::E9Settings, e9::Part)>) {
    while let Ok((s, part)) = rx.recv() {
        s.save();
        e9::apply(&s, part);
    }
}

fn send_e9(s: e9::E9Settings, part: e9::Part) {
    if let Some(tx) = E9_TX.get() {
        let _ = tx.send((s, part));
    }
}

fn send_audio(cmd: pslink::AudioCmd) {
    if let Some(tx) = AUDIO.get() {
        let _ = tx.send(cmd);
    }
}

fn request_refresh() {
    if let Some(tx) = REFRESH.get() {
        let _ = tx.send(());
    }
}

/// Called by the panel's âœ• button.
fn remove_device(key: String) {
    UI.with(|c| {
        let Ok(mut g) = c.try_borrow_mut() else { return };
        let Some(ui) = g.as_mut() else { return };
        ui.entries.retain(|e| !(e.key == key && e.status == Status::Disconnected));
        save_known(&ui.entries);
        sync_tray(ui, false, None);
    });
}

// ---------------------------------------------------------------- tray

fn tooltip(ui: &Ui) -> String {
    let mut s = String::from("Peripherals Lobby");
    let mut any = false;
    for e in ui.entries.iter().filter(|e| e.status == Status::Connected) {
        any = true;
        let v = match e.level {
            _ if e.conn == Conn::Usb => format!("âš¡ {}", t("Carregando")),
            Some(l) if !e.stale => format!("{l}%{}", if e.charging { " âš¡" } else { "" }),
            Some(l) => format!("{l}% ?"),
            None => if e.kind == Kind::Gamepad { t("conectado").to_string() } else { t("sem resposta").to_string() },
        };
        let line = format!("\n{}  {}", e.name, v);
        if s.chars().count() + line.chars().count() > 126 { s.push_str("\nâ€¦"); break; }
        s.push_str(&line);
    }
    if !any { s.push('\n'); s.push_str(t("Nenhum dispositivo conectado")); }
    s
}

fn flyout_data(ui: &Ui) -> flyout::Data {
    flyout::Data {
        updated: ui.updated.clone(),
        refreshing: false,
        rows: ui.entries.iter()
            .filter(|e| settings::show_disconnected() || e.status != Status::Disconnected)
            .map(|e| Row {
            panel: if e.conn == Conn::PsLink { flyout::Panel::Headset }
                else if e.key == "rx:04F3:E9AF" { flyout::Panel::Mouse }
                else if e.key == "rx:3151" { flyout::Panel::Keyboard }
                else if e.key == devices::U2_KEY { flyout::Panel::Gamepad }
                else { flyout::Panel::None },
            key: e.key.clone(),
            glyph: match e.kind { Kind::Mouse => flyout::G_MOUSE, Kind::Keyboard => flyout::G_KEYBOARD, Kind::Headset => flyout::G_HEADSET, Kind::Gamepad => flyout::G_GAMEPAD },
            name: e.name.clone(),
            conn_glyph: match e.conn { Conn::Rf24 => flyout::G_USB, Conn::PsLink => flyout::G_PSLINK, Conn::Usb => flyout::G_CABLE },
            conn: match e.conn { Conn::Rf24 => t("Receptor 2.4 GHz"), Conn::PsLink => "PS Link", Conn::Usb => t("Cabo USB") },
            state: match (&e.status, e.level) {
                (Status::Loading, _) => RowState::Loading,
                (Status::Disconnected, l) => RowState::Disconnected { last: l.map(|l| (l, e.at.clone())) },
                // On the cable no reliable level is available: just "charging".
                (Status::Connected, _) if e.conn == Conn::Usb => RowState::Charging,
                (Status::Connected, None) if e.charging => RowState::Charging,
                (Status::Connected, None) if e.kind == Kind::Gamepad => RowState::Online,
                (Status::Connected, None) => RowState::NoData,
                (Status::Connected, Some(level)) => RowState::Value {
                    level, charging: e.charging, stale_at: e.stale.then(|| e.at.clone()),
                },
            },
        }).collect(),
    }
}

/// Redraw the icon/tooltip and the panel.
fn sync_tray(ui: &mut Ui, readd: bool, balloon: Option<String>) {
    let mut levels: Vec<Option<(u8, bool)>> = ui.entries.iter()
        .filter(|e| e.status == Status::Connected)
        // On the cable: a full blue (charging) pill instead of an unreliable level.
        .map(|e| if e.conn == Conn::Usb { Some((100, true)) } else { e.level.map(|l| (l, e.charging)) })
        .take(MAX_PILLS).collect();
    if levels.is_empty() { levels = vec![None; 3]; }
    let new = icon::make(&levels, light_taskbar());
    if ui.hicon != 0 { unsafe { DestroyIcon(ui.hicon) }; }
    ui.hicon = new;
    if readd { ui.added = false; }

    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = ui.hwnd;
    d.uID = TRAY_UID;
    d.uFlags = 0x1 | 0x2 | 0x4; // MESSAGE | ICON | TIP
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = ui.hicon;
    fill(&mut d.szTip, &tooltip(ui));
    if let Some(text) = balloon.as_deref() {
        d.uFlags |= 0x10; // NIF_INFO
        fill(&mut d.szInfoTitle, t("Bateria baixa"));
        fill(&mut d.szInfo, text);
        d.dwInfoFlags = 0x2; // NIIF_WARNING
    }
    unsafe {
        if ui.added {
            if Shell_NotifyIconW(1, &mut d) == 0 { ui.added = Shell_NotifyIconW(0, &mut d) != 0; }
        } else {
            ui.added = Shell_NotifyIconW(0, &mut d) != 0;
        }
    }
    flyout::set_data(flyout_data(ui));
}

fn remove_tray(ui: &Ui) {
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = ui.hwnd;
    d.uID = TRAY_UID;
    unsafe { Shell_NotifyIconW(2, &mut d) };
}

fn apply_scan(ui: &mut Ui) {
    let Some(found) = SCAN.lock().unwrap().take() else { return };
    let mut balloons = Vec::new();
    let mut seen = Vec::with_capacity(found.len());
    for f in found {
        seen.push(f.key.clone());
        let idx = match ui.entries.iter().position(|e| e.key == f.key) {
            Some(i) => i,
            None => {
                ui.entries.push(Entry {
                    key: f.key.clone(), name: f.default_name.clone(), kind: f.kind, conn: f.conn,
                    status: Status::Loading, level: None, charging: false, at: String::new(),
                    stale: false, warned: false,
                });
                ui.entries.len() - 1
            }
        };
        let e = &mut ui.entries[idx];
        if let Some(n) = f.name { e.name = n; }
        e.kind = f.kind;
        e.conn = f.conn;
        let was_connected = e.status == Status::Connected;
        e.status = Status::Connected;
        match f.poll {
            Poll::Usb { level } => {
                // On the cable: charging. Keep the last level read wirelessly.
                e.charging = true;
                e.warned = false;
                // No "seen at" while on the cable: the device is right there.
                e.stale = false;
                if let Some(l) = level { e.level = Some(l); e.at = now_hhmm(); }
            }
            Poll::NoData => {
                // Keep the last value only if it is from this connection.
                if !was_connected { e.level = None; }
                e.charging = false;
                e.stale = e.level.is_some();
            }
            Poll::Value { level, charging } => {
                e.level = Some(level);
                e.charging = charging;
                e.stale = false;
                e.at = now_hhmm();
                let low = settings::low_alert();
                if low > 0 && level <= low && !charging && !e.warned {
                    e.warned = true;
                    balloons.push(format!("{}: {}%", e.name, level));
                } else if level > low + 10 || charging {
                    e.warned = false;
                }
            }
        }
    }
    for e in ui.entries.iter_mut().filter(|e| !seen.contains(&e.key)) {
        e.status = Status::Disconnected;
        e.stale = false;
        e.charging = false;
    }
    save_known(&ui.entries);
    ui.updated = now_hhmm();
    let b = (!balloons.is_empty()).then(|| balloons.join("\n"));
    sync_tray(ui, false, b);
}

fn context_menu(hwnd: HWND) {
    unsafe {
        let m = CreatePopupMenu();
        let w = hid::wide(t("Atualizar agora"));
        AppendMenuW(m, 0, ID_REFRESH, w.as_ptr());
        let w = hid::wide(t("ConfiguraÃ§Ãµes"));
        AppendMenuW(m, 0, ID_SETTINGS, w.as_ptr());
        AppendMenuW(m, 0x800, 0, std::ptr::null()); // separator
        let w = hid::wide(t("Sair"));
        AppendMenuW(m, 0, ID_EXIT, w.as_ptr());

        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        // TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON
        let cmd = TrackPopupMenu(m, 0x100 | 0x80 | 0x2, pt.x, pt.y, 0, hwnd, std::ptr::null()) as usize;
        DestroyMenu(m);
        match cmd {
            ID_REFRESH => request_refresh(),
            ID_SETTINGS => flyout::open_settings(),
            ID_EXIT => { PostMessageW(hwnd, 0x0010 /*WM_CLOSE*/, 0, 0); }
            _ => {}
        }
    }
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_KB {
        let evs: Vec<kb::KbEvent> = std::mem::take(&mut *KB_EVENTS.lock().unwrap());
        for ev in evs { flyout::set_kb_event(ev); }
        return 0;
    }
    if m == WM_U2 {
        let evs: Vec<u2::U2Event> = std::mem::take(&mut *U2_EVENTS.lock().unwrap());
        for ev in evs { flyout::set_u2_event(ev); }
        return 0;
    }
    if m == WM_RESYNC {
        UI.with(|c| if let Ok(mut g) = c.try_borrow_mut() { if let Some(ui) = g.as_mut() { sync_tray(ui, false, None); } });
        return 0;
    }
    if m == WM_HEADSET {
        if let Some(s) = HEADSET.lock().unwrap().take() { flyout::set_headset(s); }
        return 0;
    }
    if m == WM_TRAY {
        match (l & 0xFFFF) as u32 {
            WM_LBUTTONUP => flyout::toggle(),
            WM_RBUTTONUP => context_menu(h),
            _ => {}
        }
        return 0;
    }
    let handled = UI.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else { return false };
        let Some(ui) = guard.as_mut() else { return false };
        match m {
            WM_UPDATE => { apply_scan(ui); true }
            WM_DEVICECHANGE => { if w == 0x0007 || w == 0x8000 || w == 0x8004 { request_refresh(); } false }
            WM_POWERBROADCAST => { if w == 0x12 { request_refresh(); } false }
            WM_SETTINGCHANGE | WM_DPICHANGED => { sync_tray(ui, false, None); false }
            WM_DESTROY => {
                remove_tray(ui);
                PostQuitMessage(0);
                true
            }
            _ if m == ui.taskbar_created && m != 0 => { sync_tray(ui, true, None); true }
            _ => false,
        }
    });
    if handled { 0 } else { DefWindowProcW(h, m, w, l) }
}

fn dump_samples() {
    let dir = std::env::current_exe().unwrap().with_file_name("icon-samples");
    let _ = std::fs::create_dir_all(&dir);
    icon::dump_samples(&dir);
    let row = |key: &str, glyph, name: &str, cg, conn, state, panel| Row { key: key.into(), glyph, name: name.into(), conn_glyph: cg, conn, state, panel };
    let rows = vec![
        row("a", flyout::G_MOUSE, "Solakaka E9 Pro", flyout::G_USB, "Receptor 2.4 GHz", RowState::Value { level: 60, charging: false, stale_at: None }, flyout::Panel::Mouse),
        row("b", flyout::G_KEYBOARD, "MonsGeek FUN60", flyout::G_USB, "Receptor 2.4 GHz", RowState::Value { level: 100, charging: false, stale_at: None }, flyout::Panel::None),
        row("c", flyout::G_MOUSE, "Mouse M500", flyout::G_USB, "Receptor 2.4 GHz", RowState::Disconnected { last: Some((92, "06:06".into())) }, flyout::Panel::None),
        row("d", flyout::G_HEADSET, "PULSE Elite", flyout::G_PSLINK, "PS Link", RowState::Value { level: 100, charging: false, stale_at: None }, flyout::Panel::Headset),
        row("e", flyout::G_GAMEPAD, "8BitDo Ultimate", flyout::G_USB, "Receptor 2.4 GHz", RowState::Online, flyout::Panel::Gamepad),
    ];
    let hs = pslink::HeadsetSettings {
        name: "PULSE Elite".into(), preset: 2,
        names: ["Standard", "Bass Boost", "Shooter", "Audio Mode 1", "Audio Mode 2", "Audio Mode 3"].map(String::from),
        gains: [[0; 5], [3, 2, 0, 0, 0], [-1, 0, 2, 3, 0], [0; 5], [0; 5], [0; 5]],
        sidetone: 8, mic_muted: false,
    };
    flyout::dump_sample(&dir, rows, hs);
}

fn main() {
    if std::env::args().any(|a| a == "--e9-selftest") {
        // Resend the saved settings (no change) and report the mouse's acks.
        let s = e9::E9Settings::load();
        let mut out = format!("{s:?}\n");
        for part in [e9::Part::Dpi, e9::Part::Polling, e9::Part::Lod, e9::Part::Sensor, e9::Part::Power, e9::Part::Led] {
            out.push_str(&format!("{part:?}: {}\n", if e9::apply(&s, part) { "ok" } else { "FAILED" }));
        }
        let _ = std::fs::write(std::env::current_exe().unwrap().with_file_name("e9-selftest.txt"), out);
        return;
    }
    if std::env::args().any(|a| a == "--dump-icons") {
        unsafe { SetProcessDpiAwarenessContext(-4) };
        dump_samples();
        return;
    }
    unsafe {
        // Only one instance.
        let name = hid::wide("Local\\PeripheralsLobby.SingleInstance");
        CreateMutexW(std::ptr::null_mut(), 1, name.as_ptr());
        if hid::GetLastError() == 183 { return; } // ERROR_ALREADY_EXISTS

        SetProcessDpiAwarenessContext(-4); // per-monitor v2

        settings::load();
        settings::ensure_autostart(); // also keeps the path current if the exe moved

        let inst = GetModuleHandleW(std::ptr::null());
        let cls = hid::wide("PeripheralsLobbyWnd");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, style: 0, lpfnWndProc: wndproc,
            cbClsExtra: 0, cbWndExtra: 0, hInstance: inst, hIcon: 0, hCursor: 0, hbrBackground: 0,
            lpszMenuName: std::ptr::null(), lpszClassName: cls.as_ptr(), hIconSm: 0,
        };
        RegisterClassExW(&wc);
        // Hidden top-level window (not message-only) so it receives
        // WM_DEVICECHANGE and TaskbarCreated broadcasts.
        let hwnd = CreateWindowExW(0x80 /*TOOLWINDOW*/, cls.as_ptr(), cls.as_ptr(), 0, 0, 0, 0, 0, 0, 0, inst, std::ptr::null_mut());
        HWND_G.store(hwnd, Ordering::Relaxed);
        flyout::init(inst, request_refresh, remove_device, send_audio, e9::E9Settings::load(), send_e9, send_kb, send_u2, settings_changed);
        let tb = hid::wide("TaskbarCreated");

        let mut ui = Ui {
            hwnd,
            taskbar_created: RegisterWindowMessageW(tb.as_ptr()),
            hicon: 0,
            added: false,
            updated: String::new(),
            entries: load_known(),
        };
        sync_tray(&mut ui, true, None);
        UI.with(|c| *c.borrow_mut() = Some(ui));

        let (tx, rx) = channel();
        let _ = REFRESH.set(tx);
        std::thread::Builder::new().stack_size(256 * 1024).spawn(move || worker(rx)).unwrap();
        let (atx, arx) = channel();
        let _ = AUDIO.set(atx);
        std::thread::Builder::new().stack_size(256 * 1024).spawn(move || audio_worker(arx)).unwrap();
        let (ktx, krx) = channel();
        let _ = KB_TX.set(ktx);
        std::thread::Builder::new().stack_size(256 * 1024).spawn(move || kb_worker(krx)).unwrap();
        let (etx, erx) = channel();
        let _ = E9_TX.set(etx);
        std::thread::Builder::new().stack_size(128 * 1024).spawn(move || e9_worker(erx)).unwrap();
        let (utx, urx) = channel();
        let _ = U2_TX.set(utx);
        std::thread::Builder::new().stack_size(256 * 1024).spawn(move || u2_worker(urx)).unwrap();

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
