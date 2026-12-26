//! Generic drawing: a subject described as data (shaded parts), so any subject can be drawn without new Rust.
//! Integer-only and seeded, so the same parts always give the same bytes.

use super::calm;
use super::figure_shade::shade_forms;
use super::prims::{SUB, ellipse_pts, fill_poly, shade};
use crate::blueprint::{Drawing, Part, Shape, Texture};
use crate::hash::fnv1a64;
use kilnlight_core::{color::Rgba8, pixels::PixelBuffer};
use kilnlight_light::dither::rank8;
use std::collections::BTreeMap;

/// Tone levels in a drawing, 0 darkest. They are spread over however many entries the ramp has.
pub const LEVELS: u8 = 5;
const INK: Rgba8 = Rgba8 {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

/// What one canvas pixel holds before colours are looked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// Index into `Drawing::parts`.
    pub part: u16,
    pub level: u8,
    /// False for outline pixels, which belong to no trait.
    pub body: bool,
    /// Painted by a `cover` part: see-through, so it hides and outlines nothing.
    pub soft: bool,
    /// How strongly a see-through pixel tints what is behind it, percent: one of [`VEILS`]. 0 when solid.
    pub veil: u8,
}

/// The strengths of a see-through pixel. Dither only ever mixes neighbours, so no step shows as a dot grid.
pub const VEILS: [u8; 4] = [0, 20, 40, 65];

type Pt = (i64, i64);

struct Space {
    gx: i64,
    gy: i64,
    unit: i64,
    grid: i64,
    flip: bool,
}

impl Space {
    fn of(d: &Drawing) -> Space {
        Space {
            gx: i64::from(d.x) * SUB + SUB / 2,
            gy: (i64::from(d.y) + 1) * SUB,
            unit: i64::from(d.h) * SUB / i64::from(d.grid.max(1)),
            grid: i64::from(d.grid),
            flip: d.flip,
        }
    }

    fn map(&self, u: i64, v: i64) -> Pt {
        let u = if self.flip { -u } else { u };
        (
            self.gx + u * self.unit / SUB,
            self.gy + (v - self.grid * SUB) * self.unit / SUB,
        )
    }
}

/// Paints the drawing's parts in order and returns one cell per canvas pixel, row by row.
/// `light` is the screen direction towards the key light (x right, y down); it decides the lit side of every part.
///
/// ```
/// use kilnlight_studio::blueprint::Drawing;
/// use kilnlight_studio::generators::drawing::cells;
/// let d: Drawing = serde_json::from_str(r#"{"x":8,"y":15,"h":16,"grid":16,"parts":[
///     {"id":"ball","ramp":"red","shape":{"ellipse":[0,8,7,7]}}]}"#).unwrap();
/// assert!(cells(16, 16, &d, (-1, -1)).iter().flatten().any(|c| c.level == 3));
/// ```
pub fn cells(w: u32, h: u32, d: &Drawing, light: (i64, i64)) -> Vec<Option<Cell>> {
    painted(w, h, d, light, None)
}

/// Which way the surface faces at each pixel of a drawing, for lamps: every part is round, small details and
/// markings lie flat on what is under them, and see-through parts face the viewer. Normal-map colours.
pub(crate) fn forms(w: u32, h: u32, d: &Drawing) -> PixelBuffer {
    let (wi, hi) = (i64::from(w), i64::from(h));
    let mut tilt = vec![None; (w * h) as usize];
    let cells = painted(w, h, d, (-1, -1), Some(&mut tilt));
    let mut out = PixelBuffer::new(w, h).expect("canvas");
    for (i, _) in cells.iter().enumerate().filter(|(_, c)| c.is_some()) {
        let (x, y) = (i as i64 % wi, i as i64 / wi);
        // An outline pixel faces as the part beside it does.
        let beside = || {
            [(0, 1), (0, -1), (1, 0), (-1, 0)]
                .iter()
                .find_map(|(dx, dy)| {
                    let (x, y) = (x + dx, y + dy);
                    (x >= 0 && y >= 0 && x < wi && y < hi)
                        .then(|| tilt[(y * wi + x) as usize])
                        .flatten()
                })
        };
        let (nx, ny): Pt = tilt[i].or_else(beside).unwrap_or((0, 0));
        let nz = (127 * 127 - nx * nx - ny * ny).max(0).isqrt();
        let part = |v: i64| (128 + v).clamp(1, 255) as u8;
        // Image rows run down, normals point up.
        let _ = out.set(
            x as u32,
            y as u32,
            Rgba8 {
                r: part(nx),
                g: part(-ny),
                b: part(nz),
                a: 255,
            },
        );
    }
    out
}

fn painted(
    w: u32,
    h: u32,
    d: &Drawing,
    light: (i64, i64),
    mut tilt: Option<&mut Vec<Option<Pt>>>,
) -> Vec<Option<Cell>> {
    let mut out: Vec<Option<Cell>> = vec![None; (w * h) as usize];
    let mut mass = d.form_shade.then(|| vec![None; out.len()]);
    each_copy(d, &Space::of(d), |i, part, polys| {
        let clip = part
            .clip
            .as_ref()
            .and_then(|id| d.parts.iter().position(|p| &p.id == id));
        paint(
            &mut out,
            w,
            h,
            &polys,
            part,
            i as u16,
            clip,
            light,
            d.quiet,
            tilt.as_deref_mut(),
            mass.as_deref_mut(),
        );
    });
    if let Some(mass) = &mass {
        shade_forms(&mut out, mass, &d.parts, (w.into(), h.into()), light);
    }
    if d.outline {
        ring(&mut out, w, h);
    }
    out
}

/// Calls `f` with the polygons of every painted copy (mirror, repeat and spin) of every part, in paint order.
fn each_copy(d: &Drawing, space: &Space, mut f: impl FnMut(usize, &Part, Vec<Vec<Pt>>)) {
    for (i, part) in d.parts.iter().enumerate() {
        let [n, du, dv] = part.repeat.unwrap_or([1, 0, 0]).map(i64::from);
        let [turns, cu, cv] = part.spin.unwrap_or([1, 0, 0]).map(i64::from);
        for k in 0..n.max(1) * turns.max(1) {
            let (k, turn) = (k / turns.max(1), k % turns.max(1));
            let (sin, cos) = sin_cos(36_000 * turn / turns.max(1));
            for mirrored in [false, true] {
                if mirrored && part.mirror.is_none() {
                    continue;
                }
                let axis = i64::from(part.mirror.unwrap_or(0));
                // Design points in 1/1024 units, so turned copies keep their shape.
                let place = |(u, v): Pt| {
                    let (a, b) = (u - cu * SUB, v - cv * SUB);
                    let u = cu * SUB + (a * cos - b * sin) / ONE + du * k * SUB;
                    let v = cv * SUB + (a * sin + b * cos) / ONE + dv * k * SUB;
                    let u = if mirrored { 2 * axis * SUB - u } else { u };
                    part.sway.iter().fold(space.map(u, v), |(x, y), s| {
                        let ((sin, cos), (a, b)) = (s.sin_cos, (x - s.about.0, y - s.about.1));
                        (
                            s.about.0 + s.by.0 + (a * cos - b * sin) / ONE,
                            s.about.1 + s.by.1 + (a * sin + b * cos) / ONE,
                        )
                    })
                };
                f(i, part, outline_of(&part.shape, &place, space.unit));
            }
        }
    }
}

/// Top and bottom of what `parts` paint, in design units times [`SUB`]. Clipped parts stay inside their
/// target, so they are left out.
pub(crate) fn extent(parts: &[Part]) -> (i64, i64) {
    let d = Drawing {
        x: 0,
        y: 0,
        h: 1,
        grid: 1,
        parts: parts.iter().filter(|p| p.clip.is_none()).cloned().collect(),
        outline: false,
        flip: false,
        quiet: false,
        form_shade: false,
    };
    // One design unit per pixel, so the positions come out as design units.
    let space = Space {
        gx: 0,
        gy: 0,
        unit: SUB,
        grid: 0,
        flip: false,
    };
    let mut b: Option<(i64, i64)> = None;
    each_copy(&d, &space, |_, _, polys| {
        for (_, y) in polys.into_iter().flatten() {
            let r = b.get_or_insert((y, y));
            *r = (r.0.min(y), r.1.max(y));
        }
    });
    b.unwrap_or((0, 0))
}

/// Largest side of the frame [`whole`] renders into.
const MAX_FRAME: i64 = 2048;

/// The complete drawing, including what would fall outside a canvas: cells of a tight frame, its width and
/// height, and the canvas position of its top-left pixel.
pub fn whole(d: &Drawing) -> (Vec<Option<Cell>>, u32, u32, i32, i32) {
    let mut b = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    each_copy(d, &Space::of(d), |_, _, polys| {
        for (x, y) in polys.into_iter().flatten() {
            b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        }
    });
    if b.0 > b.2 {
        return (Vec::new(), 0, 0, 0, 0);
    }
    // Two spare pixels on each side for rounding and the outline.
    let (x0, y0) = (b.0.div_euclid(SUB) - 2, b.1.div_euclid(SUB) - 2);
    let w = (b.2.div_euclid(SUB) + 3 - x0).clamp(1, MAX_FRAME) as u32;
    let h = (b.3.div_euclid(SUB) + 3 - y0).clamp(1, MAX_FRAME) as u32;
    let mut moved = d.clone();
    (moved.x, moved.y) = (d.x - x0 as i32, d.y - y0 as i32);
    (cells(w, h, &moved, (-1, -1)), w, h, x0 as i32, y0 as i32)
}

/// Every canvas position the drawing paints, or one of its parts alone, uncovered and without the outline. Also
/// outside the canvas.
pub(crate) fn pixels(d: &Drawing, part: Option<&str>) -> Vec<(i64, i64)> {
    let mut d = d.clone();
    if let Some(id) = part {
        d.outline = false;
        // A turned mirror image is a part of its own.
        d.parts
            .retain(|p| p.id == id || p.id.strip_suffix("-mirror") == Some(id));
        d.parts.iter_mut().for_each(|p| p.clip = None);
    }
    let (cells, w, _, x0, y0) = whole(&d);
    let at = |i: usize| {
        (
            i64::from(x0) + i64::from(i as u32 % w),
            i64::from(y0) + i64::from(i as u32 / w),
        )
    };
    cells
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_some_and(|c| c.body))
        .map(|(i, _)| at(i))
        .collect()
}

/// Looks up each cell's colour in the ramp its part names. Unknown ramps are rejected by validation.
pub fn draw(
    w: u32,
    h: u32,
    d: &Drawing,
    light: (i64, i64),
    ramps: &BTreeMap<&str, Vec<Rgba8>>,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h).expect("canvas");
    for (i, cell) in cells(w, h, d, light).iter().enumerate() {
        let Some(c) = cell else { continue };
        if let Some(ramp) = ramps.get(d.parts[usize::from(c.part)].ramp.as_str()) {
            let color = shade(ramp, i32::from(c.level), i32::from(LEVELS));
            let _ = buf.set(i as u32 % w, i as u32 / w, color);
        }
    }
    buf
}

fn outline_of(shape: &Shape, place: &dyn Fn(Pt) -> Pt, unit: i64) -> Vec<Vec<Pt>> {
    let pts = |v: &[[i16; 2]]| -> Vec<Pt> {
        v.iter()
            .map(|p| place((i64::from(p[0]) * SUB, i64::from(p[1]) * SUB)))
            .collect()
    };
    match shape {
        Shape::Poly(v) => vec![pts(v)],
        Shape::Blob(v) => vec![smooth(pts(v), true)],
        Shape::Ellipse([cu, cv, ru, rv]) => {
            let [cu, cv, ru, rv] = [*cu, *cv, *ru, *rv].map(|v| i64::from(v) * SUB);
            // A quarter pixel more, so that a radius of one pixel gives a round dot and not a dash.
            let pad = SUB * SUB / 4 / unit.max(1);
            // The 16-gon is smoothed so that large discs do not show corners.
            let ring = ellipse_pts(cu, cv, ru + pad, rv + pad);
            vec![smooth(ring.into_iter().map(place).collect(), true)]
        }
        Shape::Line { pts: v, width } => stroke(&pts(v), *width, unit),
        Shape::Curve { pts: v, width } => stroke(&smooth(pts(v), false), *width, unit),
    }
}

pub(crate) const ONE: i64 = 1 << 14;

/// Sine and cosine scaled by [`ONE`], for an angle in hundredths of a degree (0..36000). Integer-only, using
/// `sin a = 4 a (180 - a) / (40500 - a (180 - a))`, which is within 0.002 of the true value.
pub(crate) fn sin_cos(angle: i64) -> (i64, i64) {
    let sin = |a: i64| {
        let a = a % 36_000;
        let (half, sign) = if a < 18_000 { (a, 1) } else { (a - 18_000, -1) };
        let p = half * (18_000 - half);
        sign * 4 * p * ONE / (405_000_000 - p)
    };
    (sin(angle), sin(angle + 9_000))
}

/// Chaikin corner cutting, three rounds. Open curves keep their end points.
fn smooth(mut pts: Vec<Pt>, closed: bool) -> Vec<Pt> {
    if pts.len() < 3 {
        return pts;
    }
    for _ in 0..3 {
        let n = pts.len();
        let mut next = Vec::with_capacity(n * 2);
        if !closed {
            next.push(pts[0]);
        }
        for i in 0..if closed { n } else { n - 1 } {
            let ((ax, ay), (bx, by)) = (pts[i], pts[(i + 1) % n]);
            next.push(((3 * ax + bx) / 4, (3 * ay + by) / 4));
            next.push(((ax + 3 * bx) / 4, (ay + 3 * by) / 4));
        }
        if !closed {
            next.push(pts[n - 1]);
        }
        pts = next;
    }
    pts
}

/// Tapered stroke as one quad per segment plus a disc at each joint. Never thinner than one pixel.
fn stroke(pts: &[Pt], width: [u16; 2], unit: i64) -> Vec<Vec<Pt>> {
    let last = pts.len().saturating_sub(1).max(1) as i64;
    let half = |i: usize| {
        let (a, b) = (i64::from(width[0]), i64::from(width[1]));
        ((a * unit + (b - a) * unit * i as i64 / last) / 2).max(SUB / 2)
    };
    let mut out = Vec::new();
    for (i, w) in pts.windows(2).enumerate() {
        let ((ax, ay), (bx, by)) = (w[0], w[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let len = (dx * dx + dy * dy).isqrt().max(1);
        let off = |r: i64| (-dy * r / len, dx * r / len);
        let ((px, py), (qx, qy)) = (off(half(i)), off(half(i + 1)));
        out.push(vec![
            (ax + px, ay + py),
            (bx + qx, by + qy),
            (bx - qx, by - qy),
            (ax - px, ay - py),
        ]);
    }
    for (i, &(x, y)) in pts.iter().enumerate() {
        let r = half(i);
        if r > SUB {
            out.push(ellipse_pts(x, y, r, r));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn paint(
    out: &mut [Option<Cell>],
    w: u32,
    h: u32,
    polys: &[Vec<Pt>],
    part: &Part,
    index: u16,
    clip: Option<usize>,
    light: (i64, i64),
    quiet: bool,
    tilt: Option<&mut Vec<Option<Pt>>>,
    mass: Option<&mut [Option<u16>]>,
) {
    let mut mask = PixelBuffer::new(w, h).expect("canvas");
    for p in polys {
        fill_poly(&mut mask, p, INK);
    }
    // `solid` is the whole shape, so a clipped part is still shaded by its own outline.
    let solid =
        |x: i64, y: i64| x >= 0 && y >= 0 && mask.get(x as u32, y as u32).is_some_and(|p| p.a != 0);
    let (wi, hi) = (i64::from(w), i64::from(h));
    let at = |x: i64, y: i64| (y * wi + x) as usize;
    let mut bounds: Option<(i64, i64, i64, i64)> = None;
    for y in 0..hi {
        for x in 0..wi {
            if solid(x, y) {
                let b = bounds.get_or_insert((x, y, x, y));
                *b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
            }
        }
    }
    let Some((x0, y0, x1, y1)) = bounds else {
        return;
    };
    let side = (x1 - x0 + 1).min(y1 - y0 + 1);
    let edge = |n: i64, min: i64| if side < min { 0 } else { (side / n).max(1) };
    let (lit, spec, dark, core) = (edge(6, 3), edge(16, 12), edge(4, 3), edge(12, 14));
    let toward =
        |x: i64, y: i64, n: i64| solid_or_edge(&solid, x + light.0 * n, y + light.1 * n, wi, hi);
    let rows = match part.texture {
        Some(Texture::Streaks(s)) if s >= 2 => calm::streak_rows(y1 - y0 + 1, i64::from(s)),
        _ => Vec::new(),
    };
    let level = |x: i64, y: i64| -> u8 {
        let base = match part.tone.or(part.cover.map(|_| 3)) {
            Some(t) => i64::from(t),
            None if mass.is_some() => 2,
            None if spec > 0 && !toward(x, y, spec) => 4,
            None if lit > 0 && !toward(x, y, lit) => 3,
            None if core > 0 && !toward(x, y, -core) => 0,
            None if dark > 0 && !toward(x, y, -dark) => 1,
            None => 2,
        };
        (base + grain(part.texture, x - x0, y - y0, &rows, index, quiet)).clamp(0, i64::from(LEVELS) - 1)
            as u8
    };
    let fade = part
        .cover
        .map(|_| depths(&solid, (x0, y0, x1, y1), (wi, hi)));
    let mut touched = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            if !solid(x, y) {
                continue;
            }
            if let Some(c) = clip {
                if !out[at(x, y)].is_some_and(|o| o.body && usize::from(o.part) == c) {
                    continue;
                }
            }
            let mut veil = 0;
            if let (Some(cover), Some(fade)) = (part.cover, &fade) {
                let depth = fade[((y - y0) * (x1 - x0 + 1) + x - x0) as usize];
                veil = density(x, y, depth, side, cover, index);
                if veil == 0 {
                    continue;
                }
                // Overlapping clouds add up instead of cutting holes in each other.
                veil = veil.max(out[at(x, y)].map_or(0, |o| o.veil));
            }
            touched.push((
                at(x, y),
                Cell {
                    part: index,
                    level: level(x, y),
                    body: true,
                    soft: veil > 0,
                    veil,
                },
            ));
        }
    }
    // Contact shade: what the part sits on gets darker around it, so parts of one ramp stay apart.
    if mass.is_none() && clip.is_none() && part.tone.is_none() && part.cover.is_none() {
        for y in (y0 - 1).max(0)..=(y1 + 1).min(hi - 1) {
            for x in (x0 - 1).max(0)..=(x1 + 1).min(wi - 1) {
                let near = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .any(|(dx, dy)| solid(x + dx, y + dy));
                if near && !solid(x, y) {
                    if let Some(c) = out[at(x, y)].as_mut().filter(|c| !c.soft) {
                        c.level = c.level.saturating_sub(2);
                    }
                }
            }
        }
    }
    // Markings and small details lie flat on what is under them.
    let detail = part.clip.is_some() || side < 5 || part.tone.is_some() && side < 12;
    if let Some(mass) = mass {
        let flat = part.clip.is_some() || part.tone.is_some() && side < 12;
        for &(i, c) in touched.iter().filter(|(_, c)| !c.soft) {
            mass[i] = mass[i].filter(|_| flat).or(Some(c.part));
        }
    }
    if let Some(tilt) = tilt {
        let depth = depths(&solid, (x0, y0, x1, y1), (wi, hi));
        let deep = |x: i64, y: i64| {
            if (x0..=x1).contains(&x) && (y0..=y1).contains(&y) {
                depth[((y - y0) * (x1 - x0 + 1) + x - x0) as usize]
            } else {
                0
            }
        };
        let round = depth.iter().copied().max().unwrap_or(1).max(1);
        for &(i, _) in &touched {
            if detail && tilt[i].is_some() {
                continue;
            }
            let (x, y) = (i as i64 % wi, i as i64 / wi);
            // The slope over two distances, so one stair of the outline does not turn it.
            let slope = |f: &dyn Fn(i64) -> i64| f(-1) - f(1) + f(-3) - f(3);
            let (gx, gy) = (slope(&|n| deep(x + n, y)), slope(&|n| deep(x, y + n)));
            let len = (gx * gx + gy * gy).isqrt().max(1);
            // As on a cylinder: sideways at the rim, towards the viewer in the middle.
            let aside = (round - deep(x, y)).max(0) * 127 / round;
            tilt[i] = Some(if part.cover.is_some() {
                (0, 0)
            } else {
                (gx * aside / len, gy * aside / len)
            });
        }
    }
    for (i, c) in touched {
        out[i] = Some(c);
    }
}

/// Distance of every pixel in `b` (inclusive) to the edge of the shape, in thirds of a pixel: a two-pass 3-4
/// chamfer. The canvas edge is no edge, so a cropped cloud does not thin out at the frame.
fn depths(
    solid: &dyn Fn(i64, i64) -> bool,
    b: (i64, i64, i64, i64),
    (w, h): (i64, i64),
) -> Vec<i64> {
    const FAR: i64 = 1 << 20;
    let (x0, y0, x1, y1) = b;
    let cols = x1 - x0 + 1;
    let mut out: Vec<i64> = (y0..=y1)
        .flat_map(|y| (x0..=x1).map(move |x| (x, y)))
        .map(|(x, y)| if solid(x, y) { FAR } else { 0 })
        .collect();
    let mut pass = |xs: &[i64], ys: &[i64], step: i64| {
        for &y in ys {
            for &x in xs {
                let i = ((y - y0) * cols + x - x0) as usize;
                for (dx, dy, cost) in [
                    (-step, 0, 3),
                    (0, -step, 3),
                    (-step, -step, 4),
                    (step, -step, 4),
                ] {
                    let (nx, ny) = (x + dx, y + dy);
                    let there = if (x0..=x1).contains(&nx) && (y0..=y1).contains(&ny) {
                        out[((ny - y0) * cols + nx - x0) as usize]
                    } else if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        FAR
                    } else {
                        0
                    };
                    out[i] = out[i].min(there + cost);
                }
            }
        }
    };
    let (mut xs, mut ys): (Vec<i64>, Vec<i64>) = ((x0..=x1).collect(), (y0..=y1).collect());
    pass(&xs, &ys, 1);
    xs.reverse();
    ys.reverse();
    pass(&xs, &ys, -1);
    out
}

/// Strength with which a `cover` part paints this pixel, one of [`VEILS`]. A dense core thins out over the
/// whole way to the edge, uneven like a cloud, and ordered dither carries every step of that.
fn density(x: i64, y: i64, depth: i64, side: i64, cover: u8, salt: u16) -> u8 {
    let fade = (side * 3 / 2).clamp(3, 72);
    let d = depth.min(fade);
    // Smoothstep, 0..=1000.
    let rise = d * d * (3 * fade - 2 * d) * 1000 / (fade * fade * fade);
    let here = i64::from(cover) * rise * (45 + haze(x, y, salt) * 110 / 100) / 100_000;
    if here < 2 {
        return 0;
    }
    let low = VEILS
        .iter()
        .rposition(|&v| i64::from(v) <= here)
        .unwrap_or(0);
    let Some(&next) = VEILS.get(low + 1) else {
        return VEILS[low];
    };
    let gap = i64::from(next - VEILS[low]);
    if (here - i64::from(VEILS[low])) * 64 > gap * i64::from(rank8(x as u32, y as u32)) + gap / 2 {
        next
    } else {
        VEILS[low]
    }
}

/// Integer value noise in 0..100 on a lattice of `cw` x `ch` pixels.
pub(super) fn octave(x: i64, y: i64, (cw, ch): (i64, i64), salt: u16) -> i64 {
    let lattice = |i: i64, j: i64| {
        ((fnv1a64(&[
            &i.to_le_bytes(),
            &j.to_le_bytes(),
            &salt.to_le_bytes(),
            &cw.to_le_bytes(),
        ]) >> 24)
            % 100) as i64
    };
    let ease = |f: i64, n: i64| f * f * (3 * n - 2 * f) * 256 / (n * n * n);
    let (i, j) = (x.div_euclid(cw), y.div_euclid(ch));
    let (fx, fy) = (ease(x.rem_euclid(cw), cw), ease(y.rem_euclid(ch), ch));
    let top = lattice(i, j) * (256 - fx) + lattice(i + 1, j) * fx;
    let low = lattice(i, j + 1) * (256 - fx) + lattice(i + 1, j + 1) * fx;
    (top * (256 - fy) + low * fy) / (256 * 256)
}

/// A value in 0..100 that swells and sinks slowly over wide, flat billows: two octaves of integer value noise.
fn haze(x: i64, y: i64, salt: u16) -> i64 {
    // Rows slide sideways, so the billows trail instead of standing in a grid.
    let u = x + y;
    let v = (octave(u, y, (30, 11), salt) * 2 + octave(u, y, (13, 6), salt)) / 3;
    (50 + (v - 50) * 3 / 2).clamp(0, 99)
}

/// Outside the canvas counts as solid, so a cropped part gets no false edge at the frame.
fn solid_or_edge(solid: &dyn Fn(i64, i64) -> bool, x: i64, y: i64, w: i64, h: i64) -> bool {
    x < 0 || y < 0 || x >= w || y >= h || solid(x, y)
}

/// Tone change of a texture at a pixel, relative to the part's top-left corner. Marks are at least two pixels.
/// `rows` are the [`calm::streak_rows`] of a part with streaks.
fn grain(t: Option<Texture>, x: i64, y: i64, rows: &[Option<i64>], salt: u16, quiet: bool) -> i64 {
    let Some(t) = t else { return 0 };
    // Sizes below 2 are refused by validation with the part's path; painting must not divide by them first.
    if t.size() < 2 {
        return 0;
    }
    if quiet {
        let laid = matches!(
            t,
            Texture::Planks(_) | Texture::Boards(_) | Texture::Bricks(_)
        );
        // Seams stay, one tone deep; the tint of whole rows and bricks goes.
        if laid {
            return -i64::from(grain(Some(t), x, y, rows, salt, false) == -2);
        }
    }
    let noise = |a: i64, b: i64| {
        (fnv1a64(&[&a.to_le_bytes(), &b.to_le_bytes(), &salt.to_le_bytes()]) >> 24) % 100
    };
    let step = |n: u64, dark: u64, light: u64| {
        if n < dark {
            -1
        } else if n >= 100 - light {
            1
        } else {
            0
        }
    };
    match t {
        Texture::Planks(s) => {
            let s = i64::from(s);
            if x % s == s - 1 {
                -2
            } else {
                step(noise(x / s, 0), 30, 25)
            }
        }
        Texture::Boards(s) => {
            let s = i64::from(s);
            let row = y / s;
            let joint = noise(row, 7) as i64;
            if y % s == s - 1 || (x + joint) % (s * 7) == 0 {
                -2
            } else {
                step(noise(row, 0), 30, 25)
            }
        }
        Texture::Bricks(s) => {
            let s = i64::from(s);
            let row = y / s;
            let bx = x + (row % 2) * s;
            if y % s == s - 1 || bx % (2 * s) == 0 {
                -2
            } else {
                step(noise(row, bx / (2 * s)), 22, 18)
            }
        }
        Texture::Scales(s) => {
            let s = i64::from(s);
            let row = y / s;
            let cx = (x + (row % 2) * (s / 2)) % s - s / 2;
            let cy = y % s;
            if cx * cx + cy * cy >= s * s * 3 / 4 || cy == s - 1 && cx.abs() <= 1 {
                -1
            } else if cy == 0 && cx.abs() <= s / 4 {
                1
            } else {
                0
            }
        }
        Texture::Fur(s) => {
            let s = i64::from(s);
            let (cx, cy) = (x / 2, (y + x) / s);
            step(noise(cx, cy), 18, 16)
        }
        Texture::Leaf(s) => {
            let s = i64::from(s);
            let row = y / s;
            let cell = (x + (row % 2) * (s / 2)) / s;
            step(noise(cell, row), 32, 28)
        }
        Texture::Speckle(s) => {
            let s = i64::from(s);
            if y % s < 1 && x % s < 2 {
                step(noise(x / s, y / s), 30, 25)
            } else {
                0
            }
        }
        Texture::Soft(s) => calm::soft(x, y, i64::from(s), salt),
        Texture::Streaks(s) => calm::streaks(x, y, rows, i64::from(s), salt),
    }
}

/// One-pixel silhouette line in the darkest tone of the part it touches.
fn ring(out: &mut [Option<Cell>], w: u32, h: u32) {
    let (wi, hi) = (i64::from(w), i64::from(h));
    let mut add = Vec::new();
    for y in 0..hi {
        for x in 0..wi {
            if out[(y * wi + x) as usize].is_some() {
                continue;
            }
            let hit = [(0, 1), (0, -1), (1, 0), (-1, 0)]
                .iter()
                .find_map(|(dx, dy)| {
                    let (nx, ny) = (x + dx, y + dy);
                    (nx >= 0 && ny >= 0 && nx < wi && ny < hi)
                        .then(|| out[(ny * wi + nx) as usize])
                        .flatten()
                        .filter(|c| !c.soft)
                });
            if let Some(c) = hit {
                add.push((
                    (y * wi + x) as usize,
                    Cell {
                        level: 0,
                        body: false,
                        ..c
                    },
                ));
            }
        }
    }
    for (i, c) in add {
        out[i] = Some(c);
    }
}
