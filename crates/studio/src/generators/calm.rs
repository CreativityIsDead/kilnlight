// Portions ported from Pixelcore (https://github.com/xikhar/pixelcore, v0.3.0, commit 8c77ab4)
// Source: skills/pixelcore/assets/engine/paint/calm.js
// Original work Copyright (c) 2026 Shikhar, licensed under the MIT License (see THIRD_PARTY_NOTICES.md).

//! Quiet surface patterns for large areas: three tones at most, no specks.

use super::drawing::octave;
use crate::hash::fnv1a64;
use kilnlight_light::dither::rank8;

/// Wide, flat patches one tone darker, `size` pixels tall and five times as wide, with a dithered seam.
pub(super) fn soft(x: i64, y: i64, size: i64, salt: u16) -> i64 {
    // Two pixels wide at least, so no edge leaves a speck.
    let x = x.div_euclid(2);
    let wide = (size * 5 / 2).max(2);
    let v =
        (octave(x, y, (wide, size), salt) * 2 + octave(x, y, (wide / 2, (size + 1) / 2), salt)) / 3;
    -i64::from(v * 64 + i64::from(rank8(x as u32, y as u32)) * 8 < 38 * 64)
}

/// For each row of a part `tall` pixels high, the number of the dash row that lies on it. Rows get further apart
/// towards the bottom, where they are `gap` apart.
pub(super) fn streak_rows(tall: i64, gap: i64) -> Vec<Option<i64>> {
    let mut rows = vec![None; tall as usize];
    let (mut row, mut top) = (0i64, 0i64);
    while top < tall {
        rows[top as usize] = Some(row);
        top += 2 + (gap - 2) * top / tall;
        row += 1;
    }
    rows
}

/// Broken level dashes on `rows` that get longer from the top (far) to the bottom (near): water, wet floors, sand.
pub(super) fn streaks(x: i64, y: i64, rows: &[Option<i64>], gap: i64, salt: u16) -> i64 {
    let Some(row) = rows[y as usize] else { return 0 };
    let noise = |a: i64, b: i64| {
        ((fnv1a64(&[
            &a.to_le_bytes(),
            &b.to_le_bytes(),
            &row.to_le_bytes(),
            &salt.to_le_bytes(),
        ]) >> 24)
            % 100) as i64
    };
    let long = 5 + (gap * 4 - 5).max(0) * y / rows.len() as i64;
    let x = x + noise(0, 1) * long / 50;
    let cell = x.div_euclid(long * 2);
    // Whole stretches of a row stay empty, so the eye can rest.
    if noise(cell.div_euclid(2), 2) < 45 {
        return 0;
    }
    let dash = (long * (50 + noise(cell, 3)) / 100).max(2);
    if x.rem_euclid(long * 2) >= dash {
        return 0;
    }
    if noise(cell, 4) < 70 { 1 } else { -1 }
}
