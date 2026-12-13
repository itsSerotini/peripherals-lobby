//! Tiny anti-aliased rasterizer (signed distance fields) over a BGRA buffer.
//! Pixels are premultiplied BGRA (0xAARRGGBB as u32, little endian = B,G,R,A).

pub struct Canvas<'a> {
    pub w: i32,
    pub h: i32,
    pub px: &'a mut [u32],
}

#[inline]
fn clamp01(v: f32) -> f32 { v.clamp(0.0, 1.0) }

/// Signed distance to a rounded box centred at origin, half-size (hx, hy), radius r.
#[inline]
fn sd_round_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = px.abs() - (hx - r);
    let qy = py.abs() - (hy - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

impl<'a> Canvas<'a> {
    pub fn new(w: i32, h: i32, px: &'a mut [u32]) -> Self { Canvas { w, h, px } }

    pub fn clear(&mut self, rgb: u32, a: u8) {
        let p = premul(rgb, a as f32 / 255.0);
        self.px.iter_mut().for_each(|x| *x = p);
    }

    /// Source-over blend of `rgb` with coverage*alpha `a` (0..1).
    #[inline]
    pub fn blend(&mut self, x: i32, y: i32, rgb: u32, a: f32) {
        if a <= 0.0 || x < 0 || y < 0 || x >= self.w || y >= self.h { return; }
        let i = (y * self.w + x) as usize;
        let d = self.px[i];
        let inv = 1.0 - a;
        let ch = |shift: u32, src: u32| -> u32 {
            let dc = ((d >> shift) & 0xFF) as f32;
            let sc = ((src >> shift) & 0xFF) as f32 * a;
            ((sc + dc * inv).round().min(255.0)) as u32
        };
        let da = ((d >> 24) & 0xFF) as f32;
        let out_a = ((a * 255.0 + da * inv).round().min(255.0)) as u32;
        self.px[i] = (out_a << 24) | (ch(16, rgb) << 16) | (ch(8, rgb) << 8) | ch(0, rgb);
    }

    /// Filled rounded rectangle (float coords, pixel edges).
    pub fn fill_rrect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, rgb: u32, alpha: f32) {
        if x1 <= x0 || y1 <= y0 { return; }
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (hx, hy) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
        let r = r.min(hx).min(hy);
        for y in (y0.floor() as i32)..(y1.ceil() as i32) {
            for x in (x0.floor() as i32)..(x1.ceil() as i32) {
                let d = sd_round_box(x as f32 + 0.5 - cx, y as f32 + 0.5 - cy, hx, hy, r);
                self.blend(x, y, rgb, clamp01(0.5 - d) * alpha);
            }
        }
    }

    /// Rounded rectangle outline of thickness `t`, drawn inside the given bounds.
    pub fn stroke_rrect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, t: f32, rgb: u32, alpha: f32) {
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (hx, hy) = ((x1 - x0) / 2.0 - t / 2.0, (y1 - y0) / 2.0 - t / 2.0);
        let r = (r - t / 2.0).max(0.0).min(hx).min(hy);
        for y in (y0.floor() as i32)..(y1.ceil() as i32) {
            for x in (x0.floor() as i32)..(x1.ceil() as i32) {
                let d = sd_round_box(x as f32 + 0.5 - cx, y as f32 + 0.5 - cy, hx, hy, r);
                self.blend(x, y, rgb, clamp01(0.5 - (d.abs() - t / 2.0)) * alpha);
            }
        }
    }

    /// Horizontal battery glyph: outline + nub + proportional fill.
    pub fn battery(&mut self, x: f32, y: f32, w: f32, h: f32, level: Option<u8>, outline: u32, fill: u32) {
        let t = (h / 7.0).max(1.0);
        let nub = (w * 0.09).max(1.5);
        let body_w = w - nub;
        self.stroke_rrect(x, y, x + body_w, y + h, h * 0.28, t, outline, 1.0);
        self.fill_rrect(x + body_w, y + h * 0.3, x + w, y + h * 0.7, nub * 0.5, outline, 1.0);
        if let Some(l) = level {
            let gap = t + (h * 0.09).max(0.8);
            let inner = body_w - 2.0 * gap;
            let fw = (inner * l as f32 / 100.0).max(if l > 0 { 1.5 } else { 0.0 });
            self.fill_rrect(x + gap, y + gap, x + gap + fw, y + h - gap, h * 0.12, fill, 1.0);
        }
    }
}

pub fn premul(rgb: u32, a: f32) -> u32 {
    let c = |s: u32| ((((rgb >> s) & 0xFF) as f32 * a).round() as u32) << s;
    (((a * 255.0).round() as u32) << 24) | c(16) | c(8) | c(0)
}

/// Premultiplied buffer -> straight alpha (for icons).
pub fn unpremultiply(px: &mut [u32]) {
    for p in px.iter_mut() {
        let a = (*p >> 24) & 0xFF;
        if a == 0 { *p = 0; continue; }
        let f = |s: u32| ((((*p >> s) & 0xFF) * 255 + a / 2) / a).min(255) << s;
        *p = (a << 24) | f(16) | f(8) | f(0);
    }
}

pub fn level_color(level: u8, charging: bool) -> u32 {
    if charging { 0x38BDF8 } else if level <= 20 { 0xEF4444 } else if level <= 50 { 0xF59E0B } else { 0x22C55E }
}
