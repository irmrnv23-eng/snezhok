//! Pixel renderer: paints snow into an alpha plane, later uploaded to the
//! layered window via UpdateLayeredWindow. All sprites are generated
//! procedurally — no assets, no files.

use snow_core::{Engine, FlakeKind};

/// Six-arm crystal sprites, one per variant.
pub struct Sprites {
    crystals: Vec<CrySprite>,
}

struct CrySprite {
    size: usize,
    /// Alpha 0..1 per pixel.
    data: Vec<f32>,
}

impl Sprites {
    pub fn new() -> Self {
        Self {
            crystals: (0..6u8).map(build_crystal).collect(),
        }
    }

    fn crystal(&self, variant: u8) -> &CrySprite {
        &self.crystals[(variant as usize) % self.crystals.len()]
    }
}

fn dist_pt_seg(px: f32, py: f32, seg: &[f32; 4]) -> f32 {
    let (x0, y0, x1, y1) = (seg[0], seg[1], seg[2], seg[3]);
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len2 = dx * dx + dy * dy;
    if len2 <= 1e-6 {
        return ((px - x0) * (px - x0) + (py - y0) * (py - y0)).sqrt();
    }
    let t = (((px - x0) * dx + (py - y0) * dy) / len2).clamp(0.0, 1.0);
    let cx = x0 + t * dx;
    let cy = y0 + t * dy;
    ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt()
}

/// Deterministic six-arm snowflake; `variant` tweaks arm length/tilt.
fn build_crystal(variant: u8) -> CrySprite {
    const S: usize = 96;
    let mut alpha = vec![0.0f32; S * S];
    let c = S as f32 * 0.5;
    let r = S as f32 * 0.44;
    let jitter = [0.0f32, 0.12, -0.07, 0.05, -0.16, 0.09][(variant as usize) % 6];
    let arm_scale = 0.86 - 0.06 * ((variant % 3) as f32) / 3.0;

    let mut segs: Vec<[f32; 4]> = Vec::new();
    for i in 0..6 {
        let ang = i as f32 * std::f32::consts::TAU / 6.0 + jitter;
        let (dx, dy) = (ang.cos(), ang.sin());
        let r0 = r * 0.13;
        let r1 = r * arm_scale;
        segs.push([c + dx * r0, c + dy * r0, c + dx * r1, c + dy * r1]);
        for t in [0.42f32, 0.68] {
            let bx = c + dx * r1 * t;
            let by = c + dy * r1 * t;
            let bl = r1 * 0.26 * (1.15 - t);
            for s in [-1.0f32, 1.0] {
                let ba = ang + s * 1.05;
                segs.push([bx, by, bx + ba.cos() * bl, by + ba.sin() * bl]);
            }
        }
    }
    // Faint hexagonal plate in the middle.
    let hex_r = r * 0.3;
    for i in 0..6 {
        let a0 = i as f32 * std::f32::consts::TAU / 6.0;
        let a1 = (i + 1) as f32 * std::f32::consts::TAU / 6.0;
        segs.push([
            c + a0.cos() * hex_r,
            c + a0.sin() * hex_r,
            c + a1.cos() * hex_r,
            c + a1.sin() * hex_r,
        ]);
    }

    let half = 1.05f32;
    let soft = 1.15f32;
    for y in 0..S {
        for x in 0..S {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let mut best = 0.0f32;
            for s in &segs {
                let d = dist_pt_seg(px, py, s);
                let v = ((half + soft - d) / soft).clamp(0.0, 1.0);
                best = best.max(v * 0.92);
            }
            let dc = ((px - c) * (px - c) + (py - c) * (py - c)).sqrt();
            let plate = (1.0 - dc / (r * 0.18)).clamp(0.0, 1.0) * 0.3;
            alpha[y * S + x] = (best + plate).min(1.0);
        }
    }
    CrySprite { size: S, data: alpha }
}

/// Alpha-over compositing onto the white-snow alpha plane.
#[inline]
fn blend(plane: &mut [u8], idx: usize, v: f32) {
    let add = (v * 255.0).round() as u32;
    if add == 0 {
        return;
    }
    let old = plane[idx] as u32;
    let out = add + old * (255 - add) / 255;
    plane[idx] = out.min(255) as u8;
}

/// Soft round flake; `softness` 1.6 = crisp, 2.4 = blurred foreground flake.
fn draw_soft(plane: &mut [u8], w: i32, h: i32, cx: f32, cy: f32, r: f32, alpha: f32, softness: f32) {
    let ri = (r + 1.5).ceil() as i32;
    let (cxi, cyi) = (cx as i32, cy as i32);
    for dy in -ri..=ri {
        let py = cyi + dy;
        if py < 0 || py >= h {
            continue;
        }
        let row = (py * w) as usize;
        for dx in -ri..=ri {
            let px = cxi + dx;
            if px < 0 || px >= w {
                continue;
            }
            let ddx = px as f32 + 0.5 - cx;
            let ddy = dy as f32 + 0.5 - cy;
            let dist = (ddx * ddx + ddy * ddy).sqrt();
            if dist >= r {
                continue;
            }
            let t = dist / r;
            let prof = (1.0 - t * t).powf(softness);
            blend(plane, row + px as usize, prof * alpha);
        }
    }
}

fn bilinear(spr: &CrySprite, fx: f32, fy: f32) -> f32 {
    let s = spr.size as f32;
    let x = fx.clamp(0.0, s - 1.001);
    let y = fy.clamp(0.0, s - 1.001);
    let x0 = x as usize;
    let y0 = y as usize;
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let row = |yy: usize, xx: usize| spr.data[yy * spr.size + xx];
    let top = row(y0, x0) * (1.0 - tx) + row(y0, x0 + 1) * tx;
    let bot = row(y0 + 1, x0) * (1.0 - tx) + row(y0 + 1, x0 + 1) * tx;
    top * (1.0 - ty) + bot * ty
}

fn draw_crystal(plane: &mut [u8], w: i32, h: i32, spr: &CrySprite, cx: f32, cy: f32, r: f32, alpha: f32) {
    let src_r = spr.size as f32 * 0.44;
    let scale = (r / src_r).max(0.02);
    let half = ((spr.size as f32 * scale) * 0.5 + 1.0).ceil() as i32;
    let (cxi, cyi) = (cx as i32, cy as i32);
    let s = spr.size as f32;
    for dy in -half..=half {
        let py = cyi + dy;
        if py < 0 || py >= h {
            continue;
        }
        let row = (py * w) as usize;
        for dx in -half..=half {
            let px = cxi + dx;
            if px < 0 || px >= w {
                continue;
            }
            // Source pixel under this destination pixel (bilinear).
            let fx = (px as f32 + 0.5 - cx) / scale + s * 0.5;
            let fy = (py as f32 + 0.5 - cy) / scale + s * 0.5;
            let v = bilinear(spr, fx, fy);
            if v > 0.01 {
                blend(plane, row + px as usize, v * alpha);
            }
        }
    }
}

/// Paint drifts, flakes and crystals into the alpha plane.
pub fn render(engine: &Engine, sprites: &Sprites, plane: &mut [u8], w: i32, h: i32, vx: i32, vy: i32) {
    plane.fill(0);

    // Drifts along the bottom edge of every monitor.
    for (mi, d) in engine.drifts().iter().enumerate() {
        if d.peak() < 0.5 {
            continue;
        }
        let m = engine.monitors()[mi];
        let bottom_local = (m.y + m.h - vy) as i32;
        if bottom_local <= 0 {
            continue;
        }
        let x_from = (m.x - vx).max(0);
        let x_to = ((m.x + m.w) - vx).min(w);
        for px in x_from..x_to {
            let world_x = (px + vx) as f32 + 0.5;
            let hh = d.height_at(world_x);
            if hh < 0.5 {
                continue;
            }
            let top = (bottom_local as f32 - hh).ceil() as i32;
            let top = top.max(0);
            for py in top..bottom_local.min(h) {
                // Soft crest: the top rows fade in.
                let depth = (py - top) as f32;
                let crest = (depth * 0.5 + 1.0).clamp(0.0, 1.0);
                blend(plane, (py * w) as usize + px as usize, 0.84 * crest);
            }
        }
    }

    // Flakes.
    for f in engine.flakes() {
        let lx = f.x - vx as f32;
        let ly = f.y - vy as f32;
        if lx < -60.0 || ly < -60.0 || lx > w as f32 + 60.0 || ly > h as f32 + 60.0 {
            continue;
        }
        let a = 0.35 + 0.65 * f.z;
        match f.kind {
            FlakeKind::Soft => {
                draw_soft(plane, w, h, lx, ly, f.r, a, 1.6);
            }
            FlakeKind::Big => {
                draw_soft(plane, w, h, lx, ly, f.r, a * 0.42, 2.4);
            }
            FlakeKind::Crystal { variant } => {
                draw_crystal(plane, w, h, sprites.crystal(variant), lx, ly, f.r, a);
            }
        }
    }
}

/// Cool-white tint: expand the alpha plane into premultiplied BGRA.
pub fn tint_bgra(plane: &[u8], out: &mut [u8]) {
    debug_assert_eq!(plane.len() * 4, out.len());
    for (i, &a) in plane.iter().enumerate() {
        let av = a as u32;
        out[i * 4] = ((255 * av) / 255) as u8; // B
        out[i * 4 + 1] = ((250 * av) / 255) as u8; // G
        out[i * 4 + 2] = ((252 * av) / 255) as u8; // R
        out[i * 4 + 3] = a; // A
    }
}
