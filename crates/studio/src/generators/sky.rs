use super::prims::{Canvas, shade};
use kilnlight_core::color::Rgba8;
use kilnlight_core::lights::Dither;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_core::rng::SplitMix64;
use kilnlight_light::dither::threshold;

/// Bayer-dithered vertical gradient, darkest at the bottom of the ramp's light end at the top.
pub fn sky(
    canvas_w: u32,
    canvas_h: u32,
    ramp: &[kilnlight_core::color::Rgba8],
    bands: u8,
    dither: Dither,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(canvas_w, canvas_h).expect("canvas size");
    let bands = i32::from(bands.max(1));
    let h = canvas_h.max(1);
    for y in 0..canvas_h {
        for x in 0..canvas_w {
            let t = (y as i32 * 255) / h as i32;
            let nudge = threshold(dither, x, y) / 8;
            let level = ((255 - t + nudge).clamp(0, 255) * (bands - 1).max(0)) / 255;
            let c = shade(ramp, level, bands.max(1));
            let _ = buf.set(x, y, kilnlight_core::color::Rgba8 { a: 255, ..c });
        }
    }
    buf
}

/// Distant stepped silhouettes sitting on the bottom of the canvas.
pub fn skyline(
    w: u32,
    h: u32,
    ramp: &[kilnlight_core::color::Rgba8],
    min_h: u16,
    max_h: u16,
    rng: &mut SplitMix64,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut buf };
    let fill = shade(ramp, 1, 3);
    let edge = shade(ramp, 0, 3);
    let min_h = u32::from(min_h).min(h);
    let max_h = u32::from(max_h).min(h).max(min_h);
    let span = (max_h - min_h).max(1);
    let mut x = 0u32;
    let mut next_spire = 24 + rng.below(25);
    while x < w {
        let bw = 6 + rng.below(10);
        let bh = min_h + rng.below(span + 1);
        let top = h.saturating_sub(bh) as i32;
        canvas.rect(x as i32, top, bw as i32, bh as i32, fill);
        canvas.line(x as i32, top, (x + bw - 1) as i32, top, edge);
        if x >= next_spire {
            let sx = x as i32 + (bw as i32 / 2);
            canvas.line(sx, top, sx, (top - 6).max(0), edge);
            canvas.put(sx, (top - 7).max(0), fill);
            canvas.put(sx, (top - 6).max(0), fill);
            next_spire = x + 24 + rng.below(25);
        }
        x += bw;
    }
    buf
}

/// Options of the painted sky. See [`painted`].
pub struct Painted {
    pub horizon: u32,
    pub sun: Option<[u32; 3]>,
    pub clouds: u8,
    pub stars: u8,
}

/// Picks between `ramp[i]` and `ramp[i + 1]` for a position given in 256ths of a ramp step. Only the middle
/// 40% of a step is dithered, in 2-pixel dashes, so bands stay readable and the seams look hand-placed.
pub(crate) fn dithered(ramp: &[Rgba8], pos: i32, x: u32, y: u32) -> Rgba8 {
    let last = ramp.len() as i32 - 1;
    let pos = pos.clamp(0, last * 256);
    let (i, frac) = (pos / 256, pos % 256);
    let mix = ((frac - 77) * 256 / 102).clamp(0, 256);
    let up = mix > threshold(Dither::Bayer4, x / 2, y) + 128;
    ramp[(i + i32::from(up)).min(last) as usize]
}

/// Painted sky: a dithered gradient from `ramp[0]` at the top to the last entry at the horizon, a glow around
/// the sun, stars in the upper half, and flat-based cloud banks lit from below. `glow` colours the sun and the
/// cloud edges.
pub fn painted(
    w: u32,
    h: u32,
    ramp: &[Rgba8],
    glow: &[Rgba8],
    o: &Painted,
    rng: &mut SplitMix64,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h).expect("canvas size");
    let steps = ramp.len() as i32 - 1;
    let horizon = o.horizon.max(1) as i32;
    let row_pos = |y: i32| y.min(horizon) * steps * 256 / horizon;
    for y in 0..h {
        for x in 0..w {
            let mut pos = row_pos(y as i32);
            if let Some([sx, sy, r]) = o.sun {
                // The glow is wider than tall and adds up to one and a half ramp steps.
                let (dx, dy) = ((x as i32 - sx as i32) / 2, y as i32 - sy as i32);
                let (d, reach) = ((dx * dx + dy * dy).isqrt(), r as i32 * 4);
                pos += (reach - d).max(0) * 384 / reach;
            }
            let _ = buf.set(x, y, dithered(ramp, pos, x, y));
        }
    }
    let star = shade(glow, 3, 4);
    for _ in 0..o.stars {
        let (x, y) = (rng.below(w), rng.below((horizon as u32 / 2).max(1)));
        // Brighter stars are a 2-pixel dash, the rest a single pixel one ramp step above the sky.
        if rng.below(4) == 0 {
            let _ = buf.set(x, y, star);
        } else {
            let i = (row_pos(y as i32) / 256 + 2).min(steps) as usize;
            let _ = buf.set(x, y, ramp[i]);
        }
    }
    let mut canvas = Canvas { buf: &mut buf };
    if let Some([sx, sy, r]) = o.sun {
        let (sx, sy, r) = (sx as i32, sy as i32, r as i32);
        canvas.ellipse_fill(sx, sy, r + 1, r + 1, shade(glow, 2, 4));
        canvas.ellipse_fill(sx, sy, r, r, shade(glow, 3, 4));
    }
    for i in 0..i32::from(o.clouds) {
        // One bank per column slot; the vertical slot cycles so neighbours never line up.
        let slot = w as i32 / i32::from(o.clouds);
        let cx = i * slot + rng.below(slot.max(1) as u32) as i32;
        let cy = horizon * (22 + (i * 37) % 52) / 100 + rng.below(5) as i32;
        // Banks thin out towards the horizon.
        let size = 6 + 14 * (horizon - cy).max(0) / horizon;
        let level = row_pos(cy) / 256;
        let body = ramp[(level - 1).max(0) as usize];
        let top = ramp[level.min(steps) as usize];
        let rim = ramp[(level + 2).min(steps) as usize];
        cloud(&mut canvas, cx, cy, size, [body, top, rim], rng);
    }
    buf
}

/// A flat-based bank: five overlapping flat ellipses cut off at row `cy`, a rim row lit from below and two streaks.
fn cloud(canvas: &mut Canvas, cx: i32, cy: i32, size: i32, tone: [Rgba8; 3], rng: &mut SplitMix64) {
    let puffs = [(-2, 5), (-1, 9), (0, 12), (1, 8), (2, 4)];
    let mut spans = Vec::new();
    for (k, tall) in puffs {
        let px = cx + k * size + rng.below(4) as i32;
        spans.push((px, size, (size * tall / 24).max(2)));
    }
    for (color, inset) in [(tone[1], 0), (tone[0], 1)] {
        for &(px, rx, ry) in &spans {
            for y in 0..=ry - inset {
                let half = rx * ((ry * ry - (y + inset) * (y + inset)).max(0)).isqrt() / ry;
                canvas.rect(px - half, cy - y, half * 2 + 1, 1, color);
            }
        }
    }
    let (x0, x1) = (cx - 3 * size, cx + 3 * size);
    canvas.rect(x0 + size / 2, cy + 1, x1 - x0 - size, 1, tone[2]);
    canvas.rect(cx - size, cy + 3, size * 2, 1, tone[0]);
    canvas.rect(cx + size, cy + 5, size, 1, tone[0]);
}

/// Two overlapping hill ranges on the bottom of the canvas: the far one in `ramp[1]`, the near one in `ramp[0]`.
pub fn hills(
    w: u32,
    h: u32,
    ramp: &[Rgba8],
    min_h: u16,
    max_h: u16,
    rng: &mut SplitMix64,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h).expect("canvas size");
    let (lo, hi) = (i32::from(min_h), i32::from(max_h).min(h as i32));
    let mid = (lo + hi) / 2;
    for (color, lo, hi, gap) in [
        (shade(ramp, 1, 4), mid, hi, 46u32),
        (shade(ramp, 0, 4), lo, mid, 34),
    ] {
        let span = (hi - lo).max(1) as u32;
        let knots: Vec<i32> = (0..w / gap + 3)
            .map(|_| lo + rng.below(span + 1) as i32)
            .collect();
        let bumps: Vec<i32> = (0..w / 5 + 2).map(|_| rng.below(3) as i32 - 1).collect();
        for x in 0..w {
            let (k, t) = ((x / gap) as usize, (x % gap) as i32 * 256 / gap as i32);
            // Smoothstep in 256ths.
            let s = t * t / 256 * (768 - 2 * t) / 256;
            let top = (knots[k] * (256 - s) + knots[k + 1] * s) / 256 + bumps[(x / 5) as usize];
            for y in (h as i32 - top).max(0)..h as i32 {
                let _ = buf.set(x, y as u32, color);
            }
        }
    }
    buf
}
