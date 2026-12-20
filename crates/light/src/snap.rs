use crate::{color_oklab::LabPalette, normals::div_round, shade::FULL};
use kilnlight_core::{color::Rgba8, palette::Palette, pixels::PixelBuffer};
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
    let width = img.width() as usize;
    assert_eq!((base.width(), base.height()), (img.width(), img.height()));
    assert_eq!(factors.len(), width * img.height() as usize);
    let lab = LabPalette::new(palette);
    // palette index -> (its ramp, position in it); the first ramp in name order wins.
    let mut home: [Option<(&[u8], usize)>; 256] = [None; 256];
    for ramp in ramps.values() {
        for (pos, &i) in ramp.iter().enumerate() {
            home[usize::from(i)].get_or_insert((ramp.as_slice(), pos));
        }
    }
    for y in 0..img.height() {
        for x in 0..img.width() {
            let lit = img.get(x, y).expect("in bounds");
            if lit.a == 0 {
                continue;
            }
            let base_px = base.get(x, y).expect("in bounds");
            let picked = match lab.nearest(base_px).and_then(|b| home[usize::from(b)]) {
                Some((ramp, pos)) => {
                    let f = i64::from(factors[y as usize * width + x as usize]);
                    let last = ramp.len() as i64 - 1;
                    let shift = -div_round((FULL - f) * last, FULL);
                    Some(ramp[(pos as i64 + shift).clamp(0, last) as usize])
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
