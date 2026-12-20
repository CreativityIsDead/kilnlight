use super::Idx;
use serde::Serialize;

/// Block size, origin offset, and peak-contrast score in thousandths (850 = 0.85).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct GridGuess {
    pub k: u32,
    pub ox: u32,
    pub oy: u32,
    pub score: u32,
}

/// Best-scoring `k` in 1..=16 whose offset scores ≥ 0.85 and ≥ 1.5/`k`. `k = 1` never qualifies.
/// Harmonics of the true block size can also clear 0.85, so the highest score wins; ties keep the larger `k`.
pub fn detect(idx: &[Idx], w: u32, h: u32) -> (GridGuess, bool) {
    let cleaned = despeckle(idx, w, h);
    let (hx, hy, total) = histograms(&cleaned, w, h);
    let mut best_any = GridGuess {
        k: 1,
        ox: 0,
        oy: 0,
        score: 0,
    };
    let mut chosen: Option<GridGuess> = None;
    for k in 1..=16 {
        if k > w || k > h {
            break;
        }
        let g = best_offset(&hx, &hy, k);
        if g.score > best_any.score {
            best_any = g;
        }
        if qualifies(g.score, total, k) {
            chosen = Some(match chosen {
                Some(prev) if prev.score > g.score || (prev.score == g.score && prev.k > g.k) => {
                    prev
                }
                _ => g,
            });
        }
    }
    match chosen {
        Some(g) => (g, true),
        None => (best_any, false),
    }
}

/// Best offset for a caller-supplied `k`. Score is still measured; the caller decides confidence.
pub fn detect_k(idx: &[Idx], w: u32, h: u32, k: u32) -> GridGuess {
    let cleaned = despeckle(idx, w, h);
    let (hx, hy, _) = histograms(&cleaned, w, h);
    best_offset(&hx, &hy, k.max(1))
}

fn qualifies(score_milli: u32, total: u32, k: u32) -> bool {
    if total == 0 || k <= 1 {
        return false;
    }
    // score ≥ 0.85 and score ≥ 1.5/k.
    score_milli >= 850 && u64::from(score_milli) * u64::from(k) >= 1500
}

fn best_offset(hx: &[u32], hy: &[u32], k: u32) -> GridGuess {
    let mut best = GridGuess {
        k,
        ox: 0,
        oy: 0,
        score: 0,
    };
    if k <= 1 {
        return best;
    }
    for oy in 0..k {
        for ox in 0..k {
            let score = (contrast(hx, k, ox) + contrast(hy, k, oy)) / 2;
            if score > best.score || (score == best.score && (oy, ox) < (best.oy, best.ox)) {
                best = GridGuess { k, ox, oy, score };
            }
        }
    }
    best
}

/// Peak energy on periodic grid lines versus the columns/rows between them.
/// `k >= 4` claims a ±1 window so a 1 px blur jitter still counts as on-grid.
fn contrast(hist: &[u32], k: u32, off: u32) -> u32 {
    let n = hist.len();
    if n == 0 || k <= 1 {
        return 0;
    }
    let window = if k >= 4 { 1i32 } else { 0 };
    let mut claimed = vec![false; n];
    let mut on = 0u64;
    let mut n_on = 0u64;
    let mut line = off % k;
    while (line as usize) < n {
        let mut peak = 0u64;
        for d in -window..=window {
            let p = line as i32 + d;
            if p >= 0 && (p as usize) < n {
                peak += u64::from(hist[p as usize]);
                claimed[p as usize] = true;
            }
        }
        on += peak;
        n_on += 1;
        line += k;
    }
    let mut off_sum = 0u64;
    let mut n_off = 0u64;
    for (i, v) in hist.iter().enumerate() {
        if !claimed[i] {
            off_sum += u64::from(*v);
            n_off += 1;
        }
    }
    if n_on == 0 || n_off == 0 {
        return 0;
    }
    let on_mean = on * 1000 / n_on;
    let off_mean = off_sum * 1000 / n_off;
    if on_mean + off_mean == 0 {
        0
    } else {
        (on_mean * 1000 / (on_mean + off_mean)) as u32
    }
}

fn histograms(idx: &[Idx], w: u32, h: u32) -> (Vec<u32>, Vec<u32>, u32) {
    let mut hx = vec![0u32; w as usize];
    let mut hy = vec![0u32; h as usize];
    let mut total = 0u32;
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if x + 1 < w && idx[i] != idx[i + 1] {
                hx[(x + 1) as usize] += 1;
                total += 1;
            }
            if y + 1 < h && idx[i] != idx[i + w as usize] {
                hy[(y + 1) as usize] += 1;
                total += 1;
            }
        }
    }
    (hx, hy, total)
}

/// Detect-only cleanup: fill 1 px alpha holes and drop isolated colour speckles.
fn despeckle(idx: &[Idx], w: u32, h: u32) -> Vec<Idx> {
    let mut out = idx.to_vec();
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let mut same = 0u32;
            let mut opaque_n = 0u32;
            let mut counts = [0u32; 256];
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let Some(n) = at(idx, w, h, x, y, dx, dy) else {
                        continue;
                    };
                    if let Some(v) = n {
                        opaque_n += 1;
                        counts[v as usize] += 1;
                        if idx[i] == Some(v) {
                            same += 1;
                        }
                    }
                }
            }
            if idx[i].is_some() && same == 0 {
                out[i] = None;
            } else if idx[i].is_none() && opaque_n >= 5 {
                let mut best_i = 0u8;
                let mut best_n = 0u32;
                for (v, n) in counts.iter().enumerate() {
                    if *n > best_n {
                        best_n = *n;
                        best_i = v as u8;
                    }
                }
                out[i] = Some(best_i);
            }
        }
    }
    out
}

fn at(idx: &[Idx], w: u32, h: u32, x: u32, y: u32, dx: i32, dy: i32) -> Option<Idx> {
    let nx = x as i32 + dx;
    let ny = y as i32 + dy;
    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
        return None;
    }
    Some(idx[(ny as u32 * w + nx as u32) as usize])
}
