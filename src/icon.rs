//! The single tray icon: one rounded "level pill" per device, side by side,
//! filled from the bottom with that device's charge.
use crate::gfx::{self, Canvas};
use crate::win::*;

/// `levels`: one entry per device; None = unknown/disconnected.
pub fn make(levels: &[Option<(u8, bool)>], light: bool) -> HICON {
    let s = unsafe { GetSystemMetrics(49 /*SM_CXSMICON*/) }.clamp(16, 64);
    let mut px = render(s, levels, light);
    gfx::unpremultiply(&mut px);
    unsafe { to_hicon(s, &px) }
}

pub fn render(s: i32, levels: &[Option<(u8, bool)>], light: bool) -> Vec<u32> {
    let mut px = vec![0u32; (s * s) as usize];
    let mut c = Canvas::new(s, s, &mut px);
    let fg = if light { 0x1A1A1A } else { 0xFFFFFF };
    let n = levels.len().max(1) as f32;
    let sf = s as f32;
    let pad_x = (sf * 0.09).max(1.0);
    let pad_y = (sf * 0.06).max(0.5);
    let gap_ratio = 0.45;
    let bw = (sf - 2.0 * pad_x) / (n + (n - 1.0) * gap_ratio);
    let gap = bw * gap_ratio;
    let (top, bottom) = (pad_y, sf - pad_y);
    let r = bw / 2.0;
    for (i, lv) in levels.iter().enumerate() {
        let x0 = pad_x + i as f32 * (bw + gap);
        let x1 = x0 + bw;
        // track
        c.fill_rrect(x0, top, x1, bottom, r, fg, if light { 0.22 } else { 0.28 });
        if let Some((level, charging)) = *lv {
            let h = (bottom - top) * level as f32 / 100.0;
            let h = h.max(bw); // keep it a pill even when nearly empty
            c.fill_rrect(x0, bottom - h, x1, bottom, r, gfx::level_color(level, charging), 1.0);
        }
    }
    px
}

unsafe fn to_hicon(s: i32, px: &[u32]) -> HICON {
    let screen = GetDC(0);
    let bmi = BITMAPINFOHEADER {
        biSize: 40, biWidth: s, biHeight: -s, biPlanes: 1, biBitCount: 32, biCompression: 0,
        biSizeImage: 0, biXPelsPerMeter: 0, biYPelsPerMeter: 0, biClrUsed: 0, biClrImportant: 0,
    };
    let mut bits: *mut u8 = std::ptr::null_mut();
    let color = CreateDIBSection(screen, &bmi, 0, &mut bits, std::ptr::null_mut(), 0);
    ReleaseDC(0, screen);
    std::ptr::copy_nonoverlapping(px.as_ptr() as *const u8, bits, px.len() * 4);
    let mask_bits = vec![0u8; (((s + 15) / 16 * 2) * s) as usize];
    let mask = CreateBitmap(s, s, 1, 1, mask_bits.as_ptr() as *const _);
    let ii = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
    let h = CreateIconIndirect(&ii);
    DeleteObject(color);
    DeleteObject(mask);
    h
}

/// Debug: sample tray icons composited on taskbar colours, 8x zoom (`--dump-icons`).
pub fn dump_samples(dir: &std::path::Path) {
    let samples: [[Option<(u8, bool)>; 3]; 4] = [
        [Some((60, false)), Some((100, false)), Some((100, false))],
        [Some((15, false)), Some((45, false)), Some((80, true))],
        [None, Some((70, false)), Some((30, false))],
        [Some((5, false)), None, None],
    ];
    for s in [16, 20, 24, 32] {
        for light in [false, true] {
            let scale = 8usize;
            let su = s as usize;
            let cell = su + 4;
            let w = cell * samples.len() * scale;
            let h = cell * scale;
            let bg: u32 = if light { 0xEEEEEE } else { 0x202020 };
            let mut img = vec![bg; w * h];
            for (k, lv) in samples.iter().enumerate() {
                let px = render(s, lv, light);
                for y in 0..su * scale {
                    for x in 0..su * scale {
                        let p = px[(y / scale) * su + x / scale];
                        let a = (p >> 24) & 0xFF;
                        let mix = |sh: u32| (((p >> sh) & 0xFF) + ((bg >> sh) & 0xFF) * (255 - a) / 255).min(255) << sh;
                        img[(y + 2 * scale) * w + k * cell * scale + 2 * scale + x] = mix(16) | mix(8) | mix(0);
                    }
                }
            }
            write_bmp(&dir.join(format!("tray_{s}_{}.bmp", if light { "light" } else { "dark" })), w, h, &img);
        }
    }
}

pub fn write_bmp(path: &std::path::Path, w: usize, h: usize, rgb: &[u32]) {
    let row = (w * 3 + 3) & !3;
    let size = 54 + row * h;
    let mut f = Vec::with_capacity(size);
    f.extend_from_slice(b"BM");
    f.extend_from_slice(&(size as u32).to_le_bytes());
    f.extend_from_slice(&0u32.to_le_bytes());
    f.extend_from_slice(&54u32.to_le_bytes());
    f.extend_from_slice(&40u32.to_le_bytes());
    f.extend_from_slice(&(w as i32).to_le_bytes());
    f.extend_from_slice(&(-(h as i32)).to_le_bytes());
    f.extend_from_slice(&1u16.to_le_bytes());
    f.extend_from_slice(&24u16.to_le_bytes());
    f.extend_from_slice(&[0u8; 24]);
    for y in 0..h {
        for x in 0..w {
            let p = rgb[y * w + x];
            f.extend_from_slice(&[p as u8, (p >> 8) as u8, (p >> 16) as u8]);
        }
        f.resize(f.len() + (row - w * 3), 0);
    }
    let _ = std::fs::write(path, f);
}
