use crate::{
    color_oklab::LabPalette,
    dither::rank8,
    normals::div_round,
    shade::{FULL, Pool},
};
use kilnlight_core::{
    color::Rgba8,
    lights::{PointLight, RampTint},
    palette::Palette,
    pixels::PixelBuffer,
};
use std::collections::BTreeMap;

/// Replaces the RGB of every non-transparent pixel with the nearest palette colour (`Palette::nearest`); alpha is
/// kept. An empty palette, or one with only transparent entries, leaves the image unchanged.
///
/// ```
/// use kilnlight_core::{color::Rgba8, palette::Palette, pixels::PixelBuffer};
/// use kilnlight_light::snap::snap_to_palette;
/// let mut img = PixelBuffer::from_raw(1, 1, vec![250, 10, 10, 200]).unwrap();
/// snap_to_palette(&mut img, &Palette::new(vec![Rgba8::parse_hex("#ff0000").unwrap()]).unwrap());
/// assert_eq!(img.as_bytes(), &[255, 0, 0, 200]);
/// ```
// shortcut: O(pixels × colours); add a colour cache if profiling shows snapping dominates.
pub fn snap_to_palette(img: &mut PixelBuffer, palette: &Palette) {
    for y in 0..img.height() {
        for x in 0..img.width() {
            let px = img.get(x, y).expect("in bounds");
            if px.a == 0 {
                continue;
            }
            if let Some(i) = palette.nearest(px) {
                let c = palette.colors()[usize::from(i)];
                img.set(x, y, Rgba8 { a: px.a, ..c }).expect("in bounds");
            }
        }
    }
}

/// Like [`snap_to_palette`] but by squared OKLab distance. Alpha is kept; an empty or all-transparent palette
/// leaves the image unchanged.
///
/// ```
/// use kilnlight_core::{color::Rgba8, palette::Palette, pixels::PixelBuffer};
/// use kilnlight_light::snap::snap_to_oklab;
/// let mut img = PixelBuffer::from_raw(1, 1, vec![10, 10, 10, 255]).unwrap();
/// let p = Palette::new(vec![Rgba8::parse_hex("#000000").unwrap(), Rgba8::parse_hex("#ffffff").unwrap()]).unwrap();
/// snap_to_oklab(&mut img, &p);
/// assert_eq!(img.as_bytes(), &[0, 0, 0, 255]);
/// ```
pub fn snap_to_oklab(img: &mut PixelBuffer, palette: &Palette) {
    let lab = LabPalette::new(palette);
    for y in 0..img.height() {
        for x in 0..img.width() {
            let px = img.get(x, y).expect("in bounds");
            if px.a == 0 {
                continue;
            }
            if let Some(i) = lab.nearest(px) {
                let c = palette.colors()[usize::from(i)];
                img.set(x, y, Rgba8 { a: px.a, ..c }).expect("in bounds");
            }
        }
    }
}

/// Ramp snapping. For each opaque pixel: find the palette entry nearest (OKLab) to the unlit `base` pixel, then
/// the first ramp (name order) that contains it, at position `pos` of `len`. With light factor `f`
/// (`factors`, from `shade_factors`) the result is `ramp[clamp(pos - round((FULL - f) · (len - 1) / FULL), 0, len - 1)]`.
/// A colour that is in no ramp becomes the OKLab-nearest palette colour of its lit value. Alpha is kept.
/// Panics if `base`, `img` or `factors` disagree in size.
pub fn snap_to_ramps(
    img: &mut PixelBuffer,
    base: &PixelBuffer,
    factors: &[u32],
    palette: &Palette,
    ramps: &BTreeMap<String, Vec<u8>>,
) {
    snap_to_ramps_tweaked(
        img,
        base,
        factors,
        palette,
        ramps,
        Tweaks {
            floor: false,
            lift: &[],
            contrast: 100,
            pools: &[],
            points: &[],
            tints: &[],
            glowing: &[],
            emissive: false,
            frame_width: 1,
        },
    );
}

/// The opt-in changes of ramp snapping.
pub(crate) struct Tweaks<'a> {
    /// A colour at ramp position `pos` never lands below `(pos + 1) / 2` when `pos >= 2`, it is darker than luma
    /// 96 or its ramp has two colours.
    pub floor: bool,
    /// Steps by which each pixel (row-major, or none) lands higher.
    pub lift: &'a [u8],
    /// Percent by which ramp positions are spread around the middle of the ramp before shading; 100 keeps them.
    /// Under 100 only the positions above the middle move.
    pub contrast: i64,
    /// What soft point lights add per pixel (row-major, or none).
    pub pools: &'a [Pool],
    /// The lamps that `pools` name, and the ramps in their colours.
    pub points: &'a [PointLight],
    pub tints: &'a [RampTint],
    /// Among soft pools, what gives light itself shows as painted: the whole layer (`emissive`), or the ramps
    /// that hold one of these palette indices.
    pub glowing: &'a [u8],
    pub emissive: bool,
    pub frame_width: u32,
}

/// Ramp steps a soft pool lifts a pixel. The exact gain is a fraction; ordered dither rounds it, so the light
/// falls off evenly over its whole radius and no ring shows. A subject (`calm`) gets no dither: at
/// sprite size it reads as mesh over faces, cloth and tools.
fn pool_steps(p: Pool, last: i64, at: (u32, u32), calm: bool) -> i64 {
    // The heart goes a step beyond plain light: ramps lean to the light colour at the top, so it also warms.
    let gain = i64::from(p.gain) * last + i64::from(p.heart) * FULL / 255;
    let rank = i64::from(rank8(at.0, at.1)) * 2 + 1;
    // Not the full range: lone dots far apart read as dirt, not as light.
    let threshold = 64 + if calm { 0 } else { (rank - 64) * 45 / 64 };
    (gain + FULL - threshold * FULL / 128).div_euclid(FULL)
}

/// Light of a lamp (0..=255, as [`Pool::heart`]) from which a surface takes its colour fully, and partly: on
/// scenery, and on a subject, where a weaker light still has to show which side it comes from.
const TINT: [i64; 2] = [112, 40];
const TINT_CALM: [i64; 2] = [90, 22];

/// The ramp of `tint` for a pool and the step it adds to the painted tone, if the lamp is close enough. Colour and
/// brightness change at the same border, so one dither carries both; on a subject the border is clean.
fn tinted<'a>(tint: &'a RampTint, p: Pool, at: (u32, u32), calm: bool) -> Option<(&'a [u8], i64)> {
    let ([near, far], nudge) = if calm {
        (TINT_CALM, 0)
    } else {
        (TINT, i64::from(rank8(at.0, at.1)) * 2 - 63)
    };
    let v = i64::from(p.heart);
    if v + nudge * 28 / 64 >= near {
        Some((&tint.near, 1))
    } else if v + nudge * 14 / 64 >= far {
        // No room in the palette for the way there: the full colour, from halfway.
        if tint.far.is_empty() {
            (v * 2 >= near + far).then_some((&tint.near, 0))
        } else {
            Some((&tint.far, 0))
        }
    } else {
        None
    }
}

/// [`snap_to_ramps`] with [`Tweaks`].
pub(crate) fn snap_to_ramps_tweaked(
    img: &mut PixelBuffer,
    base: &PixelBuffer,
    factors: &[u32],
    palette: &Palette,
    ramps: &BTreeMap<String, Vec<u8>>,
    tweaks: Tweaks,
) {
    let width = img.width() as usize;
    assert_eq!((base.width(), base.height()), (img.width(), img.height()));
    assert_eq!(factors.len(), width * img.height() as usize);
    let lab = LabPalette::new(palette);
    // palette index -> (its ramp, position in it); the first ramp in name order wins.
    let mut home: [Option<(&str, &[u8], usize)>; 256] = [None; 256];
    for (name, ramp) in ramps {
        for (pos, &i) in ramp.iter().enumerate() {
            home[usize::from(i)].get_or_insert((name.as_str(), ramp.as_slice(), pos));
        }
    }
    let tints: BTreeMap<(&str, u8), &RampTint> = tweaks
        .points
        .iter()
        .enumerate()
        .take(256)
        .flat_map(|(n, p)| {
            tweaks
                .tints
                .iter()
                .filter(move |t| t.light == p.color)
                .map(move |t| ((t.ramp.as_str(), n as u8), t))
        })
        .collect();
    for y in 0..img.height() {
        for x in 0..img.width() {
            let lit = img.get(x, y).expect("in bounds");
            if lit.a == 0 {
                continue;
            }
            let base_px = base.get(x, y).expect("in bounds");
            let picked = match lab.nearest(base_px).and_then(|b| home[usize::from(b)]) {
                Some((_, ramp, pos))
                    if !tweaks.pools.is_empty()
                        && (tweaks.emissive || ramp.iter().any(|i| tweaks.glowing.contains(i))) =>
                {
                    Some(ramp[pos])
                }
                Some((name, ramp, pos)) => {
                    let f = i64::from(factors[y as usize * width + x as usize]);
                    let last = ramp.len() as i64 - 1;
                    let shift = -div_round((FULL - f) * last, FULL);
                    // Held up: the upper positions, dark colours and two-colour ramps, which would collapse. A light
                    // tone low in a longer ramp is one the artist dimmed (night glass in a snow ramp): it goes down.
                    let c = palette.colors()[usize::from(ramp[pos])];
                    let dark =
                        u32::from(c.r) * 54 + u32::from(c.g) * 183 + u32::from(c.b) * 19 < 96 * 256;
                    let held = tweaks.floor && (pos >= 2 || dark || last <= 1);
                    let low = if held { (pos as i64 + 1) / 2 } else { 0 };
                    // Doubled, so the middle of an even-length ramp stays exact.
                    // A weak key takes away highlights only; the shadow side never gets lighter.
                    let from_mid = pos as i64 * 2 - last;
                    let percent = if from_mid > 0 {
                        tweaks.contrast
                    } else {
                        tweaks.contrast.max(100)
                    };
                    let spread = div_round(from_mid * percent, 100);
                    let at = ((last + spread + 1).div_euclid(2) + shift).max(low);
                    let i = y as usize * width + x as usize;
                    let glow = tweaks.lift.get(i).map_or(0, |&s| i64::from(s));
                    let pool = tweaks.pools.get(i).map_or(0, |&p| {
                        pool_steps(p, last, (x % tweaks.frame_width, y), tweaks.floor)
                    });
                    // A pool at most restores the painted tone and goes one step beyond; a glow comes on top.
                    let pooled = (at + pool).min((at - shift + 1).max(at));
                    let lamp = tweaks.pools.get(i).and_then(|&p| {
                        tinted(
                            tints.get(&(name, p.lamp))?,
                            p,
                            (x % tweaks.frame_width, y),
                            tweaks.floor,
                        )
                    });
                    let warm = lamp.and_then(|(t, up)| {
                        t.get((at - shift + up + glow).max(pooled + glow).clamp(0, last) as usize)
                    });
                    Some(
                        warm.copied()
                            .unwrap_or(ramp[(pooled + glow).clamp(0, last) as usize]),
                    )
                }
                None => lab.nearest(lit),
            };
            if let Some(i) = picked {
                let c = palette.colors()[usize::from(i)];
                img.set(x, y, Rgba8 { a: lit.a, ..c }).expect("in bounds");
            }
        }
    }
}
