//! A tiny original 3x5 bitmap font for labels (variant grids). Pure data, no I/O.

use crate::color::Rgba8;
use crate::pixels::PixelBuffer;

/// Glyph width in pixels.
pub const GLYPH_W: u32 = 3;
/// Glyph height in pixels.
pub const GLYPH_H: u32 = 5;

/// The 5 rows of `c`, top to bottom; in each row bit 2 is the left column and bit 0 the right.
/// Covers `a-z 0-9 - _` and space; upper case folds to lower case; anything else is a solid block.
///
/// ```
/// use kilnlight_core::font::glyph;
/// assert_eq!(glyph('t'), [0b111, 0b010, 0b010, 0b010, 0b010]);
/// assert_eq!(glyph('T'), glyph('t'));
/// assert_eq!(glyph('?'), [0b111; 5]);
/// ```
pub fn glyph(c: char) -> [u8; 5] {
    match c.to_ascii_lowercase() {
        'a' => [0b010, 0b101, 0b111, 0b101, 0b101],
        'b' => [0b110, 0b101, 0b110, 0b101, 0b110],
        'c' => [0b011, 0b100, 0b100, 0b100, 0b011],
        'd' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'e' => [0b111, 0b100, 0b110, 0b100, 0b111],
        'f' => [0b111, 0b100, 0b110, 0b100, 0b100],
        'g' => [0b011, 0b100, 0b101, 0b101, 0b011],
        'h' => [0b101, 0b101, 0b111, 0b101, 0b101],
        'i' => [0b111, 0b010, 0b010, 0b010, 0b111],
        'j' => [0b001, 0b001, 0b001, 0b101, 0b010],
        'k' => [0b101, 0b101, 0b110, 0b101, 0b101],
        'l' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'm' => [0b111, 0b111, 0b101, 0b101, 0b101],
        'n' => [0b110, 0b101, 0b101, 0b101, 0b101],
        'o' => [0b010, 0b101, 0b101, 0b101, 0b010],
        'p' => [0b110, 0b101, 0b110, 0b100, 0b100],
        'q' => [0b010, 0b101, 0b101, 0b110, 0b011],
        'r' => [0b110, 0b101, 0b110, 0b101, 0b101],
        's' => [0b011, 0b100, 0b010, 0b001, 0b110],
        't' => [0b111, 0b010, 0b010, 0b010, 0b010],
        'u' => [0b101, 0b101, 0b101, 0b101, 0b111],
        'v' => [0b101, 0b101, 0b101, 0b101, 0b010],
        'w' => [0b101, 0b101, 0b101, 0b111, 0b111],
        'x' => [0b101, 0b101, 0b010, 0b101, 0b101],
        'y' => [0b101, 0b101, 0b010, 0b010, 0b010],
        'z' => [0b111, 0b001, 0b010, 0b100, 0b111],
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b110, 0b001, 0b010, 0b100, 0b111],
        '3' => [0b110, 0b001, 0b010, 0b001, 0b110],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b110, 0b001, 0b110],
        '6' => [0b011, 0b100, 0b110, 0b101, 0b010],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b010, 0b101, 0b010, 0b101, 0b010],
        '9' => [0b010, 0b101, 0b011, 0b001, 0b110],
        '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        '_' => [0b000, 0b000, 0b000, 0b000, 0b111],
        ' ' => [0; 5],
        _ => [0b111; 5],
    }
}

/// Width in pixels of `text` drawn by [`draw_text`] (1 px between glyphs; 0 for an empty string).
///
/// ```
/// use kilnlight_core::font::text_width;
/// assert_eq!(text_width(""), 0);
/// assert_eq!(text_width("ab"), 7);
/// ```
pub fn text_width(text: &str) -> u32 {
    let n = text.chars().count() as u32;
    if n == 0 { 0 } else { n * (GLYPH_W + 1) - 1 }
}

/// Draws `text` with its top-left at (`x`, `y`), one pixel between glyphs, in `color`. Pixels outside `buf` are
/// skipped, so text may run off any edge. Deterministic: same input, same bytes.
///
/// ```
/// use kilnlight_core::{color::Rgba8, font::draw_text, pixels::PixelBuffer};
/// let mut img = PixelBuffer::new(4, 5).unwrap();
/// let white = Rgba8 { r: 255, g: 255, b: 255, a: 255 };
/// draw_text(&mut img, 2, 0, "a", white);
/// assert_eq!(img.get(3, 0), Some(white));
/// assert_eq!(img.get(2, 0).unwrap().a, 0);
/// ```
pub fn draw_text(buf: &mut PixelBuffer, x: u32, y: u32, text: &str, color: Rgba8) {
    for (i, ch) in text.chars().enumerate() {
        let left = x.saturating_add((i as u32).saturating_mul(GLYPH_W + 1));
        for (row, bits) in glyph(ch).into_iter().enumerate() {
            for col in 0..GLYPH_W {
                if bits & (1 << (GLYPH_W - 1 - col)) == 0 {
                    continue;
                }
                let (px, py) = (left.saturating_add(col), y.saturating_add(row as u32));
                // `set` only fails outside the buffer, which is exactly the clipping rule.
                let _ = buf.set(px, py, color);
            }
        }
    }
}
