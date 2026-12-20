use crate::error::{Error, Result};
use crate::palette_formats::{PaletteFormat, write_palette};
use crate::paths::file_stems;
use crate::png::{MAX_SIDE, encode_png};
use crate::project::write_atomic;
use kilnlight_core::compose::{
    NormalY, effective_columns, flatten, frame_origin_padded, layout_padded, scale,
};
use kilnlight_core::document::{Document, Tag};
use kilnlight_core::error::Error as CoreError;
use kilnlight_core::pixels::PixelBuffer;
use schemars::JsonSchema;
use serde::Serialize;
use std::path::Path;

/// File name of the export manifest.
pub const EXPORT_MANIFEST: &str = "export.json";
/// One encoded export file: `(path relative to the output folder, bytes)`.
pub type ExportFile = (String, Vec<u8>);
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
    /// Transparent pixels around every frame, 0..=16, before scaling (`E_INDEX_OUT_OF_RANGE` above 16).
    pub padding: u32,
    /// Copy each frame's edge pixels one pixel into the padding; needs `padding >= 1`.
    pub extrude: bool,
}

impl Default for ExportOptions {
    /// Scale 1, one row, no palettes, no padding: what v1.0 wrote.
    fn default() -> Self {
        ExportOptions {
            scale: 1,
            columns: 0,
            palettes: Vec::new(),
            padding: 0,
            extrude: false,
        }
    }
}

/// Normal-map strips to export next to the colour sheets: `strips[i]` belongs to `doc.layers[i]`
/// (see `kilnlight_light::render::normal_strips`); `y` is recorded in the manifest.
#[derive(Debug, Clone, Copy)]
pub struct NormalSheets<'a> {
    pub strips: &'a [PixelBuffer],
    pub y: NormalY,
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
    /// Padding around every frame in output pixels; absent when 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<u32>,
    /// `true` when the padding holds extruded edge pixels; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extrude: Option<bool>,
    /// The flattened normal sheet (`normals.png`), laid out like `image`; absent without normals.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normals: Option<String>,
    /// `"up"` or `"down"`: direction of the green channel in the normal sheets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normal_y: Option<String>,
}

/// Content rectangle of each frame in every sheet (padding excluded).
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
    /// Relative path of the layer's normal sheet (`normals/<stem>.png`); absent without normals.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normal_file: Option<String>,
}

/// Writes game-ready files into `out_dir`: `layers/<stem>.png` for every layer, the requested palettes, `flat.png`
/// (visible layers composed with their opacity) and `export.json` last. `strips[i]` is the strip to export for
/// `doc.layers[i]` — `layer.pixels` for unlit output, or a lit render. Everything is checked and built in memory
/// before the first write, so a rejected export writes nothing. Existing files are replaced; nothing is deleted.
/// With `opts.padding > 0` every sheet has `padding` transparent pixels around each frame and `frames[]` still holds
/// the content rectangles. For normal sheets see [`export_with_normals`].
///
/// ```
/// use kilnlight_core::{document::Document, ops::{apply, Op}};
/// use kilnlight_io::export::{export, ExportOptions};
/// let doc = apply(&Document::new(4, 4).unwrap(), &Op::AddLayer { name: "ink".into(), index: None }).unwrap();
/// let strips: Vec<_> = doc.layers.iter().map(|l| l.pixels.clone()).collect();
/// let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/.doctest-export");
/// let opts = ExportOptions { scale: 2, ..ExportOptions::default() };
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
    export_with_normals(doc, strips, out_dir, opts, None)
}

/// Visible layers of `set` with their opacity, bottom to top, as [`flatten`] takes them.
fn visible_layers<'a>(doc: &Document, set: &'a [PixelBuffer]) -> Vec<(&'a PixelBuffer, u8)> {
    doc.layers
        .iter()
        .zip(set)
        .filter(|(l, _)| l.visible)
        .map(|(l, s)| (s, l.opacity))
        .collect()
}

/// As [`export`]; with `normals`, also writes `normals.png` and `normals/<stem>.png`, laid out, padded and scaled
/// exactly like the colour sheets, and records them in the manifest. Same all-or-nothing rule: every size and
/// option is checked and every file encoded before the first write.
pub fn export_with_normals(
    doc: &Document,
    strips: &[PixelBuffer],
    out_dir: &Path,
    opts: &ExportOptions,
    normals: Option<NormalSheets<'_>>,
) -> Result<ExportManifest> {
    let (files, manifest) = export_files(doc, strips, opts, normals)?;
    for (name, bytes) in &files {
        write_atomic(&out_dir.join(name), bytes)?;
    }
    Ok(manifest)
}

/// Every file [`export_with_normals`] writes, as `(relative path, bytes)` in write order with `export.json` last,
/// plus the manifest. Checks and encodes everything; touches no filesystem (the browser viewer downloads these).
///
/// ```
/// use kilnlight_core::{document::Document, ops::{apply, Op}};
/// use kilnlight_io::export::{export_files, ExportOptions, EXPORT_MANIFEST};
/// let doc = apply(&Document::new(4, 4).unwrap(), &Op::AddLayer { name: "ink".into(), index: None }).unwrap();
/// let strips: Vec<_> = doc.layers.iter().map(|l| l.pixels.clone()).collect();
/// let (files, manifest) = export_files(&doc, &strips, &ExportOptions::default(), None).unwrap();
/// assert_eq!(files.last().unwrap().0, EXPORT_MANIFEST);
/// assert_eq!(manifest.image, "flat.png");
/// ```
pub fn export_files(
    doc: &Document,
    strips: &[PixelBuffer],
    opts: &ExportOptions,
    normals: Option<NormalSheets<'_>>,
) -> Result<(Vec<ExportFile>, ExportManifest)> {
    doc.validate()?;
    let (sw, h, n) = (doc.strip_width(), doc.height, doc.frames.len());
    let check = |set: &[PixelBuffer]| -> Result<()> {
        if set.len() != doc.layers.len() {
            return Err(CoreError::SizeMismatch {
                expected: doc.layers.len(),
                actual: set.len(),
            }
            .into());
        }
        if let Some(s) = set.iter().find(|s| (s.width(), s.height()) != (sw, h)) {
            return Err(CoreError::SizeMismatch {
                expected: sw as usize * h as usize * 4,
                actual: s.as_bytes().len(),
            }
            .into());
        }
        Ok(())
    };
    check(strips)?;
    if let Some(nm) = &normals {
        check(nm.strips)?;
    }
    let sheet = |strip: &PixelBuffer| -> Result<PixelBuffer> {
        let padded = layout_padded(
            strip,
            doc.width,
            n,
            opts.columns,
            opts.padding,
            opts.extrude,
        )?;
        let out = scale(&padded, opts.scale)?;
        if out.width() > MAX_SIDE || out.height() > MAX_SIDE {
            return Err(Error::ImageTooLarge {
                width: out.width(),
                height: out.height(),
            });
        }
        Ok(out)
    };

    let mut files = vec![(
        "flat.png".to_string(),
        encode_png(&sheet(&flatten(sw, h, &visible_layers(doc, strips))?)?)?,
    )];
    if let Some(nm) = &normals {
        files.push((
            "normals.png".to_string(),
            encode_png(&sheet(&flatten(sw, h, &visible_layers(doc, nm.strips))?)?)?,
        ));
    }
    let names: Vec<&str> = doc.layers.iter().map(|l| l.name.as_str()).collect();
    let mut layers = Vec::new();
    for (i, ((layer, strip), stem)) in doc
        .layers
        .iter()
        .zip(strips)
        .zip(file_stems(&names))
        .enumerate()
    {
        let file = format!("layers/{stem}.png");
        files.push((file.clone(), encode_png(&sheet(strip)?)?));
        let normal_file = match &normals {
            Some(nm) => {
                let f = format!("normals/{stem}.png");
                files.push((f.clone(), encode_png(&sheet(&nm.strips[i])?)?));
                Some(f)
            }
            None => None,
        };
        layers.push(ExportLayer {
            name: layer.name.clone(),
            file,
            visible: layer.visible,
            opacity: layer.opacity,
            normal_file,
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
                let (x, y) = frame_origin_padded(i, doc.width, h, n, opts.columns, opts.padding);
                ExportFrame {
                    x: x * opts.scale,
                    y: y * opts.scale,
                    w: fw,
                    h: fh,
                    duration_ms: f.duration_ms,
                }
            })
            .collect(),
        tags: doc.tags.clone(),
        layers,
        palettes,
        padding: (opts.padding > 0).then(|| opts.padding * opts.scale),
        extrude: opts.extrude.then_some(true),
        normals: normals.map(|_| "normals.png".to_string()),
        normal_y: normals.map(|nm| nm.y.as_str().to_string()),
    };
    let mut json =
        serde_json::to_string_pretty(&manifest).expect("manifest is always serialisable");
    json.push('\n');
    files.push((EXPORT_MANIFEST.to_string(), json.into_bytes()));
    Ok((files, manifest))
}
