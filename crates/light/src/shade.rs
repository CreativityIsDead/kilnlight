use crate::{
    dither::threshold,
    normals::{FLAT, decode, div_round, unit127},
};
use kilnlight_core::{
    color::Rgba8,
    lights::{Dither, Lights},
    pixels::PixelBuffer,
};

/// Full light: a factor of `FULL` leaves a channel unchanged. Factors never exceed it (lighting only darkens).
pub const FULL: i64 = 255 * 255;
/// Squared length of a unit vector in the 127-scaled normal space.
const UNIT2: i64 = 127 * 127;

/// Lights `base` using `normals` (same size, ADR 0005 encoding). Integer only; alpha copied from `base`;
/// transparent pixels unchanged. A base pixel whose normal has alpha 0 is treated as facing the viewer.
///
/// Per channel c: `factor = ambient·255 + Σ key + Σ point`, clamped to [`FULL`], where a light adds
/// `intensity · color[c] · max(0, n·l) / 127²`, times `((2r − d) / 2r)²` for a point light (`d` = doubled distance
/// in the sprite plane). `bands > 0` rounds the factor to that many steps. `out = round(base · factor / FULL)`.
/// Panics if sizes differ or `frame_width` is 0 or does not divide the width.
///
/// ```
/// use kilnlight_core::{lights::Lights, pixels::PixelBuffer};
/// use kilnlight_light::{normals::derive_normals, shade::shade};
/// let base = PixelBuffer::from_raw(1, 1, vec![200, 100, 50, 255]).unwrap();
/// let dark = Lights { ambient: 0, ..Lights::default() };
/// let lit = shade(&base, &derive_normals(&base, 1), &dark, 1);
/// assert_eq!(lit.as_bytes(), &[0, 0, 0, 255]);
/// ```
pub fn shade(
    base: &PixelBuffer,
    normals: &PixelBuffer,
    lights: &Lights,
    frame_width: u32,
) -> PixelBuffer {
    shade_factors(base, normals, lights, frame_width).0
}

/// As [`shade`], and also returns each pixel's mean final channel factor (0..=[`FULL`], row-major, 0 for
/// transparent pixels). Dither: when `lights.bands > 0` and `lights.dither != None`, the pre-banding factor of
/// every channel is moved by `threshold · FULL / (2 · bands · 128)` (at most half a band) and clamped to
/// `0..=FULL`. With `bands == 0` or `Dither::None` the output equals v1.0 byte for byte.
pub fn shade_factors(
    base: &PixelBuffer,
    normals: &PixelBuffer,
    lights: &Lights,
    frame_width: u32,
) -> (PixelBuffer, Vec<u32>) {
    shade_factors_masked(base, normals, lights, frame_width, None)
}

/// As [`shade_factors`], with an optional shadow mask: one byte per pixel of `base` (row-major, strip-wide), 255 =
/// fully lit, 0 = key and point light fully blocked. The mask scales the key and point contribution only, never
/// the ambient term, and acts before banding. `None` and an all-255 mask give exactly the unmasked result.
/// Panics if the mask length is not `width * height`, plus the panics of [`shade_factors`].
///
/// ```
/// use kilnlight_core::{lights::Lights, pixels::PixelBuffer};
/// use kilnlight_light::{normals::derive_normals, shade::shade_factors_masked};
/// let base = PixelBuffer::from_raw(1, 1, vec![200, 100, 50, 255]).unwrap();
/// let l = Lights { ambient: 0, ..Lights::default() };
/// let (lit, _) = shade_factors_masked(&base, &derive_normals(&base, 1), &l, 1, Some(&[0]));
/// assert_eq!(lit.as_bytes(), &[0, 0, 0, 255]);
/// ```
pub fn shade_factors_masked(
    base: &PixelBuffer,
    normals: &PixelBuffer,
    lights: &Lights,
    frame_width: u32,
    shadow: Option<&[u8]>,
) -> (PixelBuffer, Vec<u32>) {
    assert_eq!(
        (base.width(), base.height()),
        (normals.width(), normals.height())
    );
    assert!(frame_width > 0 && base.width() % frame_width == 0);
    if let Some(s) = shadow {
        assert_eq!(s.len(), base.width() as usize * base.height() as usize);
    }
    let key = lights.key.as_ref().map(|k| {
        let d = k.direction.map(i32::from);
        (unit127(d), weights(k.color, k.intensity))
    });
    let mut out = base.clone();
    let mut factors = vec![0u32; base.width() as usize * base.height() as usize];
    for y in 0..base.height() {
        for x in 0..base.width() {
            let px = base.get(x, y).expect("in bounds");
            if px.a == 0 {
                continue;
            }
            let n = normals
                .get(x, y)
                .and_then(decode)
                .unwrap_or(decode(FLAT).expect("opaque"));
            let mut direct = [0i64; 3];
            if let Some((l, w)) = &key {
                add(&mut direct, w, lambert(n, *l), 1, 1);
            }
            // Doubled coordinates keep the pixel centre (x + ½, y + ½) on the integer grid.
            let (fx, fy) = (i64::from(x % frame_width) * 2 + 1, i64::from(y) * 2 + 1);
            for p in &lights.points {
                let reach = i64::from(p.radius) * 2;
                let (dx, dy) = (i64::from(p.x) * 2 - fx, i64::from(p.y) * 2 - fy);
                let mut d = (dx * dx + dy * dy).isqrt();
                if lights.soft_pools {
                    // The distance is jittered, so every band edge the light causes is broken, and nothing else.
                    d = (d + pool_jitter(x % frame_width, y, reach)).max(0);
                }
                if d >= reach {
                    continue;
                }
                // Inside the radius every component is at most 2 · 65 535, so the i32 vector cannot overflow.
                let l = to_light([dx, -dy, i64::from(p.height) * 2]);
                let t = reach - d;
                add(
                    &mut direct,
                    &weights(p.color, p.intensity),
                    lambert(n, l),
                    t * t,
                    reach * reach,
                );
            }
            let m = shadow.map_or(255, |s| {
                i64::from(s[y as usize * base.width() as usize + x as usize])
            });
            // m == 255 adds the direct sum untouched, so an unmasked render equals the pre-mask code exactly.
            let mut factor = [i64::from(lights.ambient) * 255; 3];
            for i in 0..3 {
                factor[i] += if m == 255 {
                    direct[i]
                } else {
                    direct[i] * m / 255
                };
            }
            let nudge = if lights.bands > 0 {
                i64::from(threshold(lights.dither, x % frame_width, y)) * FULL
                    / (2 * i64::from(lights.bands) * 128)
            } else {
                0
            };
            let c = [px.r, px.g, px.b];
            let mut lit = [0u8; 3];
            let mut sum = 0i64;
            for i in 0..3 {
                let mut f = factor[i].min(FULL);
                if lights.bands > 0 {
                    let b = i64::from(lights.bands);
                    f = (f + nudge).clamp(0, FULL);
                    f = div_round(div_round(f * b, FULL) * FULL, b);
                }
                lit[i] = div_round(i64::from(c[i]) * f, FULL) as u8;
                sum += f;
            }
            factors[y as usize * base.width() as usize + x as usize] = div_round(sum, 3) as u32;
            out.set(
                x,
                y,
                Rgba8 {
                    r: lit[0],
                    g: lit[1],
                    b: lit[2],
                    a: px.a,
                },
            )
            .expect("in bounds");
        }
    }
    (out, factors)
}

/// Ordered offset of a point light's distance, up to a thirty-second of its reach either way.
pub(crate) fn pool_jitter(x: u32, y: u32, reach: i64) -> i64 {
    i64::from(threshold(Dither::Bayer4, x, y)) * reach / (32 * 127)
}

/// `intensity · color[c]` per channel, so `weight · lambert / 127²` is in factor units.
fn weights(color: Rgba8, intensity: u8) -> [i64; 3] {
    [color.r, color.g, color.b].map(|c| i64::from(intensity) * i64::from(c))
}

fn lambert(n: [i32; 3], l: [i32; 3]) -> i64 {
    n.iter()
        .zip(l)
        .map(|(&a, b)| i64::from(a) * i64::from(b))
        .sum::<i64>()
        .max(0)
}

fn add(factor: &mut [i64; 3], w: &[i64; 3], lambert: i64, num: i64, den: i64) {
    for i in 0..3 {
        // i128: quadratic point falloff can overflow i64 at large radii.
        factor[i] += (i128::from(w[i]) * i128::from(lambert) * i128::from(num)
            / (i128::from(UNIT2) * i128::from(den))) as i64;
    }
}

fn to_light(v: [i64; 3]) -> [i32; 3] {
    if v == [0, 0, 0] {
        return [0, 0, 127];
    }
    unit127(v.map(|c| c as i32))
}
