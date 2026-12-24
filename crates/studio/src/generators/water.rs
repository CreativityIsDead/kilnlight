//! Open water, timber piers and natural ground.

use crate::blueprint::GroundStyle;
use super::prims::{Canvas, shade};
use super::sky::dithered;
use kilnlight_core::color::Rgba8;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_core::rng::SplitMix64;

/// Water in `rect`: light at the horizon, dark near the viewer, with wave dashes that grow and spread apart
/// towards the viewer. `glint` is the canvas column of the sun's reflection, drawn in `shine`.
pub fn water(
    w: u32,
    h: u32,
    ramp: &[Rgba8],
    shine: &[Rgba8],
    rect: [u32; 4],
    glint: Option<u32>,
    rng: &mut SplitMix64,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h).expect("canvas size");
    let [rx, ry, rw, rh] = rect.map(|v| v as i32);
    for y in ry..ry + rh {
        // From ramp step 2 at the horizon to step 0 at two thirds of the way down.
        let pos = 512 - (y - ry) * 768 / rh;
        for x in rx..rx + rw {
            let _ = buf.set(x as u32, y as u32, dithered(ramp, pos, x as u32, y as u32));
        }
    }
    let mut canvas = Canvas { buf: &mut buf };
    let mut row = 0;
    while row < rh {
        let y = ry + row;
        let len = 4 + row / 5;
        let level = (2 - row * 3 / rh).max(0);
        for _ in 0..(rw / (len * 5)).max(1) {
            let x = rx + rng.below(rw as u32) as i32;
            let run = len + rng.below(len as u32) as i32;
            // Two crests for every trough. Runs are cut at the rect, never wrapped.
            let c = if rng.below(3) == 0 {
                (level - 1).max(0)
            } else {
                (level + 1).min(3)
            };
            canvas.rect(x, y, run.min(rx + rw - x), 1, shade(ramp, c, 4));
        }
        if let Some(gx) = glint {
            let half = 5 + row / 6;
            let shift = rng.below(half as u32 + 1) as i32 - half / 2;
            let run = (half + rng.below(half as u32) as i32) * if row % 3 == 0 { 2 } else { 1 };
            let c = if row * 2 < rh { 3 } else { 2 };
            let x0 = (gx as i32 + shift - run / 2).max(rx);
            canvas.rect(x0, y, run.min(rx + rw - x0), 1, shade(shine, c, 4));
        }
        row += 1 + row / 16;
    }
    buf
}

/// Timber pier between columns `xs`: plank deck seen slightly from above, a front beam, and posts down to `base`.
#[allow(clippy::too_many_arguments)]
pub fn pier(
    w: u32,
    h: u32,
    ramp: &[Rgba8],
    xs: [u32; 2],
    y: u32,
    deck: u16,
    base: u32,
    rng: &mut SplitMix64,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h).expect("canvas size");
    let mut canvas = Canvas { buf: &mut buf };
    let [ink, dark, mid, light] = [0, 1, 2, 3].map(|l| shade(ramp, l, 4));
    let (x0, x1, y, deck, base) = (
        xs[0] as i32,
        xs[1] as i32,
        y as i32,
        i32::from(deck),
        base as i32,
    );
    // Posts first, so the beam covers their heads.
    let beam = y + deck;
    let mut x = x0 + 8;
    while x + 6 <= x1 {
        canvas.rect(x, beam + 4, 6, base - beam - 3, dark);
        canvas.rect(x, beam + 4, 1, base - beam - 3, mid);
        canvas.rect(x + 4, beam + 4, 2, base - beam - 3, ink);
        canvas.rect(x, beam + 4, 6, 2, ink);
        x += 38;
    }
    // Deck: boards fan out from the middle. Each board keeps one tone; short grain dashes break it up.
    let cx = (x0 + x1) / 2;
    let boards: Vec<Rgba8> = (0..=(x1 - x0) / 11 + 2)
        .map(|_| if rng.below(4) == 0 { dark } else { mid })
        .collect();
    for row in 0..deck {
        let scale = 256 + 64 * row / deck;
        for x in x0..=x1 {
            // Distance along the far edge, so seams slant outwards to the viewer.
            let u = (x - cx) * 256 / scale + (cx - x0);
            let (board, inner) = (u.div_euclid(11), u.rem_euclid(11));
            let c = if inner == 0 {
                ink
            } else {
                boards[board.clamp(0, boards.len() as i32 - 1) as usize]
            };
            canvas.put(x, y + row, c);
        }
    }
    for _ in 0..(x1 - x0) * deck / 90 {
        let gx = x0 + rng.below((x1 - x0) as u32) as i32;
        let gy = y + 1 + rng.below(deck as u32 - 1) as i32;
        let c = if rng.below(2) == 0 { light } else { dark };
        canvas.rect(gx, gy, 3.min(x1 - gx + 1), 1, c);
    }
    canvas.rect(x0, y, x1 - x0 + 1, 1, dark);
    // Front beam: lit top edge, body, shadow line.
    canvas.rect(x0, beam, x1 - x0 + 1, 1, light);
    canvas.rect(x0, beam + 1, x1 - x0 + 1, 3, dark);
    canvas.rect(x0, beam + 4, x1 - x0 + 1, 1, ink);
    buf
}

/// Ground in `rect` (grass, sand, snow or earth, by ramp): an uneven far edge, darker towards the viewer, with
/// tufts that grow and spread apart towards the viewer.
pub fn ground(w: u32, h: u32, ramp: &[Rgba8], rect: [u32; 4], style: GroundStyle, rng: &mut SplitMix64) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h).expect("canvas size");
    let [rx, ry, rw, rh] = rect.map(|v| v as i32);
    let edge: Vec<i32> = (0..rw / 6 + 2).map(|_| rng.below(3) as i32).collect();
    for x in 0..rw {
        // Only grass has a ragged far edge.
        let top = if style == GroundStyle::Grass { edge[(x / 6) as usize] } else { 0 };
        for y in top..rh {
            let pos = 512 - y * 640 / rh;
            let (px, py) = ((rx + x) as u32, (ry + y) as u32);
            let _ = buf.set(px, py, dithered(ramp, pos, px, py));
        }
    }
    let mut canvas = Canvas { buf: &mut buf };
    if matches!(style, GroundStyle::Paved | GroundStyle::Boards) {
        // Level joints, farther apart towards the viewer, with staggered ends.
        let dark = shade(ramp, 0, 4);
        let mut row = 2;
        while row < rh {
            let deep = 3 + row / 8;
            let wide = if style == GroundStyle::Boards { deep * 14 } else { deep * 3 };
            canvas.rect(rx, ry + row, rw, 1, dark);
            let mut x = rng.below(wide as u32) as i32;
            while x < rw {
                canvas.rect(rx + x, ry + row + 1, 1, (deep - 1).min(rh - row - 1).max(0), dark);
                x += wide;
            }
            row += deep;
        }
    }
    let mut row = if style == GroundStyle::Grass { 3 } else { rh };
    while row < rh {
        let size = 2 + row / 14;
        let level = (2 - row * 5 / (rh * 2)).max(0);
        for _ in 0..(rw / (size * 14)).max(1) {
            // A tuft: three blades on a shadow dash.
            let x = rx + rng.below(rw as u32) as i32;
            let y = ry + row;
            let c = shade(ramp, (level + 1).min(3), 4);
            let blade = |dx: i32, tall: i32| (x + dx, y - tall, tall);
            for (bx, by, tall) in [blade(0, size), blade(size, size + 1), blade(size * 2, size)] {
                if bx < rx + rw {
                    canvas.rect(bx, by.max(ry + 3), 1, tall.min(y - ry - 3).max(1), c);
                }
            }
            canvas.rect(
                x,
                y,
                (size * 2 + 1).min(rx + rw - x),
                1,
                shade(ramp, (level - 1).max(0), 4),
            );
        }
        row += 3 + row / 12;
    }
    buf
}
