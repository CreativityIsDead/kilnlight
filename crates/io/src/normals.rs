//! Authored normal maps: PNG strips and `<name>_normal` Aseprite layers become core normals (ADR 0005 encoding).

use crate::error::Result;
use crate::png::decode_png;
use kilnlight_core::{
    document::Document, error::Error as CoreError, ops::NormalEdit, pixels::PixelBuffer,
};
use std::collections::BTreeSet;

/// Suffix that marks an Aseprite layer as the normal map of the layer with the remaining name.
pub const NORMAL_SUFFIX: &str = "_normal";

/// One edit per non-transparent pixel of `strip`, in row-major order, with `frame = x / frame_width` and `x`
/// local to the frame. A zero colour channel is raised to 1 (a -128 component is not representable, ADR 0005).
/// `frame_width` of 0, or one that does not divide the strip width, is `E_INVALID_DOCUMENT`.
///
/// ```
/// use kilnlight_core::{color::Rgba8, pixels::PixelBuffer};
/// use kilnlight_io::normals::normal_edits_from_strip;
/// let mut strip = PixelBuffer::new(4, 1).unwrap();
/// strip.set(3, 0, Rgba8 { r: 0, g: 128, b: 255, a: 255 }).unwrap();
/// let edits = normal_edits_from_strip(&strip, 2).unwrap();
/// assert_eq!((edits[0].frame, edits[0].x, edits[0].color.r), (1, 1, 1));
/// ```
pub fn normal_edits_from_strip(strip: &PixelBuffer, frame_width: u32) -> Result<Vec<NormalEdit>> {
    if frame_width == 0 || strip.width() % frame_width != 0 {
        return Err(CoreError::InvalidDocument(format!(
            "frame width {frame_width} does not divide the strip width {}",
            strip.width()
        ))
        .into());
    }
    let mut edits = Vec::new();
    for y in 0..strip.height() {
        for x in 0..strip.width() {
            let Some(mut color) = strip.get(x, y) else {
                continue;
            };
            if color.a == 0 {
                continue;
            }
            color.r = color.r.max(1);
            color.g = color.g.max(1);
            color.b = color.b.max(1);
            edits.push(NormalEdit {
                frame: (x / frame_width) as usize,
                x: x % frame_width,
                y,
                color,
            });
        }
    }
    Ok(edits)
}

/// Decodes `png`, requires it to be exactly the size of `doc`'s layer strips (`E_SIZE_MISMATCH`), and returns its
/// edits. A PNG with no opaque pixel is `E_INVALID_DOCUMENT` (an empty normal map is `clear`, not `set`).
/// This is the one validation path for the CLI, MCP and viewer.
pub fn normal_edits_for(doc: &Document, png: &[u8]) -> Result<Vec<NormalEdit>> {
    let strip = decode_png(png)?;
    if (strip.width(), strip.height()) != (doc.strip_width(), doc.height) {
        return Err(CoreError::SizeMismatch {
            expected: doc.strip_width() as usize * doc.height as usize * 4,
            actual: strip.as_bytes().len(),
        }
        .into());
    }
    let edits = normal_edits_from_strip(&strip, doc.width)?;
    if edits.is_empty() {
        return Err(CoreError::InvalidDocument(
            "the normal PNG has no opaque pixel; use `normals clear` to remove normals".into(),
        )
        .into());
    }
    Ok(edits)
}

/// Moves every `<base>_normal` layer whose `<base>` layer exists (and has no normals yet) into that layer's
/// `normals`/`normal_pixels`, raising zero colour channels of opaque pixels to 1, and deletes the normal layer.
/// The normal layer's `source` path becomes the base layer's `normals` path. Layers without a matching base and
/// nested names such as `a_normal_normal` are left alone. Returns the base names that received normals.
pub fn attach_normal_layers(doc: &mut Document) -> Vec<String> {
    let names: Vec<String> = doc.layers.iter().map(|l| l.name.clone()).collect();
    let mut pairs: Vec<(usize, usize)> = Vec::new(); // (base index, normal-layer index)
    for (ni, layer) in doc.layers.iter().enumerate() {
        let Some(base) = layer.name.strip_suffix(NORMAL_SUFFIX) else {
            continue;
        };
        if base.is_empty() || base.ends_with(NORMAL_SUFFIX) {
            continue;
        }
        let Some(bi) = names.iter().position(|n| n == base) else {
            continue;
        };
        if doc.layers[bi].normals.is_some() || pairs.iter().any(|&(b, _)| b == bi) {
            continue;
        }
        pairs.push((bi, ni));
    }
    for &(bi, ni) in &pairs {
        let mut pixels = doc.layers[ni].pixels.clone();
        for y in 0..pixels.height() {
            for x in 0..pixels.width() {
                let mut c = pixels.get(x, y).expect("inside the strip");
                if c.a != 0 && (c.r == 0 || c.g == 0 || c.b == 0) {
                    (c.r, c.g, c.b) = (c.r.max(1), c.g.max(1), c.b.max(1));
                    pixels.set(x, y, c).expect("inside the strip");
                }
            }
        }
        doc.layers[bi].normals = Some(doc.layers[ni].source.clone());
        doc.layers[bi].normal_pixels = Some(pixels);
    }
    let drop: BTreeSet<usize> = pairs.iter().map(|&(_, n)| n).collect();
    let mut i = 0;
    doc.layers.retain(|_| {
        i += 1;
        !drop.contains(&(i - 1))
    });
    pairs.iter().map(|&(b, _)| names[b].clone()).collect()
}
