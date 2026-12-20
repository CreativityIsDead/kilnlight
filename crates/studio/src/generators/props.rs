use super::GenOut;
use super::prims::{Canvas, shade};
use kilnlight_core::color::Rgba8;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_core::rng::SplitMix64;

pub fn lantern(w: u32, h: u32, ramp: &[Rgba8], x: u32, y: u32, count: u8, spacing: u16) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let iron = shade(ramp, 0, 4);
    let core = shade(ramp, 3, 4);
    for i in 0..count {
        let lx = x as i32 + i as i32 * i32::from(spacing);
        let ly = y as i32;
        canvas.line(lx + 3, ly, lx + 3, ly + 4, iron);
        canvas.rect(lx, ly + 4, 7, 9, iron);
        canvas.rect(lx + 2, ly + 6, 3, 3, core);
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
    let face = shade(ramp, 3, 4);
    let ink = shade(ramp, 0, 4);
    let r = i32::from(r);
    canvas.ellipse_fill(cx as i32, cy as i32, r, r, face);
    canvas.ellipse_ring(cx as i32, cy as i32, r, r, ink);
    for &(dx, dy) in &TICK {
        let tx = cx as i32 + dx * (r - 2) / 64;
        let ty = cy as i32 + dy * (r - 2) / 64;
        canvas.rect(tx, ty, 2, 2, ink);
    }
    // Hands at 10:10.
    canvas.line(
        cx as i32,
        cy as i32,
        cx as i32 - r / 3,
        cy as i32 - r / 3,
        ink,
    );
    canvas.line(
        cx as i32,
        cy as i32,
        cx as i32 + r / 3,
        cy as i32 - r / 4,
        ink,
    );
    canvas.rect(cx as i32, cy as i32, 2, 2, ink);
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn gear(w: u32, h: u32, ramp: &[Rgba8], cx: u32, cy: u32, r: u16, teeth: u8) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let body = shade(ramp, 1, 4);
    let ink = shade(ramp, 0, 4);
    let r = i32::from(r);
    canvas.ellipse_fill(cx as i32, cy as i32, r - 2, r - 2, body);
    let teeth = i32::from(teeth.max(4));
    for i in 0..teeth {
        let (dx, dy) = TICK[(i as usize * 12 / teeth as usize) % 12];
        let tx = cx as i32 + dx * r / 64;
        let ty = cy as i32 + dy * r / 64;
        canvas.rect(tx - 1, ty - 1, 3, 3, ink);
    }
    canvas.ellipse_fill(cx as i32, cy as i32, (r / 3).max(2), (r / 3).max(2), ink);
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

/// Integer direction table, 12 steps, components in -64..=64. No trig.
const TICK: [(i32, i32); 12] = [
    (0, -64),
    (32, -55),
    (55, -32),
    (64, 0),
    (55, 32),
    (32, 55),
    (0, 64),
    (-32, 55),
    (-55, 32),
    (-64, 0),
    (-55, -32),
    (-32, -55),
];
