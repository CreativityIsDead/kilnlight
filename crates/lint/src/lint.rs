use crate::checks::{Frames, flat_region, palette_fit, pixel_grid, stray_pixel};
use crate::report::{LINT_SCHEMA_VERSION, LintReport, Summary};
use kilnlight_core::compose::flatten;
use kilnlight_core::document::Document;
use kilnlight_core::error::{Error, Result};
use kilnlight_core::palette::Palette;
use kilnlight_core::pixels::PixelBuffer;

/// Runs every check over a strip of frames `frame_width` wide. `palette_fit` is skipped when `palette` is `None`
/// or has no visible colour. Fails with `E_ZERO_SIZE` for a zero frame width and `E_INVALID_DOCUMENT` when the strip
/// width is not a multiple of it.
///
/// ```
/// use kilnlight_core::pixels::PixelBuffer;
/// use kilnlight_lint::lint::lint;
/// let blank = PixelBuffer::new(8, 4).unwrap();
/// let report = lint(&blank, 4, None).unwrap();
/// assert_eq!(report.frame_count, 2);
/// assert!(report.summary.ok);
/// ```
pub fn lint(
    strip: &PixelBuffer,
    frame_width: u32,
    palette: Option<&Palette>,
) -> Result<LintReport> {
    if frame_width == 0 {
        return Err(Error::ZeroSize);
    }
    if strip.width() % frame_width != 0 {
        return Err(Error::InvalidDocument(format!(
            "strip width {} is not a multiple of frame width {frame_width}",
            strip.width()
        )));
    }
    let frames = Frames {
        strip,
        width: frame_width,
        height: strip.height(),
        count: (strip.width() / frame_width) as usize,
    };
    let [scale, off_grid] = pixel_grid(frames);
    let checks = vec![
        palette_fit(frames, palette),
        stray_pixel(frames),
        flat_region(frames),
        scale,
        off_grid,
    ];
    Ok(LintReport {
        schema: LINT_SCHEMA_VERSION,
        frame_width,
        frame_height: frames.height,
        frame_count: frames.count,
        summary: Summary::of(&checks),
        checks,
    })
}

/// Lints what a player sees: visible layers flattened with their opacity, against the document palette
/// (skipped when the palette is empty).
///
/// ```
/// use kilnlight_core::{document::Document, ops::{apply, Op}};
/// use kilnlight_lint::lint::lint_document;
/// let doc = apply(&Document::new(4, 4).unwrap(), &Op::AddLayer { name: "ink".into(), index: None }).unwrap();
/// assert!(lint_document(&doc).unwrap().summary.ok);
/// ```
pub fn lint_document(doc: &Document) -> Result<LintReport> {
    doc.validate()?;
    let visible: Vec<(&PixelBuffer, u8)> = doc
        .layers
        .iter()
        .filter(|l| l.visible)
        .map(|l| (&l.pixels, l.opacity))
        .collect();
    let flat = flatten(doc.strip_width(), doc.height, &visible)?;
    let palette = (!doc.palette.colors().is_empty()).then_some(&doc.palette);
    lint(&flat, doc.width, palette)
}
