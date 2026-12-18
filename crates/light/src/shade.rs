use crate::normals::{FLAT, decode, div_round, unit127};
use kilnlight_core::{color::Rgba8, lights::Lights, pixels::PixelBuffer};

/// Full light: a factor of `FULL` leaves a channel unchanged. Factors never exceed it (lighting only darkens).
pub const FULL: i64 = 255 * 255;
/// Squared length of a unit vector in the 127-scaled normal space.
const UNIT2: i64 = 127 * 127;

/// Lights `base` using `normals` (same size, ADR 0005 encoding). Integer only; alpha copied from `base`;
/// transparent pixels unchanged. A base pixel whose normal has alpha 0 is treated as facing the viewer.
///
/// Per channel c: `factor = ambient·255 + Σ key + Σ point`, clamped to [`FULL`], where a light adds
/// `intensity · color[c] · max(0, n·l) / 127²`, times `(2r − d) / 2r` for a point light (`d` = doubled distance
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
    assert_eq!(
        (base.width(), base.height()),
        (normals.width(), normals.height())
    );
    assert!(frame_width > 0 && base.width() % frame_width == 0);
    let key = lights.key.as_ref().map(|k| {
        let d = k.direction.map(i32::from);
        (unit127(d), weights(k.color, k.intensity))
    });
    let mut out = base.clone();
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
            let mut factor = [i64::from(lights.ambient) * 255; 3];
            if let Some((l, w)) = &key {
                add(&mut factor, w, lambert(n, *l), 1, 1);
            }
            // Doubled coordinates keep the pixel centre (x + ½, y + ½) on the integer grid.
            let (fx, fy) = (i64::from(x % frame_width) * 2 + 1, i64::from(y) * 2 + 1);
            for p in &lights.points {
                let reach = i64::from(p.radius) * 2;
                let (dx, dy) = (i64::from(p.x) * 2 - fx, i64::from(p.y) * 2 - fy);
                let d = (dx * dx + dy * dy).isqrt();
                if d >= reach {
                    continue;
                }
                // Inside the radius every component is at most 2 · 65 535, so the i32 vector cannot overflow.
                let l = to_light([dx, -dy, i64::from(p.height) * 2]);
                add(
                    &mut factor,
                    &weights(p.color, p.intensity),
                    lambert(n, l),
                    reach - d,
                    reach,
                );
            }
            let c = [px.r, px.g, px.b];
            let mut lit = [0u8; 3];
            for i in 0..3 {
                let mut f = factor[i].min(FULL);
                if lights.bands > 0 {
                    let b = i64::from(lights.bands);
                    f = div_round(div_round(f * b, FULL) * FULL, b);
                }
                lit[i] = div_round(i64::from(c[i]) * f, FULL) as u8;
            }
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
    out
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
        factor[i] += w[i] * lambert * num / (UNIT2 * den);
    }
}

fn to_light(v: [i64; 3]) -> [i32; 3] {
    if v == [0, 0, 0] {
        return [0, 0, 127];
    }
    unit127(v.map(|c| c as i32))
}
