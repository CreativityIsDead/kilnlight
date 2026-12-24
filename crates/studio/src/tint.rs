//! Lamp colours for scenes with a `look`: near a point light every material gets a second ramp, the same tones
//! in that light. They are made from the finished layers, so only ramps that a lamp reaches take up palette room.
//! Integer-only.

use crate::build::core_err;
use crate::error::StudioError;
use kilnlight_core::color::Rgba8;
use kilnlight_core::document::Document;
use kilnlight_core::lights::{PointLight, RampTint};
use kilnlight_core::palette::{MAX_COLORS, Palette};
use std::collections::BTreeMap;

/// Lamps whose channels all differ by at most this share their ramps.
const ALIKE: u8 = 48;
/// A ramp the lamp reaches with fewer pixels than this keeps its own colours.
const LEAST: usize = 12;

fn luma(c: Rgba8) -> i64 {
    (i64::from(c.r) * 54 + i64::from(c.g) * 183 + i64::from(c.b) * 19) / 256
}

fn alike(a: Rgba8, b: Rgba8) -> bool {
    [(a.r, b.r), (a.g, b.g), (a.b, b.b)]
        .iter()
        .all(|(x, y)| x.abs_diff(*y) <= ALIKE)
}

/// A surface colour in the light of a lamp: part the surface as seen through a filter, part the lamp's own
/// colour, at the surface's brightness, so a ramp keeps its contrast.
fn lit(c: Rgba8, lamp: Rgba8) -> Rgba8 {
    let (ch, l) = (
        [c.r, c.g, c.b].map(i64::from),
        [lamp.r, lamp.g, lamp.b].map(i64::from),
    );
    let top = l.iter().copied().max().unwrap_or(0).max(1);
    let filter = [0, 1, 2].map(|i| ch[i] * l[i] / top);
    let y = |v: [i64; 3]| ((v[0] * 54 + v[1] * 183 + v[2] * 19) / 256).max(1);
    let want = luma(c).max(1);
    let level = |v: [i64; 3]| v.map(|x| x * want * 16 / y(v));
    let (a, b) = (level(filter), level(l));
    let part = |i: usize| ((a[i] * 40 + b[i] * 60) / 1600).clamp(0, 255) as u8;
    Rgba8 {
        r: part(0),
        g: part(1),
        b: part(2),
        a: 255,
    }
}

/// The tone between plain and lit. Past the middle: halfway, a cold surface and a warm lamp only make grey.
fn between(a: Rgba8, b: Rgba8) -> Rgba8 {
    let f = |a: u8, b: u8| ((u16::from(a) * 38 + u16::from(b) * 62) / 100) as u8;
    Rgba8 {
        r: f(a.r, b.r),
        g: f(a.g, b.g),
        b: f(a.b, b.b),
        a: 255,
    }
}

/// Adds `lights.tints` and their colours. Ramps the lamps reach with most pixels come first; what no longer fits
/// the palette keeps its plain ramp.
pub(crate) fn add_tints(doc: &mut Document) -> Result<(), StudioError> {
    if !doc.lights.soft_pools || doc.lights.points.is_empty() {
        return Ok(());
    }
    let points = doc.lights.points.clone();
    // Lamps of like colour are one kind of light.
    let mut kinds: Vec<Rgba8> = Vec::new();
    let kind: Vec<usize> = points
        .iter()
        .map(|p| {
            kinds
                .iter()
                .position(|k| alike(*k, p.color))
                .unwrap_or_else(|| {
                    kinds.push(p.color);
                    kinds.len() - 1
                })
        })
        .collect();
    let mut colors = doc.palette.colors().to_vec();
    let mut home: BTreeMap<[u8; 3], &str> = BTreeMap::new();
    for (name, ramp) in &doc.ramps {
        for c in ramp.iter().filter_map(|&i| colors.get(usize::from(i))) {
            home.entry([c.r, c.g, c.b]).or_insert(name);
        }
    }
    let mut reach: BTreeMap<(usize, &str), usize> = BTreeMap::new();
    for layer in doc
        .layers
        .iter()
        .filter(|l| !l.no_point_light && !l.is_emissive)
    {
        for (p, k) in points.iter().zip(&kind) {
            for (x, y) in within(p, doc.width, doc.height) {
                let Some(c) = layer.pixels.get(x, y).filter(|c| c.a != 0) else {
                    continue;
                };
                if let Some(name) = home.get(&[c.r, c.g, c.b]) {
                    *reach.entry((*k, name)).or_default() += 1;
                }
            }
        }
    }
    let mut order: Vec<((usize, &str), usize)> =
        reach.into_iter().filter(|(_, n)| *n >= LEAST).collect();
    order.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let mut add = |tones: Vec<Rgba8>| -> Option<Vec<u8>> {
        let mut next = colors.clone();
        let idx = tones
            .into_iter()
            .map(|c| {
                next.iter().position(|x| *x == c).unwrap_or_else(|| {
                    next.push(c);
                    next.len() - 1
                }) as u8
            })
            .collect();
        (next.len() <= MAX_COLORS).then(|| {
            colors = next;
            idx
        })
    };
    let tones = |name: &str| -> Vec<Rgba8> {
        doc.ramps[name]
            .iter()
            .map(|&i| doc.palette.colors()[usize::from(i)])
            .collect()
    };
    // Full light on every ramp first, then the way there.
    let near: Vec<_> = order
        .iter()
        .filter_map(|((k, name), _)| {
            Some((
                *k,
                *name,
                add(tones(name).into_iter().map(|c| lit(c, kinds[*k])).collect())?,
            ))
        })
        .collect();
    let mut tints = Vec::new();
    for (k, name, near) in near {
        let far = add(tones(name)
            .into_iter()
            .map(|c| between(c, lit(c, kinds[k])))
            .collect())
        .unwrap_or_default();
        let mut own: Vec<Rgba8> = points
            .iter()
            .zip(&kind)
            .filter(|(_, n)| **n == k)
            .map(|(p, _)| p.color)
            .collect();
        own.sort_by_key(|c| [c.r, c.g, c.b]);
        own.dedup();
        tints.extend(own.into_iter().map(|light| RampTint {
            ramp: name.to_string(),
            light,
            near: near.clone(),
            far: far.clone(),
        }));
    }
    doc.palette = Palette::new(colors).map_err(core_err)?;
    doc.lights.tints = tints;
    Ok(())
}

/// Pixels where the lamp is strong enough to colour anything: two thirds of its radius.
fn within(p: &PointLight, w: u32, h: u32) -> impl Iterator<Item = (u32, u32)> {
    let (px, py, r) = (i64::from(p.x), i64::from(p.y), i64::from(p.radius) * 2 / 3);
    let span = move |c: i64, max: u32| {
        (c - r).clamp(0, i64::from(max)) as u32..(c + r + 1).clamp(0, i64::from(max)) as u32
    };
    span(py, h)
        .flat_map(move |y| span(px, w).map(move |x| (x, y)))
        .filter(move |&(x, y)| (i64::from(x) - px).pow(2) + (i64::from(y) - py).pow(2) <= r * r)
}
