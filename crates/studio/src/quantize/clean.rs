use super::Idx;

pub struct CleanStats {
    pub islands_removed: u32,
    pub speckles_fixed: u32,
    pub outline_px: u32,
}

/// Drop small islands, replace isolated speckles, optionally outline. Lightest/darkest ramp indices are kept.
pub fn clean(
    idx: &mut [Idx],
    w: u32,
    h: u32,
    min_island: u32,
    outline: Option<u8>,
    protect: &[u8],
) -> CleanStats {
    let islands_removed = drop_islands(idx, w, h, min_island);
    let speckles_fixed = speckles(idx, w, h, protect);
    let outline_px = if let Some(c) = outline {
        draw_outline(idx, w, h, c)
    } else {
        0
    };
    CleanStats {
        islands_removed,
        speckles_fixed,
        outline_px,
    }
}

pub fn stray_px(idx: &[Idx], w: u32, h: u32) -> u32 {
    let mut n = 0;
    for y in 0..h {
        for x in 0..w {
            if idx[(y * w + x) as usize].is_some() && !has_neighbor(idx, w, h, x, y) {
                n += 1;
            }
        }
    }
    n
}

pub fn opaque_px(idx: &[Idx]) -> u32 {
    idx.iter().filter(|p| p.is_some()).count() as u32
}

fn drop_islands(idx: &mut [Idx], w: u32, h: u32, min_island: u32) -> u32 {
    let n = (w * h) as usize;
    let mut seen = vec![false; n];
    let mut comps: Vec<Vec<usize>> = Vec::new();
    for start in 0..n {
        if seen[start] || idx[start].is_none() {
            continue;
        }
        let mut stack = vec![start];
        seen[start] = true;
        let mut cells = Vec::new();
        while let Some(i) = stack.pop() {
            cells.push(i);
            let x = (i as u32) % w;
            let y = (i as u32) / w;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let j = (ny as u32 * w + nx as u32) as usize;
                    if !seen[j] && idx[j].is_some() {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        comps.push(cells);
    }
    let largest = comps.iter().map(|c| c.len()).max().unwrap_or(0);
    let mut removed = 0;
    for cells in comps {
        if cells.len() as u32 >= min_island || cells.len() == largest {
            continue;
        }
        removed += 1;
        for i in cells {
            idx[i] = None;
        }
    }
    removed
}

fn speckles(idx: &mut [Idx], w: u32, h: u32, protect: &[u8]) -> u32 {
    let snap = idx.to_vec();
    let mut fixed = 0;
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let Some(cur) = snap[i] else { continue };
            if protect.contains(&cur) {
                continue;
            }
            if same4(&snap, w, h, x, y, cur) {
                continue;
            }
            if let Some(maj) = majority8(&snap, w, h, x, y) {
                idx[i] = Some(maj);
                fixed += 1;
            }
        }
    }
    fixed
}

fn draw_outline(idx: &mut [Idx], w: u32, h: u32, color: u8) -> u32 {
    let snap = idx.to_vec();
    if already_outlined(&snap, w, h, color) {
        return 0;
    }
    let mut n = 0;
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if snap[i].is_some() {
                continue;
            }
            if opaque4(&snap, w, h, x, y) {
                idx[i] = Some(color);
                n += 1;
            }
        }
    }
    n
}

/// True when every opaque pixel that touches transparency is already the outline colour.
fn already_outlined(idx: &[Idx], w: u32, h: u32, color: u8) -> bool {
    let mut edge = 0u32;
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if idx[i].is_none() || !transparent4(idx, w, h, x, y) {
                continue;
            }
            if idx[i] != Some(color) {
                return false;
            }
            edge += 1;
        }
    }
    edge > 0
}

fn same4(idx: &[Idx], w: u32, h: u32, x: u32, y: u32, cur: u8) -> bool {
    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        if let Some(n) = at(idx, w, h, x, y, dx, dy) {
            if n == Some(cur) {
                return true;
            }
        }
    }
    false
}

fn majority8(idx: &[Idx], w: u32, h: u32, x: u32, y: u32) -> Option<u8> {
    let mut counts = [0u8; 256];
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            if let Some(Some(i)) = at(idx, w, h, x, y, dx, dy) {
                counts[i as usize] = counts[i as usize].saturating_add(1);
            }
        }
    }
    let mut best = None;
    for (i, n) in counts.iter().enumerate() {
        if *n >= 6 {
            best = Some(i as u8);
            break;
        }
    }
    best
}

fn opaque4(idx: &[Idx], w: u32, h: u32, x: u32, y: u32) -> bool {
    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        if matches!(at(idx, w, h, x, y, dx, dy), Some(Some(_))) {
            return true;
        }
    }
    false
}

fn transparent4(idx: &[Idx], w: u32, h: u32, x: u32, y: u32) -> bool {
    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        if matches!(at(idx, w, h, x, y, dx, dy), Some(None)) {
            return true;
        }
    }
    false
}

fn has_neighbor(idx: &[Idx], w: u32, h: u32, x: u32, y: u32) -> bool {
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            if matches!(at(idx, w, h, x, y, dx, dy), Some(Some(_))) {
                return true;
            }
        }
    }
    false
}

fn at(idx: &[Idx], w: u32, h: u32, x: u32, y: u32, dx: i32, dy: i32) -> Option<Idx> {
    let nx = x as i32 + dx;
    let ny = y as i32 + dy;
    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
        return None;
    }
    Some(idx[(ny as u32 * w + nx as u32) as usize])
}
