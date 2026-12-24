//! Emissive bloom (plan 0014 step 05): banded glow around emissive pixels. Integer only.

use crate::{
    normals::div_round,
    passes::{FramePass, Scene, band},
};
use kilnlight_core::{
    color::Rgba8,
    lights::{BloomConfig, SnapMode},
    palette::Palette,
};

/// Brightness 0..=255 of a colour's RGB: `(54r + 183g + 19b + 128) >> 8`.
pub fn luma(c: Rgba8) -> u8 {
    ((54 * u32::from(c.r) + 183 * u32::from(c.g) + 19 * u32::from(c.b) + 128) >> 8) as u8
}

/// Screen blend of one channel: `255 - round((255-a)(255-b)/255)`.
pub fn screen(a: u8, b: u8) -> u8 {
    (255 - div_round(i64::from(255 - a) * i64::from(255 - b), 255)) as u8
}

/// Sums over a square window with separable running sums, outside pixels counting as zero.
pub fn box_sum(src: &[u32], w: usize, h: usize, r: usize) -> Vec<u32> {
    assert_eq!(src.len(), w * h, "plane must hold w * h cells");
    let mut tmp = vec![0u32; w * h];
    if w == 0 || h == 0 {
        return tmp;
    }
    for (row, out) in src.chunks_exact(w).zip(tmp.chunks_exact_mut(w)) {
        let mut s: u32 = row[..=r.min(w - 1)].iter().sum();
        for (x, o) in out.iter_mut().enumerate() {
            *o = s;
            if let Some(&add) = row.get(x + r + 1) {
                s += add;
            }
            if x >= r {
                s -= row[x - r];
            }
        }
    }
    let row = |y: usize| &tmp[y * w..(y + 1) * w];
    let mut acc = vec![0u32; w];
    for y in 0..=r.min(h - 1) {
        for (a, v) in acc.iter_mut().zip(row(y)) {
            *a += v;
        }
    }
    let mut out = vec![0u32; w * h];
    for y in 0..h {
        out[y * w..(y + 1) * w].copy_from_slice(&acc);
        if y + r + 1 < h {
            for (a, v) in acc.iter_mut().zip(row(y + r + 1)) {
                *a += v;
            }
        }
        if y >= r {
            for (a, v) in acc.iter_mut().zip(row(y - r)) {
                *a -= v;
            }
        }
    }
    out
}

/// Unbanded blend weight for a window holding `count` source pixels.
fn raw_weight(count: u32, radius: u8, intensity: u8) -> u8 {
    let d = 2 * i64::from(radius) + 1;
    let raw = div_round(255 * i64::from(count), d * d).min(255);
    div_round(raw * i64::from(intensity), 255) as u8
}

/// Combined unbanded weight at radii `1`, `max(1, radius/2)`, and `radius`.
pub fn combined_raw(counts: [u32; 3], radius: u8, intensity: u8) -> u8 {
    let radii = [1, (radius / 2).max(1), radius];
    let mut acc = 0u16;
    for i in 0..3 {
        acc += u16::from(raw_weight(counts[i], radii[i], intensity));
    }
    acc.min(255) as u8
}

/// Blend weight for a window holding `count` source pixels.
pub fn weight(count: u32, radius: u8, intensity: u8, bands: u8) -> u8 {
    let w = raw_weight(count, radius, intensity);
    band(w, bands).min(intensity)
}

/// Multi-radius weight: combine the three box scales, then band once.
pub fn weight_multi(counts: [u32; 3], radius: u8, intensity: u8, bands: u8) -> u8 {
    let mut w = combined_raw(counts, radius, intensity);
    // A one-pixel gem averages to a dim core; keep it above the first band step when intensity is high.
    if counts[0] > 0 && intensity >= 128 {
        w = w.max(64);
    }
    band(w, bands).min(intensity)
}

pub struct Bloom {
    radius: u8,
    intensity: u8,
    bands: u8,
    threshold: u8,
    indexed: [bool; 256],
    has_indices: bool,
}

impl Bloom {
    pub fn is_active(cfg: &BloomConfig) -> bool {
        cfg.enabled && cfg.radius > 0 && cfg.intensity > 0
    }

    pub fn new(cfg: &BloomConfig) -> Bloom {
        let mut indexed = [false; 256];
        for &i in &cfg.emissive_indices {
            indexed[usize::from(i)] = true;
        }
        Bloom {
            radius: cfg.radius,
            intensity: cfg.intensity,
            bands: cfg.bands,
            threshold: cfg.threshold,
            indexed,
            has_indices: !cfg.emissive_indices.is_empty(),
        }
    }

    fn is_indexed(&self, palette: &Palette, c: Rgba8, memo: &mut Option<([u8; 3], bool)>) -> bool {
        let key = [c.r, c.g, c.b];
        if let Some((k, v)) = *memo {
            if k == key {
                return v;
            }
        }
        let v = palette
            .nearest(c)
            .is_some_and(|i| self.indexed[usize::from(i)]);
        *memo = Some((key, v));
        v
    }
}

impl FramePass for Bloom {
    fn apply(&self, scene: &mut Scene) {
        let (w, h) = (scene.width as usize, scene.height as usize);
        let n = w * h;
        let mut source = vec![false; n];
        let mut color = vec![[0u8; 3]; n];
        let mut near: Option<u8> = None;
        for layer in scene.layers().iter().filter(|l| l.meta.visible) {
            let flagged = layer.meta.is_emissive;
            if !flagged && !self.has_indices {
                continue;
            }
            let mut memo = None;
            for y in 0..h {
                for x in 0..w {
                    let (px, py) = (x as u32, y as u32);
                    let (Some(base), Some(lit)) = (layer.base_at(px, py), layer.lit_at(px, py))
                    else {
                        continue;
                    };
                    if base.a == 0 || luma(base) < self.threshold {
                        continue;
                    }
                    if !flagged && !self.is_indexed(&scene.doc.palette, base, &mut memo) {
                        continue;
                    }
                    source[y * w + x] = true;
                    color[y * w + x] = [lit.r, lit.g, lit.b];
                    let d = layer.meta.depth;
                    near = Some(near.map_or(d, |n| n.min(d)));
                }
            }
        }
        let Some(near) = near else {
            return;
        };
        let r = usize::from(self.radius);
        let radii = [1usize, usize::from((self.radius / 2).max(1)), r];
        let src_u32: Vec<u32> = source.iter().map(|&s| u32::from(s)).collect();
        let counts: [Vec<u32>; 3] = [
            box_sum(&src_u32, w, h, radii[0]),
            box_sum(&src_u32, w, h, radii[1]),
            box_sum(&src_u32, w, h, radii[2]),
        ];
        let count = &counts[2];
        let chan = |k: usize| {
            let plane: Vec<u32> = (0..n)
                .map(|i| if source[i] { u32::from(color[i][k]) } else { 0 })
                .collect();
            box_sum(&plane, w, h, r)
        };
        let (sr, sg, sb) = (chan(0), chan(1), chan(2));
        let weights: Vec<u8> = (0..n)
            .map(|i| {
                weight_multi(
                    [counts[0][i], counts[1][i], counts[2][i]],
                    self.radius,
                    self.intensity,
                    self.bands,
                )
            })
            .collect();
        let ramped = scene.doc.lights.shade_floor && scene.doc.lights.snap == SnapMode::Ramp;
        for layer in scene.layers_mut() {
            if layer.meta.is_aperture_mask || layer.meta.no_point_light || layer.meta.depth < near {
                continue;
            }
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    let t = weights[i];
                    if t == 0 || source[i] {
                        continue;
                    }
                    let Some(lit) = layer.lit_at(x as u32, y as u32) else {
                        continue;
                    };
                    let c = i64::from(count[i]);
                    if c == 0 {
                        continue;
                    }
                    let glow = |s: u32| div_round(i64::from(s), c) as u8;
                    let screened = Rgba8 {
                        r: screen(lit.r, glow(sr[i])),
                        g: screen(lit.g, glow(sg[i])),
                        b: screen(lit.b, glow(sb[i])),
                        a: 255,
                    };
                    if ramped {
                        layer.glow(x as u32, y as u32, screened, t);
                    } else {
                        layer.mix(x as u32, y as u32, screened, t);
                    }
                }
            }
        }
    }
}
