use super::GenOut;
use super::prims::{Canvas, shade};
use crate::blueprint::FoliageForm;
use kilnlight_core::color::Rgba8;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_core::rng::SplitMix64;

pub fn foliage(w: u32, h: u32, ramp: &[Rgba8], rect: [u32; 4], form: FoliageForm) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let dark = shade(ramp, 0, 4);
    let mid = shade(ramp, 2, 4);
    let leaf = shade(ramp, 3.min(ramp.len() as i32 - 1), 4);
    let [rx, ry, rw, rh] = rect;
    let x = rx as i32;
    let y = ry as i32;
    let rw = rw as i32;
    let rh = rh as i32;
    match form {
        FoliageForm::Pot => {
            let pot_h = (rh / 3).max(6);
            let pot_w = (rw / 2).max(8);
            let px = x + (rw - pot_w) / 2;
            let py = y + rh - pot_h;
            canvas.rect(px, py, pot_w, pot_h, dark);
            canvas.rect(px + 1, py + 1, pot_w - 2, 2, mid);
            canvas.ellipse_fill(x + rw / 2, py - 2, (rw / 3).max(4), (rh / 4).max(4), mid);
            canvas.ellipse_fill(
                x + rw / 3,
                py - rh / 5,
                (rw / 5).max(3),
                (rh / 6).max(3),
                leaf,
            );
            canvas.ellipse_fill(
                x + 2 * rw / 3,
                py - rh / 6,
                (rw / 5).max(3),
                (rh / 6).max(3),
                dark,
            );
        }
        FoliageForm::Canopy => {
            canvas.ellipse_fill(x + rw / 2, y + rh / 2, rw / 2, rh / 2, mid);
            canvas.ellipse_fill(x + rw / 3, y + rh / 3, rw / 4, rh / 4, leaf);
            canvas.ellipse_fill(x + 2 * rw / 3, y + rh / 2, rw / 5, rh / 5, dark);
        }
        FoliageForm::Vine => {
            canvas.rect(x + rw / 2, y, 2, rh, dark);
            let mut yy = y + 4;
            while yy < y + rh - 4 {
                canvas.ellipse_fill(x + rw / 2 - 4, yy, 4, 3, mid);
                canvas.ellipse_fill(x + rw / 2 + 5, yy + 3, 4, 3, leaf);
                yy += 8;
            }
        }
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn tree(w: u32, h: u32, ramp: &[Rgba8], x: u32, y: u32, th: u16) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let dark = shade(ramp, 0, 4);
    let mid = shade(ramp, 1, 4);
    let tip = shade(ramp, 2, 4);
    let th = i32::from(th.max(8));
    let base_y = y as i32;
    let top = base_y - th;
    let cx = x as i32;
    canvas.rect(cx - 2, base_y - th / 5, 4, th / 5, dark);
    let tiers = 4;
    for i in 0..tiers {
        let t = i + 1;
        let yy = top + i * (th * 3 / 4) / tiers;
        let half = 3 + t * (th / 10).max(2);
        let color = if i == 0 {
            tip
        } else if i % 2 == 0 {
            mid
        } else {
            dark
        };
        canvas.rect(cx - half, yy, half * 2, (th / 5).max(4), color);
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn stairs(w: u32, h: u32, ramp: &[Rgba8], rect: [u32; 4], spiral: bool) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let dark = shade(ramp, 0, 4);
    let mid = shade(ramp, 1, 4);
    let hi = shade(ramp, 2, 4);
    let [rx, ry, rw, rh] = rect;
    let x = rx as i32;
    let y = ry as i32;
    let rw = rw as i32;
    let rh = rh as i32;
    if spiral {
        let cx = x + rw / 2;
        canvas.rect(cx - 2, y, 4, rh, dark);
        let steps = (rh / 6).max(3);
        for i in 0..steps {
            let yy = y + rh - (i + 1) * rh / steps;
            let reach = 4 + (i * (rw / 2 - 4) / steps.max(1));
            if i % 2 == 0 {
                canvas.rect(cx - reach, yy, reach, 3, mid);
                canvas.rect(cx - reach, yy, reach, 2, hi);
            } else {
                canvas.rect(cx, yy, reach, 3, mid);
                canvas.rect(cx, yy, reach, 2, hi);
            }
        }
    } else {
        let steps = (rh / 6).max(3);
        let step_h = (rh / steps).max(3);
        let step_w = (rw / steps).max(4);
        for i in 0..steps {
            let sx = x + i * step_w;
            let sy = y + rh - (i + 1) * step_h;
            let sw = rw - i * step_w;
            canvas.rect(sx, sy, sw.max(4), step_h, mid);
            canvas.rect(sx, sy, sw.max(4), 2, hi);
            canvas.rect(sx, sy + step_h - 1, sw.max(4), 1, dark);
        }
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn bookshelf(w: u32, h: u32, ramp: &[Rgba8], rect: [u32; 4], rng: &mut SplitMix64) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let wood = shade(ramp, 1, 4);
    let dark = shade(ramp, 0, 4);
    let [rx, ry, rw, rh] = rect;
    canvas.rect(rx as i32, ry as i32, rw as i32, rh as i32, dark);
    canvas.rect(
        rx as i32 + 2,
        ry as i32 + 2,
        rw as i32 - 4,
        rh as i32 - 4,
        wood,
    );
    let shelves = 3.max((rh / 16).min(5));
    for s in 0..shelves {
        let sy = ry as i32 + 2 + (s as i32 + 1) * (rh as i32 - 4) / shelves as i32;
        canvas.rect(rx as i32 + 2, sy - 2, rw as i32 - 4, 2, dark);
        let mut bx = rx as i32 + 4;
        let top = sy - ((rh as i32 - 4) / shelves as i32) + 2;
        while bx < (rx + rw) as i32 - 6 {
            let bw = 2 + rng.below(3) as i32;
            let bh = 6 + rng.below(5) as i32;
            let color = shade(ramp, 1 + rng.below(3) as i32, 4);
            canvas.rect(bx, (sy - 2 - bh).max(top), bw, bh.min(sy - 2 - top), color);
            bx += bw + 1;
        }
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn hearth(w: u32, h: u32, ramp: &[Rgba8], rect: [u32; 4]) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let stone = shade(ramp, 1, 4);
    let dark = shade(ramp, 0, 4);
    let ember = shade(ramp, 3, 4);
    let glow = shade(ramp, 2, 4);
    let [rx, ry, rw, rh] = rect;
    let x = rx as i32;
    let y = ry as i32;
    let rw = rw as i32;
    let rh = rh as i32;
    canvas.rect(x, y, rw, rh, stone);
    canvas.rect(x, y, rw, 3, dark);
    canvas.rect(x + 4, y + 6, rw - 8, rh - 10, dark);
    canvas.rect(x + 8, y + rh - 14, rw - 16, 8, glow);
    canvas.rect(x + rw / 2 - 4, y + rh - 13, 8, 6, ember);
    canvas.rect(x + rw / 2 - 2, y + rh - 12, 4, 4, shade(ramp, 3, 4));
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn water(w: u32, h: u32, ramp: &[Rgba8], rect: [u32; 4]) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let deep = shade(ramp, 1, 4);
    let mid = shade(ramp, 2, 4);
    let hi = shade(ramp, 3.min(ramp.len() as i32 - 1), 4);
    let [rx, ry, rw, rh] = rect;
    canvas.ellipse_fill(
        rx as i32 + rw as i32 / 2,
        ry as i32 + rh as i32 / 2,
        (rw as i32 / 2).max(2),
        (rh as i32 / 2).max(2),
        deep,
    );
    let bands = 3;
    for k in 1..=bands {
        let y = ry as i32 + (k * rh as i32) / (bands + 1);
        let inset = 4 + k * 2;
        canvas.rect(
            rx as i32 + inset,
            y,
            (rw as i32 - inset * 2).max(4),
            2,
            if k == 2 { hi } else { mid },
        );
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn rain(w: u32, h: u32, ramp: &[Rgba8], density: u8, rng: &mut SplitMix64) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let drop = shade(ramp, 3.min(ramp.len() as i32 - 1), 4);
    let density = u32::from(density.max(1));
    let count = (w * h / 180).max(8) * density / 10;
    for _ in 0..count {
        let x = rng.below(w.saturating_sub(8).max(1)) as i32;
        let y = rng.below(h.saturating_sub(10).max(1)) as i32;
        let len = 5 + rng.below(4) as i32;
        for t in 0..len {
            canvas.put(x + t / 2, y + t, drop);
            canvas.put(x + t / 2 + 1, y + t, drop);
        }
    }
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

pub fn alley_walls(w: u32, h: u32, ramp: &[Rgba8], rect: [u32; 4], rng: &mut SplitMix64) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut normals = PixelBuffer::new(w, h).expect("canvas size");
    let mortar = shade(ramp, 0, 4);
    let [rx, ry, rw, rh] = rect;
    let mid = rx + rw / 2;
    let sky_h = (rh / 4).max(8);
    for y in ry..ry + rh {
        for x in rx..rx + rw {
            let from_edge = if x < mid { x - rx } else { rx + rw - 1 - x };
            let wall_top = ry + sky_h + from_edge * (rh / 3) / (rw / 2).max(1);
            if y < wall_top {
                continue;
            }
            let course_h = 5u32;
            let brick_w = 10u32;
            let ly = y - wall_top;
            let course = ly / course_h;
            let offset = if course % 2 == 1 { brick_w / 2 } else { 0 };
            let lx = (from_edge + offset) % brick_w;
            let in_mortar = ly % course_h == 0 || lx == 0;
            let color = if in_mortar {
                mortar
            } else {
                shade(ramp, 1 + rng.below(3) as i32, 4)
            };
            let _ = pixels.set(x, y, Rgba8 { a: 255, ..color });
        }
    }
    bevel_like(&pixels, &mut normals);
    GenOut {
        pixels,
        normals: Some(normals),
        warnings: Vec::new(),
    }
}

pub fn torii(w: u32, h: u32, ramp: &[Rgba8], rect: [u32; 4]) -> GenOut {
    let mut pixels = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut pixels };
    let wood = shade(ramp, 1, 4);
    let dark = shade(ramp, 0, 4);
    let hi = shade(ramp, 2, 4);
    let [rx, ry, rw, rh] = rect;
    let x = rx as i32;
    let y = ry as i32;
    let rw = rw as i32;
    let rh = rh as i32;
    let post_w = 4.max(rw / 10);
    canvas.rect(x + 4, y + 8, post_w, rh - 8, wood);
    canvas.rect(x + rw - 4 - post_w, y + 8, post_w, rh - 8, wood);
    canvas.rect(x, y, rw, 4, dark);
    canvas.rect(x + 2, y + 4, rw - 4, 3, hi);
    canvas.rect(x + 6, y + rh / 3, rw - 12, 3, wood);
    GenOut {
        pixels,
        normals: None,
        warnings: Vec::new(),
    }
}

fn bevel_like(pixels: &PixelBuffer, normals: &mut PixelBuffer) {
    use kilnlight_light::normals::FLAT;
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
