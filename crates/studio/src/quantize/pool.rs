use super::Idx;
use kilnlight_core::pixels::PixelBuffer;

/// One index per `k×k` cell starting at `(ox, oy)`, covering the whole image.
pub fn mode_pool(idx: &[Idx], w: u32, h: u32, k: u32, ox: u32, oy: u32) -> (Vec<Idx>, u32, u32) {
    let xs = spans(w, ox, k);
    let ys = spans(h, oy, k);
    let cw = xs.len() as u32;
    let ch = ys.len() as u32;
    let mut out = vec![None; (cw * ch) as usize];
    for (cy, &(y0, y1)) in ys.iter().enumerate() {
        for (cx, &(x0, x1)) in xs.iter().enumerate() {
            out[cy * cw as usize + cx] = vote(idx, w, x0, y0, x1, y1);
        }
    }
    (out, cw, ch)
}

/// Integer rectangle map `[floor(i*sw/tw), floor((i+1)*sw/tw))`; empty ranges take the nearest source cell.
pub fn remap(idx: &[Idx], sw: u32, sh: u32, tw: u32, th: u32) -> Vec<Idx> {
    let mut out = vec![None; (tw * th) as usize];
    for ty in 0..th {
        let (y0, y1) = range(ty, sh, th);
        for tx in 0..tw {
            let (x0, x1) = range(tx, sw, tw);
            out[(ty * tw + tx) as usize] = vote(idx, sw, x0, y0, x1, y1);
        }
    }
    out
}

pub fn to_pixels(
    idx: &[Idx],
    w: u32,
    h: u32,
    colors: &[kilnlight_core::color::Rgba8],
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h).expect("target");
    for y in 0..h {
        for x in 0..w {
            if let Some(i) = idx[(y * w + x) as usize] {
                let mut c = colors[i as usize];
                c.a = 255;
                let _ = buf.set(x, y, c);
            }
        }
    }
    buf
}

fn spans(len: u32, off: u32, k: u32) -> Vec<(u32, u32)> {
    let k = k.max(1);
    let off = if off >= len { 0 } else { off };
    let mut v = Vec::new();
    let mut x = off;
    while x + k <= len {
        v.push((x, x + k));
        x += k;
    }
    if v.is_empty() && len > 0 {
        v.push((0, len));
    }
    v
}

fn range(i: u32, src: u32, dst: u32) -> (u32, u32) {
    if src == 0 || dst == 0 {
        return (0, 0);
    }
    let a = i * src / dst;
    let mut b = (i + 1) * src / dst;
    if b <= a {
        b = (a + 1).min(src);
    }
    (a.min(src), b.min(src))
}

fn vote(idx: &[Idx], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> Idx {
    let mut opaque = 0u32;
    let mut total = 0u32;
    let mut counts = [0u32; 256];
    for y in y0..y1 {
        for x in x0..x1 {
            total += 1;
            if let Some(i) = idx[(y * w + x) as usize] {
                opaque += 1;
                counts[i as usize] += 1;
            }
        }
    }
    if total == 0 || opaque * 2 <= total {
        return None;
    }
    let mut best_i = 0u8;
    let mut best_n = 0u32;
    for (i, n) in counts.iter().enumerate() {
        if *n > best_n {
            best_n = *n;
            best_i = i as u8;
        }
    }
    Some(best_i)
}
