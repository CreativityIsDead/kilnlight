//! Light shafts (plan 0014 step 04): coloured beams through aperture layers, blocked by nearer casters. Integer only.

use crate::{
    dither::rank8,
    normals::div_round,
    passes::{FrameLayer, FramePass, Scene, band},
};
use kilnlight_core::{document::Layer, lights::LightShaft};

/// `round(tan(a°) · 1024)` for `a` = 0..=89.
const TAN_1024: [u32; 90] = [
    0, 18, 36, 54, 72, 90, 108, 126, 144, 162, 181, 199, 218, 236, 255, 274, 294, 313, 333, 353,
    373, 393, 414, 435, 456, 477, 499, 522, 544, 568, 591, 615, 640, 665, 691, 717, 744, 772, 800,
    829, 859, 890, 922, 955, 989, 1024, 1060, 1098, 1137, 1178, 1220, 1265, 1311, 1359, 1409, 1462,
    1518, 1577, 1639, 1704, 1774, 1847, 1926, 2010, 2100, 2196, 2300, 2412, 2534, 2668, 2813, 2974,
    3152, 3349, 3571, 3822, 4107, 4435, 4818, 5268, 5807, 6465, 7286, 8340, 9743, 11704, 14644,
    19539, 29324, 58665,
];

/// Slope of a half-angle of `spread` degrees in 1/1024 units; `None` for 90 and above (the half-plane).
///
/// ```
/// use kilnlight_light::shafts::tan_1024;
/// assert_eq!((tan_1024(0), tan_1024(45), tan_1024(90)), (Some(0), Some(1024), None));
/// ```
pub fn tan_1024(spread: u8) -> Option<u32> {
    TAN_1024.get(usize::from(spread)).copied()
}

/// Occupancy grid plus the inclusive bounding box `[x0, y0, x1, y1]` of its `true` cells (`None` = all false).
struct Grid<'a> {
    cells: &'a [bool],
    w: usize,
    bbox: Option<[i64; 4]>,
}

/// `ceil(a / b)` for `b > 0`.
fn ceil_div(a: i64, b: i64) -> i64 {
    -((-a).div_euclid(b))
}

impl<'a> Grid<'a> {
    fn new(cells: &'a [bool], w: usize) -> Grid<'a> {
        let mut bbox: Option<[i64; 4]> = None;
        for (i, _) in cells.iter().enumerate().filter(|&(_, &c)| c) {
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            bbox = Some(match bbox {
                None => [x, y, x, y],
                Some([a, b, c, d]) => [a.min(x), b.min(y), c.max(x), d.max(y)],
            });
        }
        Grid { cells, w, bbox }
    }

    /// Same answer as walking `1..=n` samples from `from` along `v` (`n = max(|v.0|, |v.1|)`, `from` inside the
    /// frame) and returning true at the first `true` cell, but only visits samples inside the occupied box.
    fn hits(&self, from: (i64, i64), v: (i64, i64), n: i64) -> bool {
        let Some([bx0, by0, bx1, by1]) = self.bbox else {
            return false;
        };
        let (tx, ty) = (from.0 + v.0, from.1 + v.1);
        if from.0.max(tx) < bx0
            || from.0.min(tx) > bx1
            || from.1.max(ty) < by0
            || from.1.min(ty) > by1
        {
            return false;
        }
        let (mut lo, mut hi) = (1, n);
        for (p, b, l, h) in [(from.0, v.0, bx0, bx1), (from.1, v.1, by0, by1)] {
            let (a, c) = (2 * n * (l - p) - n, 2 * n * (h + 1 - p) - n - 1);
            if b == 0 {
                if a > 0 || c < 0 {
                    return false;
                }
                continue;
            }
            let (s, e) = if b > 0 {
                (ceil_div(a, 2 * b), c.div_euclid(2 * b))
            } else {
                (ceil_div(-c, -2 * b), (-a).div_euclid(-2 * b))
            };
            lo = lo.max(s);
            hi = hi.min(e);
        }
        for k in lo..=hi {
            let x = from.0 + (2 * v.0 * k + n).div_euclid(2 * n);
            let y = from.1 + (2 * v.1 * k + n).div_euclid(2 * n);
            if self.cells[y as usize * self.w + x as usize] {
                return true;
            }
        }
        false
    }
}

/// Energy 0..=255 of `shaft` at every pixel of one `w` × `h` frame (row-major). `open` is the aperture grid
/// (`None` = no aperture layer, the whole frame is open), `block` the blocker grid (`None` = nothing blocks); both are
/// `w * h`, `true` = opaque pixel. Rules 2 to 6 of the plan; the result is banded with `shaft.bands` but not yet scaled
/// by `intensity` (see [`weight`]). A `direction` of `[0, 0]` (invalid, rejected by validation) gives all zeros.
///
/// ```
/// use kilnlight_core::lights::LightShaft;
/// use kilnlight_light::shafts::energy;
/// let s = LightShaft { origin: [0, 2], direction: [1, 0], spread: 0, length: 3, intensity: 255, ..LightShaft::default() };
/// let e = energy(&s, 6, 4, None, None);
/// assert_eq!(&e[12..18], &[0, 191, 128, 64, 0, 0]); // row 2: fades with distance, stops after 3 pixels
/// ```
pub fn energy(
    shaft: &LightShaft,
    w: u32,
    h: u32,
    open: Option<&[bool]>,
    block: Option<&[bool]>,
) -> Vec<u8> {
    let (wu, hu) = (w as usize, h as usize);
    let mut out = vec![0u8; wu * hu];
    let (ox, oy) = (i64::from(shaft.origin[0]), i64::from(shaft.origin[1]));
    let (dx, dy) = (i64::from(shaft.direction[0]), i64::from(shaft.direction[1]));
    if (dx, dy) == (0, 0) {
        return out;
    }
    let nd = (dx * dx + dy * dy).isqrt();
    let tan = tan_1024(shaft.spread).map(i64::from);
    let len = i64::from(shaft.length);
    let open = open.map(|o| Grid::new(o, wu));
    let block = block.map(|b| Grid::new(b, wu));
    for y in 0..hu {
        for x in 0..wu {
            let (vx, vy) = (x as i64 - ox, y as i64 - oy);
            let r2 = vx * vx + vy * vy;
            if r2 == 0 || r2 > len * len {
                continue;
            }
            let along = dx * vx + dy * vy;
            if along <= 0 {
                continue;
            }
            if let Some(t) = tan {
                if (dx * vy - dy * vx).abs() * 1024 > along * t + nd * 512 {
                    continue;
                }
            }
            let (from, back, n) = ((x as i64, y as i64), (-vx, -vy), vx.abs().max(vy.abs()));
            let i = y * wu + x;
            if let Some(o) = &open {
                if !(o.cells[i] || o.hits(from, back, n)) {
                    continue;
                }
            }
            if let Some(b) = &block {
                if b.hits(from, back, n) {
                    continue;
                }
            }
            let r = r2.isqrt();
            let mut e = div_round(255 * (len + 1 - r), len + 1);
            if let Some(t) = tan {
                let cross = (dx * vy - dy * vx).abs();
                let edge = 1024 - (cross * 1024 / (along * t).max(1));
                e = e * edge.max(0) / 1024;
            }
            out[i] = band(e as u8, shaft.bands);
        }
    }
    out
}

/// Blend weight 0..=`intensity` for `energy`: `round(energy · intensity / 255)`.
///
/// ```
/// use kilnlight_light::shafts::weight;
/// assert_eq!((weight(255, 128), weight(100, 0), weight(191, 255)), (128, 0, 191));
/// ```
pub fn weight(energy: u8, intensity: u8) -> u8 {
    div_round(i64::from(energy) * i64::from(intensity), 255) as u8
}

/// The shaft pass registered by [`crate::passes::Pipeline::from_lights`] when any shaft has `intensity > 0`.
///
/// ```
/// use kilnlight_core::lights::LightShaft;
/// use kilnlight_light::shafts::Shafts;
/// assert!(Shafts::new(&[]).is_empty());
/// assert!(Shafts::new(&[LightShaft { intensity: 0, ..LightShaft::default() }]).is_empty());
/// assert!(!Shafts::new(&[LightShaft::default()]).is_empty());
/// ```
pub struct Shafts {
    shafts: Vec<LightShaft>,
}

impl Shafts {
    /// Keeps the shafts that can change a pixel (`intensity > 0`), in document order.
    pub fn new(shafts: &[LightShaft]) -> Shafts {
        Shafts {
            shafts: shafts.iter().filter(|s| s.intensity > 0).cloned().collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.shafts.is_empty()
    }
}

/// Union of the opaque pixels of the layers `pick` accepts, frame-local, row-major.
fn occupancy(
    layers: &[FrameLayer<'_>],
    w: u32,
    h: u32,
    pick: impl Fn(&Layer) -> bool,
) -> Vec<bool> {
    let mut grid = vec![false; w as usize * h as usize];
    for layer in layers.iter().filter(|l| pick(l.meta)) {
        for y in 0..h {
            for x in 0..w {
                if layer.opaque(x, y) {
                    grid[y as usize * w as usize + x as usize] = true;
                }
            }
        }
    }
    grid
}

/// Strongest blend weight of a shaft, so what it falls on stays recognisable.
const MOST: u8 = 160;

/// Ramp steps a beam of weight `t` (0..=[`MOST`]) lifts a pixel. On scenery up to two, rounded by ordered dither, so
/// the beam fades out without contour lines. On a subject (`calm`) one, with a clean border: dither there reads as mesh.
fn steps(t: u8, x: u32, y: u32, calm: bool) -> u8 {
    let (t, most) = (i64::from(t), i64::from(MOST));
    if calm {
        return u8::from(t * 4 >= most);
    }
    // Not the full range: lone dots far apart read as dirt, not as light.
    let threshold = 64 + (i64::from(rank8(x, y)) * 2 - 63) * 45 / 64;
    ((t * 2 + threshold * most / 128) / most) as u8
}

impl FramePass for Shafts {
    fn apply(&self, scene: &mut Scene) {
        let (w, h) = (scene.width, scene.height);
        let lift = scene.doc.lights.air_lift;
        let open = scene
            .layers()
            .iter()
            .any(|l| l.meta.is_aperture_mask)
            .then(|| occupancy(scene.layers(), w, h, |m| m.is_aperture_mask));
        for shaft in &self.shafts {
            let [near, far] = shaft.depth_range;
            let blocks = |m: &Layer| m.visible && m.casts_shadow && m.depth < near;
            let block = scene
                .layers()
                .iter()
                .any(|l| blocks(l.meta))
                .then(|| occupancy(scene.layers(), w, h, blocks));
            // Bands would draw arcs around the origin; `steps` rounds instead.
            let smooth = LightShaft {
                bands: 0,
                ..shaft.clone()
            };
            let e = energy(
                if lift { &smooth } else { shaft },
                w,
                h,
                open.as_deref(),
                block.as_deref(),
            );
            let hits: Vec<(u32, u32, u8)> = e
                .iter()
                .enumerate()
                .filter(|&(_, &v)| v != 0)
                .map(|(i, &v)| {
                    let (x, y) = ((i % w as usize) as u32, (i / w as usize) as u32);
                    (x, y, weight(v, shaft.intensity).min(MOST))
                })
                .filter(|&(_, _, t)| t != 0)
                .collect();
            if hits.is_empty() {
                continue;
            }
            for layer in scene.layers_mut() {
                let m = layer.meta;
                if m.is_aperture_mask || m.depth < near || m.depth > far {
                    continue;
                }
                for &(x, y, t) in &hits {
                    if lift {
                        layer.beam(x, y, shaft.color, t, steps(t, x, y, m.casts_shadow));
                    } else {
                        layer.mix(x, y, shaft.color, t);
                    }
                }
            }
        }
    }
}
