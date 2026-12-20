//! `export --variants`: the unlit project plus one lit export per preset, and an optional comparison grid.
//! Each folder is exactly what `export` / `export --lit --preset <name>` writes for that project.

use crate::{CliError, guard_output, summary};
use kilnlight_core::compose::{crop_frame, flatten, label_grid, scale, with_swatch_bar};
use kilnlight_core::document::Document;
use kilnlight_core::error::Error as CoreError;
use kilnlight_core::ops::apply;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::error::Error as IoError;
use kilnlight_io::export::{ExportOptions, export};
use kilnlight_io::png::{MAX_SIDE, encode_png};
use kilnlight_io::project::{load_project, write_atomic};
use kilnlight_light::presets::{all_names, op_to_apply};
use kilnlight_light::render::render_lit_with_effects;
use serde_json::{Value, json};
use std::path::Path;

/// Folder of the unlit export inside the output folder. A preset may not use this name.
pub const UNLIT_DIR: &str = "unlit";
/// File name of the variant manifest.
pub const VARIANTS_MANIFEST: &str = "variants.json";
/// File name of the comparison grid.
pub const GRID_FILE: &str = "variant-grid.png";

/// One rendered variant, held in memory until every variant has been built.
struct Built {
    name: String,
    source: &'static str,
    doc: Document,
    strips: Vec<PixelBuffer>,
}

/// Turns raw `--variants` / MCP `variants` entries into preset names. Empty input or exactly `["all"]` gives an
/// empty list, which [`export_variants`] reads as "every preset". `all` next to other names, or an empty entry, is
/// `E_CLI_USAGE`.
///
/// ```
/// use kilnlight_cli::variants::normalize_names;
/// let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
/// assert!(normalize_names(&s(&["all"])).unwrap().is_empty());
/// assert_eq!(normalize_names(&s(&["torch", "sunset"])).unwrap(), s(&["torch", "sunset"]));
/// assert_eq!(normalize_names(&s(&["all", "torch"])).unwrap_err().code, "E_CLI_USAGE");
/// ```
pub fn normalize_names(raw: &[String]) -> Result<Vec<String>, CliError> {
    if raw.iter().any(String::is_empty) {
        return Err(CliError::usage("--variants has an empty name"));
    }
    match raw {
        [] => Ok(Vec::new()),
        [one] if one == "all" => Ok(Vec::new()),
        _ if raw.iter().any(|n| n == "all") => Err(CliError::usage(
            "`all` cannot be combined with other variant names",
        )),
        _ => Ok(raw.to_vec()),
    }
}

/// Writes `output/unlit/…`, `output/<preset>/…` for each preset (sorted, duplicates removed; empty `names` = every
/// document preset and built-in), `output/variants.json` last and `output/variant-grid.png` when `grid`.
/// Everything is resolved, rendered and encoded before the first write, so an unknown preset
/// (`E_PRESET_NOT_FOUND`) writes nothing. The project is never changed. Existing files are replaced; nothing is
/// deleted. With `grid`, `opts.columns` also sets the grid's columns (0 = a near-square grid) and `opts.scale`
/// scales the whole grid.
pub fn export_variants(
    project: &Path,
    output: &Path,
    names: &[String],
    grid: bool,
    opts: &ExportOptions,
    effects: bool,
) -> Result<Value, CliError> {
    guard_output(project, output)?;
    let base = load_project(project)?;
    let mut names: Vec<String> = if names.is_empty() {
        all_names(&base)
    } else {
        names.to_vec()
    };
    names.sort();
    names.dedup();
    if names.iter().any(|n| n == UNLIT_DIR) {
        return Err(CoreError::InvalidDocument(format!(
            "preset name {UNLIT_DIR:?} is reserved for the unlit export folder; rename the preset"
        ))
        .into());
    }

    let mut built = vec![Built {
        name: UNLIT_DIR.to_string(),
        source: "unlit",
        strips: base.layers.iter().map(|l| l.pixels.clone()).collect(),
        doc: base.clone(),
    }];
    for name in &names {
        let source = if base.presets.contains_key(name) {
            "document"
        } else {
            "builtin"
        };
        let doc = apply(&base, &op_to_apply(&base, name)?)?;
        built.push(Built {
            name: name.clone(),
            source,
            strips: render_lit_with_effects(&doc, effects),
            doc,
        });
    }

    let grid_png = if grid {
        Some(encode_png(&grid_image(&base, &built, opts)?)?)
    } else {
        None
    };

    for b in &built {
        export(&b.doc, &b.strips, &output.join(&b.name), opts)?;
    }
    if let Some(png) = &grid_png {
        write_atomic(&output.join(GRID_FILE), png)?;
    }
    let manifest = json!({
        "schema": 1,
        "tool": format!("kilnlight {}", env!("CARGO_PKG_VERSION")),
        "unlit": UNLIT_DIR,
        "variants": built[1..]
            .iter()
            .map(|b| json!({ "name": b.name, "dir": b.name, "source": b.source }))
            .collect::<Vec<_>>(),
        "grid": grid.then_some(GRID_FILE),
        "scale": opts.scale,
    });
    let mut text =
        serde_json::to_string_pretty(&manifest).expect("manifest is always serialisable");
    text.push('\n');
    write_atomic(&output.join(VARIANTS_MANIFEST), text.as_bytes())?;

    let mut out = summary("export", output, &base);
    out["variants"] = json!(names);
    out["grid"] = json!(grid.then_some(GRID_FILE));
    out["manifest"] = json!(VARIANTS_MANIFEST);
    Ok(out)
}

/// Frame 0 of every variant (unlit first, then presets), labelled, with the source palette's swatches underneath,
/// scaled by `opts.scale`.
fn grid_image(
    base: &Document,
    built: &[Built],
    opts: &ExportOptions,
) -> Result<PixelBuffer, CliError> {
    let mut tiles = Vec::new();
    for b in built {
        let visible: Vec<_> = b
            .doc
            .layers
            .iter()
            .zip(&b.strips)
            .filter(|(l, _)| l.visible)
            .map(|(l, s)| (s, l.opacity))
            .collect();
        let flat = flatten(b.doc.strip_width(), b.doc.height, &visible)?;
        tiles.push((b.name.clone(), crop_frame(&flat, b.doc.width, 0)?));
    }
    let columns = if opts.columns == 0 {
        (1..=tiles.len() as u32)
            .find(|c| c * c >= tiles.len() as u32)
            .unwrap_or(1)
    } else {
        opts.columns
    };
    let image = with_swatch_bar(&label_grid(&tiles, columns)?, &base.palette)?;
    let image = scale(&image, opts.scale)?;
    if image.width() > MAX_SIDE || image.height() > MAX_SIDE {
        return Err(IoError::ImageTooLarge {
            width: image.width(),
            height: image.height(),
        }
        .into());
    }
    Ok(image)
}
