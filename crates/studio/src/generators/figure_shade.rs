// Portions ported from Pixelcore (https://github.com/xikhar/pixelcore, v0.3.0, commit 8c77ab4)
// Source: skills/pixelcore/assets/engine/anim/figure.js
// Original work Copyright (c) 2026 Shikhar, licensed under the MIT License (see THIRD_PARTY_NOTICES.md).

//! Shading by thickness: a thin limb gets two tones and a wide body five, and parts separate where they overlap.
//! Integer-only. Cost: at most `2 * REACH` reads per pixel.

use super::drawing::Cell;
use crate::blueprint::Part;

/// How far a pixel looks for the edge of its mass, towards the light and away from it.
const REACH: i64 = 24;
const BESIDE: [(i64, i64); 4] = [(0, 1), (0, -1), (1, 0), (-1, 0)];

/// Moves the tone of every shaded pixel. `mass` is the part each pixel belongs to: markings belong to the part
/// under them.
pub(super) fn shade_forms(
    out: &mut [Option<Cell>],
    mass: &[Option<u16>],
    parts: &[Part],
    (w, h): (i64, i64),
    light: (i64, i64),
) {
    // Joined parts shade as one mass, whichever of them names the other.
    let mut group: Vec<usize> = (0..parts.len()).collect();
    for (i, p) in parts.iter().enumerate() {
        let to = p.join.as_ref().and_then(|id| parts.iter().position(|q| &q.id == id));
        if let Some(to) = to {
            let (from, to) = (group[i], group[to]);
            group.iter_mut().filter(|g| **g == from).for_each(|g| *g = to);
        }
    }
    let inside = |x: i64, y: i64| x >= 0 && y >= 0 && x < w && y < h;
    let at = |x: i64, y: i64| (y * w + x) as usize;
    let mass_at = |x: i64, y: i64| mass[at(x, y)].map(usize::from);
    let shaded = |c: Option<Cell>| {
        c.filter(|c| {
            let p = &parts[usize::from(c.part)];
            c.body && !c.soft && p.tone.is_none() && p.cover.is_none()
        })
    };
    let mut tones: Vec<Option<u8>> = vec![None; out.len()];
    for y in 0..h {
        for x in 0..w {
            let i = at(x, y);
            let (Some(cell), Some(me)) = (shaded(out[i]), mass_at(x, y)) else {
                continue;
            };
            let same = |m: usize| group[m] == group[me];
            // Steps to the first pixel of something else, and what is there. The canvas edge is no edge.
            let walk = |sign: i64| {
                for n in 1..=REACH {
                    let (x, y) = (x + light.0 * sign * n, y + light.1 * sign * n);
                    if !inside(x, y) {
                        break;
                    }
                    match mass_at(x, y) {
                        Some(m) if same(m) => {}
                        hit => return (n, hit),
                    }
                }
                (REACH + 1, Some(me))
            };
            let ((lit, before), (dark, _)) = (walk(1), walk(-1));
            let mut step = form_step(lit, dark);
            if lit == 1 && before.is_none() && lit + dark > 5 {
                step = 2;
            }
            // Something nearer stands between this and the light.
            if lit <= 2 && before.is_some_and(|m| m > me && !same(m)) {
                step = if step > 0 { 0 } else { step - 1 };
            }
            let seam = BESIDE.iter().any(|(dx, dy)| {
                inside(x + dx, y + dy)
                    && mass_at(x + dx, y + dy).is_some_and(|m| m > me && !same(m))
            });
            let dim = i64::from(parts[me].dim);
            tones[i] = Some(if seam {
                0
            } else {
                (i64::from(cell.level) + step - dim).clamp(0, 4) as u8
            });
        }
    }
    // A tone that no neighbour shares is a speck: it takes the tone most of the four beside it have.
    for y in 0..h {
        for x in 0..w {
            let Some(own) = tones[at(x, y)] else { continue };
            let near = |dx: i64, dy: i64| {
                inside(x + dx, y + dy)
                    .then(|| tones[at(x + dx, y + dy)])
                    .flatten()
            };
            let alone = (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
                .all(|d| d == (0, 0) || near(d.0, d.1) != Some(own));
            let beside: Vec<u8> = BESIDE.iter().filter_map(|d| near(d.0, d.1)).collect();
            let most = beside
                .iter()
                .copied()
                .max_by_key(|t| (beside.iter().filter(|o| *o == t).count(), *t));
            if let Some(c) = out[at(x, y)].as_mut() {
                c.level = most.filter(|_| alone).unwrap_or(own);
            }
        }
    }
}

/// Tone steps from the middle tone for a pixel `lit` steps from the lit edge and `dark` from the far one.
fn form_step(lit: i64, dark: i64) -> i64 {
    let span = lit + dark - 1;
    // Position across the mass in percent, at the middle of the pixel.
    let t = (2 * lit - 1) * 50 / span;
    match span {
        ..=2 => i64::from(t < 50),
        3..=9 if t < 26 => 1,
        7..=9 if t > 88 => -2,
        3..=9 => -i64::from(t > 70),
        _ if t < 10 => 2,
        _ if t < 30 => 1,
        _ if t > 86 => -2,
        _ => -i64::from(t > 64),
    }
}
