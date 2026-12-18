use kilnlight_core::{color::Rgba8, palette::Palette, pixels::PixelBuffer};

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
