use super::GenOut;
use super::prims::{Canvas, shade};
use kilnlight_core::color::Rgba8;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_core::rng::SplitMix64;
use kilnlight_light::normals::FLAT;

pub fn brick_wall(
    w: u32,
    h: u32,
    ramp: &[Rgba8],
    course_h: u8,
    brick_w: u8,
    rect: [u32; 4],
    rng: &mut SplitMix64,
) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut normals = PixelBuffer::new(w, h).expect("canvas size");
    let mortar = shade(ramp, 0, 4);
    let [rx, ry, rw, rh] = rect;
    let course_h = u32::from(course_h.max(2));
    let brick_w = u32::from(brick_w.max(2));
    for y in ry..ry + rh {
        for x in rx..rx + rw {
            let ly = y - ry;
            let course = ly / course_h;
            let offset = if course % 2 == 1 { brick_w / 2 } else { 0 };
            let lx = (x - rx + offset) % brick_w;
            let in_mortar = ly % course_h == 0 || lx == 0;
            let color = if in_mortar {
                mortar
            } else {
                let jitter = rng.below(3) as i32;
                shade(ramp, 1 + jitter, 4)
            };
            let _ = pixels.set(x, y, Rgba8 { a: 255, ..color });
        }
    }
    bevel_normals(&pixels, &mut normals);
    GenOut {
        pixels,
        normals: Some(normals),
        warnings: Vec::new(),
    }
}

pub fn arch_windows(
    w: u32,
    h: u32,
    ramp: &[Rgba8],
    cols: u8,
    rows: u8,
    rect: [u32; 4],
    round_top: bool,
) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let glass = shade(ramp, 2, 4);
    for (x, y, ww, hh) in openings(cols, rows, rect) {
        if round_top {
            canvas.arch(x, y, ww, hh, glass);
        } else {
            canvas.rect(x, y, ww, hh, glass);
        }
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn window_frame(
    w: u32,
    h: u32,
    ramp: &[Rgba8],
    cols: u8,
    rows: u8,
    rect: [u32; 4],
    round_top: bool,
) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let iron = shade(ramp, 1, 4);
    let hi = shade(ramp, 3, 4);
    for (x, y, ww, hh) in openings(cols, rows, rect) {
        // 2-px frame so lint never sees a lone pixel.
        if round_top {
            canvas.arch(x - 2, y - 2, ww + 4, hh + 4, iron);
            canvas.arch(x, y, ww, hh, Rgba8::TRANSPARENT);
        } else {
            canvas.rect(x - 2, y - 2, ww + 4, hh + 4, iron);
            canvas.rect(x, y, ww, hh, Rgba8::TRANSPARENT);
        }
        canvas.line(x + ww / 2, y - 1, x + ww / 2, y + hh, hi);
        canvas.line(x - 1, y + hh / 2, x + ww, y + hh / 2, hi);
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn dome_ribs(w: u32, h: u32, ramp: &[Rgba8], ribs: u8, rect: [u32; 4]) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let [rx, ry, rw, rh] = rect;
    let cx = rx as i32 + rw as i32 / 2;
    let cy = ry as i32 + rh as i32;
    let glass = shade(ramp, 2, 4);
    let iron = shade(ramp, 0, 4);
    canvas.ellipse_fill(cx, cy, rw as i32 / 2, rh as i32, glass);
    // Keep only the upper half of the ellipse inside the rect.
    for y in 0..h {
        for x in 0..w {
            if y < ry || y >= ry + rh || x < rx || x >= rx + rw {
                canvas.put(x as i32, y as i32, Rgba8::TRANSPARENT);
            }
        }
    }
    let ribs = u32::from(ribs.max(1));
    for i in 0..=ribs {
        let x = rx as i32 + (i * rw / ribs) as i32;
        canvas.line(cx, ry as i32, x, (ry + rh - 1) as i32, iron);
        canvas.line(cx + 1, ry as i32, x + 1, (ry + rh - 1) as i32, iron);
    }
    for k in 1..4 {
        let y = ry as i32 + (k * rh as i32) / 4;
        canvas.line(rx as i32, y, (rx + rw - 1) as i32, y, iron);
        canvas.line(rx as i32, y + 1, (rx + rw - 1) as i32, y + 1, iron);
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn floor_tiles(
    w: u32,
    h: u32,
    ramp: &[Rgba8],
    tile: u8,
    rect: [u32; 4],
    rng: &mut SplitMix64,
) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let grout = shade(ramp, 0, 4);
    let [rx, ry, rw, rh] = rect;
    let mut y = ry;
    let mut row = 0u32;
    while y < ry + rh {
        let shrink = (row / 3).min(2);
        let tile = u32::from(tile.max(2)).saturating_sub(shrink).max(2);
        let mut x = rx;
        while x < rx + rw {
            for yy in y..(y + tile).min(ry + rh) {
                for xx in x..(x + tile).min(rx + rw) {
                    let grout_px = yy == y || xx == x;
                    let c = if grout_px {
                        grout
                    } else {
                        shade(ramp, 1 + rng.below(2) as i32, 4)
                    };
                    let _ = pixels.set(xx, yy, Rgba8 { a: 255, ..c });
                }
            }
            x += tile;
        }
        y += tile;
        row += 1;
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

fn openings(cols: u8, rows: u8, rect: [u32; 4]) -> Vec<(i32, i32, i32, i32)> {
    let [rx, ry, rw, rh] = rect;
    let cols = u32::from(cols.max(1));
    let rows = u32::from(rows.max(1));
    let cw = (rw / cols).max(6);
    let ch = (rh / rows).max(8);
    let mut out = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let x = rx + c * cw + 3;
            let y = ry + r * ch + 3;
            let ww = cw.saturating_sub(6).max(3) as i32;
            let hh = ch.saturating_sub(6).max(4) as i32;
            out.push((x as i32, y as i32, ww, hh));
        }
    }
    out
}

fn bevel_normals(pixels: &PixelBuffer, normals: &mut PixelBuffer) {
    let w = pixels.width() as i32;
    let h = pixels.height() as i32;
    let opaque = |x: i32, y: i32| {
        x >= 0
            && y >= 0
            && x < w
            && y < h
            && pixels.get(x as u32, y as u32).is_some_and(|c| c.a != 0)
    };
    for y in 0..h {
        for x in 0..w {
            if !opaque(x, y) {
                let _ = normals.set(x as u32, y as u32, Rgba8 { a: 0, ..FLAT });
                continue;
            }
            let mut nx = 0i32;
            let mut ny = 0i32;
            if !opaque(x - 1, y) {
                nx -= 80;
            }
            if !opaque(x + 1, y) {
                nx += 80;
            }
            if !opaque(x, y - 1) {
                ny += 80;
            }
            if !opaque(x, y + 1) {
                ny -= 80;
            }
            let enc = |v: i32| (v.clamp(-127, 127) + 128) as u8;
            let _ = normals.set(
                x as u32,
                y as u32,
                Rgba8 {
                    r: enc(nx),
                    g: enc(ny),
                    b: 255,
                    a: 255,
                },
            );
        }
    }
}
