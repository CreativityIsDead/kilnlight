use kilnlight_core::{color::Rgba8, pixels::PixelBuffer};
use kilnlight_light::normals::FLAT;

pub struct Canvas<'a> {
    pub buf: &'a mut PixelBuffer,
}

impl Canvas<'_> {
    /// Writes `c` when `(x, y)` is inside the buffer.
    ///
    /// ```
    /// use kilnlight_core::{color::Rgba8, pixels::PixelBuffer};
    /// use kilnlight_studio::generators::prims::Canvas;
    /// let mut buf = PixelBuffer::new(2, 2).unwrap();
    /// Canvas { buf: &mut buf }.put(0, 0, Rgba8 { r: 1, g: 2, b: 3, a: 255 });
    /// assert_eq!(buf.get(0, 0).unwrap().r, 1);
    /// ```
    pub fn put(&mut self, x: i32, y: i32, c: Rgba8) {
        if x < 0 || y < 0 {
            return;
        }
        let _ = self.buf.set(x as u32, y as u32, c);
    }

    pub fn line(&mut self, mut x0: i32, mut y0: i32, x1: i32, y1: i32, c: Rgba8) {
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.put(x0, y0, c);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgba8) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.put(xx, yy, c);
            }
        }
    }

    pub fn ellipse_fill(&mut self, cx: i32, cy: i32, rx: i32, ry: i32, c: Rgba8) {
        if rx <= 0 || ry <= 0 {
            self.put(cx, cy, c);
            return;
        }
        for y in -ry..=ry {
            for x in -rx..=rx {
                if x * x * ry * ry + y * y * rx * rx <= rx * rx * ry * ry {
                    self.put(cx + x, cy + y, c);
                }
            }
        }
    }

    pub fn ellipse_ring(&mut self, cx: i32, cy: i32, rx: i32, ry: i32, c: Rgba8) {
        if rx <= 0 || ry <= 0 {
            self.put(cx, cy, c);
            return;
        }
        for y in -ry..=ry {
            for x in -rx..=rx {
                let outer = x * x * ry * ry + y * y * rx * rx <= rx * rx * ry * ry;
                let inner = (rx > 1 && ry > 1)
                    && x * x * (ry - 1) * (ry - 1) + y * y * (rx - 1) * (rx - 1)
                        <= (rx - 1) * (rx - 1) * (ry - 1) * (ry - 1);
                if outer && !inner {
                    self.put(cx + x, cy + y, c);
                }
            }
        }
    }

    /// Filled rectangle with a semicircular top.
    pub fn arch(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgba8) {
        if w <= 0 || h <= 0 {
            return;
        }
        let r = (w / 2).max(1);
        let body_top = y + r.min(h);
        self.rect(x, body_top, w, (y + h - body_top).max(0), c);
        self.ellipse_fill(x + w / 2, body_top, r, r.min(h), c);
    }

    /// Circle stroke. Reuses the ellipse ring.
    pub fn circle(&mut self, cx: i32, cy: i32, r: i32, c: Rgba8) {
        self.ellipse_ring(cx, cy, r, r, c);
    }

    /// Filled gothic arch: two circle arcs meeting at a point, rectangular body below.
    pub fn pointed_arch(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgba8) {
        if w <= 0 || h <= 0 {
            return;
        }
        let r = w.max(1);
        let half = w / 2;
        let mut rise = 0;
        while rise + 1 < h && half * half + (rise + 1) * (rise + 1) <= r * r {
            rise += 1;
        }
        let rise = rise.max(1).min(h);
        let spring = y + rise;
        self.rect(x, spring, w, (y + h - spring).max(0), c);
        let r2 = r * r;
        for py in y..spring {
            for px in x..x + w {
                let dy = py - spring;
                let dl = (px - x) * (px - x) + dy * dy;
                let dr = (px - (x + w)) * (px - (x + w)) + dy * dy;
                if dl <= r2 && dr <= r2 {
                    self.put(px, py, c);
                }
            }
        }
        self.put(x + half, y, c);
        if w >= 2 {
            self.put(x + half - 1, y, c);
        }
    }
}

/// Integer direction table, 16 steps, components in -64..=64. No trig.
pub const DIR16: [(i32, i32); 16] = [
    (0, -64),
    (24, -59),
    (45, -45),
    (59, -24),
    (64, 0),
    (59, 24),
    (45, 45),
    (24, 59),
    (0, 64),
    (-24, 59),
    (-45, 45),
    (-59, 24),
    (-64, 0),
    (-59, -24),
    (-45, -45),
    (-24, -59),
];

/// Direction `i` of `n` around the circle, using [`DIR16`].
pub fn dir(i: i32, n: i32) -> (i32, i32) {
    let n = n.max(1);
    DIR16[((i.rem_euclid(n) * 16) / n) as usize]
}

/// `ramp[0]` darkest. `shade(ramp, level, levels)` = ramp[level * (len-1) / (levels-1)], integer.
///
/// ```
/// use kilnlight_core::color::Rgba8;
/// use kilnlight_studio::generators::prims::shade;
/// let ramp = [Rgba8 { r: 0, g: 0, b: 0, a: 255 }, Rgba8 { r: 9, g: 9, b: 9, a: 255 }];
/// assert_eq!(shade(&ramp, 1, 2).r, 9);
/// ```
pub fn shade(ramp: &[Rgba8], level: i32, levels: i32) -> Rgba8 {
    if ramp.is_empty() {
        return Rgba8::TRANSPARENT;
    }
    if ramp.len() == 1 || levels <= 1 {
        return ramp[0];
    }
    let level = level.clamp(0, levels - 1);
    let i = (level as usize * (ramp.len() - 1)) / (levels as usize - 1);
    ramp[i.min(ramp.len() - 1)]
}

pub fn ramp_colors(palette: &[Rgba8], indices: &[u8]) -> Vec<Rgba8> {
    indices
        .iter()
        .filter_map(|&i| palette.get(usize::from(i)).copied())
        .collect()
}

/// Fixed-point scale: one pixel is `SUB` units. Keeps all sprite geometry integer-only.
pub const SUB: i64 = 1024;

/// Unit circle sampled every 22.5 degrees, scaled by 1000 (integers only).
const CIRCLE16: [(i64, i64); 16] = [
    (1000, 0),
    (924, 383),
    (707, 707),
    (383, 924),
    (0, 1000),
    (-383, 924),
    (-707, 707),
    (-924, 383),
    (-1000, 0),
    (-924, -383),
    (-707, -707),
    (-383, -924),
    (0, -1000),
    (383, -924),
    (707, -707),
    (924, -383),
];

/// Where a sprite stands: ground contact pixel (bottom centre), pixel height and mirror flag.
///
/// The sprite covers rows `y + 1 - h ..= y`. Its lowest opaque row is `y`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    pub x: u32,
    pub y: u32,
    pub h: u16,
    pub flip: bool,
}

/// Maps design units (48 tall, feet at v = 48, u centred on 0) to fixed-point canvas space.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rig {
    gx: i64,
    gy: i64,
    unit: i64,
    flip: bool,
    grid: i64,
}

impl Rig {
    pub(crate) fn new(a: &Anchor) -> Rig {
        Rig {
            gx: i64::from(a.x) * SUB + SUB / 2,
            gy: (i64::from(a.y) + 1) * SUB,
            unit: i64::from(a.h) * SUB / 48,
            flip: a.flip,
            grid: 48,
        }
    }

    fn map(&self, u: i64, v: i64) -> (i64, i64) {
        let u = if self.flip { -u } else { u };
        (
            self.gx + u * self.unit,
            self.gy + (v - self.grid) * self.unit,
        )
    }

    /// Fills a design-space polygon with one colour.
    pub(crate) fn fill(&self, buf: &mut PixelBuffer, pts: &[(i64, i64)], c: Rgba8) {
        let mapped: Vec<(i64, i64)> = pts.iter().map(|&(u, v)| self.map(u, v)).collect();
        fill_poly(buf, &mapped, c);
    }

    /// [`Rig::form`] with proportions taken from the part's design bounding box: a light edge of 1/8 and a
    /// shadow side of 1/6 of the shorter side.
    pub(crate) fn part(&self, buf: &mut PixelBuffer, pts: &[(i64, i64)], t: [Rgba8; 3]) {
        let (bw, bh) = design_size(pts);
        let side = bw.min(bh);
        self.form(buf, pts, t, (side / 8).max(1), side / 6);
    }
}

/// Width and height of a design polygon's bounding box, in design units.
pub(crate) fn design_size(pts: &[(i64, i64)]) -> (i64, i64) {
    let (x0, y0, x1, y1) = bounds(pts);
    (x1 - x0, y1 - y0)
}

/// Translates design points by whole units.
pub(crate) fn shift(pts: &[(i64, i64)], du: i64, dv: i64) -> Vec<(i64, i64)> {
    pts.iter().map(|&(u, v)| (u + du, v + dv)).collect()
}

/// Four corners of an axis-aligned design rectangle, in winding order.
pub(crate) fn rect_pts(u0: i64, v0: i64, u1: i64, v1: i64) -> [(i64, i64); 4] {
    [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
}

/// A 16-gon approximating an ellipse centred at `(cu, cv)` with radii `(ru, rv)`.
pub(crate) fn ellipse_pts(cu: i64, cv: i64, ru: i64, rv: i64) -> Vec<(i64, i64)> {
    CIRCLE16
        .iter()
        .map(|&(cx, cy)| (cu + ru * cx / 1000, cv + rv * cy / 1000))
        .collect()
}

/// Dark, mid and light tones of a ramp: `shade` levels 0, 1 and 2 of 3. For a 4-entry ramp that is entries 0, 1 and 3.
pub(crate) fn tones(ramp: &[Rgba8]) -> [Rgba8; 3] {
    [shade(ramp, 0, 3), shade(ramp, 1, 3), shade(ramp, 2, 3)]
}

/// Even-odd polygon fill in fixed point. A pixel `(px, py)` is painted when its centre
/// `(px * SUB + SUB / 2, py * SUB + SUB / 2)` lies inside the polygon. Pixels outside the buffer are skipped.
/// All arithmetic is `i64` with integer division, so the output is identical on every platform.
///
/// ```
/// use kilnlight_core::{color::Rgba8, pixels::PixelBuffer};
/// use kilnlight_studio::generators::prims::{SUB, fill_poly};
/// let mut buf = PixelBuffer::new(4, 4).unwrap();
/// let c = Rgba8 { r: 1, g: 2, b: 3, a: 255 };
/// fill_poly(&mut buf, &[(0, 0), (4 * SUB, 0), (4 * SUB, 4 * SUB), (0, 4 * SUB)], c);
/// assert_eq!(buf.get(3, 3).unwrap(), c);
/// ```
pub fn fill_poly(buf: &mut PixelBuffer, pts: &[(i64, i64)], c: Rgba8) {
    if pts.len() < 3 {
        return;
    }
    let (min_x, min_y, max_x, max_y) = bounds(pts);
    let (x0, x1) = pixel_range(min_x, max_x, i64::from(buf.width()));
    let (y0, y1) = pixel_range(min_y, max_y, i64::from(buf.height()));
    for py in y0..=y1 {
        let xs = crossings(pts, py * SUB + SUB / 2);
        for px in x0..=x1 {
            if inside(&xs, px * SUB + SUB / 2) {
                let _ = buf.set(px as u32, py as u32, c);
            }
        }
    }
}

/// Sorted x crossings of the polygon edges with the horizontal line at fixed-point `cy`.
fn crossings(pts: &[(i64, i64)], cy: i64) -> Vec<i64> {
    let mut xs: Vec<i64> = Vec::new();
    for (i, &(ax, ay)) in pts.iter().enumerate() {
        let (bx, by) = pts[(i + 1) % pts.len()];
        if (ay <= cy) == (by <= cy) {
            continue;
        }
        xs.push(ax + (cy - ay) * (bx - ax) / (by - ay));
    }
    xs.sort_unstable();
    xs
}

/// Even-odd test: is the fixed-point x `cx` inside a span of the sorted crossings?
fn inside(xs: &[i64], cx: i64) -> bool {
    xs.chunks_exact(2).any(|s| cx >= s[0] && cx < s[1])
}

/// Bounding box `(min_x, min_y, max_x, max_y)` in fixed point. An empty slice gives zeros.
fn bounds(pts: &[(i64, i64)]) -> (i64, i64, i64, i64) {
    let min_x = pts.iter().map(|p| p.0).min().unwrap_or(0);
    let max_x = pts.iter().map(|p| p.0).max().unwrap_or(0);
    let min_y = pts.iter().map(|p| p.1).min().unwrap_or(0);
    let max_y = pts.iter().map(|p| p.1).max().unwrap_or(0);
    (min_x, min_y, max_x, max_y)
}

/// Inclusive pixel range covering fixed-point `[lo, hi]`, clipped to `0..n`. May be empty.
fn pixel_range(lo: i64, hi: i64, n: i64) -> (i64, i64) {
    ((lo / SUB).max(0), (hi / SUB).min(n - 1))
}

/// Paints `c` on every transparent pixel that is 4-adjacent to an opaque one, but only on rows `<= max_row`.
/// Pass the anchor's `y` so the outline never moves the ground row.
///
/// ```
/// use kilnlight_core::{color::Rgba8, pixels::PixelBuffer};
/// use kilnlight_studio::generators::prims::outline;
/// let mut buf = PixelBuffer::new(3, 3).unwrap();
/// let ink = Rgba8 { r: 0, g: 0, b: 0, a: 255 };
/// buf.set(1, 1, Rgba8 { r: 9, g: 9, b: 9, a: 255 }).unwrap();
/// outline(&mut buf, ink, 2);
/// assert_eq!(buf.get(1, 0).unwrap(), ink);
/// assert_eq!(buf.get(0, 0).unwrap().a, 0);
/// ```
pub fn outline(buf: &mut PixelBuffer, c: Rgba8, max_row: u32) {
    let (w, h) = (buf.width(), buf.height());
    let mut paint: Vec<(u32, u32)> = Vec::new();
    {
        let opaque = |x: i64, y: i64| -> bool {
            x >= 0
                && y >= 0
                && x < i64::from(w)
                && y < i64::from(h)
                && buf.get(x as u32, y as u32).is_some_and(|p| p.a != 0)
        };
        for y in 0..h.min(max_row.saturating_add(1)) {
            for x in 0..w {
                let (xi, yi) = (i64::from(x), i64::from(y));
                if !opaque(xi, yi)
                    && [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|&(dx, dy)| opaque(xi + dx, yi + dy))
                {
                    paint.push((x, y));
                }
            }
        }
    }
    for (x, y) in paint {
        let _ = buf.set(x, y, c);
    }
}

/// Four tones of a ramp, darkest first: `shade` levels 0..=3 of 4.
pub(crate) fn tones4(ramp: &[Rgba8]) -> [Rgba8; 4] {
    [0, 1, 2, 3].map(|l| shade(ramp, l, 4))
}

/// Viewer-facing normal for every opaque pixel, alpha 0 elsewhere (ADR 0005 encoding).
pub fn flat_normals(pixels: &PixelBuffer) -> PixelBuffer {
    let mut out = pixels.clone();
    for y in 0..out.height() {
        for x in 0..out.width() {
            let a = if out.get(x, y).is_some_and(|p| p.a != 0) {
                255
            } else {
                0
            };
            let _ = out.set(x, y, Rgba8 { a, ..FLAT });
        }
    }
    out
}

impl Rig {
    /// Same anchor, but the design grid is `grid` units tall instead of 48 (feet at `v = grid`).
    pub(crate) fn with_grid(a: &Anchor, grid: i64) -> Rig {
        Rig {
            unit: i64::from(a.h) * SUB / grid,
            grid,
            ..Rig::new(a)
        }
    }

    /// Fills a part with three tones lit from the screen's upper left. `hi` and `lo` are the widths, in design
    /// units, of the light edge (upper left) and the shadow side (lower right). 0 turns a band off.
    /// A pixel is light when the point `hi` left and `hi / 2` up of it is outside the part, else dark when the
    /// point `lo` right and `lo / 2` down of it is outside, else mid. The bands follow the outline, so slanted edges stay clean.
    pub(crate) fn form(
        &self,
        buf: &mut PixelBuffer,
        pts: &[(i64, i64)],
        t: [Rgba8; 3],
        hi: i64,
        lo: i64,
    ) {
        let poly: Vec<(i64, i64)> = pts.iter().map(|&(u, v)| self.map(u, v)).collect();
        let (hi, lo) = (hi * self.unit, lo * self.unit);
        let (min_x, min_y, max_x, max_y) = bounds(&poly);
        let (x0, x1) = pixel_range(min_x, max_x, i64::from(buf.width()));
        let (y0, y1) = pixel_range(min_y, max_y, i64::from(buf.height()));
        for py in y0..=y1 {
            let cy = py * SUB + SUB / 2;
            let row = crossings(&poly, cy);
            let up = crossings(&poly, cy - hi / 2);
            let down = crossings(&poly, cy + lo / 2);
            for px in x0..=x1 {
                let cx = px * SUB + SUB / 2;
                if !inside(&row, cx) {
                    continue;
                }
                let c = if hi > 0 && !inside(&up, cx - hi) {
                    t[2]
                } else if lo > 0 && !inside(&down, cx + lo) {
                    t[0]
                } else {
                    t[1]
                };
                let _ = buf.set(px as u32, py as u32, c);
            }
        }
    }

    /// A stroke `width` design units thick between two design points.
    pub(crate) fn stroke(
        &self,
        buf: &mut PixelBuffer,
        a: (i64, i64),
        b: (i64, i64),
        width: i64,
        c: Rgba8,
    ) {
        let ((ax, ay), (bx, by)) = (self.map(a.0, a.1), self.map(b.0, b.1));
        // Never thinner than one pixel, measured across the steeper axis.
        let w = (width * self.unit).max(SUB) / 2;
        let quad = if (bx - ax).abs() >= (by - ay).abs() {
            [(ax, ay - w), (bx, by - w), (bx, by + w), (ax, ay + w)]
        } else {
            [(ax - w, ay), (ax + w, ay), (bx + w, by), (bx - w, by)]
        };
        fill_poly(buf, &quad, c);
    }
}
