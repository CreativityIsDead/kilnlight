//! Occluder shadows (plan 0014 step 02): one mask per layer, computed before shading. Integer only.

use crate::{normals::div_round, passes::ShadowStage};
use kilnlight_core::{
    document::{Document, Layer},
    lights::{KeyLight, Lights, PointLight, ShadowConfig},
};

/// Weight scale so integer division of point-light falloff keeps precision.
const WEIGHT: i64 = 1024;

/// The shadow stage registered by [`crate::passes::Pipeline::from_lights`] when `lights.shadows.enabled`.
///
/// ```
/// use kilnlight_core::{document::Document, lights::Lights};
/// use kilnlight_light::{passes::ShadowStage, shadow::Shadows};
/// let doc = Document::new(4, 4).unwrap();
/// assert!(Shadows::new(&Lights::default()).masks(&doc).is_empty());
/// ```
pub struct Shadows {
    cfg: ShadowConfig,
    key: Option<KeyLight>,
    points: Vec<PointLight>,
}

impl Shadows {
    pub fn new(lights: &Lights) -> Shadows {
        Shadows {
            cfg: lights.shadows.clone(),
            key: lights.key.clone(),
            points: lights.points.clone(),
        }
    }

    /// 0..=255 share of the light weight that is blocked at frame pixel `(x, y)`.
    fn occlusion(&self, occ: &[bool], w: usize, h: usize, x: i64, y: i64) -> i64 {
        let max = i64::from(self.cfg.max_distance);
        let (mut total, mut blocked) = (0i64, 0i64);
        if let Some(k) = &self.key {
            let wt = i64::from(k.intensity) * WEIGHT;
            if wt > 0 {
                total += wt;
                let v = (i64::from(k.direction[0]), -i64::from(k.direction[1]));
                if v != (0, 0) && ray_hits(occ, w, h, (x, y), v, max) {
                    blocked += wt;
                }
            }
        }
        for p in &self.points {
            let reach = i64::from(p.radius) * 2;
            let (vx, vy) = (i64::from(p.x) - x, i64::from(p.y) - y);
            // Doubled coordinates, as in shading; the box test keeps the squares far from overflow.
            let (dx, dy) = (vx * 2 - 1, vy * 2 - 1);
            if dx.abs() >= reach || dy.abs() >= reach {
                continue;
            }
            let d = (dx * dx + dy * dy).isqrt();
            if d >= reach {
                continue;
            }
            let t = reach - d;
            let wt = i64::from(p.intensity) * WEIGHT * t * t / (reach * reach);
            if wt == 0 {
                continue;
            }
            total += wt;
            let n = vx.abs().max(vy.abs());
            if n > 1 && ray_hits(occ, w, h, (x, y), (vx, vy), max.min(n - 1)) {
                blocked += wt;
            }
        }
        if total == 0 {
            0
        } else {
            div_round(blocked * 255, total)
        }
    }
}

impl ShadowStage for Shadows {
    fn masks(&self, doc: &Document) -> Vec<Option<Vec<u8>>> {
        let (w, h) = (doc.width as usize, doc.height as usize);
        let strip = doc.strip_width() as usize;
        doc.layers
            .iter()
            .map(|recv| {
                if !recv.receives_shadow || self.cfg.strength == 0 {
                    return None;
                }
                let casters: Vec<&Layer> = doc
                    .layers
                    .iter()
                    .filter(|c| c.casts_shadow && c.visible && c.depth < recv.depth)
                    .collect();
                if casters.is_empty() {
                    return None;
                }
                let base = recv.pixels.as_bytes();
                let mut mask = vec![255u8; strip * h];
                if self.points.is_empty() {
                    if let Some(key) = &self.key {
                        let (dx, dy) = (key.direction[0], -key.direction[1]);
                        if dx == 0 || dy == 0 {
                            for frame in 0..doc.frames.len() {
                                let x0 = frame * w;
                                let mut occ = vec![false; w * h];
                                for caster in &casters {
                                    let b = caster.pixels.as_bytes();
                                    for y in 0..h {
                                        for x in 0..w {
                                            occ[y * w + x] |= b[(y * strip + x0 + x) * 4 + 3] != 0;
                                        }
                                    }
                                }
                                let mut blocked = vec![false; w * h];
                                if dy == 0 && dx > 0 {
                                    for y in 0..h {
                                        let mut nearest: Option<usize> = None;
                                        for x in (0..w).rev() {
                                            blocked[y * w + x] = nearest.is_some_and(|tx| {
                                                tx > x
                                                    && tx - x
                                                        <= i64::from(self.cfg.max_distance) as usize
                                            });
                                            if occ[y * w + x] {
                                                nearest = Some(x);
                                            }
                                        }
                                    }
                                } else if dy == 0 {
                                    for y in 0..h {
                                        let mut nearest: Option<usize> = None;
                                        for x in 0..w {
                                            blocked[y * w + x] = nearest.is_some_and(|tx| {
                                                tx < x
                                                    && x - tx
                                                        <= i64::from(self.cfg.max_distance) as usize
                                            });
                                            if occ[y * w + x] {
                                                nearest = Some(x);
                                            }
                                        }
                                    }
                                } else if dy > 0 {
                                    for x in 0..w {
                                        let mut nearest: Option<usize> = None;
                                        for y in 0..h {
                                            blocked[y * w + x] = nearest.is_some_and(|ty| {
                                                ty < y
                                                    && y - ty
                                                        <= i64::from(self.cfg.max_distance) as usize
                                            });
                                            if occ[y * w + x] {
                                                nearest = Some(y);
                                            }
                                        }
                                    }
                                } else {
                                    for x in 0..w {
                                        let mut nearest: Option<usize> = None;
                                        for y in (0..h).rev() {
                                            blocked[y * w + x] = nearest.is_some_and(|ty| {
                                                ty > y
                                                    && ty - y
                                                        <= i64::from(self.cfg.max_distance) as usize
                                            });
                                            if occ[y * w + x] {
                                                nearest = Some(y);
                                            }
                                        }
                                    }
                                }
                                for y in 0..h {
                                    for x in 0..w {
                                        let i = y * strip + x0 + x;
                                        if base[i * 4 + 3] != 0 && blocked[y * w + x] {
                                            mask[i] = 255 - self.cfg.strength;
                                        }
                                    }
                                }
                            }
                            return Some(mask);
                        }
                    }
                }
                for frame in 0..doc.frames.len() {
                    let x0 = frame * w;
                    let occ = occupancy(&casters, strip, x0, w, h);
                    for y in 0..h {
                        for x in 0..w {
                            let i = y * strip + x0 + x;
                            if base[i * 4 + 3] == 0 {
                                continue;
                            }
                            let o = self.occlusion(&occ, w, h, x as i64, y as i64);
                            mask[i] =
                                (255 - div_round(i64::from(self.cfg.strength) * o, 255)) as u8;
                        }
                    }
                }
                Some(mask)
            })
            .collect()
    }
}

/// Union of the casters' opaque pixels for one frame, frame-local, row-major.
fn occupancy(casters: &[&Layer], strip: usize, x0: usize, w: usize, h: usize) -> Vec<bool> {
    let mut occ = vec![false; w * h];
    for c in casters {
        let b = c.pixels.as_bytes();
        for y in 0..h {
            for x in 0..w {
                if b[(y * strip + x0 + x) * 4 + 3] != 0 {
                    occ[y * w + x] = true;
                }
            }
        }
    }
    occ
}

/// Walks `len` samples from `from` (exclusive) along `v` (not `(0, 0)`); true at the first occupied pixel.
/// Leaving the frame ends the walk: a straight line cannot come back.
fn ray_hits(occ: &[bool], w: usize, h: usize, from: (i64, i64), v: (i64, i64), len: i64) -> bool {
    let n = v.0.abs().max(v.1.abs());
    for k in 1..=len {
        let x = from.0 + (2 * v.0 * k + n).div_euclid(2 * n);
        let y = from.1 + (2 * v.1 * k + n).div_euclid(2 * n);
        if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
            return false;
        }
        if occ[y as usize * w + x as usize] {
            return true;
        }
    }
    false
}
