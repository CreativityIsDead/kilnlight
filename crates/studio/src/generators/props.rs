use super::GenOut;
use super::prims::{Canvas, dir, shade};
use kilnlight_core::color::Rgba8;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_core::rng::SplitMix64;

pub fn lantern(w: u32, h: u32, ramp: &[Rgba8], x: u32, y: u32, count: u8, spacing: u16) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let iron = shade(ramp, 0, 4);
    let glass = shade(ramp, 2, 4);
    let core = shade(ramp, 3, 4);
    for i in 0..count {
        let lx = x as i32 + i as i32 * i32::from(spacing);
        let ly = y as i32;
        canvas.rect(lx + 4, ly, 2, 4, iron);
        canvas.rect(lx, ly + 4, 11, 2, iron);
        canvas.rect(lx, ly + 6, 11, 8, iron);
        canvas.rect(lx + 2, ly + 8, 7, 4, glass);
        canvas.rect(lx + 4, ly + 8, 3, 3, core);
        canvas.rect(lx + 1, ly + 14, 9, 2, iron);
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn clock_face(w: u32, h: u32, ramp: &[Rgba8], cx: u32, cy: u32, r: u16) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let face = shade(ramp, 2, 4);
    let ink = shade(ramp, 0, 4);
    let rim = shade(ramp, 1, 4);
    let r = i32::from(r);
    let cx = cx as i32;
    let cy = cy as i32;
    canvas.ellipse_fill(cx, cy, r, r, face);
    canvas.circle(cx, cy, r, ink);
    canvas.circle(cx, cy, (r - 1).max(1), rim);
    canvas.circle(cx, cy, (r / 2).max(3), rim);
    for i in 0..12 {
        let (dx, dy) = dir(i, 12);
        let x0 = cx + dx * (r - 5).max(2) / 64;
        let y0 = cy + dy * (r - 5).max(2) / 64;
        let x1 = cx + dx * (r - 2).max(3) / 64;
        let y1 = cy + dy * (r - 2).max(3) / 64;
        canvas.line(x0, y0, x1, y1, ink);
        canvas.line(x0 + 1, y0, x1 + 1, y1, ink);
    }
    // Hands at 10:10, 2 px thick.
    thick_line(&mut canvas, cx, cy, cx - r / 3, cy - r / 3, ink);
    thick_line(&mut canvas, cx, cy, cx + r / 3, cy - r / 4, ink);
    canvas.rect(cx - 1, cy - 1, 3, 3, ink);
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn gear(w: u32, h: u32, ramp: &[Rgba8], cx: u32, cy: u32, r: u16, teeth: u8) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let body = shade(ramp, 3, 4);
    let rim = shade(ramp, 1, 4);
    let ink = shade(ramp, 0, 4);
    let r = i32::from(r);
    let cx = cx as i32;
    let cy = cy as i32;
    let teeth = i32::from(teeth.max(4));
    canvas.ellipse_fill(cx, cy, (r - 3).max(2), (r - 3).max(2), body);
    canvas.circle(cx, cy, (r - 2).max(2), rim);
    canvas.circle(cx, cy, (r - 3).max(1), rim);
    let hub = (r / 4).max(2);
    canvas.ellipse_fill(cx, cy, hub, hub, ink);
    canvas.ellipse_fill(cx, cy, (hub - 2).max(1), (hub - 2).max(1), body);
    let spokes = if r >= 14 { 4 } else { 3 };
    for i in 0..spokes {
        let (dx, dy) = dir(i, spokes);
        thick_line(
            &mut canvas,
            cx + dx * hub / 64,
            cy + dy * hub / 64,
            cx + dx * (r - 4).max(hub + 1) / 64,
            cy + dy * (r - 4).max(hub + 1) / 64,
            rim,
        );
    }
    for i in 0..teeth {
        let (dx, dy) = dir(i, teeth);
        for t in 0..4 {
            let px = cx + dx * (r - 2 + t) / 64;
            let py = cy + dy * (r - 2 + t) / 64;
            canvas.rect(px, py, 2, 2, ink);
        }
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn railing(w: u32, h: u32, ramp: &[Rgba8], y: u32, x0: u32, x1: u32, post_gap: u8) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let iron = shade(ramp, 1, 4);
    let y = y as i32;
    canvas.rect(x0 as i32, y, (x1 - x0 + 1) as i32, 2, iron);
    canvas.rect(x0 as i32, y + 8, (x1 - x0 + 1) as i32, 2, iron);
    let gap = u32::from(post_gap.max(2));
    let mut x = x0;
    while x <= x1 {
        canvas.rect(x as i32, y, 2, 12, iron);
        x += gap;
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn foreground_frame(
    w: u32,
    h: u32,
    ramp: &[Rgba8],
    corners: u8,
    beam: bool,
    rng: &mut SplitMix64,
) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let dark = shade(ramp, 0, 4);
    let leaf = shade(ramp, 1, 4);
    if beam {
        canvas.rect(0, 0, w as i32, 6, dark);
        canvas.rect(0, 6, w as i32, 2, leaf);
    }
    let spots = [
        (8, 8),
        (w as i32 - 10, 8),
        (8, h as i32 - 10),
        (w as i32 - 10, h as i32 - 10),
    ];
    for &(cx, cy) in spots.iter().take(usize::from(corners.min(4))) {
        for _ in 0..5 {
            let ox = rng.below(7) as i32 - 3;
            let oy = rng.below(7) as i32 - 3;
            canvas.ellipse_fill(cx + ox, cy + oy, 6, 5, dark);
            canvas.ellipse_fill(cx + ox, cy + oy, 3, 3, leaf);
        }
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

fn thick_line(canvas: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, c: Rgba8) {
    canvas.line(x0, y0, x1, y1, c);
    canvas.line(x0 + 1, y0, x1 + 1, y1, c);
}
