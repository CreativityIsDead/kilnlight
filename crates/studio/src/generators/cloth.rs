// Portions ported from Pixelcore (https://github.com/xikhar/pixelcore, v0.3.0, commit 8c77ab4)
// Source: skills/pixelcore/assets/engine/anim/cloth.js
// Original work Copyright (c) 2026 Shikhar, licensed under the MIT License (see THIRD_PARTY_NOTICES.md).

//! Cloth held at two points, written out as plain drawing parts.

use super::drawing::{ONE, sin_cos};
use crate::blueprint::{Part, Shape};

type Pt = (i64, i64);

/// The cloth `like.id` between `a` and `b`, then its folds and hem clipped to it. It sags between the hands,
/// hangs `drop` and has `folds` waves. All lengths share one unit; `point` turns them into grid points, `fine` of
/// them to a body unit.
pub(crate) fn drape<E>(
    like: &Part,
    (a, b): (Pt, Pt),
    drop: i64,
    folds: i64,
    fine: i64,
    point: impl Fn(Pt) -> Result<[i16; 2], E>,
) -> Result<Vec<Part>, E> {
    let (a, b) = if a.0 <= b.0 { (a, b) } else { (b, a) };
    let steps = 20;
    let wave = |s: i64| sin_cos((36_000 * folds * s / steps).rem_euclid(36_000)).0;
    let top = |s: i64| {
        let sag = drop / 6 * 4 * s * (steps - s) / (steps * steps);
        (
            a.0 + (b.0 - a.0) * s / steps,
            a.1 + (b.1 - a.1) * s / steps + sag,
        )
    };
    let low = |s: i64| {
        let (x, y) = top(s);
        (x, y + drop + drop / 12 * wave(s) / ONE)
    };
    let part = |id: String, shape: Shape, tone: Option<u8>| Part {
        id,
        shape,
        tone,
        clip: Some(like.id.clone()),
        texture: None,
        ..like.clone()
    };
    let edge = (0..=steps).map(top).chain((0..=steps).rev().map(low));
    let mut out = vec![Part {
        shape: Shape::Poly(edge.map(&point).collect::<Result<_, _>>()?),
        ..like.clone()
    }];
    // Folds run down from the gathered top edge and open towards the hem.
    let across = |k: i64, percent: i64, y: i64| {
        let at = (k * 100 + percent) * steps * 10 / (folds * 100);
        let (p, q) = (top(at / 10), top((at / 10 + 1).min(steps)));
        (p.0 + (q.0 - p.0) * (at % 10) / 10, p.1 + y)
    };
    for k in 0..folds {
        for (name, tone, from, to) in [("fold", 1, 55, 95), ("lit", 3, 10, 40)] {
            let wedge = [
                across(k, (from + to) / 2, drop / 6),
                across(k, to, drop * 5 / 4),
                across(k, from, drop * 5 / 4),
            ];
            let shape = Shape::Poly(wedge.into_iter().map(&point).collect::<Result<_, _>>()?);
            out.push(part(
                format!("{}-{name}-{}", like.id, k + 1),
                shape,
                Some(tone),
            ));
        }
    }
    let hem = (0..=steps).map(low).map(&point).collect::<Result<_, _>>()?;
    let hem = Shape::Line {
        pts: hem,
        width: [2 * fine as u16; 2],
    };
    out.push(part(format!("{}-hem", like.id), hem, Some(1)));
    Ok(out)
}
