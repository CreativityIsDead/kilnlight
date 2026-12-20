use super::prims::{Canvas, shade};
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
