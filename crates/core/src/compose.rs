//! Pure image composition for export: flatten layers, lay frames out as a sheet, integer upscale.

use crate::error::{Error, Result};
use crate::pixels::PixelBuffer;

/// Largest export scale factor.
pub const MAX_SCALE: u32 = 16;

/// Straight-alpha source-over of `layers` (bottom to top) onto a transparent `width` x `height` canvas.
/// Each layer's alpha is first scaled by its opacity: `a' = (a·op + 127) / 255`. Then
/// `out_a = sa + (da·(255 − sa) + 127) / 255` and
/// `out_c = (sc·sa·255 + dc·da·(255 − sa) + out_a·255/2) / (out_a·255)`, at most 255; all zero when `out_a = 0`.
/// Every layer must be `width` x `height` (`E_SIZE_MISMATCH`).
///
/// ```
/// use kilnlight_core::{compose::flatten, pixels::PixelBuffer};
/// let red = PixelBuffer::from_raw(1, 1, vec![255, 0, 0, 255]).unwrap();
/// assert_eq!(flatten(1, 1, &[(&red, 255)]).unwrap(), red);
/// ```
pub fn flatten(width: u32, height: u32, layers: &[(&PixelBuffer, u8)]) -> Result<PixelBuffer> {
    let mut data = PixelBuffer::new(width, height)?.into_bytes();
    for (img, opacity) in layers {
        if (img.width(), img.height()) != (width, height) {
            return Err(Error::SizeMismatch {
                expected: data.len(),
                actual: img.as_bytes().len(),
            });
        }
        for (d, s) in data.chunks_exact_mut(4).zip(img.as_bytes().chunks_exact(4)) {
            let sa = (u32::from(s[3]) * u32::from(*opacity) + 127) / 255;
            if sa == 0 {
                continue;
            }
            let da = u32::from(d[3]);
            let oa = sa + (da * (255 - sa) + 127) / 255;
            for i in 0..3 {
                let num =
                    u32::from(s[i]) * sa * 255 + u32::from(d[i]) * da * (255 - sa) + oa * 255 / 2;
                d[i] = (num / (oa * 255)).min(255) as u8;
            }
            d[3] = oa as u8;
        }
    }
    PixelBuffer::from_raw(width, height, data)
}

/// Nearest-neighbour upscale by `factor` in 1..=[`MAX_SCALE`] (else `E_INDEX_OUT_OF_RANGE`).
///
/// ```
/// use kilnlight_core::{compose::scale, pixels::PixelBuffer};
/// let px = PixelBuffer::from_raw(1, 1, vec![1, 2, 3, 4]).unwrap();
/// assert_eq!(scale(&px, 2).unwrap().as_bytes(), [1, 2, 3, 4].repeat(4));
/// ```
pub fn scale(img: &PixelBuffer, factor: u32) -> Result<PixelBuffer> {
    if !(1..=MAX_SCALE).contains(&factor) {
        return Err(Error::IndexOutOfRange {
            index: factor as usize,
            len: MAX_SCALE as usize,
        });
    }
    let too_big = || Error::InvalidDocument(format!("image is too large to scale by {factor}"));
    let w = img.width().checked_mul(factor).ok_or_else(too_big)?;
    let h = img.height().checked_mul(factor).ok_or_else(too_big)?;
    let src = img.as_bytes();
    let row_in = img.width() as usize * 4;
    let mut data = Vec::with_capacity(w as usize * h as usize * 4);
    for row in src.chunks_exact(row_in) {
        let wide: Vec<u8> = row
            .chunks_exact(4)
            .flat_map(|p| p.repeat(factor as usize))
            .collect();
        for _ in 0..factor {
            data.extend_from_slice(&wide);
        }
    }
    PixelBuffer::from_raw(w, h, data)
}

/// Number of sheet columns actually used: `columns`, or all frames in one row when it is 0 or too large.
pub fn effective_columns(frame_count: usize, columns: u32) -> u32 {
    if columns == 0 || columns as usize >= frame_count {
        frame_count as u32
    } else {
        columns
    }
}

/// Top-left of frame `i` in a sheet with `columns` columns (see [`effective_columns`]), in unscaled pixels.
pub fn frame_origin(
    i: usize,
    frame_w: u32,
    frame_h: u32,
    frame_count: usize,
    columns: u32,
) -> (u32, u32) {
    let cols = effective_columns(frame_count, columns) as usize;
    ((i % cols) as u32 * frame_w, (i / cols) as u32 * frame_h)
}

/// Rearranges a horizontal strip of `frame_count` frames, each `frame_w` wide, into a sheet with `columns` columns
/// (0 or ≥ `frame_count` keeps the strip). Unused cells are transparent. The strip must be `frame_w · frame_count`
/// wide (`E_SIZE_MISMATCH`).
///
/// ```
/// use kilnlight_core::{compose::layout, pixels::PixelBuffer};
/// let strip = PixelBuffer::from_raw(3, 1, vec![1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3]).unwrap();
/// let sheet = layout(&strip, 1, 3, 2).unwrap();
/// assert_eq!((sheet.width(), sheet.height()), (2, 2));
/// ```
pub fn layout(
    strip: &PixelBuffer,
    frame_w: u32,
    frame_count: usize,
    columns: u32,
) -> Result<PixelBuffer> {
    let expected = frame_w as usize * frame_count;
    if strip.width() as usize != expected {
        return Err(Error::SizeMismatch {
            expected,
            actual: strip.width() as usize,
        });
    }
    let cols = effective_columns(frame_count, columns);
    if cols as usize == frame_count {
        return Ok(strip.clone());
    }
    let fh = strip.height();
    let rows = frame_count.div_ceil(cols as usize) as u32;
    let mut sheet = PixelBuffer::new(cols * frame_w, rows * fh)?;
    for i in 0..frame_count {
        let (ox, oy) = frame_origin(i, frame_w, fh, frame_count, columns);
        for y in 0..fh {
            for x in 0..frame_w {
                let px = strip
                    .get(i as u32 * frame_w + x, y)
                    .expect("inside the strip");
                sheet.set(ox + x, oy + y, px)?;
            }
        }
    }
    Ok(sheet)
}
