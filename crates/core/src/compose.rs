//! Pure image composition for export: flatten layers, lay frames out as a sheet, integer upscale.

use crate::color::Rgba8;
use crate::error::{Error, Result};
use crate::font::{GLYPH_H, draw_text, text_width};
use crate::palette::Palette;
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

/// Largest sheet padding, in unscaled pixels.
pub const MAX_PADDING: u32 = 16;

/// Which way the green channel of exported normals points (ADR 0005 stores +y up).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalY {
    /// As stored: +y is up.
    Up,
    /// Green inverted for engines whose +y is down: `g -> clamp(256 - g, 1, 255)`.
    Down,
}

impl NormalY {
    /// `"up"` or `"down"`, as written to `export.json` and accepted by the CLI.
    pub fn as_str(self) -> &'static str {
        match self {
            NormalY::Up => "up",
            NormalY::Down => "down",
        }
    }
}

/// Top-left of the **content** of frame `i` in a sheet laid out by [`layout_padded`], in unscaled pixels. With
/// `padding == 0` it equals [`frame_origin`].
pub fn frame_origin_padded(
    i: usize,
    frame_w: u32,
    frame_h: u32,
    frame_count: usize,
    columns: u32,
    padding: u32,
) -> (u32, u32) {
    let cols = effective_columns(frame_count, columns) as usize;
    let (cell_w, cell_h) = (frame_w + 2 * padding, frame_h + 2 * padding);
    (
        (i % cols) as u32 * cell_w + padding,
        (i / cols) as u32 * cell_h + padding,
    )
}

/// Like [`layout`], with `padding` transparent pixels around every frame, so each cell is
/// `(frame_w + 2p) x (frame_h + 2p)` and the content of frame `i` starts at [`frame_origin_padded`]. `padding == 0`
/// returns exactly what [`layout`] returns. With `extrude`, each frame's edge pixels are copied one pixel outward
/// into the padding (corners copy the corner pixel); the other padding stays transparent.
/// Errors: `padding > MAX_PADDING` is `E_INDEX_OUT_OF_RANGE`; `extrude` with `padding == 0` is `E_INVALID_DOCUMENT`;
/// a strip that is not `frame_w · frame_count` wide is `E_SIZE_MISMATCH`.
///
/// ```
/// use kilnlight_core::{compose::layout_padded, pixels::PixelBuffer};
/// let strip = PixelBuffer::from_raw(2, 1, vec![1, 1, 1, 1, 2, 2, 2, 2]).unwrap();
/// let sheet = layout_padded(&strip, 1, 2, 0, 1, true).unwrap();
/// assert_eq!((sheet.width(), sheet.height()), (6, 3));
/// assert_eq!(sheet.get(0, 0).unwrap().r, 1);
/// ```
pub fn layout_padded(
    strip: &PixelBuffer,
    frame_w: u32,
    frame_count: usize,
    columns: u32,
    padding: u32,
    extrude: bool,
) -> Result<PixelBuffer> {
    if padding > MAX_PADDING {
        return Err(Error::IndexOutOfRange {
            index: padding as usize,
            len: MAX_PADDING as usize,
        });
    }
    if extrude && padding == 0 {
        return Err(Error::InvalidDocument(
            "extrusion needs padding of at least 1".into(),
        ));
    }
    if padding == 0 {
        return layout(strip, frame_w, frame_count, columns);
    }
    if frame_w == 0 {
        return Err(Error::ZeroSize);
    }
    let expected = frame_w as usize * frame_count;
    if strip.width() as usize != expected {
        return Err(Error::SizeMismatch {
            expected,
            actual: strip.width() as usize,
        });
    }
    let fh = strip.height();
    let cols = effective_columns(frame_count, columns);
    let rows = frame_count.div_ceil(cols as usize) as u32;
    let too_big = || Error::InvalidDocument("padded sheet is too large".into());
    let sheet_w = cols
        .checked_mul(frame_w + 2 * padding)
        .ok_or_else(too_big)?;
    let sheet_h = rows.checked_mul(fh + 2 * padding).ok_or_else(too_big)?;
    let mut sheet = PixelBuffer::new(sheet_w, sheet_h)?;
    for i in 0..frame_count {
        let (ox, oy) = frame_origin_padded(i, frame_w, fh, frame_count, columns, padding);
        let src = |x: u32, y: u32| {
            strip
                .get(i as u32 * frame_w + x, y)
                .expect("inside the strip")
        };
        for y in 0..fh {
            for x in 0..frame_w {
                sheet.set(ox + x, oy + y, src(x, y))?;
            }
        }
        if extrude {
            let (fw, fh) = (i64::from(frame_w), i64::from(fh));
            for v in -1..=fh {
                for u in -1..=fw {
                    if (0..fw).contains(&u) && (0..fh).contains(&v) {
                        continue;
                    }
                    let px = src(u.clamp(0, fw - 1) as u32, v.clamp(0, fh - 1) as u32);
                    sheet.set((i64::from(ox) + u) as u32, (i64::from(oy) + v) as u32, px)?;
                }
            }
        }
    }
    Ok(sheet)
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

/// Outer and inter-cell margin of a labelled grid, in pixels.
pub const GRID_PAD: u32 = 2;
/// Height of the label row under each tile: 1 px, 5 px glyphs, 1 px.
pub const LABEL_H: u32 = GLYPH_H + 2;
/// Side of one palette swatch in [`with_swatch_bar`].
pub const SWATCH: u32 = 4;
/// Opaque grid background.
pub const GRID_BG: Rgba8 = Rgba8 {
    r: 24,
    g: 24,
    b: 32,
    a: 255,
};
/// Opaque backdrop drawn under every tile so transparent sprite pixels are visible.
pub const TILE_BG: Rgba8 = Rgba8 {
    r: 44,
    g: 44,
    b: 58,
    a: 255,
};
/// Label colour.
pub const LABEL_FG: Rgba8 = Rgba8 {
    r: 230,
    g: 230,
    b: 230,
    a: 255,
};

/// `fg` over opaque `bg`: `(c·a + bg·(255 − a) + 127) / 255` per channel, alpha 255.
fn over(bg: Rgba8, fg: Rgba8) -> Rgba8 {
    let a = u32::from(fg.a);
    let mix = |f: u8, b: u8| ((u32::from(f) * a + u32::from(b) * (255 - a) + 127) / 255) as u8;
    Rgba8 {
        r: mix(fg.r, bg.r),
        g: mix(fg.g, bg.g),
        b: mix(fg.b, bg.b),
        a: 255,
    }
}

fn fill(buf: &mut PixelBuffer, x: u32, y: u32, w: u32, h: u32, c: Rgba8) -> Result<()> {
    for yy in y..y + h {
        for xx in x..x + w {
            buf.set(xx, yy, c)?;
        }
    }
    Ok(())
}

/// Frame `index` of a horizontal strip of frames each `frame_w` wide (`E_INDEX_OUT_OF_RANGE` past the last frame).
///
/// ```
/// use kilnlight_core::{compose::crop_frame, pixels::PixelBuffer};
/// let strip = PixelBuffer::from_raw(2, 1, vec![1, 1, 1, 1, 2, 2, 2, 2]).unwrap();
/// assert_eq!(crop_frame(&strip, 1, 1).unwrap().as_bytes(), [2, 2, 2, 2]);
/// ```
pub fn crop_frame(strip: &PixelBuffer, frame_w: u32, index: usize) -> Result<PixelBuffer> {
    if frame_w == 0 {
        return Err(Error::ZeroSize);
    }
    let count = (strip.width() / frame_w) as usize;
    if index >= count {
        return Err(Error::IndexOutOfRange { index, len: count });
    }
    let row = strip.width() as usize * 4;
    let (w, x0) = (frame_w as usize * 4, index * frame_w as usize * 4);
    let data = (0..strip.height() as usize)
        .flat_map(|y| &strip.as_bytes()[y * row + x0..y * row + x0 + w])
        .copied()
        .collect();
    PixelBuffer::from_raw(frame_w, strip.height(), data)
}

/// Labelled comparison grid. Every tile must have the size of the first (`E_SIZE_MISMATCH`); at least one tile is
/// required (`E_INVALID_DOCUMENT`). Geometry, all integer:
/// `cell_w = max(tile_w, widest label)`, `cell_h = tile_h + LABEL_H`, `cols = effective_columns(n, columns)`,
/// image = `GRID_PAD + cols·(cell_w + GRID_PAD)` by `GRID_PAD + rows·(cell_h + GRID_PAD)`. Cell `i` starts at
/// `GRID_PAD + (i % cols)·(cell_w + GRID_PAD)`, `GRID_PAD + (i / cols)·(cell_h + GRID_PAD)`. The tile is drawn over
/// [`TILE_BG`], centred horizontally in the cell (`(cell_w − tile_w) / 2`); its label is [`LABEL_FG`], centred the
/// same way, starting 1 px under the tile. Everything else is [`GRID_BG`]; the result is fully opaque.
///
/// ```
/// use kilnlight_core::{compose::label_grid, pixels::PixelBuffer};
/// let tile = PixelBuffer::new(4, 4).unwrap();
/// let grid = label_grid(&[("a".into(), tile.clone()), ("b".into(), tile)], 0).unwrap();
/// assert_eq!((grid.width(), grid.height()), (2 + 2 * 6, 2 + 13));
/// ```
pub fn label_grid(tiles: &[(String, PixelBuffer)], columns: u32) -> Result<PixelBuffer> {
    let Some((_, first)) = tiles.first() else {
        return Err(Error::InvalidDocument(
            "a grid needs at least one tile".into(),
        ));
    };
    let (fw, fh) = (first.width(), first.height());
    if let Some((_, t)) = tiles
        .iter()
        .find(|(_, t)| (t.width(), t.height()) != (fw, fh))
    {
        return Err(Error::SizeMismatch {
            expected: fw as usize * fh as usize * 4,
            actual: t.as_bytes().len(),
        });
    }
    let cell_w = tiles.iter().map(|(l, _)| text_width(l)).fold(fw, u32::max);
    let cell_h = fh + LABEL_H;
    let cols = effective_columns(tiles.len(), columns);
    let rows = tiles.len().div_ceil(cols as usize) as u32;
    let too_big = || Error::InvalidDocument("the grid is too large".into());
    let w = (cell_w + GRID_PAD)
        .checked_mul(cols)
        .and_then(|v| v.checked_add(GRID_PAD));
    let h = (cell_h + GRID_PAD)
        .checked_mul(rows)
        .and_then(|v| v.checked_add(GRID_PAD));
    let (w, h) = (w.ok_or_else(too_big)?, h.ok_or_else(too_big)?);
    let mut out = PixelBuffer::new(w, h)?;
    fill(&mut out, 0, 0, w, h, GRID_BG)?;
    for (i, (label, tile)) in tiles.iter().enumerate() {
        let ox = GRID_PAD + (i as u32 % cols) * (cell_w + GRID_PAD);
        let oy = GRID_PAD + (i as u32 / cols) * (cell_h + GRID_PAD);
        fill(&mut out, ox, oy, cell_w, fh, TILE_BG)?;
        let tx = ox + (cell_w - fw) / 2;
        for y in 0..fh {
            for x in 0..fw {
                let px = tile.get(x, y).expect("inside the tile");
                if px.a > 0 {
                    out.set(tx + x, oy + y, over(TILE_BG, px))?;
                }
            }
        }
        let lx = ox + (cell_w - text_width(label)) / 2;
        draw_text(&mut out, lx, oy + fh + 1, label, LABEL_FG);
    }
    Ok(out)
}

/// `buf` with a swatch bar underneath: `GRID_PAD` rows of [`GRID_BG`], then one [`SWATCH`]×[`SWATCH`] cell per
/// palette colour (palette order, left to right, wrapping every `max(1, width / SWATCH)` cells, clipped at the right
/// edge). Colours are drawn over [`GRID_BG`], so a transparent entry shows the background. An empty palette returns
/// a copy of `buf`.
///
/// ```
/// use kilnlight_core::{color::Rgba8, compose::with_swatch_bar, palette::Palette, pixels::PixelBuffer};
/// let buf = PixelBuffer::new(8, 8).unwrap();
/// let red = Rgba8 { r: 255, g: 0, b: 0, a: 255 };
/// let bar = with_swatch_bar(&buf, &Palette::new(vec![red]).unwrap()).unwrap();
/// assert_eq!(bar.height(), 8 + 2 + 4);
/// assert_eq!(bar.get(0, 10), Some(red));
/// ```
pub fn with_swatch_bar(buf: &PixelBuffer, palette: &Palette) -> Result<PixelBuffer> {
    let colors = palette.colors();
    if colors.is_empty() {
        return Ok(buf.clone());
    }
    let w = buf.width();
    let per_row = (w / SWATCH).max(1) as usize;
    let rows = colors.len().div_ceil(per_row) as u32;
    let h = buf
        .height()
        .checked_add(GRID_PAD + rows * SWATCH)
        .ok_or_else(|| Error::InvalidDocument("the grid is too large".into()))?;
    let mut out = PixelBuffer::new(w, h)?;
    fill(&mut out, 0, 0, w, h, GRID_BG)?;
    for y in 0..buf.height() {
        for x in 0..w {
            out.set(x, y, buf.get(x, y).expect("inside the source"))?;
        }
    }
    for (i, c) in colors.iter().enumerate() {
        let cx = (i % per_row) as u32 * SWATCH;
        let cy = buf.height() + GRID_PAD + (i / per_row) as u32 * SWATCH;
        for dy in 0..SWATCH {
            for dx in 0..SWATCH {
                if cx + dx < w {
                    out.set(cx + dx, cy + dy, over(GRID_BG, *c))?;
                }
            }
        }
    }
    Ok(out)
}
