//! FUN60 (61-key ANSI) tables: physical layout <-> matrix index, the Fn-action
//! catalog shown in the panel, names, and scan-code -> HID usage for capture.

/// (matrix index, label, width in quarter-units). Rows are 60 quarter-units wide.
pub const ROWS: [&[(u8, &str, u8)]; 5] = [
    &[(1, "Esc", 4), (7, "1", 4), (13, "2", 4), (19, "3", 4), (25, "4", 4), (31, "5", 4), (37, "6", 4),
      (43, "7", 4), (49, "8", 4), (55, "9", 4), (61, "0", 4), (67, "-", 4), (73, "=", 4), (79, "Bksp", 8)],
    &[(2, "Tab", 6), (8, "Q", 4), (14, "W", 4), (20, "E", 4), (26, "R", 4), (32, "T", 4), (38, "Y", 4),
      (44, "U", 4), (50, "I", 4), (56, "O", 4), (62, "P", 4), (68, "[", 4), (74, "]", 4), (80, "\\", 6)],
    &[(3, "Caps", 7), (9, "A", 4), (15, "S", 4), (21, "D", 4), (27, "F", 4), (33, "G", 4), (39, "H", 4),
      (45, "J", 4), (51, "K", 4), (57, "L", 4), (63, ";", 4), (69, "'", 4), (81, "Enter", 9)],
    &[(4, "Shift", 9), (16, "Z", 4), (22, "X", 4), (28, "C", 4), (34, "V", 4), (40, "B", 4), (46, "N", 4),
      (52, "M", 4), (58, ",", 4), (64, ".", 4), (70, "/", 4), (76, "Shift", 11)],
    &[(5, "Ctrl", 5), (17, "Win", 5), (23, "Alt", 5), (41, "Espaço", 25), (65, "Alt", 5), (71, "Fn", 5),
      (77, "Menu", 5), (83, "Ctrl", 5)],
];

/// The Fn key itself (not remappable on the Fn layer).
pub const FN_INDEX: u8 = 71;

pub fn key_label(index: u8) -> &'static str {
    ROWS.iter().flat_map(|r| r.iter()).find(|k| k.0 == index).map_or("?", |k| k.1)
}

/// Factory Fn layer of this FUN60 MAX (read from the keyboard on 2026-12-13).
pub const DEFAULT_FN: [(u8, [u8; 4]); 41] = [
    (1, [0, 0, 0x35, 0]), (7, [0, 0, 0x3A, 0]), (13, [0, 0, 0x3B, 0]), (17, [0x0A, 3, 0, 0]),
    (19, [0, 0, 0x3C, 0]), (20, [0x0E, 0, 0, 0]), (25, [0, 0, 0x3D, 0]), (26, [0x0E, 0, 1, 0]),
    (28, [3, 0, 0x92, 1]), (31, [0, 0, 0x3E, 0]), (32, [0x0E, 0, 2, 0]), (33, [8, 0, 4, 0]),
    (37, [0, 0, 0x3F, 0]), (38, [0x0E, 0, 5, 0]), (39, [8, 0, 4, 1]), (41, [0x0A, 8, 0, 0]),
    (43, [0, 0, 0x40, 0]), (44, [0x0E, 0, 6, 0]), (45, [8, 0, 4, 2]), (49, [0, 0, 0x41, 0]),
    (50, [0, 0, 0x49, 0]), (51, [8, 0, 4, 3]), (52, [3, 0, 0xE2, 0]), (55, [0, 0, 0x42, 0]),
    (57, [0x0A, 0x0C, 0, 0]), (58, [3, 0, 0xEA, 0]), (61, [0, 0, 0x43, 0]), (62, [0, 0, 0x46, 0]),
    (63, [0x0D, 3, 1, 0]), (64, [3, 0, 0xE9, 0]), (65, [0x0A, 0x0B, 0, 0]), (67, [0, 0, 0x44, 0]),
    (68, [0x0D, 2, 2, 0]), (69, [0x0D, 3, 2, 0]), (70, [0x0D, 5, 0, 0]), (73, [0, 0, 0x45, 0]),
    (74, [0x0D, 2, 1, 0]), (79, [0, 0, 0x4C, 0]), (80, [0x0D, 5, 1, 0]), (81, [0x0D, 1, 0, 0]),
    (0, [0, 0, 0, 0]),
];

pub fn default_fn(index: u8) -> [u8; 4] {
    DEFAULT_FN.iter().find(|d| d.0 == index && index != 0).map_or([0; 4], |d| d.1)
}

/// Category name + its actions (label, 4-byte action).
pub const CATEGORIES: [(&str, &[(&str, [u8; 4])]); 6] = [
    ("Tecla", &[]), // captured from the keyboard
    ("Mídia", &[
        ("Play/Pause", [3, 0, 205, 0]), ("Próxima", [3, 0, 181, 0]), ("Anterior", [3, 0, 182, 0]),
        ("Parar", [3, 0, 183, 0]), ("Mudo", [3, 0, 226, 0]), ("Volume −", [3, 0, 234, 0]),
        ("Volume +", [3, 0, 233, 0]), ("Player", [3, 0, 131, 1]),
    ]),
    ("Sistema", &[
        ("Calculadora", [3, 0, 146, 1]), ("Meu PC", [3, 0, 148, 1]), ("E-mail", [3, 0, 138, 1]),
        ("Navegador", [3, 0, 35, 2]), ("Pesquisar", [3, 0, 33, 2]), ("Bloquear PC", [0, 0, 227, 15]),
        ("Área de trab.", [0, 0, 227, 7]), ("Explorador", [0, 0, 227, 8]), ("Ger. tarefas", [0, 224, 225, 41]),
        ("Brilho tela −", [3, 0, 112, 0]), ("Brilho tela +", [3, 0, 111, 0]), ("Suspender", [2, 0, 130, 0]),
        ("Trava Win", [10, 3, 0, 0]),
    ]),
    ("Luz", &[
        ("Próx. efeito", [13, 1, 0, 0]), ("Brilho +", [13, 2, 1, 0]), ("Brilho −", [13, 2, 2, 0]),
        ("Velocidade +", [13, 3, 1, 0]), ("Velocidade −", [13, 3, 2, 0]), ("Cor ▶", [13, 5, 1, 0]),
        ("Cor ◀", [13, 5, 0, 0]),
    ]),
    ("Conexão", &[
        ("Bluetooth 1", [14, 0, 0, 0]), ("Bluetooth 2", [14, 0, 1, 0]), ("Bluetooth 3", [14, 0, 2, 0]),
        ("2.4 GHz", [14, 0, 5, 0]), ("Cabo USB", [14, 0, 6, 0]),
    ]),
    ("Perfil", &[
        ("Perfil 1", [8, 0, 4, 0]), ("Perfil 2", [8, 0, 4, 1]), ("Perfil 3", [8, 0, 4, 2]),
        ("Perfil 4", [8, 0, 4, 3]), ("Próx. perfil", [8, 0, 3, 0]),
    ]),
];

/// Navigation keys offered as ready-made buttons (label, HID usage).
pub const NAV_KEYS: [(&str, u8); 10] = [
    ("↑", 82), ("←", 80), ("↓", 81), ("→", 79), ("Home", 74),
    ("End", 77), ("PgUp", 75), ("PgDn", 78), ("Ins", 73), ("Del", 76),
];

/// Fn+W/A/S/D -> arrows (matrix index, HID usage).
pub const WASD_ARROWS: [(u8, u8); 4] = [(14, 82), (9, 80), (15, 81), (21, 79)];

/// Category index an action belongs to (0 = key/combo).
pub fn category_of(a: [u8; 4]) -> usize {
    for (ci, (_, items)) in CATEGORIES.iter().enumerate() {
        if items.iter().any(|i| i.1 == a) { return ci; }
    }
    0
}

pub fn hid_name(h: u8) -> String {
    let s = match h {
        4..=29 => return ((b'A' + h - 4) as char).to_string(),
        30..=38 => return ((b'1' + h - 30) as char).to_string(),
        39 => "0", 40 => "Enter", 41 => "Esc", 42 => "Backspace", 43 => "Tab", 44 => "Espaço",
        45 => "-", 46 => "=", 47 => "[", 48 => "]", 49 => "\\", 51 => ";", 52 => "'", 53 => "`",
        54 => ",", 55 => ".", 56 => "/", 57 => "Caps Lock",
        58..=69 => return format!("F{}", h - 57),
        70 => "PrintScreen", 71 => "Scroll Lock", 72 => "Pause", 73 => "Insert", 74 => "Home",
        75 => "Page Up", 76 => "Delete", 77 => "End", 78 => "Page Down", 79 => "→", 80 => "←",
        81 => "↓", 82 => "↑", 100 => "\\ (ISO)", 101 => "Menu",
        104..=115 => return format!("F{}", h - 91),
        224 => "Ctrl", 225 => "Shift", 226 => "Alt", 227 => "Win", 228 => "Ctrl dir.",
        229 => "Shift dir.", 230 => "Alt dir.", 231 => "Win dir.",
        _ => return format!("0x{h:02X}"),
    };
    s.to_string()
}

/// Human name of a 4-byte action.
pub fn action_name(a: [u8; 4]) -> String {
    use crate::i18n::t;
    if a == [0; 4] { return t("Nenhuma").into(); }
    for (_, items) in CATEGORIES.iter() {
        if let Some(i) = items.iter().find(|i| i.1 == a) { return t(i.0).to_string(); }
    }
    if a[0] == 0 {
        let parts: Vec<String> = a[1..].iter().filter(|&&b| b != 0)
            .map(|&b| { let n = hid_name(b); crate::i18n::tr(&n).map_or(n, |x| x.to_string()) })
            .collect();
        return parts.join(" + ");
    }
    format!("{} ({:02X} {:02X} {:02X})", t("Função do teclado"), a[0], a[1], a[2])
}

/// Set-1 scan code (+ extended flag) -> HID usage.
pub fn scan_to_hid(scan: u32, ext: bool) -> Option<u8> {
    let h = if ext {
        match scan {
            0x1C => 40, 0x37 => 70, 0x47 => 74, 0x48 => 82, 0x49 => 75, 0x4B => 80, 0x4D => 79,
            0x4F => 77, 0x50 => 81, 0x51 => 78, 0x52 => 73, 0x53 => 76, 0x5D => 101,
            _ => return None,
        }
    } else {
        match scan {
            0x01 => 41, 0x02..=0x0A => 30 + (scan - 0x02) as u8, 0x0B => 39, 0x0C => 45, 0x0D => 46,
            0x0E => 42, 0x0F => 43,
            0x10 => 20, 0x11 => 26, 0x12 => 8, 0x13 => 21, 0x14 => 23, 0x15 => 28, 0x16 => 24,
            0x17 => 12, 0x18 => 18, 0x19 => 19, 0x1A => 47, 0x1B => 48, 0x1C => 40,
            0x1E => 4, 0x1F => 22, 0x20 => 7, 0x21 => 9, 0x22 => 10, 0x23 => 11, 0x24 => 13,
            0x25 => 14, 0x26 => 15, 0x27 => 51, 0x28 => 52, 0x29 => 53, 0x2B => 49,
            0x2C => 29, 0x2D => 27, 0x2E => 6, 0x2F => 25, 0x30 => 5, 0x31 => 17, 0x32 => 16,
            0x33 => 54, 0x34 => 55, 0x35 => 56, 0x39 => 44, 0x3A => 57,
            0x3B..=0x44 => 58 + (scan - 0x3B) as u8, 0x57 => 68, 0x58 => 69, 0x46 => 71,
            0x56 => 100, 0x64..=0x6E => 104 + (scan - 0x64) as u8,
            _ => return None,
        }
    };
    Some(h)
}

/// Build a key/combo action: up to two modifiers (HID 224..231) + one key.
pub fn combo(mods: &[u8], key: u8) -> [u8; 4] {
    match mods {
        [] => [0, 0, key, 0],
        [m] => [0, 0, *m, key],
        [m1, m2, ..] => [0, *m1, *m2, key],
    }
}

/// Lighting effects offered (code, Portuguese name), FUN60 light layout.
pub const LED_EFFECTS: [(u8, &str); 21] = [
    (0, "Desligado"), (1, "Fixo"), (2, "Respiração"), (18, "Meteoro"), (5, "Ondulação"),
    (23, "Trem"), (17, "Chuva"), (9, "Convergência"), (7, "Serpente"), (3, "Neon"), (4, "Onda"),
    (6, "Gotas"), (8, "Reativo"), (10, "Onda senoidal"), (11, "Caleidoscópio"), (12, "Onda em linha"),
    (14, "Laser"), (15, "Onda circular"), (16, "Deslumbrante"), (19, "Reativo inverso"),
    (24, "Fogos de artifício"),
];

pub fn led_name(code: u8) -> &'static str {
    LED_EFFECTS.iter().find(|e| e.0 == code).map_or("Outro", |e| e.1)
}
