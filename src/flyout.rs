//! Panel shown when the tray icon is clicked (styled after the PlayStation
//! Link app). Pages: the device list, the headset settings and the mouse
//! settings. Hidden (not destroyed) when it loses focus.
use crate::e9::{self, E9Settings, Part};
use crate::kb::{KbCmd, KbEvent, Led};
use crate::kbmap;
use crate::i18n::t;
use crate::settings;
use crate::gfx::Canvas;
use crate::hid::wide;
use crate::u2::{self, U2Cmd, U2Event};
use crate::pslink::{mode, AudioCmd, HeadsetSettings, CUSTOM_PRESET, EQ_MAX, EQ_MIN, MODES};
use crate::win::*;
use std::cell::RefCell;

pub const G_HEADSET: u16 = 0xE7F6;
pub const G_MOUSE: u16 = 0xE962;
pub const G_KEYBOARD: u16 = 0xE765;
pub const G_GAMEPAD: u16 = 0xE7FC;
pub const G_USB: u16 = 0xE701; // wireless signal
pub const G_CABLE: u16 = 0xE88E; // USB plug
pub const G_PSLINK: u16 = 0xE945;
const G_REFRESH: u16 = 0xE72C;
const G_REMOVE: u16 = 0xE711;
const G_CHEVRON: u16 = 0xE76C;
const G_BACK: u16 = 0xE72B;
const G_GEAR: u16 = 0xE713;

pub enum RowState {
    Loading,
    Value { level: u8, charging: bool, stale_at: Option<String> },
    NoData,
    /// On the USB cable, level unknown.
    Charging,
    /// Connected, but the device never reports a battery level (8BitDo pad over 2.4 GHz).
    Online,
    /// Not reachable; `last` = last known level and when it was read.
    Disconnected { last: Option<(u8, String)> },
}

impl RowState {
    fn gone(&self) -> bool { matches!(self, RowState::Disconnected { .. }) }
}

pub struct Row {
    pub key: String,
    pub glyph: u16,
    pub name: String,
    pub conn_glyph: u16,
    pub conn: &'static str,
    pub state: RowState,
    /// Has a settings page (PS Link headset).
    pub panel: Panel,
}

#[derive(Default)]
pub struct Data {
    pub rows: Vec<Row>,
    pub updated: String,
    pub refreshing: bool,
}

pub enum Hs {
    Loading,
    Ready(HeadsetSettings),
    Unavailable,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Refresh, Remove(usize), Open(usize), Back,
    // headset
    Preset(u32), Band(usize), Sidetone, Mute, ResetEq,
    // mouse
    MDpiLevel(usize), MDpi, MPoll(usize), MLod(u8), MAngle, MMotion, MRipple, MSleep, MWake, MLightOff,
    MLedBox, MLed(usize), MColor(usize),
    // keyboard
    KKey(u8), KRestore, KClear, KCat(usize), KOpt(usize), KCapture, KLedBox, KLed(usize), KBright, KSpeed, KRetry,
    KNav(usize), KWasd, KResetAll,
    // gamepad (8BitDo): input, output, default, range slider (LT RT LS RS), rumble (side, level)
    PKey(usize), POut(usize), PDefault, PRange(usize), PRumble(usize, u8), PRetry, PResetAll,
    // settings
    Gear, SAutostart, SShowDisc, SLang(u8), SPoll(usize), SAlert(usize),
}

/// Which settings page a row opens.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Panel { None, Headset, Mouse, Keyboard, Gamepad }

#[derive(Clone, Copy, PartialEq)]
enum Page { Main, Headset, Mouse, Keyboard, Gamepad, Settings }

#[derive(Clone, Copy, PartialEq)]
enum KbLoad { Loading, Asleep, Ready, Failed }

/// Keyboard page state.
struct KbView {
    load: KbLoad,
    fnmap: Vec<[u8; 4]>,
    led: Led,
    sel: u8,
    cat: usize,
    capture: bool,
    led_open: bool,
    /// Shown above the keyboard while a change waits for the keyboard to wake.
    notice: Option<&'static str>,
    /// "Restaurar tudo" was clicked once; the next click confirms.
    reset_armed: bool,
    /// Brightness to restore when leaving "Off" (which is Static at brightness 0).
    prev_bright: u8,
}

/// "Off" is sent as Static with brightness 0: with the firmware's real Off mode
/// the lighting engine stops and the connection indicator (Fn+R/T/Y/U) stays lit.
fn led_is_off(l: &Led) -> bool { l.mode == 0 || l.bright == 0 }

impl Default for KbView {
    fn default() -> Self {
        KbView { load: KbLoad::Loading, fnmap: vec![[0; 4]; 128], led: Led::default(), sel: 28, cat: 2,
            capture: false, led_open: false, notice: None, reset_armed: false, prev_bright: 4 }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum PadLoad { Loading, Ready, Failed, NotFound }

/// 8BitDo controller page state. Every change is written as a whole config
/// (a short session during which the controller is not a gamepad).
struct PadView {
    load: PadLoad,
    cfg: Option<u2::Config>,
    sel: usize,
    saving: bool,
    error: bool,
    /// Handle being dragged on a range slider: 0 = start, 1 = end.
    handle: usize,
    reset_armed: bool,
}

impl Default for PadView {
    fn default() -> Self {
        PadView { load: PadLoad::Loading, cfg: None, sel: 0, saving: false, error: false, handle: 0, reset_armed: false }
    }
}

struct Fly {
    hwnd: HWND,
    data: Data,
    page: Page,
    hs: Hs,
    hs_title: String,
    e9: E9Settings,
    m_title: String,
    led_open: bool,
    kb: KbView,
    k_title: String,
    pad: PadView,
    p_title: String,
    hidden_at: u32,
    hover: Option<Hit>,
    drag: Option<Hit>,
    hits: Vec<(RECT, Hit)>,
    on_refresh: fn(),
    on_remove: fn(String),
    on_audio: fn(AudioCmd),
    on_e9: fn(E9Settings, Part),
    on_kb: fn(KbCmd),
    on_u2: fn(U2Cmd),
    on_settings: fn(),
}

thread_local! {
    static FLY: RefCell<Option<Fly>> = const { RefCell::new(None) };
}

const W: i32 = 340;
const PAD: i32 = 20;
const ROW_H: i32 = 72;
const TX: i32 = 64; // text column

struct Theme { bg: u32, text: u32, sub: u32, dim: u32, sep: u32, hover: u32, accent: u32, track: u32 }

fn theme(light: bool) -> Theme {
    if light {
        Theme { bg: 0xF3F3F3, text: 0x1A1A1A, sub: 0x3C3C3C, dim: 0x707070, sep: 0xDDDDDD, hover: 0x000000, accent: 0x0067C0, track: 0xC8C8C8 }
    } else {
        Theme { bg: 0x1C1C1C, text: 0xFFFFFF, sub: 0xD6D6D6, dim: 0x9A9A9A, sep: 0x343434, hover: 0xFFFFFF, accent: 0x3B8EEA, track: 0x4A4A4A }
    }
}

pub fn apps_light() -> bool {
    reg_get_dword(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme") == Some(1)
}

fn font_exists(file: &str) -> bool {
    std::path::Path::new(r"C:\Windows\Fonts").join(file).exists()
}

// ---------------------------------------------------------------- painter

/// Labels that are exactly a known UI text get translated on the way to the screen.
fn localize(s: String) -> String {
    match crate::i18n::tr(&s) { Some(x) => x.to_string(), None => s }
}

struct Txt { s: String, x: i32, y: i32, size: i32, weight: i32, color: u32, icon: bool, center_w: i32 }

struct Painter {
    k: f32,
    w: i32,
    h: i32,
    px: Vec<u32>,
    texts: Vec<Txt>,
    hits: Vec<(RECT, Hit)>,
    hover: Option<Hit>,
    t: Theme,
}

impl Painter {
    fn new(k: f32, lw: i32, lh: i32, light: bool, hover: Option<Hit>) -> Painter {
        let s = |v: i32| (v as f32 * k).round() as i32;
        let (w, h) = (s(lw), s(lh));
        let t = theme(light);
        let mut p = Painter { k, w, h, px: vec![0u32; (w * h) as usize], texts: Vec::new(), hits: Vec::new(), hover, t };
        let bg = p.t.bg;
        Canvas::new(w, h, &mut p.px).clear(bg, 255);
        p
    }
    fn s(&self, v: i32) -> i32 { (v as f32 * self.k).round() as i32 }
    fn sf(&self, v: f32) -> f32 { v * self.k }
    fn canvas(&mut self) -> Canvas<'_> { Canvas::new(self.w, self.h, &mut self.px) }
    fn text(&mut self, s: impl Into<String>, x: i32, y: i32, size: i32, weight: i32, color: u32) {
        let s = localize(s.into());
        self.texts.push(Txt { s, x, y, size, weight, color, icon: false, center_w: 0 });
    }
    fn text_c(&mut self, s: impl Into<String>, x: i32, y: i32, w: i32, size: i32, weight: i32, color: u32) {
        let s = localize(s.into());
        self.texts.push(Txt { s, x, y, size, weight, color, icon: false, center_w: w });
    }
    fn glyph(&mut self, g: u16, x: i32, y: i32, size: i32, color: u32) {
        self.texts.push(Txt { s: String::from_utf16_lossy(&[g]), x, y, size, weight: 400, color, icon: true, center_w: 0 });
    }
    /// Logical-units rounded rect fill.
    fn rrect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, r: f32, rgb: u32, a: f32) {
        let (a0, b0, a1, b1, rr) = (self.s(x0) as f32, self.s(y0) as f32, self.s(x1) as f32, self.s(y1) as f32, self.sf(r));
        self.canvas().fill_rrect(a0, b0, a1, b1, rr, rgb, a);
    }
    fn hline(&mut self, x0: i32, x1: i32, y: i32, rgb: u32) {
        let (a0, a1, b0) = (self.s(x0) as f32, self.s(x1) as f32, self.s(y) as f32);
        let h = self.s(1).max(1) as f32;
        self.canvas().fill_rrect(a0, b0, a1, b0 + h, 0.0, rgb, 1.0);
    }
    fn hit(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, hit: Hit) -> bool {
        self.hits.push((RECT { left: self.s(x0), top: self.s(y0), right: self.s(x1), bottom: self.s(y1) }, hit));
        self.hover == Some(hit)
    }
    /// 32x32 icon button.
    fn button(&mut self, x: i32, y: i32, glyph: u16, size: i32, hit: Hit) {
        if self.hit(x, y, x + 32, y + 32, hit) {
            let c = self.t.hover;
            self.rrect(x, y, x + 32, y + 32, 6.0, c, 0.09);
        }
        let c = self.t.sub;
        self.glyph(glyph, x + (32 - size) / 2, y + (32 - size) / 2, size, c);
    }

    fn finish(mut self) -> (i32, i32, Vec<u32>, Vec<(RECT, Hit)>) {
        self.flush_text();
        (self.w, self.h, self.px, self.hits)
    }

    /// Draw the queued text into the pixels now, so later shapes (overlays) cover it.
    fn flush_text(&mut self) {
        if self.texts.is_empty() { return; }
        unsafe {
            let screen = GetDC(0);
            let dc = CreateCompatibleDC(screen);
            ReleaseDC(0, screen);
            let b = bmi(self.w, self.h);
            let mut bits: *mut u8 = std::ptr::null_mut();
            let dib = CreateDIBSection(dc, &b, 0, &mut bits, std::ptr::null_mut(), 0);
            std::ptr::copy_nonoverlapping(self.px.as_ptr() as *const u8, bits, self.px.len() * 4);
            let old = SelectObject(dc, dib);
            SetBkMode(dc, 1);
            let var = font_exists("SegUIVar.ttf");
            let text_face = wide(if var { "Segoe UI Variable Text" } else { "Segoe UI" });
            let title_face = wide(if var { "Segoe UI Variable Display" } else { "Segoe UI" });
            let icon_face = wide(if font_exists("SegoeIcons.ttf") { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" });
            for t in &self.texts {
                let face = if t.icon { &icon_face } else if t.size >= 20 { &title_face } else { &text_face };
                let size = (t.size as f32 * self.k).round() as i32;
                let f = CreateFontW(-size, 0, 0, 0, t.weight, 0, 0, 0, 1, 0, 0, 5 /*CLEARTYPE*/, 0, face.as_ptr());
                let of = SelectObject(dc, f);
                SetTextColor(dc, (t.color & 0xFF) << 16 | (t.color & 0xFF00) | (t.color >> 16) & 0xFF);
                let tw = wide(&t.s);
                let x = (t.x as f32 * self.k).round() as i32;
                let y = (t.y as f32 * self.k).round() as i32;
                let (right, flags) = if t.center_w > 0 {
                    (x + (t.center_w as f32 * self.k).round() as i32, 0x1 /*CENTER*/)
                } else {
                    (self.w - (PAD as f32 * self.k) as i32 / 2, 0x8000 /*END_ELLIPSIS*/)
                };
                let mut r = RECT { left: x, top: y, right, bottom: y + size * 2 };
                DrawTextW(dc, tw.as_ptr(), -1, &mut r, 0x20 | 0x800 | flags /*SINGLELINE|NOPREFIX*/);
                SelectObject(dc, of);
                DeleteObject(f);
            }
            GdiFlush();
            std::ptr::copy_nonoverlapping(bits, self.px.as_mut_ptr() as *mut u8, self.px.len() * 4);
            SelectObject(dc, old);
            DeleteObject(dib);
            DeleteDC(dc);
        }
        self.texts.clear();
    }
}

// ---------------------------------------------------------------- main page

fn main_height(d: &Data) -> i32 {
    let con = d.rows.iter().filter(|r| !r.state.gone()).count() as i32;
    let dis = d.rows.len() as i32 - con;
    let mut y = 62;
    if con > 0 { y += 24 + con * ROW_H; }
    if dis > 0 { y += 12 + 24 + dis * ROW_H; }
    if con + dis == 0 { y += 40; }
    y + 54
}

fn render_main(p: &mut Painter, d: &Data) {
    let t_text = p.t.text;
    p.text(t("Dispositivos"), PAD, 16, 20, 600, t_text);
    let mut y = 62;
    if d.rows.is_empty() {
        let c = p.t.dim;
        p.text(t("Nenhum dispositivo compatível encontrado ainda."), PAD, y + 4, 12, 400, c);
        y += 40;
    }
    for absent in [false, true] {
        let rows: Vec<(usize, &Row)> = d.rows.iter().enumerate().filter(|(_, r)| r.state.gone() == absent).collect();
        if rows.is_empty() { continue; }
        if absent && y > 62 { y += 12; }
        let c = p.t.dim;
        p.text(if absent { "Desconectados" } else { "Conectados" }, PAD, y, 12, 400, c);
        y += 24;
        for (idx, r) in rows {
            let (main, sub) = if absent { (p.t.dim, p.t.dim) } else { (p.t.text, p.t.sub) };
            let openable = r.panel != Panel::None && !absent;
            if openable && p.hit(PAD / 2, y - 6, W - PAD / 2, y + ROW_H - 8, Hit::Open(idx)) {
                let c = p.t.hover;
                p.rrect(PAD / 2, y - 6, W - PAD / 2, y + ROW_H - 8, 6.0, c, 0.06);
            }
            p.glyph(r.glyph, PAD, y + 6, 26, main);
            p.text(r.name.clone(), TX, y + 2, 15, 600, main);
            p.glyph(r.conn_glyph, TX, y + 27, 12, sub);
            p.text(r.conn, TX + 20, y + 24, 12, 400, sub);
            let (lvl, label, fill) = match &r.state {
                RowState::Value { level, charging, stale_at } => {
                    let mut l = format!("{level}%");
                    if *charging { l.push_str(&format!("  ·  {}", t("Carregando"))); }
                    if let Some(a) = stale_at { l.push_str(&format!("  ·  {} {a}", t("visto às"))); }
                    let fill = if *charging { 0x22C55E } else if *level <= 20 { 0xEF4444 } else { p.t.sub };
                    (Some(*level), l, fill)
                }
                RowState::Loading => (None, "Lendo…".into(), p.t.dim),
                RowState::NoData => (None, "Sem resposta (desligado ou dormindo)".into(), p.t.dim),
                RowState::Charging => (None, "Carregando".into(), 0x22C55E),
                RowState::Online => (None, t("Conectado · sem leitura de bateria").into(), p.t.sub),
                RowState::Disconnected { last: None } => (None, "Desconectado".into(), p.t.dim),
                RowState::Disconnected { last: Some((l, at)) } => (Some(*l), format!("{}  ·  {} {l}% {} {at}", t("Desconectado"), t("último"), t("às")), p.t.dim),
            };
            if absent {
                p.button(W - PAD - 28, y + 14, G_REMOVE, 12, Hit::Remove(idx));
            } else if openable {
                let c = p.t.sub;
                p.glyph(G_CHEVRON, W - PAD - 18, y + 26, 14, c);
            }
            let bcol = if absent || lvl.is_none() { p.t.dim } else { p.t.sub };
            let (bx, by, bw, bh) = (p.s(TX) as f32, p.s(y + 47) as f32, p.s(20) as f32, p.s(10) as f32);
            p.canvas().battery(bx, by, bw, bh, lvl, bcol, fill);
            let lc = if lvl.is_some() && !absent { p.t.sub } else { p.t.dim };
            p.text(label, TX + 28, y + 43, 12, 400, lc);
            let sep = p.t.sep;
            p.hline(TX, W - PAD, y + ROW_H - 4, sep);
            y += ROW_H;
        }
    }
    y += 14;
    let status = if d.refreshing { "Atualizando…".to_string() }
        else if d.updated.is_empty() { "Lendo dispositivos…".into() }
        else { format!("{} {}", t("Atualizado às"), d.updated) };
    let c = p.t.dim;
    p.text(status, PAD, y + 8, 12, 400, c);
    p.button(W - PAD - 32, y, G_REFRESH, 16, Hit::Refresh);
    p.button(W - PAD - 68, y, G_GEAR, 16, Hit::Gear);
}

// ---------------------------------------------------------------- headset page

const HS_H: i32 = 508;
const CHIP_Y: i32 = 88;
const CHIP_H: i32 = 32;
const CHIP_GAP: i32 = 8;
const BAND_TOP: i32 = 200;
const BAND_BOT: i32 = 300;
const ST_Y: i32 = 434; // sidetone track centre
const BAND_LABELS: [&str; 5] = ["Graves", "Baixos", "Médios", "Altos", "Agudos"];

fn chip_rect(i: u32) -> (i32, i32, i32, i32) {
    let cw = (W - 2 * PAD - 2 * CHIP_GAP) / 3;
    let (col, row) = ((i % 3) as i32, (i / 3) as i32);
    let x = PAD + col * (cw + CHIP_GAP);
    let y = CHIP_Y + row * (CHIP_H + CHIP_GAP);
    (x, y, x + cw, y + CHIP_H)
}

fn band_x(i: usize) -> i32 {
    let cw = (W - 2 * PAD) / 5;
    PAD + i as i32 * cw + cw / 2
}

fn preset_label(i: usize, name: &str) -> String {
    if let Some(m) = mode(i as u32) { return m.label.into(); }
    match name {
        "Standard" | "" if i == 0 => "Padrão".into(),
        "Bass Boost" => "Graves".into(),
        "Shooter" => "Shooter".into(),
        n if n.starts_with("Audio Mode ") => format!("{} {}", t("Modo"), &n[11..]),
        "" => format!("{} {}", t("Modo"), i.saturating_sub(2)),
        n => n.to_string(),
    }
}

fn render_headset(p: &mut Painter, title: &str, hs: &Hs) {
    p.button(PAD - 8, 14, G_BACK, 14, Hit::Back);
    let c = p.t.text;
    let title = match hs { Hs::Ready(s) if !s.name.is_empty() => s.name.clone(), _ => title.to_string() };
    p.text(title, PAD + 30, 16, 20, 600, c);

    let s = match hs {
        Hs::Ready(s) => s,
        Hs::Loading => { let c = p.t.dim; p.text(t("Lendo ajustes do fone…"), PAD, 70, 13, 400, c); return; }
        Hs::Unavailable => { let c = p.t.dim; p.text(t("Fone desconectado ou indisponível."), PAD, 70, 13, 400, c); return; }
    };

    // Equalizer presets
    let c = p.t.dim;
    p.text(t("Equalizador"), PAD, 62, 12, 400, c);
    // Factory presets on the first row, the repurposed slots (in MODES order) on the second.
    let order = [0u32, 1, 2, MODES[0].slot, MODES[1].slot, MODES[2].slot];
    for (pos, &i) in order.iter().enumerate() {
        let (x0, y0, x1, y1) = chip_rect(pos as u32);
        let active = s.preset == i;
        let hovered = p.hit(x0, y0, x1, y1, Hit::Preset(i));
        let (bg, a, fg) = if active { (p.t.accent, 1.0, 0xFFFFFF) } else { (p.t.hover, if hovered { 0.12 } else { 0.06 }, p.t.text) };
        p.rrect(x0, y0, x1, y1, 6.0, bg, a);
        p.text_c(preset_label(i as usize, &s.names[i as usize]), x0, y0 + 8, x1 - x0, 13, if active { 600 } else { 400 }, fg);
    }

    // Bands
    let preset = s.preset.min(5) as usize;
    let editable = s.preset == CUSTOM_PRESET;
    let mid = (BAND_TOP + BAND_BOT) / 2;
    let range = (EQ_MAX as i32).max(1);
    for i in 0..5 {
        let x = band_x(i);
        let v = s.gains[preset][i] as i32;
        if editable { p.hit(x - 26, BAND_TOP - 12, x + 26, BAND_BOT + 12, Hit::Band(i)); }
        let (trk, acc, fg) = if editable { (p.t.track, p.t.accent, p.t.text) } else { (p.t.track, p.t.dim, p.t.dim) };
        p.rrect(x - 2, BAND_TOP, x + 2, BAND_BOT, 2.0, trk, 1.0);
        let vy = mid - v * (BAND_BOT - BAND_TOP) / 2 / range;
        let (a, b) = if vy < mid { (vy, mid) } else { (mid, vy) };
        if a != b { p.rrect(x - 2, a, x + 2, b, 2.0, acc, 1.0); }
        p.rrect(x - 6, mid, x + 6, mid + 1, 0.0, trk, 1.0);
        let thumb = if editable { 0xFFFFFF } else { p.t.dim };
        p.rrect(x - 8, vy - 8, x + 8, vy + 8, 8.0, acc, 1.0);
        p.rrect(x - 4, vy - 4, x + 4, vy + 4, 4.0, thumb, if editable { 1.0 } else { 0.0 });
        p.text_c(if v > 0 { format!("+{v}") } else { v.to_string() }, x - 26, BAND_TOP - 30, 52, 12, 600, fg);
        let lc = p.t.dim;
        p.text_c(BAND_LABELS[i], x - 30, BAND_BOT + 12, 60, 12, 400, lc);
    }
    let c = p.t.dim;
    if editable {
        p.text(t("Arraste as barras para ajustar"), PAD, 342, 12, 400, c);
        let hov = p.hit(W - PAD - 78, 334, W - PAD, 362, Hit::ResetEq);
        if hov { let h = p.t.hover; p.rrect(W - PAD - 78, 334, W - PAD, 362, 6.0, h, 0.09); }
        let a = p.t.accent;
        p.text_c(t("Restaurar"), W - PAD - 78, 340, 78, 12, 600, a);
    } else {
        let hint = match mode(s.preset) {
            Some(m) if !m.hint.is_empty() => m.hint,
            _ => "Escolha Personalizar para ajustar o EQ",
        };
        p.text(hint, PAD, 342, 12, 400, c);
    }
    let sep = p.t.sep;
    p.hline(PAD, W - PAD, 372, sep);

    // Microphone
    let c = p.t.dim;
    p.text(t("Microfone"), PAD, 382, 12, 400, c);
    let c = p.t.text;
    p.text(t("Ouvir a própria voz"), PAD, 406, 13, 400, c);
    let sub = p.t.sub;
    p.text_c(s.sidetone.to_string(), W - PAD - 30, 406, 30, 13, 600, sub);
    let (l, r) = (PAD + 6, W - PAD - 6);
    p.hit(PAD - 4, ST_Y - 12, W - PAD + 4, ST_Y + 14, Hit::Sidetone);
    let (trk, acc) = (p.t.track, p.t.accent);
    p.rrect(l, ST_Y, r, ST_Y + 4, 2.0, trk, 1.0);
    let tx = l + (r - l) * s.sidetone as i32 / 15;
    p.rrect(l, ST_Y, tx, ST_Y + 4, 2.0, acc, 1.0);
    p.rrect(tx - 8, ST_Y - 6, tx + 8, ST_Y + 10, 8.0, acc, 1.0);
    p.rrect(tx - 4, ST_Y - 2, tx + 4, ST_Y + 6, 4.0, 0xFFFFFF, 1.0);

    let c = p.t.text;
    p.text(t("Microfone mudo"), PAD, 464, 13, 400, c);
    let (sx0, sy0) = (W - PAD - 40, 464);
    p.hit(sx0 - 8, sy0 - 6, W - PAD + 4, sy0 + 26, Hit::Mute);
    if s.mic_muted {
        let a = p.t.accent;
        p.rrect(sx0, sy0, sx0 + 40, sy0 + 20, 10.0, a, 1.0);
        p.rrect(sx0 + 24, sy0 + 4, sx0 + 36, sy0 + 16, 6.0, 0xFFFFFF, 1.0);
    } else {
        let (d, bg) = (p.t.dim, p.t.bg);
        p.rrect(sx0, sy0, sx0 + 40, sy0 + 20, 10.0, d, 1.0);
        p.rrect(sx0 + 1, sy0 + 1, sx0 + 39, sy0 + 19, 9.0, bg, 1.0);
        p.rrect(sx0 + 4, sy0 + 4, sx0 + 16, sy0 + 16, 6.0, d, 1.0);
    }
}

// ---------------------------------------------------------------- render entry

// ---------------------------------------------------------------- mouse page

const MS_H: i32 = 702;
const LED_BOX: (i32, i32, i32, i32) = (W - PAD - 170, 618, W - PAD, 648);
const LED_ITEM_H: i32 = 26;
const G_DOWN: u16 = 0xE70D;
const G_CHECK: u16 = 0xE73E;
const M_DPI_SLIDER_Y: i32 = 152;
const M_SLEEP_SLIDER_Y: i32 = 506;
const SL_L: i32 = PAD + 6;
const SL_R: i32 = W - PAD - 6;

/// 40x20 on/off switch at (x, y).
fn switch(p: &mut Painter, x: i32, y: i32, on: bool, hit: Hit) {
    p.hit(x - 8, y - 6, x + 44, y + 26, hit);
    if on {
        let a = p.t.accent;
        p.rrect(x, y, x + 40, y + 20, 10.0, a, 1.0);
        p.rrect(x + 24, y + 4, x + 36, y + 16, 6.0, 0xFFFFFF, 1.0);
    } else {
        let (d, bg) = (p.t.dim, p.t.bg);
        p.rrect(x, y, x + 40, y + 20, 10.0, d, 1.0);
        p.rrect(x + 1, y + 1, x + 39, y + 19, 9.0, bg, 1.0);
        p.rrect(x + 4, y + 4, x + 16, y + 16, 6.0, d, 1.0);
    }
}

/// Horizontal slider across the page, `frac` in 0..=1.
fn hslider(p: &mut Painter, y: i32, frac: f32, hit: Hit) {
    p.hit(PAD - 4, y - 12, W - PAD + 4, y + 14, hit);
    let (trk, acc) = (p.t.track, p.t.accent);
    p.rrect(SL_L, y, SL_R, y + 4, 2.0, trk, 1.0);
    let tx = SL_L + ((SL_R - SL_L) as f32 * frac.clamp(0.0, 1.0)).round() as i32;
    p.rrect(SL_L, y, tx, y + 4, 2.0, acc, 1.0);
    p.rrect(tx - 8, y - 6, tx + 8, y + 10, 8.0, acc, 1.0);
    p.rrect(tx - 4, y - 2, tx + 4, y + 6, 4.0, 0xFFFFFF, 1.0);
}

/// Pill-shaped choice button; returns nothing, registers `hit`.
fn chip(p: &mut Painter, x0: i32, y0: i32, x1: i32, y1: i32, label: &str, active: bool, enabled: bool, hit: Hit) {
    let hovered = p.hit(x0, y0, x1, y1, hit);
    let (bg, a, fg) = if active { (p.t.accent, 1.0, 0xFFFFFF) }
        else { (p.t.hover, if hovered { 0.12 } else { 0.06 }, if enabled { p.t.text } else { p.t.dim }) };
    p.rrect(x0, y0, x1, y1, 6.0, bg, a);
    let ty = y0 + (y1 - y0 - 16) / 2;
    p.text_c(label, x0, ty, x1 - x0, 12, if active { 600 } else { 400 }, fg);
}

fn dpi_frac(dpi: u16) -> f32 {
    (dpi.saturating_sub(e9::DPI_MIN)) as f32 / (e9::DPI_MAX - e9::DPI_MIN) as f32
}

fn sleep_frac(m: u8) -> f32 {
    (m.saturating_sub(e9::SLEEP_MIN)) as f32 / (e9::SLEEP_MAX - e9::SLEEP_MIN) as f32
}

fn led_label(code: u8) -> &'static str {
    e9::LED_MODES.iter().find(|m| m.1 == code).map_or("Desconhecido", |m| m.0)
}

fn render_mouse(p: &mut Painter, title: &str, s: &E9Settings, led_open: bool) {
    p.button(PAD - 8, 14, G_BACK, 14, Hit::Back);
    let (text, dim, sub, sep) = (p.t.text, p.t.dim, p.t.sub, p.t.sep);
    p.text(title, PAD + 30, 16, 20, 600, text);

    // DPI levels
    p.text(t("DPI"), PAD, 62, 12, 400, dim);
    let n = e9::LEVELS as i32;
    let cw = (W - 2 * PAD - (n - 1) * 6) / n;
    for i in 0..e9::LEVELS {
        let x = PAD + i as i32 * (cw + 6);
        let enabled = s.mask & (1 << i) != 0;
        chip(p, x, 84, x + cw, 114, &s.dpi[i].to_string(), s.active as usize == i, enabled, Hit::MDpiLevel(i));
    }
    let a = s.active as usize;
    p.text(format!("{} {}", t("Nível"), a + 1), PAD, 126, 13, 400, text);
    p.text_c(format!("{} DPI", s.dpi[a]), W - PAD - 90, 126, 90, 13, 600, sub);
    hslider(p, M_DPI_SLIDER_Y, dpi_frac(s.dpi[a]), Hit::MDpi);
    p.hline(PAD, W - PAD, 178, sep);

    // Polling rate
    p.text(t("Taxa de atualização (Hz)"), PAD, 188, 12, 400, dim);
    let cw = (W - 2 * PAD - 3 * 8) / 4;
    for (i, (label, code)) in e9::POLLING.iter().enumerate() {
        let (col, row) = ((i % 4) as i32, (i / 4) as i32);
        let x = PAD + col * (cw + 8);
        let y = 210 + row * 36;
        chip(p, x, y, x + cw, y + 28, label, s.polling == *code, true, Hit::MPoll(i));
    }
    p.hline(PAD, W - PAD, 288, sep);

    // Sensor
    p.text(t("Sensor"), PAD, 298, 12, 400, dim);
    p.text(t("Altura de levantamento"), PAD, 322, 13, 400, text);
    let x2 = W - PAD - 52;
    let x1 = x2 - 58;
    chip(p, x1, 316, x1 + 52, 342, t("1 mm"), s.lod_mm == 1, true, Hit::MLod(1));
    chip(p, x2, 316, x2 + 52, 342, t("2 mm"), s.lod_mm == 2, true, Hit::MLod(2));
    for (i, (label, on, hit)) in [
        ("Angle snap", s.angle_snap, Hit::MAngle),
        ("Motion sync", s.motion_sync, Hit::MMotion),
        ("Ripple control", s.ripple, Hit::MRipple),
    ].into_iter().enumerate() {
        let y = 356 + i as i32 * 30;
        p.text(label, PAD, y, 13, 400, text);
        switch(p, W - PAD - 40, y, on, hit);
    }
    p.hline(PAD, W - PAD, 446, sep);

    // Power
    p.text(t("Energia"), PAD, 456, 12, 400, dim);
    p.text(t("Dormir após"), PAD, 478, 13, 400, text);
    p.text_c(format!("{} min", s.sleep_min), W - PAD - 70, 478, 70, 13, 600, sub);
    hslider(p, M_SLEEP_SLIDER_Y, sleep_frac(s.sleep_min), Hit::MSleep);
    p.text(t("Acordar ao mover"), PAD, 530, 13, 400, text);
    switch(p, W - PAD - 40, 530, s.wake_on_move, Hit::MWake);
    p.text(t("Apagar a luz em movimento"), PAD, 560, 13, 400, text);
    switch(p, W - PAD - 40, 560, s.light_off_moving, Hit::MLightOff);
    p.hline(PAD, W - PAD, 592, sep);

    // Lighting
    p.text(t("Iluminação"), PAD, 600, 12, 400, dim);
    p.text(t("Efeito"), PAD, 624, 13, 400, text);
    let (bx0, by0, bx1, by1) = LED_BOX;
    let hov = p.hit(bx0, by0, bx1, by1, Hit::MLedBox) || led_open;
    let hc = p.t.hover;
    p.rrect(bx0, by0, bx1, by1, 6.0, hc, if hov { 0.12 } else { 0.06 });
    p.text(led_label(s.led_mode), bx0 + 10, by0 + 6, 13, 400, text);
    p.glyph(G_DOWN, bx1 - 22, by0 + 9, 11, sub);

    // Colour swatches (used by the fixed effect; picking one switches to it)
    let fixed = s.led_mode == e9::LED_FIXED;
    p.text(t("Cor"), PAD, 666, 13, 400, if fixed { text } else { dim });
    let n = e9::LED_COLORS.len() as i32;
    let x0 = W - PAD - n * 26 + 4;
    for (i, &c) in e9::LED_COLORS.iter().enumerate() {
        let cx = x0 + i as i32 * 26;
        let cy = 662;
        let hovered = p.hit(cx - 2, cy - 2, cx + 22, cy + 22, Hit::MColor(i));
        if (fixed && s.led_rgb == c) || hovered {
            let (ring, a) = if fixed && s.led_rgb == c { (p.t.text, 1.0) } else { (p.t.dim, 0.6) };
            p.rrect(cx - 3, cy - 3, cx + 23, cy + 23, 13.0, ring, a);
            let bg = p.t.bg;
            p.rrect(cx - 1, cy - 1, cx + 21, cy + 21, 11.0, bg, 1.0);
        }
        let edge = p.t.sep;
        p.rrect(cx, cy, cx + 20, cy + 20, 10.0, edge, 1.0);
        p.rrect(cx + 1, cy + 1, cx + 19, cy + 19, 9.0, c, if fixed { 1.0 } else { 0.45 });
    }

    // Effect list, drawn last so it sits on top (opens upwards).
    if led_open {
        p.flush_text();
        let n = e9::LED_MODES.len() as i32;
        let (x0, x1) = (bx0, bx1);
        let y1 = by0 - 6;
        let y0 = y1 - n * LED_ITEM_H - 8;
        let menu_bg = if p.t.bg == 0x1C1C1C { 0x2B2B2B } else { 0xFFFFFF };
        let sep = p.t.sep;
        p.rrect(x0 - 1, y0 - 1, x1 + 1, y1 + 1, 8.0, sep, 1.0);
        p.rrect(x0, y0, x1, y1, 7.0, menu_bg, 1.0);
        for (i, (label, code)) in e9::LED_MODES.iter().enumerate() {
            let iy = y0 + 4 + i as i32 * LED_ITEM_H;
            if p.hit(x0, iy, x1, iy + LED_ITEM_H, Hit::MLed(i)) {
                let h = p.t.hover;
                p.rrect(x0 + 4, iy, x1 - 4, iy + LED_ITEM_H, 4.0, h, 0.10);
            }
            let cur = *code == s.led_mode;
            let col = if cur { p.t.accent } else { p.t.text };
            if cur { p.glyph(G_CHECK, x0 + 10, iy + 7, 11, col); }
            p.text(*label, x0 + 28, iy + 4, 13, if cur { 600 } else { 400 }, col);
        }
    }
}

// ---------------------------------------------------------------- keyboard page

const KB_H: i32 = 664;
const KB_TOP: i32 = 82;
const KB_ROW: i32 = 22;
const K_OPT_Y: i32 = 318;
const K_LED_BOX: (i32, i32, i32, i32) = (W - PAD - 170, 522, W - PAD, 550);
const K_BRIGHT_Y: i32 = 592;
const K_SPEED_Y: i32 = 640;
const K_ITEM_H: i32 = 23;

fn render_keyboard(p: &mut Painter, title: &str, v: &KbView) {
    p.button(PAD - 8, 14, G_BACK, 14, Hit::Back);
    let (text, dim, sub, sep, acc) = (p.t.text, p.t.dim, p.t.sub, p.t.sep, p.t.accent);
    p.text(title, PAD + 30, 16, 20, 600, text);

    match v.load {
        KbLoad::Loading => { p.text(t("Lendo o teclado…"), PAD, 70, 13, 400, dim); return; }
        KbLoad::Asleep => {
            p.text(t("O teclado está dormindo."), PAD, 70, 13, 600, text);
            p.text(t("Aperte qualquer tecla no FUN60 para continuar."), PAD, 92, 12, 400, dim);
            return;
        }
        KbLoad::Failed => {
            p.text(t("Não foi possível ler o teclado."), PAD, 70, 13, 400, dim);
            chip(p, PAD, 96, PAD + 130, 124, t("Tentar de novo"), false, true, Hit::KRetry);
            return;
        }
        KbLoad::Ready => {}
    }

    match v.notice {
        Some(n) => p.text(n, PAD, 58, 12, 600, 0xF59E0B),
        None => p.text(t("Camada Fn: escolha uma tecla"), PAD, 58, 12, 400, dim),
    }
    if v.notice.is_none() {
        let lbl = if v.reset_armed { "Confirmar?" } else { "Restaurar tudo" };
        chip(p, W - PAD - 104, 52, W - PAD, 76, lbl, v.reset_armed, true, Hit::KResetAll);
    }

    // Keyboard map (quarter-unit grid, 60 units per row).
    let unit = (W - 2 * PAD) as f32 / 60.0;
    for (r, row) in kbmap::ROWS.iter().enumerate() {
        let mut acc_u = 0u32;
        for &(idx, label, wq) in row.iter() {
            let x0 = PAD + (acc_u as f32 * unit).round() as i32;
            let x1 = PAD + ((acc_u + wq as u32) as f32 * unit).round() as i32 - 2;
            acc_u += wq as u32;
            let y0 = KB_TOP + r as i32 * KB_ROW;
            let y1 = y0 + KB_ROW - 2;
            let is_fn = idx == kbmap::FN_INDEX;
            let has = v.fnmap.get(idx as usize).map_or(false, |a| *a != [0; 4]);
            let selected = v.sel == idx;
            let hovered = if is_fn { false } else { p.hit(x0, y0, x1, y1, Hit::KKey(idx)) };
            let (bg, a, fg) = if selected { (acc, 1.0, 0xFFFFFF) }
                else if is_fn { (p.t.hover, 0.18, text) }
                else if has { (acc, if hovered { 0.45 } else { 0.28 }, text) }
                else { (p.t.hover, if hovered { 0.14 } else { 0.06 }, dim) };
            p.rrect(x0, y0, x1, y1, 3.0, bg, a);
            p.text_c(label, x0, y0 + 4, x1 - x0, 9, if selected || has { 600 } else { 400 }, fg);
        }
    }
    let ky = KB_TOP + 5 * KB_ROW + 6;

    // Selected key
    let sel = v.sel;
    let cur = v.fnmap.get(sel as usize).copied().unwrap_or([0; 4]);
    p.text(format!("Fn + {}", t(kbmap::key_label(sel))), PAD, ky + 4, 15, 600, text);
    let name = if v.capture { t("Pressione a tecla ou atalho…").to_string() } else { kbmap::action_name(cur) };
    p.text(name, PAD, ky + 26, 12, 400, if v.capture { acc } else { sub });
    let is_default = cur == kbmap::default_fn(sel);
    chip(p, W - PAD - 150, ky + 6, W - PAD - 78, ky + 32, t("Padrão"), false, !is_default, Hit::KRestore);
    chip(p, W - PAD - 72, ky + 6, W - PAD, ky + 32, t("Nenhuma"), cur == [0; 4], true, Hit::KClear);

    // Categories (2 rows x 3)
    let cy = ky + 48;
    let cw = (W - 2 * PAD - 2 * 8) / 3;
    for (i, (label, _)) in kbmap::CATEGORIES.iter().enumerate() {
        let (col, row) = ((i % 3) as i32, (i / 3) as i32);
        let x = PAD + col * (cw + 8);
        let y = cy + row * 32;
        chip(p, x, y, x + cw, y + 26, label, v.cat == i, true, Hit::KCat(i));
    }

    // Options of the chosen category
    let (_, items) = kbmap::CATEGORIES[v.cat];
    if v.cat == 0 {
        let lbl = if v.capture { "Cancelar gravação" } else { "Gravar tecla ou atalho" };
        chip(p, PAD, K_OPT_Y, W - PAD, K_OPT_Y + 30, lbl, v.capture, true, Hit::KCapture);
        p.text(t("Ou escolha uma tecla de navegação:"), PAD, K_OPT_Y + 38, 11, 400, dim);
        let nw = (W - 2 * PAD - 4 * 6) / 5;
        for (i, (label, hid)) in kbmap::NAV_KEYS.iter().enumerate() {
            let (col, row) = ((i % 5) as i32, (i / 5) as i32);
            let x = PAD + col * (nw + 6);
            let y = K_OPT_Y + 58 + row * 32;
            chip(p, x, y, x + nw, y + 26, label, cur == [0, 0, *hid, 0], true, Hit::KNav(i));
        }
        let wasd_on = kbmap::WASD_ARROWS.iter().all(|&(i, h)| v.fnmap.get(i as usize) == Some(&[0, 0, h, 0]));
        chip(p, PAD, K_OPT_Y + 128, W - PAD, K_OPT_Y + 156, t("WASD como setas (Fn + W A S D)"), wasd_on, true, Hit::KWasd);
    } else {
        for (i, (label, a)) in items.iter().enumerate() {
            let (col, row) = ((i % 3) as i32, (i / 3) as i32);
            let x = PAD + col * (cw + 8);
            let y = K_OPT_Y + row * 34;
            chip(p, x, y, x + cw, y + 28, label, *a == cur, true, Hit::KOpt(i));
        }
    }
    p.hline(PAD, W - PAD, 494, sep);

    // Lighting (ready-made effects)
    p.text(t("Iluminação"), PAD, 502, 12, 400, dim);
    p.text(t("Efeito"), PAD, 528, 13, 400, text);
    let (bx0, by0, bx1, by1) = K_LED_BOX;
    let hov = p.hit(bx0, by0, bx1, by1, Hit::KLedBox) || v.led_open;
    let hc = p.t.hover;
    p.rrect(bx0, by0, bx1, by1, 6.0, hc, if hov { 0.12 } else { 0.06 });
    p.text(kbmap::led_name(if led_is_off(&v.led) { 0 } else { v.led.mode }), bx0 + 10, by0 + 6, 13, 400, text);
    p.glyph(G_DOWN, bx1 - 22, by0 + 9, 11, sub);
    p.text(t("Brilho"), PAD, 566, 13, 400, text);
    p.text_c(v.led.bright.min(4).to_string(), W - PAD - 40, 566, 40, 13, 600, sub);
    hslider(p, K_BRIGHT_Y, v.led.bright.min(4) as f32 / 4.0, Hit::KBright);
    let speed = 4u8.saturating_sub(v.led.speed_raw.min(4));
    p.text(t("Velocidade"), PAD, 614, 13, 400, text);
    p.text_c(speed.to_string(), W - PAD - 40, 614, 40, 13, 600, sub);
    hslider(p, K_SPEED_Y, speed as f32 / 4.0, Hit::KSpeed);

    if v.led_open {
        p.flush_text();
        let n = kbmap::LED_EFFECTS.len() as i32;
        let (x0, x1) = (bx0, bx1);
        let y1 = by0 - 6;
        let y0 = y1 - n * K_ITEM_H - 8;
        let menu_bg = if p.t.bg == 0x1C1C1C { 0x2B2B2B } else { 0xFFFFFF };
        p.rrect(x0 - 1, y0 - 1, x1 + 1, y1 + 1, 8.0, sep, 1.0);
        p.rrect(x0, y0, x1, y1, 7.0, menu_bg, 1.0);
        for (i, (code, label)) in kbmap::LED_EFFECTS.iter().enumerate() {
            let iy = y0 + 4 + i as i32 * K_ITEM_H;
            if p.hit(x0, iy, x1, iy + K_ITEM_H, Hit::KLed(i)) {
                let h = p.t.hover;
                p.rrect(x0 + 4, iy, x1 - 4, iy + K_ITEM_H, 4.0, h, 0.10);
            }
            let cur = if led_is_off(&v.led) { *code == 0 } else { *code == v.led.mode };
            let col = if cur { acc } else { text };
            if cur { p.glyph(G_CHECK, x0 + 10, iy + 6, 11, col); }
            p.text(*label, x0 + 28, iy + 3, 13, if cur { 600 } else { 400 }, col);
        }
    }
}

// ---------------------------------------------------------------- gamepad page (8BitDo)

const PAD_H: i32 = 730;
const P_GRID_Y: i32 = 84;
const P_CELL_H: i32 = 40;
const P_SEL_Y: i32 = 272;
const P_OUT_Y: i32 = 306;
/// Range sliders: LT, RT, left stick, right stick.
const P_RANGE_Y: [i32; 4] = [462, 506, 574, 618];
const P_RUMBLE_Y: [i32; 2] = [662, 694];
const P_RUMBLE_X: i32 = PAD + 96;

fn range_max(i: usize) -> u8 { if i < 2 { u2::TRIG_MAX } else { u2::STICK_MAX } }

fn range_get(c: &u2::Config, s: usize, i: usize) -> (u8, u8) {
    if i < 2 { c.trigger(s, i) } else { c.stick(s, i - 2) }
}

fn range_set(c: &mut u2::Config, s: usize, i: usize, v: (u8, u8)) {
    if i < 2 { c.set_trigger(s, i, v) } else { c.set_stick(s, i - 2, v) }
}

fn slider_x(v: u8, max: u8) -> i32 {
    SL_L + ((SL_R - SL_L) as f32 * v as f32 / max as f32).round() as i32
}

/// Two-handle slider: active travel between `lo` and `hi` (0..=max).
fn range_slider(p: &mut Painter, y: i32, lo: u8, hi: u8, max: u8, hit: Hit) {
    p.hit(PAD - 4, y - 12, W - PAD + 4, y + 14, hit);
    let (trk, acc) = (p.t.track, p.t.accent);
    let (x0, x1) = (slider_x(lo, max), slider_x(hi, max));
    p.rrect(SL_L, y, SL_R, y + 4, 2.0, trk, 1.0);
    p.rrect(x0, y, x1, y + 4, 2.0, acc, 1.0);
    for x in [x0, x1] {
        p.rrect(x - 8, y - 6, x + 8, y + 10, 8.0, acc, 1.0);
        p.rrect(x - 4, y - 2, x + 4, y + 6, 4.0, 0xFFFFFF, 1.0);
    }
}

fn pct(v: u8, max: u8) -> u32 { (v as u32 * 100 + max as u32 / 2) / max as u32 }

fn render_gamepad(p: &mut Painter, title: &str, v: &PadView) {
    p.button(PAD - 8, 14, G_BACK, 14, Hit::Back);
    let (text, dim, sub, sep, acc) = (p.t.text, p.t.dim, p.t.sub, p.t.sep, p.t.accent);
    p.text(title, PAD + 30, 16, 20, 600, text);

    let c = match (v.load, &v.cfg) {
        (PadLoad::Ready, Some(c)) => c,
        (PadLoad::Loading, _) | (PadLoad::Ready, None) => {
            p.text(t("Lendo o controle…"), PAD, 70, 13, 400, dim);
            p.text(t("Ele fica pausado por alguns segundos."), PAD, 92, 12, 400, dim);
            return;
        }
        (PadLoad::NotFound, _) => {
            p.text(t("Controle não encontrado."), PAD, 70, 13, 600, text);
            p.text(t("Ligue-o (cabo ou receptor) e tente de novo."), PAD, 92, 12, 400, dim);
            chip(p, PAD, 118, PAD + 130, 146, t("Tentar de novo"), false, true, Hit::PRetry);
            return;
        }
        (PadLoad::Failed, _) => {
            p.text(t("Não foi possível ler o controle."), PAD, 70, 13, 400, dim);
            chip(p, PAD, 96, PAD + 130, 124, t("Tentar de novo"), false, true, Hit::PRetry);
            return;
        }
    };
    let s = c.slot();

    if v.saving {
        p.text(t("Gravando no controle…"), PAD, 58, 12, 600, 0xF59E0B);
    } else if v.error {
        p.text(t("Não foi possível salvar no controle."), PAD, 58, 12, 600, 0xF59E0B);
    } else {
        p.text(format!("{} {} · {}", t("Perfil"), s + 1, t("escolha um botão")), PAD, 58, 12, 400, dim);
    }
    let lbl = if v.reset_armed { t("Confirmar?") } else { t("Restaurar tudo") };
    chip(p, W - PAD - 104, 52, W - PAD, 76, lbl, v.reset_armed, true, Hit::PResetAll);

    // Inputs (5 x 4)
    let cw = (W - 2 * PAD - 4 * 6) / 5;
    for i in 0..20 {
        let (col, row) = ((i % 5) as i32, (i / 5) as i32);
        let x0 = PAD + col * (cw + 6);
        let y0 = P_GRID_Y + row * (P_CELL_H + 6);
        let (x1, y1) = (x0 + cw, y0 + P_CELL_H);
        let hovered = p.hit(x0, y0, x1, y1, Hit::PKey(i));
        let out = c.key(s, i);
        let changed = out != u2::default_output(i);
        let selected = v.sel == i;
        let (bg, a) = if selected { (acc, 1.0) } else { (p.t.hover, if hovered { 0.14 } else { 0.06 }) };
        p.rrect(x0, y0, x1, y1, 6.0, bg, a);
        let fg = if selected { 0xFFFFFF } else { text };
        p.text_c(u2::INPUTS[i], x0, y0 + 3, cw, 13, 600, fg);
        let ofg = if selected { 0xFFFFFF } else if changed { acc } else { dim };
        p.text_c(format!("→ {}", u2::output_label(out)), x0, y0 + 21, cw, 10, if changed { 600 } else { 400 }, ofg);
    }

    // Selected input
    let cur = c.key(s, v.sel);
    p.text(format!("{} → {}", u2::INPUTS[v.sel], u2::output_label(cur)), PAD, P_SEL_Y + 2, 15, 600, text);
    chip(p, W - PAD - 72, P_SEL_Y, W - PAD, P_SEL_Y + 26, t("Padrão"), false, cur != u2::default_output(v.sel), Hit::PDefault);

    // Outputs (7 per row)
    let ow = (W - 2 * PAD - 6 * 6) / 7;
    for (i, (label, bits)) in u2::OUTPUTS.iter().enumerate() {
        let (col, row) = ((i % 7) as i32, (i / 7) as i32);
        let x = PAD + col * (ow + 6);
        let y = P_OUT_Y + row * 32;
        chip(p, x, y, x + ow, y + 26, label, *bits == cur, true, Hit::POut(i));
    }
    p.hline(PAD, W - PAD, 408, sep);

    // Triggers and sticks: active travel (dead zone at the start, max at the end)
    let names = [t("Gatilho esquerdo (LT)"), t("Gatilho direito (RT)"), t("Analógico esquerdo"), t("Analógico direito")];
    p.text(t("Gatilhos · zona morta e curso"), PAD, 416, 12, 400, dim);
    p.text(t("Analógicos · zona morta e alcance"), PAD, 528, 12, 400, dim);
    for i in 0..4 {
        let (lo, hi) = range_get(c, s, i);
        let max = range_max(i);
        let y = P_RANGE_Y[i];
        p.text(names[i], PAD, y - 26, 13, 400, text);
        p.text_c(format!("{}% – {}%", pct(lo, max), pct(hi, max)), W - PAD - 100, y - 26, 100, 12, 600, sub);
        range_slider(p, y, lo, hi, max, Hit::PRange(i));
    }
    p.hline(PAD, W - PAD, 632, sep);

    // Rumble 0..5 per motor
    p.text(t("Vibração"), PAD, 640, 12, 400, dim);
    let rw = (W - PAD - P_RUMBLE_X - 5 * 5) / 6;
    for side in 0..2 {
        let y = P_RUMBLE_Y[side];
        p.text(if side == 0 { t("Esquerda") } else { t("Direita") }, PAD, y + 4, 13, 400, text);
        let cur = c.rumble(s, side);
        for lv in 0..=u2::RUMBLE_STEPS {
            let x = P_RUMBLE_X + lv as i32 * (rw + 5);
            let label = if lv == 0 { t("Off") } else { ["", "1", "2", "3", "4", "5"][lv as usize] };
            chip(p, x, y, x + rw, y + 24, label, lv == cur, true, Hit::PRumble(side, lv));
        }
    }
}

// ---------------------------------------------------------------- settings page

const ST_H: i32 = 430;

fn render_settings(p: &mut Painter) {
    p.button(PAD - 8, 14, G_BACK, 14, Hit::Back);
    let (text, dim, sep) = (p.t.text, p.t.dim, p.t.sep);
    p.text(t("Configurações"), PAD + 30, 16, 20, 600, text);

    p.text(t("Geral"), PAD, 62, 12, 400, dim);
    p.text(t("Iniciar com o Windows"), PAD, 88, 13, 400, text);
    switch(p, W - PAD - 40, 88, settings::autostart_enabled(), Hit::SAutostart);
    p.text(t("Mostrar desconectados"), PAD, 120, 13, 400, text);
    switch(p, W - PAD - 40, 120, settings::show_disconnected(), Hit::SShowDisc);

    let cw = (W - 2 * PAD - 3 * 6) / 4;
    let row = |p: &mut Painter, y: i32, labels: &[(&'static str, bool, Hit)]| {
        for (i, (label, on, hit)) in labels.iter().enumerate() {
            let x = PAD + i as i32 * (cw + 6);
            chip(p, x, y, x + cw, y + 28, t(label), *on, true, *hit);
        }
    };

    p.text(t("Idioma"), PAD, 160, 13, 400, text);
    let lang = settings::lang_choice();
    let langs: Vec<(&'static str, bool, Hit)> = settings::LANG_CHOICES.iter().map(|&(l, v)| (l, lang == v, Hit::SLang(v))).collect();
    row(p, 184, &langs);

    p.text(t("Verificar bateria a cada"), PAD, 228, 13, 400, text);
    let poll = settings::poll_secs();
    let polls: Vec<(&'static str, bool, Hit)> = settings::POLL_CHOICES.iter().enumerate().map(|(i, &(l, v))| (l, poll == v, Hit::SPoll(i))).collect();
    row(p, 252, &polls);

    p.text(t("Aviso de bateria baixa"), PAD, 296, 13, 400, text);
    let alert = settings::low_alert();
    let alerts: Vec<(&'static str, bool, Hit)> = settings::ALERT_CHOICES.iter().enumerate().map(|(i, &(l, v))| (l, alert == v, Hit::SAlert(i))).collect();
    row(p, 320, &alerts);

    p.hline(PAD, W - PAD, 366, sep);
    p.text(t("Sobre"), PAD, 376, 12, 400, dim);
    p.text(format!("Peripherals Lobby  ·  {} {}", t("Versão"), env!("CARGO_PKG_VERSION")), PAD, 398, 13, 400, text);
}

fn height_of(f: &Fly) -> i32 {
    match f.page {
        Page::Main => main_height(&f.data), Page::Headset => HS_H, Page::Mouse => MS_H,
        Page::Keyboard => KB_H, Page::Gamepad => PAD_H, Page::Settings => ST_H,
    }
}

fn render_fly(k: f32, f: &Fly, light: bool) -> (i32, i32, Vec<u32>, Vec<(RECT, Hit)>) {
    let mut p = Painter::new(k, W, height_of(f), light, f.drag.or(f.hover));
    match f.page {
        Page::Main => render_main(&mut p, &f.data),
        Page::Headset => render_headset(&mut p, &f.hs_title, &f.hs),
        Page::Mouse => render_mouse(&mut p, &f.m_title, &f.e9, f.led_open),
        Page::Keyboard => render_keyboard(&mut p, &f.k_title, &f.kb),
        Page::Gamepad => render_gamepad(&mut p, &f.p_title, &f.pad),
        Page::Settings => render_settings(&mut p),
    }
    p.finish()
}

fn bmi(w: i32, h: i32) -> BITMAPINFOHEADER {
    BITMAPINFOHEADER {
        biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: 0,
        biSizeImage: 0, biXPelsPerMeter: 0, biYPelsPerMeter: 0, biClrUsed: 0, biClrImportant: 0,
    }
}

fn dpi_scale() -> f32 {
    let mut pt = POINT::default();
    unsafe {
        GetCursorPos(&mut pt);
        let m = MonitorFromPoint(pt, 2);
        let (mut x, mut y) = (96u32, 96u32);
        GetDpiForMonitor(m, 0, &mut x, &mut y);
        x as f32 / 96.0
    }
}

fn window_scale(h: HWND) -> f32 {
    let mut r = RECT::default();
    unsafe { GetClientRect(h, &mut r) };
    if r.right > 0 { r.right as f32 / W as f32 } else { dpi_scale() }
}

// ---------------------------------------------------------------- input

/// Topmost hit: the last area registered wins (overlays are drawn last).
fn hit_at(hits: &[(RECT, Hit)], x: i32, y: i32) -> Option<Hit> {
    hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, h)| *h)
}

/// Update the dragged control's value from a client-area point.
fn drag_to(f: &mut Fly, k: f32, x: i32, y: i32) {
    let (lx, ly) = (x as f32 / k, y as f32 / k);
    let frac = ((lx - SL_L as f32) / (SL_R - SL_L) as f32).clamp(0.0, 1.0);
    if let Some(Hit::PRange(i)) = f.drag {
        let max = range_max(i);
        let val = (frac * max as f32).round() as u8;
        let handle = f.pad.handle;
        if let Some(c) = f.pad.cfg.as_mut() {
            let s = c.slot();
            let (mut lo, mut hi) = range_get(c, s, i);
            if handle == 0 { lo = val.min(hi.saturating_sub(1)); } else { hi = val.max(lo.saturating_add(1)).min(max); }
            range_set(c, s, i, (lo, hi));
        }
        return;
    }
    match f.drag {
        Some(Hit::KBright) => { f.kb.led.bright = (frac * 4.0).round() as u8; return; }
        Some(Hit::KSpeed) => { f.kb.led.speed_raw = 4 - (frac * 4.0).round() as u8; return; }
        Some(Hit::MDpi) => {
            let raw = e9::DPI_MIN as f32 + frac * (e9::DPI_MAX - e9::DPI_MIN) as f32;
            let v = ((raw / e9::DPI_STEP as f32).round() as u16 * e9::DPI_STEP).clamp(e9::DPI_MIN, e9::DPI_MAX);
            let a = f.e9.active as usize;
            f.e9.dpi[a] = v;
            return;
        }
        Some(Hit::MSleep) => {
            let v = e9::SLEEP_MIN as f32 + frac * (e9::SLEEP_MAX - e9::SLEEP_MIN) as f32;
            f.e9.sleep_min = v.round() as u8;
            return;
        }
        _ => {}
    }
    let Hs::Ready(s) = &mut f.hs else { return };
    match f.drag {
        Some(Hit::Band(i)) => {
            let mid = (BAND_TOP + BAND_BOT) as f32 / 2.0;
            let half = (BAND_BOT - BAND_TOP) as f32 / 2.0;
            let v = ((mid - ly) / half * EQ_MAX as f32).round() as i32;
            s.gains[s.preset.min(5) as usize][i] = v.clamp(EQ_MIN as i32, EQ_MAX as i32) as i8;
        }
        Some(Hit::Sidetone) => {
            let (l, r) = ((PAD + 6) as f32, (W - PAD - 6) as f32);
            s.sidetone = (((lx - l) / (r - l)) * 15.0).round().clamp(0.0, 15.0) as u8;
        }
        _ => {}
    }
}

enum Act { None, Refresh(fn()), Remove(fn(String), String), Audio(fn(AudioCmd), AudioCmd), E9(fn(E9Settings, Part), E9Settings, Part), Kb(fn(KbCmd), KbCmd), U2(fn(U2Cmd), U2Cmd), Resize }

/// Queue the edited controller config for writing.
fn pad_write(f: &mut Fly) -> Act {
    let Some(c) = f.pad.cfg.as_ref() else { return Act::None };
    f.pad.saving = true;
    f.pad.error = false;
    Act::U2(f.on_u2, U2Cmd::Write(c.clone()))
}

/// Fn-key capture: turn a physical key press (+ Ctrl/Shift/Alt) into an action.
fn capture_key(f: &mut Fly, vk: usize, l: LPARAM) -> Option<Act> {
    if !(f.page == Page::Keyboard && f.kb.capture) { return None; }
    // Wait for the real key while modifiers are held.
    if matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5) { return Some(Act::None); }
    let scan = ((l >> 16) & 0xFF) as u32;
    let ext = (l >> 24) & 1 == 1;
    let Some(hid) = kbmap::scan_to_hid(scan, ext) else { return Some(Act::None) };
    let mut mods = Vec::new();
    unsafe {
        if GetKeyState(0x11) < 0 { mods.push(224); }
        if GetKeyState(0x10) < 0 { mods.push(225); }
        if GetKeyState(0x12) < 0 { mods.push(226); }
    }
    let action = kbmap::combo(&mods, hid);
    f.kb.capture = false;
    let sel = f.kb.sel;
    f.kb.fnmap[sel as usize] = action;
    Some(Act::Kb(f.on_kb, KbCmd::SetFn(sel, action)))
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    const WM_ACTIVATE: u32 = 0x0006;
    const WM_PAINT: u32 = 0x000F;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_MOUSELEAVE: u32 = 0x02A3;
    const WM_KEYDOWN: u32 = 0x0100;
    let (x, y) = ((l & 0xFFFF) as i16 as i32, ((l >> 16) & 0xFFFF) as i16 as i32);
    match m {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let k = window_scale(h);
            FLY.with(|f| {
                if let Some(f) = f.borrow_mut().as_mut() {
                    let (pw, ph, px, hits) = render_fly(k, f, apps_light());
                    f.hits = hits;
                    let b = bmi(pw, ph);
                    SetDIBitsToDevice(dc, 0, 0, pw as u32, ph as u32, 0, 0, 0, ph as u32, px.as_ptr() as *const _, &b, 0);
                }
            });
            EndPaint(h, &ps);
            0
        }
        WM_ACTIVATE => {
            if w & 0xFFFF == 0 { hide(); }
            0
        }
        WM_KEYDOWN | 0x0104 /*WM_SYSKEYDOWN*/ => {
            let act = FLY.with(|f| f.borrow_mut().as_mut().and_then(|f| capture_key(f, w, l)));
            match act {
                Some(Act::Kb(cb, cmd)) => { InvalidateRect(h, std::ptr::null(), 0); cb(cmd); }
                Some(_) => {}
                None => if w == 0x1B { hide(); } else if m == 0x0104 { return DefWindowProcW(h, m, w, l); },
            }
            0
        }
        WM_LBUTTONDOWN => {
            let k = window_scale(h);
            FLY.with(|f| {
                if let Some(f) = f.borrow_mut().as_mut() {
                    if f.led_open || f.kb.led_open { return; }
                    if let Some(Hit::PRange(i)) = hit_at(&f.hits, x, y) {
                        if f.pad.saving { return; }
                        // Grab the handle nearest to the click.
                        if let Some(c) = f.pad.cfg.as_ref() {
                            let (lo, hi) = range_get(c, c.slot(), i);
                            let lx = (x as f32 / k).round() as i32;
                            let (d0, d1) = ((lx - slider_x(lo, range_max(i))).abs(), (lx - slider_x(hi, range_max(i))).abs());
                            f.pad.handle = if d0 < d1 || (d0 == d1 && lx < slider_x(lo, range_max(i))) { 0 } else { 1 };
                        }
                        f.drag = Some(Hit::PRange(i));
                        SetCapture(h);
                        drag_to(f, k, x, y);
                        InvalidateRect(h, std::ptr::null(), 0);
                        return;
                    }
                    if let Some(hit @ (Hit::Band(_) | Hit::Sidetone | Hit::MDpi | Hit::MSleep | Hit::KBright | Hit::KSpeed)) = hit_at(&f.hits, x, y) {
                        f.drag = Some(hit);
                        SetCapture(h);
                        drag_to(f, k, x, y);
                        InvalidateRect(h, std::ptr::null(), 0);
                    }
                }
            });
            0
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let k = window_scale(h);
            FLY.with(|f| {
                if let Some(f) = f.borrow_mut().as_mut() {
                    if f.drag.is_some() {
                        if m == WM_MOUSEMOVE { drag_to(f, k, x, y); InvalidateRect(h, std::ptr::null(), 0); }
                        return;
                    }
                    let over = if m == WM_MOUSEMOVE { hit_at(&f.hits, x, y) } else { None };
                    if over != f.hover {
                        f.hover = over;
                        InvalidateRect(h, std::ptr::null(), 0);
                    }
                }
            });
            if m == WM_MOUSEMOVE {
                let mut t = TRACKMOUSEEVENT { cbSize: 24, dwFlags: 2 /*TME_LEAVE*/, hwndTrack: h, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
            }
            0
        }
        WM_LBUTTONUP => {
            let act = FLY.with(|f| {
                let mut g = f.borrow_mut();
                let Some(f) = g.as_mut() else { return Act::None };
                InvalidateRect(h, std::ptr::null(), 0);
                // End of a drag: send the new value.
                if let Some(d) = f.drag.take() {
                    ReleaseCapture();
                    match d {
                        Hit::KBright | Hit::KSpeed => return Act::Kb(f.on_kb, KbCmd::SetLed(f.kb.led)),
                        Hit::PRange(_) => return pad_write(f),
                        Hit::MDpi => return Act::E9(f.on_e9, f.e9.clone(), Part::Dpi),
                        Hit::MSleep => return Act::E9(f.on_e9, f.e9.clone(), Part::Power),
                        _ => {}
                    }
                    let Hs::Ready(s) = &f.hs else { return Act::None };
                    return match d {
                        Hit::Band(_) => Act::Audio(f.on_audio, AudioCmd::Bands(s.preset, s.gains[s.preset.min(5) as usize])),
                        Hit::Sidetone => Act::Audio(f.on_audio, AudioCmd::Sidetone(s.sidetone)),
                        _ => Act::None,
                    };
                }
                let hit = hit_at(&f.hits, x, y);
                // An open effect list swallows any click outside it.
                if f.led_open && !matches!(hit, Some(Hit::MLed(_) | Hit::MLedBox)) {
                    f.led_open = false;
                    return Act::None;
                }
                if hit != Some(Hit::KResetAll) { f.kb.reset_armed = false; }
                if hit != Some(Hit::PResetAll) { f.pad.reset_armed = false; }
                if f.kb.led_open && !matches!(hit, Some(Hit::KLed(_) | Hit::KLedBox)) {
                    f.kb.led_open = false;
                    return Act::None;
                }
                let Some(hit) = hit else { return Act::None };
                match hit {
                    Hit::Refresh => { f.data.refreshing = true; Act::Refresh(f.on_refresh) }
                    Hit::Remove(i) => {
                        f.hover = None;
                        match f.data.rows.get(i) { Some(r) => Act::Remove(f.on_remove, r.key.clone()), None => Act::None }
                    }
                    Hit::Open(i) => {
                        let Some(row) = f.data.rows.get(i) else { return Act::None };
                        let (panel, name) = (row.panel, row.name.clone());
                        f.hover = None;
                        match panel {
                            Panel::Headset => {
                                f.hs_title = name;
                                if !matches!(f.hs, Hs::Ready(_)) { f.hs = Hs::Loading; }
                                f.page = Page::Headset;
                                (f.on_audio)(AudioCmd::Read);
                            }
                            Panel::Mouse => { f.m_title = name; f.page = Page::Mouse; }
                            Panel::Keyboard => {
                                f.k_title = name;
                                f.page = Page::Keyboard;
                                f.kb.load = KbLoad::Loading;
                                f.kb.capture = false;
                                (f.on_kb)(KbCmd::Read);
                            }
                            Panel::Gamepad => {
                                f.p_title = name;
                                f.page = Page::Gamepad;
                                if f.pad.cfg.is_none() || !f.pad.saving {
                                    f.pad.load = PadLoad::Loading;
                                    f.pad.error = false;
                                    (f.on_u2)(U2Cmd::Read);
                                }
                            }
                            Panel::None => return Act::None,
                        }
                        Act::Resize
                    }
                    Hit::MDpiLevel(i) => {
                        f.e9.active = i as u8;
                        f.e9.mask |= 1 << i; // selecting a level also enables it
                        Act::E9(f.on_e9, f.e9.clone(), Part::Dpi)
                    }
                    Hit::MPoll(i) => { f.e9.polling = e9::POLLING[i].1; Act::E9(f.on_e9, f.e9.clone(), Part::Polling) }
                    Hit::MLod(v) => { f.e9.lod_mm = v; Act::E9(f.on_e9, f.e9.clone(), Part::Lod) }
                    Hit::MAngle => { f.e9.angle_snap = !f.e9.angle_snap; Act::E9(f.on_e9, f.e9.clone(), Part::Sensor) }
                    Hit::MMotion => { f.e9.motion_sync = !f.e9.motion_sync; Act::E9(f.on_e9, f.e9.clone(), Part::Sensor) }
                    Hit::MRipple => { f.e9.ripple = !f.e9.ripple; Act::E9(f.on_e9, f.e9.clone(), Part::Sensor) }
                    Hit::MWake => { f.e9.wake_on_move = !f.e9.wake_on_move; Act::E9(f.on_e9, f.e9.clone(), Part::Power) }
                    Hit::MLightOff => { f.e9.light_off_moving = !f.e9.light_off_moving; Act::E9(f.on_e9, f.e9.clone(), Part::Power) }
                    Hit::MLedBox => { f.led_open = !f.led_open; f.hover = None; Act::None }
                    Hit::MLed(i) => {
                        f.led_open = false;
                        f.hover = None;
                        f.e9.led_mode = e9::LED_MODES[i].1;
                        Act::E9(f.on_e9, f.e9.clone(), Part::Led)
                    }
                    Hit::MColor(i) => {
                        f.e9.led_rgb = e9::LED_COLORS[i];
                        f.e9.led_mode = e9::LED_FIXED;
                        Act::E9(f.on_e9, f.e9.clone(), Part::Led)
                    }
                    Hit::MDpi | Hit::MSleep => Act::None,
                    Hit::KKey(i) => {
                        f.kb.sel = i;
                        f.kb.capture = false;
                        f.kb.cat = kbmap::category_of(f.kb.fnmap[i as usize]);
                        Act::None
                    }
                    Hit::KRestore | Hit::KClear | Hit::KOpt(_) => {
                        let sel = f.kb.sel;
                        let action = match hit {
                            Hit::KRestore => kbmap::default_fn(sel),
                            Hit::KClear => [0; 4],
                            Hit::KOpt(i) => kbmap::CATEGORIES[f.kb.cat].1[i].1,
                            _ => unreachable!(),
                        };
                        f.kb.capture = false;
                        f.kb.fnmap[sel as usize] = action;
                        if hit == Hit::KRestore { f.kb.cat = kbmap::category_of(action); }
                        Act::Kb(f.on_kb, KbCmd::SetFn(sel, action))
                    }
                    Hit::KCat(i) => { f.kb.cat = i; f.kb.capture = false; Act::None }
                    Hit::KCapture => { f.kb.capture = !f.kb.capture; Act::None }
                    Hit::KLedBox => { f.kb.led_open = !f.kb.led_open; f.hover = None; Act::None }
                    Hit::KLed(i) => {
                        f.kb.led_open = false;
                        f.hover = None;
                        let code = kbmap::LED_EFFECTS[i].0;
                        if code == 0 {
                            // Off = Static at brightness 0 (see led_is_off).
                            if f.kb.led.bright > 0 { f.kb.prev_bright = f.kb.led.bright; }
                            f.kb.led.mode = 1;
                            f.kb.led.bright = 0;
                        } else {
                            if f.kb.led.mode == 0 || f.kb.led.bright == 0 { f.kb.led.bright = f.kb.prev_bright.max(1); }
                            f.kb.led.mode = code;
                        }
                        Act::Kb(f.on_kb, KbCmd::SetLed(f.kb.led))
                    }
                    Hit::KRetry => { f.kb.load = KbLoad::Loading; Act::Kb(f.on_kb, KbCmd::Read) }
                    Hit::Gear => { f.page = Page::Settings; f.hover = None; Act::Resize }
                    Hit::SAutostart => { settings::set_autostart(!settings::autostart_enabled()); Act::None }
                    Hit::SShowDisc => {
                        settings::set_show_disconnected(!settings::show_disconnected());
                        (f.on_settings)();
                        Act::None
                    }
                    Hit::SLang(v) => { settings::set_lang_choice(v); (f.on_settings)(); Act::None }
                    Hit::SPoll(i) => { settings::set_poll_secs(settings::POLL_CHOICES[i].1); Act::None }
                    Hit::SAlert(i) => { settings::set_low_alert(settings::ALERT_CHOICES[i].1); Act::None }
                    Hit::KNav(i) => {
                        let sel = f.kb.sel;
                        let action = [0, 0, kbmap::NAV_KEYS[i].1, 0];
                        f.kb.capture = false;
                        f.kb.fnmap[sel as usize] = action;
                        Act::Kb(f.on_kb, KbCmd::SetFn(sel, action))
                    }
                    Hit::KWasd => {
                        // Toggle: arrows on, or back to the factory actions of W/A/S/D.
                        let on = kbmap::WASD_ARROWS.iter().all(|&(i, h)| f.kb.fnmap[i as usize] == [0, 0, h, 0]);
                        let list: Vec<(u8, [u8; 4])> = kbmap::WASD_ARROWS.iter()
                            .map(|&(i, h)| (i, if on { kbmap::default_fn(i) } else { [0, 0, h, 0] }))
                            .collect();
                        for &(i, a) in &list { f.kb.fnmap[i as usize] = a; }
                        f.kb.capture = false;
                        Act::Kb(f.on_kb, KbCmd::SetFnMany(list))
                    }
                    Hit::KResetAll => {
                        if !f.kb.reset_armed {
                            f.kb.reset_armed = true;
                            Act::None
                        } else {
                            f.kb.reset_armed = false;
                            f.kb.capture = false;
                            let list: Vec<(u8, [u8; 4])> = (1..128u8)
                                .filter(|&i| i != kbmap::FN_INDEX)
                                .filter(|&i| f.kb.fnmap[i as usize] != kbmap::default_fn(i))
                                .map(|i| (i, kbmap::default_fn(i)))
                                .collect();
                            for &(i, a) in &list { f.kb.fnmap[i as usize] = a; }
                            f.kb.cat = kbmap::category_of(f.kb.fnmap[f.kb.sel as usize]);
                            if list.is_empty() { Act::None } else { Act::Kb(f.on_kb, KbCmd::SetFnMany(list)) }
                        }
                    }
                    Hit::KBright | Hit::KSpeed => Act::None,
                    Hit::PKey(i) => { f.pad.sel = i; Act::None }
                    Hit::POut(_) | Hit::PDefault | Hit::PRumble(..) | Hit::PResetAll if f.pad.saving => Act::None,
                    Hit::POut(o) => {
                        let sel = f.pad.sel;
                        let Some(c) = f.pad.cfg.as_mut() else { return Act::None };
                        let s = c.slot();
                        c.set_key(s, sel, u2::OUTPUTS[o].1);
                        pad_write(f)
                    }
                    Hit::PDefault => {
                        let sel = f.pad.sel;
                        let Some(c) = f.pad.cfg.as_mut() else { return Act::None };
                        let s = c.slot();
                        c.set_key(s, sel, u2::default_output(sel));
                        pad_write(f)
                    }
                    Hit::PRumble(side, lv) => {
                        let Some(c) = f.pad.cfg.as_mut() else { return Act::None };
                        let s = c.slot();
                        c.set_rumble(s, side, lv);
                        pad_write(f)
                    }
                    Hit::PResetAll => {
                        if !f.pad.reset_armed { f.pad.reset_armed = true; return Act::None; }
                        f.pad.reset_armed = false;
                        let Some(c) = f.pad.cfg.as_mut() else { return Act::None };
                        let s = c.slot();
                        c.reset_slot(s);
                        pad_write(f)
                    }
                    Hit::PRetry => { f.pad.load = PadLoad::Loading; Act::U2(f.on_u2, U2Cmd::Read) }
                    Hit::PRange(_) => Act::None,
                    Hit::Back => { f.page = Page::Main; f.hover = None; f.led_open = false; f.kb.led_open = false; f.kb.capture = false; Act::Resize }
                    Hit::Preset(p) => {
                        if let Hs::Ready(s) = &mut f.hs {
                            s.preset = p;
                            if let Some(g) = mode(p).and_then(|m| m.gains) { s.gains[p as usize] = g; }
                        }
                        let cmd = if mode(p).is_some() { AudioCmd::Mode(p) } else { AudioCmd::Preset(p) };
                        Act::Audio(f.on_audio, cmd)
                    }
                    Hit::Mute => {
                        let Hs::Ready(s) = &mut f.hs else { return Act::None };
                        s.mic_muted = !s.mic_muted;
                        Act::Audio(f.on_audio, AudioCmd::MicMute(s.mic_muted))
                    }
                    Hit::ResetEq => {
                        let Hs::Ready(s) = &mut f.hs else { return Act::None };
                        let p = s.preset.min(5);
                        s.gains[p as usize] = [0; 5];
                        Act::Audio(f.on_audio, AudioCmd::Bands(p, [0; 5]))
                    }
                    Hit::Band(_) | Hit::Sidetone => Act::None,
                }
            });
            // Callbacks run with FLY released (they may call back into us).
            match act {
                Act::Refresh(cb) => cb(),
                Act::Remove(cb, key) => cb(key),
                Act::Audio(cb, cmd) => cb(cmd),
                Act::E9(cb, s, part) => cb(s, part),
                Act::Kb(cb, cmd) => cb(cmd),
                Act::U2(cb, cmd) => cb(cmd),
                Act::Resize => FLY.with(|f| if let Some(f) = f.borrow().as_ref() { place(f, false) }),
                Act::None => {}
            }
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

// ---------------------------------------------------------------- public API

pub fn init(inst: isize, on_refresh: fn(), on_remove: fn(String), on_audio: fn(AudioCmd), e9: E9Settings, on_e9: fn(E9Settings, Part), on_kb: fn(KbCmd), on_u2: fn(U2Cmd), on_settings: fn()) {
    unsafe {
        let cls = wide("PeripheralsLobbyFlyout");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, style: 0, lpfnWndProc: wndproc,
            cbClsExtra: 0, cbWndExtra: 0, hInstance: inst, hIcon: 0,
            hCursor: LoadCursorW(0, 32512 as *const u16), hbrBackground: 0,
            lpszMenuName: std::ptr::null(), lpszClassName: cls.as_ptr(), hIconSm: 0,
        };
        RegisterClassExW(&wc);
        // WS_POPUP; WS_EX_TOOLWINDOW | WS_EX_TOPMOST
        let hwnd = CreateWindowExW(0x80 | 0x8, cls.as_ptr(), cls.as_ptr(), 0x8000_0000u32, 0, 0, 10, 10, 0, 0, inst, std::ptr::null_mut());
        let round: u32 = 2;
        DwmSetWindowAttribute(hwnd, 33, &round as *const u32 as *const _, 4);
        FLY.with(|f| *f.borrow_mut() = Some(Fly {
            hwnd, data: Data::default(), page: Page::Main, hs: Hs::Loading, hs_title: String::new(),
            e9, m_title: String::new(), led_open: false, kb: KbView::default(), k_title: String::new(),
            pad: PadView::default(), p_title: String::new(),
            hidden_at: 0, hover: None, drag: None, hits: Vec::new(), on_refresh, on_remove, on_audio, on_e9, on_kb,
            on_u2, on_settings,
        }));
    }
}

pub fn set_data(d: Data) {
    FLY.with(|f| {
        if let Some(f) = f.borrow_mut().as_mut() {
            let before = height_of(f);
            f.data = d;
            unsafe {
                if IsWindowVisible(f.hwnd) != 0 {
                    if height_of(f) != before { place(f, false); }
                    InvalidateRect(f.hwnd, std::ptr::null(), 0);
                }
            }
        }
    });
}

/// Result from the keyboard settings thread.
pub fn set_kb_event(ev: KbEvent) {
    FLY.with(|f| {
        let Ok(mut g) = f.try_borrow_mut() else { return };
        let Some(f) = g.as_mut() else { return };
        let ready = f.kb.load == KbLoad::Ready;
        match ev {
            KbEvent::Asleep => {
                if ready { f.kb.notice = Some("Teclado dormindo: aperte uma tecla para aplicar"); }
                else { f.kb.load = KbLoad::Asleep; }
            }
            KbEvent::Ready { fnmap, led } => {
                f.kb.load = KbLoad::Ready;
                f.kb.fnmap = fnmap;
                f.kb.fnmap.resize(128, [0; 4]);
                f.kb.led = led;
                f.kb.notice = None;
                f.kb.cat = kbmap::category_of(f.kb.fnmap[f.kb.sel as usize]);
            }
            KbEvent::Saved => f.kb.notice = None,
            KbEvent::Failed => {
                if ready { f.kb.notice = Some("Não foi possível salvar no teclado."); }
                else { f.kb.load = KbLoad::Failed; }
            }
        }
        unsafe { InvalidateRect(f.hwnd, std::ptr::null(), 0) };
    });
}

/// Result from the 8BitDo controller thread.
pub fn set_u2_event(ev: U2Event) {
    FLY.with(|f| {
        let Ok(mut g) = f.try_borrow_mut() else { return };
        let Some(f) = g.as_mut() else { return };
        match ev {
            U2Event::Ready(c) => {
                if f.drag.is_none() { f.pad.cfg = Some(c); }
                f.pad.load = PadLoad::Ready;
            }
            U2Event::Saved => { f.pad.saving = false; f.pad.error = false; }
            U2Event::Failed | U2Event::NotFound => {
                if f.pad.saving { f.pad.saving = false; f.pad.error = true; }
                else { f.pad.load = if matches!(ev, U2Event::NotFound) { PadLoad::NotFound } else { PadLoad::Failed }; }
            }
        }
        unsafe { InvalidateRect(f.hwnd, std::ptr::null(), 0) };
    });
}

/// Fresh headset settings from the audio thread (None = headset unavailable).
pub fn set_headset(s: Option<HeadsetSettings>) {
    FLY.with(|f| {
        if let Some(f) = f.borrow_mut().as_mut() {
            if f.drag.is_some() { return; } // don't fight the user's drag
            f.hs = match s { Some(s) => Hs::Ready(s), None => Hs::Unavailable };
            unsafe { InvalidateRect(f.hwnd, std::ptr::null(), 0) };
        }
    });
}

fn hide() {
    FLY.with(|f| {
        if let Ok(mut g) = f.try_borrow_mut() {
            if let Some(f) = g.as_mut() {
                unsafe {
                    if IsWindowVisible(f.hwnd) != 0 {
                        ShowWindow(f.hwnd, 0);
                        f.hidden_at = GetTickCount();
                    }
                }
                f.hover = None;
                f.drag = None;
                f.led_open = false;
                f.kb.led_open = false;
                f.kb.capture = false;
                f.page = Page::Main;
            }
        }
    });
}

/// Size and position the panel above the taskbar. `at_cursor`: pick the
/// monitor under the cursor (on open); otherwise keep the current monitor.
unsafe fn place(f: &Fly, _at_cursor: bool) {
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    let k = dpi_scale();
    let s = |v: i32| (v as f32 * k).round() as i32;
    let (w, h) = (s(W), s(height_of(f)));
    let mon = MonitorFromPoint(POINT { x: pt.x, y: pt.y }, 2);
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    GetMonitorInfoW(mon, &mut mi);
    let wa = &mi.rcWork;
    let m = s(12);
    let x = (wa.right - w - m).max(wa.left + m);
    let top_taskbar = pt.y < wa.top;
    let y = if top_taskbar { wa.top + m } else { wa.bottom - h - m };
    let dark: u32 = if apps_light() { 0 } else { 1 };
    DwmSetWindowAttribute(f.hwnd, 20, &dark as *const u32 as *const _, 4);
    SetWindowPos(f.hwnd, -1 /*TOPMOST*/, x, y, w, h, 0x40 | 0x10 /*SHOWWINDOW|NOACTIVATE*/);
    InvalidateRect(f.hwnd, std::ptr::null(), 0);
}

/// Open the panel directly on the settings page (tray menu).
pub fn open_settings() {
    let hwnd = FLY.with(|f| {
        let mut g = f.borrow_mut();
        let f = g.as_mut()?;
        f.page = Page::Settings;
        f.hover = None;
        unsafe { place(f, true) };
        Some(f.hwnd)
    });
    if let Some(h) = hwnd {
        unsafe {
            SetForegroundWindow(h);
            InvalidateRect(h, std::ptr::null(), 0);
        }
    }
}

pub fn toggle() {
    let hwnd = FLY.with(|f| {
        let g = f.borrow();
        let f = g.as_ref()?;
        unsafe {
            if IsWindowVisible(f.hwnd) != 0 { return Some((f.hwnd, false)); }
            // The click that deactivated (and hid) us shouldn't reopen it.
            if GetTickCount().wrapping_sub(f.hidden_at) < 300 { return None; }
            place(f, true);
        }
        Some((f.hwnd, true))
    });
    match hwnd {
        Some((h, true)) => unsafe {
            SetForegroundWindow(h);
            InvalidateRect(h, std::ptr::null(), 0);
        },
        Some((_, false)) => hide(),
        None => {}
    }
}

/// Debug: renders both pages with sample data to BMP files (`--dump-icons`).
pub fn dump_sample(dir: &std::path::Path, rows: Vec<Row>, hs: HeadsetSettings) {
    let mk = |page, hs: Hs, hover| Fly {
        hwnd: 0, data: Data { rows: Vec::new(), updated: "14:32".into(), refreshing: false }, page, hs,
        hs_title: "PULSE Elite".into(), hidden_at: 0, hover, drag: None, hits: Vec::new(),
        e9: E9Settings::default(), m_title: "Solakaka E9 Pro".into(), led_open: false,
        kb: KbView::default(), k_title: "MonsGeek FUN60".into(),
        pad: PadView::default(), p_title: "8BitDo Ultimate".into(),
        on_refresh: || {}, on_remove: |_| {}, on_audio: |_| {}, on_e9: |_, _| {}, on_kb: |_| {}, on_u2: |_| {}, on_settings: || {},
    };
    for (lang, code) in [(crate::i18n::Lang::Pt, "pt"), (crate::i18n::Lang::En, "en"), (crate::i18n::Lang::Es, "es")] {
        crate::i18n::set(lang);
        let f = mk(Page::Settings, Hs::Loading, None);
        let (w, h, px, _) = render_fly(1.0, &f, false);
        crate::icon::write_bmp(&dir.join(format!("settings_{code}.bmp")), w as usize, h as usize, &px);
    }
    crate::i18n::set(crate::i18n::Lang::En);
    {
        let mut f = mk(Page::Main, Hs::Loading, None);
        f.data.rows = rows.iter().map(|r| Row { key: r.key.clone(), glyph: r.glyph, name: r.name.clone(), conn_glyph: r.conn_glyph,
            conn: crate::i18n::t(r.conn), state: match &r.state { RowState::Value { level, charging, stale_at } => RowState::Value { level: *level, charging: *charging, stale_at: stale_at.clone() },
            RowState::Disconnected { last } => RowState::Disconnected { last: last.clone() }, RowState::NoData => RowState::NoData, RowState::Loading => RowState::Loading, RowState::Charging => RowState::Charging, RowState::Online => RowState::Online }, panel: r.panel }).collect();
        let (w, h, px, _) = render_fly(1.0, &f, false);
        crate::icon::write_bmp(&dir.join("main_en.bmp"), w as usize, h as usize, &px);
    }
    crate::i18n::set(crate::i18n::Lang::Es);
    {
        let mut f = mk(Page::Keyboard, Hs::Loading, None);
        f.kb.load = KbLoad::Ready;
        for (i, a) in kbmap::DEFAULT_FN.iter() { if *i != 0 { f.kb.fnmap[*i as usize] = *a; } }
        f.kb.led = Led { mode: 1, speed_raw: 2, bright: 4, flags: 7, rgb: [180, 180, 180] };
        let (w, h, px, _) = render_fly(1.0, &f, false);
        crate::icon::write_bmp(&dir.join("keyboard_es.bmp"), w as usize, h as usize, &px);
    }
    crate::i18n::set(crate::i18n::Lang::Pt);
    {
        let mut fnmap = vec![[0u8; 4]; 128];
        for (i, a) in kbmap::DEFAULT_FN.iter() { if *i != 0 { fnmap[*i as usize] = *a; } }
        let led = Led { mode: 1, speed_raw: 2, bright: 4, flags: 7, rgb: [180, 180, 180] };
        for (name, cat, open) in [("keyboard_dark", 2usize, false), ("keyboard_key", 0, false), ("keyboard_ledmenu", 2, true)] {
            let mut f = mk(Page::Keyboard, Hs::Loading, Some(Hit::KKey(8)));
            f.kb.load = KbLoad::Ready;
            f.kb.fnmap = fnmap.clone();
            f.kb.led = led;
            f.kb.cat = cat;
            f.kb.led_open = open;
            if cat == 0 { f.kb.sel = 8; f.kb.capture = true; }
            let (w, h, px, _) = render_fly(1.0, &f, false);
            crate::icon::write_bmp(&dir.join(format!("{name}.bmp")), w as usize, h as usize, &px);
        }
    }
    for (name, light, open) in [("mouse_dark", false, false), ("mouse_light", true, false), ("mouse_ledmenu_dark", false, true)] {
        let mut f = mk(Page::Mouse, Hs::Loading, Some(if open { Hit::MLed(5) } else { Hit::MPoll(3) }));
        f.led_open = open;
        if !open { f.e9.led_mode = e9::LED_FIXED; f.e9.led_rgb = 0x00FFFF; }
        let (w, h, px, _) = render_fly(1.0, &f, light);
        crate::icon::write_bmp(&dir.join(format!("{name}.bmp")), w as usize, h as usize, &px);
    }
    {
        // Gamepad page with the config captured from the controller (P1->B, P2->L3, RT ends at 171).
        let mut raw = vec![0xFFu8; u2::CFG_LEN];
        raw[16..20].copy_from_slice(&[3, 0, 0, 0]);
        let mut c = u2::Config { raw };
        c.reset_slot(0);
        c.set_key(0, 18, 0x1000);
        c.set_key(0, 19, 0x2);
        c.set_trigger(0, 1, (0, 171));
        c.set_stick(0, 0, (19, 128));
        c.set_rumble(0, 0, 3);
        for (name, light, sel) in [("gamepad_dark", false, 18usize), ("gamepad_light", true, 3)] {
            let mut f = mk(Page::Gamepad, Hs::Loading, Some(Hit::POut(1)));
            f.pad.load = PadLoad::Ready;
            f.pad.cfg = Some(c.clone());
            f.pad.sel = sel;
            let (w, h, px, _) = render_fly(1.0, &f, light);
            crate::icon::write_bmp(&dir.join(format!("{name}.bmp")), w as usize, h as usize, &px);
        }
    }
    let mut f = mk(Page::Main, Hs::Loading, Some(Hit::Open(3)));
    f.data.rows = rows;
    for (name, light) in [("flyout_dark", false), ("flyout_light", true)] {
        let (w, h, px, _) = render_fly(1.0, &f, light);
        crate::icon::write_bmp(&dir.join(format!("{name}.bmp")), w as usize, h as usize, &px);
    }
    let mut factory = hs.clone();
    factory.preset = 2;
    let mut boost = hs.clone();
    boost.preset = MODES[1].slot;
    boost.gains[MODES[1].slot as usize] = MODES[1].gains.unwrap();
    let mut custom = hs;
    custom.preset = CUSTOM_PRESET;
    custom.gains[CUSTOM_PRESET as usize] = [4, 2, 0, -2, 3];
    for (name, s, light) in [("headset_factory_dark", factory, false), ("headset_boost_dark", boost, false), ("headset_custom_dark", custom.clone(), false), ("headset_custom_light", custom, true)] {
        let f = mk(Page::Headset, Hs::Ready(s), Some(Hit::Preset(4)));
        let (w, h, px, _) = render_fly(1.0, &f, light);
        crate::icon::write_bmp(&dir.join(format!("{name}.bmp")), w as usize, h as usize, &px);
    }
}
