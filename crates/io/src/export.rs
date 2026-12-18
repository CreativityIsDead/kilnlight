use crate::error::{Error, Result};
use crate::palette_formats::{PaletteFormat, write_palette};
use crate::paths::file_stems;
use crate::png::{MAX_SIDE, encode_png};
use crate::project::write_atomic;
use kilnlight_core::compose::{effective_columns, flatten, frame_origin, layout, scale};
use kilnlight_core::document::{Document, Tag};
use kilnlight_core::error::Error as CoreError;
use kilnlight_core::pixels::PixelBuffer;
use schemars::JsonSchema;
use serde::Serialize;
use std::path::Path;

/// File name of the export manifest.
pub const EXPORT_MANIFEST: &str = "export.json";
/// Version of the `export.json` format.
pub const EXPORT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportOptions {
    /// Integer upscale, 1..=16.
    pub scale: u32,
    /// Sheet columns; 0 = one horizontal strip.
    pub columns: u32,
    /// Palette files to write (`palette.gpl`, `palette.hex`, `palette.json`).
    pub palettes: Vec<PaletteFormat>,
}

/// Contents of `export.json`. All sizes and positions are in output (scaled) pixels.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ExportManifest {
    pub schema: u32,
    /// `kilnlight <version>`.
    pub tool: String,
    pub frame_width: u32,
    pub frame_height: u32,
    pub scale: u32,
    /// Columns actually used in the sheet.
    pub columns: u32,
    /// The flattened sheet of visible layers.
    pub image: String,
    pub frames: Vec<ExportFrame>,
    pub tags: Vec<Tag>,
    /// Bottom to top, hidden layers included.
    pub layers: Vec<ExportLayer>,
    /// Palette file names, in the order requested.
    pub palettes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ExportFrame {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub duration_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ExportLayer {
    pub name: String,
    /// Relative path of the layer's sheet, laid out and scaled like `image`.
    pub file: String,
    pub visible: bool,
    pub opacity: u8,
}

/// Writes game-ready files into `out_dir`: `layers/<stem>.png` for every layer, the requested palettes, `flat.png`
/// (visible layers composed with their opacity) and `export.json` last. `strips[i]` is the strip to export for
/// `doc.layers[i]` — `layer.pixels` for unlit output, or a lit render. Everything is checked and built in memory
/// before the first write, so a rejected export writes nothing. Existing files are replaced; nothing is deleted.
///
/// ```
/// use kilnlight_core::{document::Document, ops::{apply, Op}};
/// use kilnlight_io::export::{export, ExportOptions};
/// let doc = apply(&Document::new(4, 4).unwrap(), &Op::AddLayer { name: "ink".into(), index: None }).unwrap();
/// let strips: Vec<_> = doc.layers.iter().map(|l| l.pixels.clone()).collect();
/// let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/.doctest-export");
/// let opts = ExportOptions { scale: 2, columns: 0, palettes: vec![] };
/// let manifest = export(&doc, &strips, &dir, &opts).unwrap();
/// assert_eq!(manifest.frame_width, 8);
/// std::fs::remove_dir_all(&dir).unwrap();
/// ```
pub fn export(
    doc: &Document,
    strips: &[PixelBuffer],
    out_dir: &Path,
    opts: &ExportOptions,
) -> Result<ExportManifest> {
    doc.validate()?;
    if strips.len() != doc.layers.len() {
        return Err(CoreError::SizeMismatch {
            expected: doc.layers.len(),
            actual: strips.len(),
        }
        .into());
    }
    let (sw, h, n) = (doc.strip_width(), doc.height, doc.frames.len());
    if let Some(s) = strips.iter().find(|s| (s.width(), s.height()) != (sw, h)) {
        return Err(CoreError::SizeMismatch {
            expected: sw as usize * h as usize * 4,
            actual: s.as_bytes().len(),
        }
        .into());
    }
    let sheet = |strip: &PixelBuffer| -> Result<PixelBuffer> {
        let out = scale(&layout(strip, doc.width, n, opts.columns)?, opts.scale)?;
        if out.width() > MAX_SIDE || out.height() > MAX_SIDE {
            return Err(Error::ImageTooLarge {
                width: out.width(),
                height: out.height(),
            });
        }
        Ok(out)
    };

    let visible: Vec<_> = doc
        .layers
        .iter()
        .zip(strips)
        .filter(|(l, _)| l.visible)
        .map(|(l, s)| (s, l.opacity))
        .collect();
    let mut files = vec![(
        "flat.png".to_string(),
        encode_png(&sheet(&flatten(sw, h, &visible)?)?)?,
    )];
    let names: Vec<&str> = doc.layers.iter().map(|l| l.name.as_str()).collect();
    let mut layers = Vec::new();
    for ((layer, strip), stem) in doc.layers.iter().zip(strips).zip(file_stems(&names)) {
        let file = format!("layers/{stem}.png");
        files.push((file.clone(), encode_png(&sheet(strip)?)?));
        layers.push(ExportLayer {
            name: layer.name.clone(),
            file,
            visible: layer.visible,
            opacity: layer.opacity,
        });
    }
    let mut palettes = Vec::new();
    for format in &opts.palettes {
        let ext = match format {
            PaletteFormat::Gpl => "gpl",
            PaletteFormat::Hex => "hex",
            PaletteFormat::Json => "json",
        };
        let name = format!("palette.{ext}");
        if !palettes.contains(&name) {
            files.push((
                name.clone(),
                write_palette(&doc.palette, *format, "kilnlight").into_bytes(),
            ));
            palettes.push(name);
        }
    }

    let (fw, fh) = (doc.width * opts.scale, h * opts.scale);
    let manifest = ExportManifest {
        schema: EXPORT_SCHEMA_VERSION,
        tool: format!("kilnlight {}", env!("CARGO_PKG_VERSION")),
        frame_width: fw,
        frame_height: fh,
        scale: opts.scale,
        columns: effective_columns(n, opts.columns),
        image: "flat.png".into(),
        frames: doc
            .frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let (x, y) = frame_origin(i, fw, fh, n, opts.columns);
                ExportFrame {
                    x,
                    y,
                    w: fw,
                    h: fh,
                    duration_ms: f.duration_ms,
                }
            })
            .collect(),
        tags: doc.tags.clone(),
        layers,
        palettes,
    };
    let mut json =
        serde_json::to_string_pretty(&manifest).expect("manifest is always serialisable");
    json.push('\n');

    for (name, bytes) in &files {
        write_atomic(&out_dir.join(name), bytes)?;
    }
    write_atomic(&out_dir.join(EXPORT_MANIFEST), json.as_bytes())?;
    Ok(manifest)
}
