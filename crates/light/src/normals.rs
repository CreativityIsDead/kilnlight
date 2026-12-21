use kilnlight_core::{color::Rgba8, pixels::PixelBuffer};

/// Height cap in pixels; pixels further than this from a transparent pixel are flat.
pub const MAX_HEIGHT: i32 = 6;

/// The normal of a pixel that faces the viewer, as stored in a normal-map strip.
pub const FLAT: Rgba8 = Rgba8 {
    r: 128,
    g: 128,
    b: 255,
    a: 255,
};

/// Derives a normal-map strip (ADR 0005 encoding) from the silhouette of `base`.
///
/// Height = chessboard distance to the nearest transparent pixel, capped at [`MAX_HEIGHT`]; the
/// normal is the central-difference slope of that height. Frames are separate: nothing bleeds across a frame edge.
/// Fully opaque frames stay [`FLAT`]. Transparent pixels get [`FLAT`] with alpha 0. Panics if `frame_width` is 0 or does not divide the strip width.
///
/// ```
/// use kilnlight_core::{color::Rgba8, pixels::PixelBuffer};
/// use kilnlight_light::normals::{derive_normals, FLAT};
/// let solid = PixelBuffer::from_raw(1, 1, vec![9, 9, 9, 255]).unwrap();
/// assert_eq!(derive_normals(&solid, 1).get(0, 0), Some(FLAT));
/// ```
pub fn derive_normals(base: &PixelBuffer, frame_width: u32) -> PixelBuffer {
    assert!(frame_width > 0 && base.width() % frame_width == 0);
    let (w, h, fw) = (
        base.width() as i32,
        base.height() as i32,
        frame_width as i32,
    );
    let opaque = |x: i32, y: i32| base.get(x as u32, y as u32).is_some_and(|c| c.a != 0);
    let mut height = vec![0i32; (w * h) as usize];
    let idx = |x: i32, y: i32| (y * w + x) as usize;
    // Height at (x, y) seen from a pixel in frame `f`. Outside the frame or image, `fallback`
    // is used: `MAX_HEIGHT` during the distance transform (frame edge is not a seed) and the
    // current pixel height for the slope (clamp, so a solid canvas stays flat).
    let at = |height: &[i32], f: i32, x: i32, y: i32, fallback: i32| {
        if x < f * fw || x >= (f + 1) * fw || y < 0 || y >= h {
            fallback
        } else {
            height[idx(x, y)]
        }
    };
    // Two-pass chessboard distance transform. Seeds are transparent pixels only.
    for y in 0..h {
        for x in 0..w {
            if opaque(x, y) {
                let f = x / fw;
                let m = [(-1, -1), (0, -1), (1, -1), (-1, 0)]
                    .iter()
                    .map(|(dx, dy)| at(&height, f, x + dx, y + dy, MAX_HEIGHT))
                    .min()
                    .unwrap_or(MAX_HEIGHT);
                height[idx(x, y)] = (m + 1).min(MAX_HEIGHT);
            }
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            if opaque(x, y) {
                let f = x / fw;
                let m = [(1, 1), (0, 1), (-1, 1), (1, 0)]
                    .iter()
                    .map(|(dx, dy)| at(&height, f, x + dx, y + dy, MAX_HEIGHT))
                    .min()
                    .unwrap_or(MAX_HEIGHT);
                height[idx(x, y)] = height[idx(x, y)].min(m + 1);
            }
        }
    }
    let mut out = Vec::with_capacity(height.len() * 4);
    for y in 0..h {
        for x in 0..w {
            if !opaque(x, y) {
                out.extend([FLAT.r, FLAT.g, FLAT.b, 0]);
                continue;
            }
            let f = x / fw;
            let here = height[idx(x, y)];
            let gx = at(&height, f, x + 1, y, here) - at(&height, f, x - 1, y, here);
            let gy = at(&height, f, x, y + 1, here) - at(&height, f, x, y - 1, here);
            // Image y points down, normal y points up: n = (-gx, gy, 2) before normalising.
            let [nx, ny, nz] = unit127([-gx, gy, 2]);
            out.extend([encode(nx), encode(ny), encode(nz), 255]);
        }
    }
    PixelBuffer::from_raw(base.width(), base.height(), out).expect("same size as base")
}

/// Decodes one normal-map pixel to a vector with components in -128..=127; `None` for alpha 0.
///
/// ```
/// use kilnlight_light::normals::{decode, FLAT};
/// assert_eq!(decode(FLAT), Some([0, 0, 127]));
/// ```
pub fn decode(px: Rgba8) -> Option<[i32; 3]> {
    (px.a != 0).then(|| [px.r, px.g, px.b].map(|c| i32::from(c) - 128))
}

/// Scales `v` (not all zero) to length 127, rounding each component half away from zero.
pub(crate) fn unit127(v: [i32; 3]) -> [i32; 3] {
    let len = (v.iter().map(|&c| i64::from(c).pow(2)).sum::<i64>())
        .isqrt()
        .max(1);
    v.map(|c| div_round(i64::from(c) * 127, len) as i32)
}

/// `n / d` rounded half away from zero; `d > 0`.
pub(crate) fn div_round(n: i64, d: i64) -> i64 {
    (n.abs() + d / 2) / d * n.signum()
}

fn encode(c: i32) -> u8 {
    (128 + c).clamp(0, 255) as u8
}
