use kilnlight_core::{color::Rgba8, pixels::PixelBuffer};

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
