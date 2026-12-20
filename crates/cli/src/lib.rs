//! Command functions behind the `kilnlight` binary. Each returns the JSON object `kilnlight --json` prints, so the
//! binary, tests and other adapters share one implementation. Files and arguments are the trust boundary here.

use kilnlight_core::compose::NormalY;
use kilnlight_core::document::Document;
use kilnlight_core::error::Error as CoreError;
use kilnlight_core::lights::{Dither, LightingPreset, SnapMode};
use kilnlight_core::ops::{Op, apply};
use kilnlight_core::palette::Palette;
use kilnlight_io::aseprite::{AseOptions, MAX_IMPORT_BYTES, read_aseprite_with};
use kilnlight_io::error::Error as IoError;
use kilnlight_io::export::{ExportOptions, NormalSheets, export_with_normals};
use kilnlight_io::normals::normal_edits_for;
use kilnlight_io::palette_formats::{MAX_PALETTE_BYTES, PaletteFormat, parse_palette};
use kilnlight_io::png::decode_png;
use kilnlight_io::project::{load_project, save_project};
use kilnlight_light::presets::{all_names, op_to_apply};
use kilnlight_light::render::{normal_strips, render_lit_with_effects};
use kilnlight_lint::lint::{lint, lint_document};
use kilnlight_lint::report::LintReport;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub mod variants;
use variants::{export_variants, normalize_names};

pub const USAGE: &str = "\
usage: kilnlight [--json] <command> [options]

commands:
  import-aseprite --in <file.aseprite> --out <dir> [--auto-normal-layers]
  import-png      --in <file.png> [--palette <file.gpl|.hex|.json>] --out <dir>
  normals set     --project <dir> --layer <name> --file <normals.png>
  normals clear   --project <dir> --layer <name>
  palette import  --project <dir> --file <palette.gpl|.hex|.json>   (Lospec JSON download works; local file only)
  op              --project <dir> --json-op '<{\"type\":...,\"params\":{...}}>'
  op              --project <dir> --ops-file <ops.json>   (a JSON array of ops; all or nothing)
  preset list     --project <dir>
  preset set      --project <dir> --name <n> (--from-current | --json <file>)
  preset apply    --project <dir> --name <n>
  preset delete   --project <dir> --name <n>
  light           --project <dir> --out <dir> [--preset <n>] [--snap rgb|oklab|ramp] [--dither none|bayer2|bayer4] [--effects on|off]
  export          --project <dir> --out <dir> [--lit [--preset <n>] [--snap rgb|oklab|ramp] [--dither none|bayer2|bayer4] [--effects on|off]]
                  [--scale 1..16] [--columns N] [--palette gpl|hex|json]...
                  [--padding 0..16 [--extrude]] [--normals [--normal-y up|down]]
  export          --project <dir> --out <dir> --variants all|<name>[,<name>...] [--variant-grid] [--effects on|off]
                  [--scale 1..16] [--columns N] [--palette gpl|hex|json]...
  lint            --project <dir>
  inspect         --project <dir>
  lint            --png <file.png> [--frame-width N] [--palette <file.gpl|.hex|.json>]

--json prints one JSON object on stdout.
Exit codes: 0 ok, 1 failed, 2 bad arguments or op JSON, 3 lint ran and an error-severity check failed.
Operations: schemas/op.v1.schema.json. Export files: docs/EXPORT.md.";

/// A failure with a stable code, a message and what to do next. Same shape as io and core errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliError {
    pub code: String,
    pub message: String,
    pub hint: String,
}

impl CliError {
    pub fn new(code: &str, message: impl Into<String>, hint: &str) -> CliError {
        CliError {
            code: code.into(),
            message: message.into(),
            hint: hint.into(),
        }
    }

    pub fn usage(message: impl Into<String>) -> CliError {
        CliError::new(
            "E_CLI_USAGE",
            message,
            "run `kilnlight --help` for the command syntax",
        )
    }

    /// `2` for bad arguments or op JSON (fix the call), `1` for everything else.
    pub fn exit_code(&self) -> u8 {
        match self.code.as_str() {
            "E_CLI_USAGE" | "E_BAD_OP" => 2,
            _ => 1,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({ "ok": false, "error": { "code": self.code, "message": self.message, "hint": self.hint } })
    }
}

impl From<IoError> for CliError {
    fn from(e: IoError) -> CliError {
        CliError::new(e.code(), e.to_string(), e.hint())
    }
}

impl From<CoreError> for CliError {
    fn from(e: CoreError) -> CliError {
        CliError::new(e.code(), e.to_string(), e.hint())
    }
}

/// Runs one command line (without the program name and without `--json`).
///
/// ```
/// let v = kilnlight_cli::run(&["--version".to_string()]).unwrap();
/// assert_eq!(v["command"], "version");
/// assert_eq!(kilnlight_cli::run(&[]).unwrap_err().code, "E_CLI_USAGE");
/// ```
pub fn run(args: &[String]) -> Result<Value, CliError> {
    let Some((command, rest)) = args.split_first() else {
        return Err(CliError::usage("missing command"));
    };
    match command.as_str() {
        "--help" | "-h" | "help" => Ok(json!({ "ok": true, "command": "help", "usage": USAGE })),
        "--version" | "-V" => {
            Ok(json!({ "ok": true, "command": "version", "version": env!("CARGO_PKG_VERSION") }))
        }
        "import-aseprite" => {
            let o = Opts::parse(rest, &["--in", "--out"], &["--auto-normal-layers"])?;
            import_aseprite(
                o.path("--in")?,
                o.path("--out")?,
                o.flag("--auto-normal-layers"),
            )
        }
        "import-png" => {
            let o = Opts::parse(rest, &["--in", "--palette", "--out"], &[])?;
            import_png(
                o.path("--in")?,
                o.get("--palette")?.map(Path::new),
                o.path("--out")?,
            )
        }
        "op" => {
            let o = Opts::parse(rest, &["--project", "--json-op", "--ops-file"], &[])?;
            match (o.get("--json-op")?, o.get("--ops-file")?) {
                (Some(op), None) => apply_operation(o.path("--project")?, op),
                (None, Some(file)) => {
                    let ops = String::from_utf8_lossy(&read_file(Path::new(file))?).into_owned();
                    apply_operations(o.path("--project")?, &ops)
                }
                _ => Err(CliError::usage(
                    "give exactly one of --json-op or --ops-file",
                )),
            }
        }
        "normals" => {
            let Some((sub, rest)) = rest.split_first() else {
                return Err(CliError::usage("normals needs `set` or `clear`"));
            };
            let o = Opts::parse(rest, &["--project", "--layer", "--file"], &[])?;
            match sub.as_str() {
                "set" => normals_set(o.path("--project")?, o.need("--layer")?, o.path("--file")?),
                "clear" if o.get("--file")?.is_none() => {
                    normals_clear(o.path("--project")?, o.need("--layer")?)
                }
                "clear" => Err(CliError::usage("normals clear takes no --file")),
                other => Err(CliError::usage(format!(
                    "unknown normals command {other:?}"
                ))),
            }
        }
        "palette" => {
            let Some((sub, rest)) = rest.split_first() else {
                return Err(CliError::usage("palette needs `import`"));
            };
            let o = Opts::parse(rest, &["--project", "--file"], &[])?;
            match sub.as_str() {
                "import" => palette_import(o.path("--project")?, o.path("--file")?),
                other => Err(CliError::usage(format!(
                    "unknown palette command {other:?}"
                ))),
            }
        }
        "light" => {
            let o = Opts::parse(
                rest,
                &[
                    "--project",
                    "--out",
                    "--preset",
                    "--snap",
                    "--dither",
                    "--effects",
                ],
                &[],
            )?;
            let ov = LightOverrides::parse(&o)?;
            light_project_with(o.path("--project")?, o.path("--out")?, &ov)
        }
        "preset" => {
            let Some((sub, rest)) = rest.split_first() else {
                return Err(CliError::usage(
                    "preset needs `list`, `set`, `apply` or `delete`",
                ));
            };
            let o = Opts::parse(
                rest,
                &["--project", "--name", "--json"],
                &["--from-current"],
            )?;
            let project = o.path("--project")?;
            let only_project = o.get("--name")?.is_none()
                && o.get("--json")?.is_none()
                && !o.flag("--from-current");
            match sub.as_str() {
                "list" if only_project => preset_list(project),
                "list" => Err(CliError::usage("preset list takes only --project")),
                "set" => preset_set(
                    project,
                    o.need("--name")?,
                    o.flag("--from-current"),
                    o.get("--json")?.map(Path::new),
                ),
                "apply" if o.get("--json")?.is_none() && !o.flag("--from-current") => {
                    preset_apply(project, o.need("--name")?)
                }
                "delete" if o.get("--json")?.is_none() && !o.flag("--from-current") => {
                    preset_delete(project, o.need("--name")?)
                }
                "apply" | "delete" => Err(CliError::usage(format!(
                    "preset {sub} takes only --project and --name"
                ))),
                other => Err(CliError::usage(format!("unknown preset command {other:?}"))),
            }
        }
        "export" => {
            let o = Opts::parse(
                rest,
                &[
                    "--project",
                    "--out",
                    "--scale",
                    "--columns",
                    "--palette",
                    "--preset",
                    "--snap",
                    "--dither",
                    "--variants",
                    "--normal-y",
                    "--padding",
                    "--effects",
                ],
                &["--lit", "--variant-grid", "--normals", "--extrude"],
            )?;
            let ov = LightOverrides::parse(&o)?;
            let variants = o.get("--variants")?;
            if variants.is_some()
                && (o.flag("--lit")
                    || ov.preset.is_some()
                    || ov.snap.is_some()
                    || ov.dither.is_some())
            {
                return Err(CliError::usage(
                    "--variants cannot be combined with --lit, --preset, --snap or --dither",
                ));
            }
            if variants.is_some()
                && (o.flag("--normals")
                    || o.flag("--extrude")
                    || o.get("--normal-y")?.is_some()
                    || o.get("--padding")?.is_some())
            {
                return Err(CliError::usage(
                    "--variants cannot be combined with --normals, --normal-y, --padding or --extrude",
                ));
            }
            if variants.is_none() && o.flag("--variant-grid") {
                return Err(CliError::usage("--variant-grid needs --variants"));
            }
            if variants.is_none()
                && !o.flag("--lit")
                && (ov.preset.is_some()
                    || ov.snap.is_some()
                    || ov.dither.is_some()
                    || ov.effects.is_some())
            {
                return Err(CliError::usage(
                    "--preset, --snap, --dither and --effects need --lit",
                ));
            }
            let palettes = o
                .all("--palette")
                .iter()
                .map(|p| palette_format(p))
                .collect::<Result<_, _>>()?;
            let padding = o.number("--padding")?.unwrap_or(0);
            let normals = engine_options(
                o.flag("--normals"),
                o.get("--normal-y")?,
                padding,
                o.flag("--extrude"),
            )?;
            let opts = ExportOptions {
                scale: o.number("--scale")?.unwrap_or(1),
                columns: o.number("--columns")?.unwrap_or(0),
                palettes,
                padding,
                extrude: o.flag("--extrude"),
            };
            if let Some(list) = variants {
                let raw: Vec<String> = list.split(',').map(str::to_string).collect();
                return export_variants(
                    o.path("--project")?,
                    o.path("--out")?,
                    &normalize_names(&raw)?,
                    o.flag("--variant-grid"),
                    &opts,
                    ov.effects.unwrap_or(true),
                );
            }
            export_project_full(
                o.path("--project")?,
                o.path("--out")?,
                o.flag("--lit"),
                &opts,
                &ov,
                normals,
            )
        }
        "lint" => {
            let o = Opts::parse(
                rest,
                &["--project", "--png", "--frame-width", "--palette"],
                &[],
            )?;
            let png_only = o.get("--frame-width")?.is_some() || o.get("--palette")?.is_some();
            match (o.get("--project")?, o.get("--png")?) {
                (Some(project), None) if !png_only => lint_project(Path::new(project)),
                (None, Some(png)) => lint_png(
                    Path::new(png),
                    o.number("--frame-width")?,
                    o.get("--palette")?.map(Path::new),
                ),
                _ => Err(CliError::usage(
                    "give exactly one of --project or --png; --frame-width and --palette need --png",
                )),
            }
        }
        "inspect" => {
            let o = Opts::parse(rest, &["--project"], &[])?;
            inspect_project(o.path("--project")?)
        }
        other => Err(CliError::usage(format!("unknown command {other:?}"))),
    }
}

/// Imports an Aseprite file as a new project in `output`. With `auto_normal_layers`, a layer named `<name>_normal`
/// becomes the authored normals of layer `<name>` instead of a visible layer.
pub fn import_aseprite(
    input: &Path,
    output: &Path,
    auto_normal_layers: bool,
) -> Result<Value, CliError> {
    let doc = read_aseprite_with(&read_file(input)?, &AseOptions { auto_normal_layers })?;
    save_project(&doc, output)?;
    Ok(summary("import-aseprite", output, &doc))
}

/// Attaches the PNG strip `file` as the authored normals of `layer` and saves. The PNG must be exactly the size of
/// the project's strip (`E_SIZE_MISMATCH`); a PNG with no opaque pixel is `E_INVALID_DOCUMENT`. Result is the
/// usual summary plus `action`, `layer` and `normal_pixels` (number of normal pixels). On error nothing is written.
pub fn normals_set(project: &Path, layer: &str, file: &Path) -> Result<Value, CliError> {
    let doc = load_project(project)?;
    doc.layer_index(layer)?;
    let edits = normal_edits_for(&doc, &read_file(file)?).map_err(|e| {
        let e = CliError::from(e);
        if e.code != "E_SIZE_MISMATCH" {
            return e;
        }
        CliError::new(
            &e.code,
            format!(
                "the normal PNG must be {}x{} px (frame width {} x {} frames); {}",
                doc.strip_width(),
                doc.height,
                doc.width,
                doc.frames.len(),
                e.message
            ),
            "export a normal strip with the same frame count and frame size as the layer strips",
        )
    })?;
    let count = edits.len();
    let op = Op::SetLayerNormals {
        layer: layer.into(),
        normals: edits,
    };
    let doc = apply(&doc, &op)?;
    save_project(&doc, project)?;
    let mut out = summary("normals", project, &doc);
    out["action"] = json!("set");
    out["layer"] = json!(layer);
    out["normal_pixels"] = json!(count);
    Ok(out)
}

/// Removes the authored normals of `layer` (they are derived from its silhouette again) and saves. A layer
/// without normals is not an error. The old `*_normal.png` file stays on disk; the manifest no longer names it.
pub fn normals_clear(project: &Path, layer: &str) -> Result<Value, CliError> {
    let doc = apply(
        &load_project(project)?,
        &Op::ClearLayerNormals {
            layer: layer.into(),
        },
    )?;
    save_project(&doc, project)?;
    let mut out = summary("normals", project, &doc);
    out["action"] = json!("clear");
    out["layer"] = json!(layer);
    Ok(out)
}

/// Replaces the project palette with the colours of the local palette `file` (`.json`, `.gpl` or `.hex`, chosen
/// by extension; a Lospec JSON download is a `.json`) and saves. Files over 1 MiB, more than 256 colours,
/// a bad colour, or no colours at all fail and leave the project untouched. Result is the usual summary plus
/// `action` (`"import"`) and `colors` (the new count). Pixels do not change. No network access.
pub fn palette_import(project: &Path, file: &Path) -> Result<Value, CliError> {
    let palette = read_palette(file)?;
    let count = palette.colors().len();
    if count == 0 {
        return Err(CliError::new(
            "E_PALETTE_PARSE",
            format!("{} contains no colours", file.display()),
            "use a palette file with at least one colour",
        ));
    }
    let doc = apply(&load_project(project)?, &Op::SetPalette { colors: palette })?;
    save_project(&doc, project)?;
    let mut out = summary("palette", project, &doc);
    out["action"] = json!("import");
    out["colors"] = json!(count);
    Ok(out)
}

/// Imports a PNG as a one-frame project with one layer named `image`; `palette` (by extension) becomes the
/// document palette.
/// Lists document presets and built-ins: `presets: [{"name", "source": "document"|"builtin"}]`, sorted by name.
/// A document preset shadows a built-in of the same name. Never writes.
pub fn preset_list(project: &Path) -> Result<Value, CliError> {
    let doc = load_project(project)?;
    let presets: Vec<Value> = all_names(&doc)
        .into_iter()
        .map(|n| {
            let source = if doc.presets.contains_key(&n) {
                "document"
            } else {
                "builtin"
            };
            json!({ "name": n, "source": source })
        })
        .collect();
    let mut out = summary("preset", project, &doc);
    out["action"] = json!("list");
    out["presets"] = json!(presets);
    Ok(out)
}

/// Stores a preset and saves: the document's current lights (`from_current`) or a `LightingPreset` JSON file.
/// Exactly one source is required. Replaces a preset of the same name.
pub fn preset_set(
    project: &Path,
    name: &str,
    from_current: bool,
    file: Option<&Path>,
) -> Result<Value, CliError> {
    let doc = load_project(project)?;
    let preset = match (from_current, file) {
        (true, None) => LightingPreset {
            lights: doc.lights.clone(),
            palette: None,
            ramps: None,
        },
        (false, Some(f)) => serde_json::from_slice(&read_file(f)?).map_err(|e| {
            CliError::new(
                "E_BAD_OP",
                format!("invalid preset JSON: {e}"),
                "match LightingPreset in schemas/op.v1.schema.json",
            )
        })?,
        _ => {
            return Err(CliError::usage(
                "give exactly one of --from-current or --json",
            ));
        }
    };
    preset_op(
        project,
        doc,
        "set",
        name,
        Op::SetPreset {
            name: name.into(),
            preset,
        },
    )
}

/// Applies preset `name` (document preset, else built-in) to the project's lights and saves.
pub fn preset_apply(project: &Path, name: &str) -> Result<Value, CliError> {
    let doc = load_project(project)?;
    let op = op_to_apply(&doc, name)?;
    preset_op(project, doc, "apply", name, op)
}

/// Removes a document preset and saves. Built-ins are not in the document: `E_PRESET_NOT_FOUND`.
pub fn preset_delete(project: &Path, name: &str) -> Result<Value, CliError> {
    let doc = load_project(project)?;
    preset_op(
        project,
        doc,
        "delete",
        name,
        Op::DeletePreset { name: name.into() },
    )
}

fn preset_op(
    project: &Path,
    doc: Document,
    action: &str,
    name: &str,
    op: Op,
) -> Result<Value, CliError> {
    let doc = apply(&doc, &op)?;
    save_project(&doc, project)?;
    let mut out = summary("preset", project, &doc);
    out["action"] = json!(action);
    out["name"] = json!(name);
    Ok(out)
}

pub fn import_png(input: &Path, palette: Option<&Path>, output: &Path) -> Result<Value, CliError> {
    let pixels = decode_png(&read_file(input)?)?;
    let blank = Document::new(pixels.width(), pixels.height())?;
    let mut doc = apply(
        &blank,
        &Op::AddLayer {
            name: "image".into(),
            index: None,
        },
    )?;
    doc.layers[0].pixels = pixels;
    if let Some(path) = palette {
        doc.palette = read_palette(path)?;
    }
    save_project(&doc, output)?;
    Ok(summary("import-png", output, &doc))
}

/// Applies one typed operation (`{"type": ..., "params": {...}}`) and saves the project. Unknown fields are
/// rejected (`E_BAD_OP`); parse or apply failures leave the project untouched.
pub fn apply_operation(project: &Path, json_op: &str) -> Result<Value, CliError> {
    let op: Op = serde_json::from_str(json_op).map_err(|e| {
        CliError::new(
            "E_BAD_OP",
            format!("invalid operation JSON: {e}"),
            "match schemas/op.v1.schema.json",
        )
    })?;
    let doc = apply(&load_project(project)?, &op)?;
    save_project(&doc, project)?;
    let mut out = summary("op", project, &doc);
    out["type"] = json!(op_type(&op));
    Ok(out)
}

/// Applies a JSON array of operations in order and saves once. All or nothing: if any op fails, the error names
/// its index and the project is left untouched.
pub fn apply_operations(project: &Path, ops_json: &str) -> Result<Value, CliError> {
    let ops: Vec<Op> = serde_json::from_str(ops_json).map_err(|e| {
        CliError::new(
            "E_BAD_OP",
            format!("invalid operations file: {e}"),
            "give a JSON array of ops matching schemas/op.v1.schema.json",
        )
    })?;
    let mut doc = load_project(project)?;
    for (i, op) in ops.iter().enumerate() {
        doc = apply(&doc, op).map_err(|e| {
            let e = CliError::from(e);
            CliError::new(&e.code, format!("op {i}: {}", e.message), &e.hint)
        })?;
    }
    save_project(&doc, project)?;
    let mut out = summary("op", project, &doc);
    out["applied"] = json!(ops.len());
    Ok(out)
}

/// Writes the lit frames as an unscaled export (one strip, no palettes) to `output`. Never changes the project.
/// In-memory lighting overrides for one `light`/`export --lit` run. The project on disk is never written.
/// Order: preset first, then `snap` and `dither`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LightOverrides {
    pub preset: Option<String>,
    pub snap: Option<SnapMode>,
    pub dither: Option<Dither>,
    pub effects: Option<bool>,
}

impl LightOverrides {
    fn parse(o: &Opts) -> Result<LightOverrides, CliError> {
        let snap = o.get("--snap")?.map(|v| match v {
            "rgb" => Ok(SnapMode::Rgb),
            "oklab" => Ok(SnapMode::Oklab),
            "ramp" => Ok(SnapMode::Ramp),
            _ => Err(CliError::usage(format!(
                "--snap must be rgb, oklab or ramp, got {v:?}"
            ))),
        });
        let dither = o.get("--dither")?.map(|v| match v {
            "none" => Ok(Dither::None),
            "bayer2" => Ok(Dither::Bayer2),
            "bayer4" => Ok(Dither::Bayer4),
            _ => Err(CliError::usage(format!(
                "--dither must be none, bayer2 or bayer4, got {v:?}"
            ))),
        });
        let effects = o.get("--effects")?.map(|v| match v {
            "on" => Ok(true),
            "off" => Ok(false),
            other => Err(CliError::usage(format!(
                "--effects must be on or off, got {other:?}"
            ))),
        });
        Ok(LightOverrides {
            preset: o.get("--preset")?.map(str::to_string),
            snap: snap.transpose()?,
            dither: dither.transpose()?,
            effects: effects.transpose()?,
        })
    }

    fn apply_to(&self, mut doc: Document) -> Result<Document, CliError> {
        if let Some(name) = &self.preset {
            let op = op_to_apply(&doc, name)?;
            doc = apply(&doc, &op)?;
        }
        if let Some(snap) = self.snap {
            doc.lights.snap = snap;
        }
        if let Some(dither) = self.dither {
            doc.lights.dither = dither;
        }
        Ok(doc)
    }
}

pub fn light_project(project: &Path, output: &Path) -> Result<Value, CliError> {
    light_project_with(project, output, &LightOverrides::default())
}

/// As [`light_project`], with in-memory lighting overrides (`--preset`, `--snap`, `--dither`, `--effects`).
pub fn light_project_with(
    project: &Path,
    output: &Path,
    ov: &LightOverrides,
) -> Result<Value, CliError> {
    exported(
        "light",
        project,
        output,
        true,
        &ExportOptions::default(),
        ov,
        None,
    )
}

/// Exports source (`lit = false`) or lit strips with `opts`. Refuses an `output` that holds a project, so source
/// layer PNGs are never overwritten.
pub fn export_project(
    project: &Path,
    output: &Path,
    lit: bool,
    opts: &ExportOptions,
) -> Result<Value, CliError> {
    export_project_with(project, output, lit, opts, &LightOverrides::default())
}

/// As [`export_project`]; the overrides apply only when `lit` is true.
pub fn export_project_with(
    project: &Path,
    output: &Path,
    lit: bool,
    opts: &ExportOptions,
    ov: &LightOverrides,
) -> Result<Value, CliError> {
    exported("export", project, output, lit, opts, ov, None)
}

/// As [`export_project_with`]; with `normals`, also writes `normals.png` and `normals/<layer>.png` (green pointing
/// as chosen) and adds `"normals": "normals.png"` to the result. Normals do not depend on lighting.
pub fn export_project_full(
    project: &Path,
    output: &Path,
    lit: bool,
    opts: &ExportOptions,
    ov: &LightOverrides,
    normals: Option<NormalY>,
) -> Result<Value, CliError> {
    exported("export", project, output, lit, opts, ov, normals)
}

/// Lints the visible layers of a project, flattened with their opacity, against its palette. Never writes.
pub fn lint_project(project: &Path) -> Result<Value, CliError> {
    Ok(lint_result(&lint_document(&load_project(project)?)?))
}

/// Lints a PNG strip of frames `frame_width` wide (default: the whole image is one frame). Never writes.
pub fn lint_png(
    input: &Path,
    frame_width: Option<u32>,
    palette: Option<&Path>,
) -> Result<Value, CliError> {
    let strip = decode_png(&read_file(input)?)?;
    let palette = palette.map(read_palette).transpose()?;
    let report = lint(
        &strip,
        frame_width.unwrap_or(strip.width()),
        palette.as_ref(),
    )?;
    Ok(lint_result(&report))
}

/// Read-only summary of a project for agents: sizes, frames, layers (no pixels or file paths), tags, palette and
/// lights, in the document's own JSON forms. Never writes.
pub fn inspect_project(project: &Path) -> Result<Value, CliError> {
    let doc = load_project(project)?;
    let layers: Vec<Value> = doc
        .layers
        .iter()
        .map(|l| {
            json!({
                "name": l.name,
                "visible": l.visible,
                "opacity": l.opacity,
                "has_normals": l.normals.is_some(),
            })
        })
        .collect();
    Ok(json!({
        "ok": true,
        "command": "inspect",
        "width": doc.width,
        "height": doc.height,
        "frames": doc.frames,
        "layers": layers,
        "tags": doc.tags,
        "palette": doc.palette,
        "lights": doc.lights,
        "presets": doc.presets.keys().collect::<Vec<_>>(),
    }))
}

/// Validates the engine-export flags and returns the normal-sheet choice: `None` without `normals`, else the green
/// direction (`"up"` by default). Extrusion without padding, or `normal_y` without `normals`, is `E_CLI_USAGE`.
pub fn engine_options(
    normals: bool,
    normal_y: Option<&str>,
    padding: u32,
    extrude: bool,
) -> Result<Option<NormalY>, CliError> {
    if extrude && padding == 0 {
        return Err(CliError::usage("extrusion needs padding of at least 1"));
    }
    if normal_y.is_some() && !normals {
        return Err(CliError::usage("normal_y needs normals"));
    }
    if !normals {
        return Ok(None);
    }
    match normal_y.unwrap_or("up") {
        "up" => Ok(Some(NormalY::Up)),
        "down" => Ok(Some(NormalY::Down)),
        other => Err(CliError::usage(format!(
            "normal_y must be up or down, got {other:?}"
        ))),
    }
}

/// `gpl`, `hex` or `json`; anything else is `E_UNKNOWN_FORMAT`.
pub fn palette_format(name: &str) -> Result<PaletteFormat, CliError> {
    match name {
        "gpl" => Ok(PaletteFormat::Gpl),
        "hex" => Ok(PaletteFormat::Hex),
        "json" => Ok(PaletteFormat::Json),
        _ => Err(IoError::UnknownFormat(name.into()).into()),
    }
}

/// Reads a palette file (at most 1 MiB); the format comes from its extension.
pub fn read_palette(path: &Path) -> Result<Palette, CliError> {
    let format = PaletteFormat::from_path(path)?;
    Ok(parse_palette(
        &String::from_utf8_lossy(&read_file_capped(path, MAX_PALETTE_BYTES)?),
        format,
    )?)
}

/// Refuses an `output` that is, or lies inside, the project folder, so source layer PNGs are never overwritten.
pub(crate) fn guard_output(project: &Path, output: &Path) -> Result<(), CliError> {
    let project_root = canonicalize_existing_ancestors(project)?;
    let output_path = canonicalize_existing_ancestors(output)?;
    if output_path == project_root || output_path.starts_with(&project_root) {
        return Err(CliError::new(
            "E_OUTPUT_IS_PROJECT",
            format!("{} is inside the project", output.display()),
            "choose an output folder outside the project directory",
        ));
    }
    Ok(())
}

fn exported(
    command: &str,
    project: &Path,
    output: &Path,
    lit: bool,
    opts: &ExportOptions,
    ov: &LightOverrides,
    normals: Option<NormalY>,
) -> Result<Value, CliError> {
    guard_output(project, output)?;
    let mut doc = load_project(project)?;
    if lit {
        doc = ov.apply_to(doc)?;
    }
    let strips = if lit {
        render_lit_with_effects(&doc, ov.effects.unwrap_or(true))
    } else {
        doc.layers.iter().map(|l| l.pixels.clone()).collect()
    };
    // Normals depend on the document only, so they are the same with and without --lit.
    let normal_set = normals.map(|y| normal_strips(&doc, y));
    let sheets = normals
        .zip(normal_set.as_deref())
        .map(|(y, strips)| NormalSheets { strips, y });
    export_with_normals(&doc, &strips, output, opts, sheets)?;
    let mut out = summary(command, output, &doc);
    if normals.is_some() {
        out["normals"] = json!("normals.png");
    }
    Ok(out)
}

fn canonicalize_existing_ancestors(path: &Path) -> Result<PathBuf, CliError> {
    let mut missing = Vec::new();
    let mut ancestor = path;
    loop {
        match fs::canonicalize(ancestor) {
            Ok(mut canonical) => {
                for component in missing.iter().rev() {
                    canonical.push(component);
                }
                return Ok(canonical);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let Some(name) = ancestor.file_name() else {
                    return Err(IoError::Read {
                        path: path.to_path_buf(),
                        reason: error.to_string(),
                    }
                    .into());
                };
                missing.push(name.to_os_string());
                ancestor = ancestor
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
            }
            Err(error) => {
                return Err(IoError::Read {
                    path: ancestor.to_path_buf(),
                    reason: error.to_string(),
                }
                .into());
            }
        }
    }
}

/// Reads a whole input file, refusing anything over [`MAX_IMPORT_BYTES`] before allocating.
fn read_file(path: &Path) -> Result<Vec<u8>, CliError> {
    read_file_capped(path, MAX_IMPORT_BYTES)
}

fn read_file_capped(path: &Path, cap: usize) -> Result<Vec<u8>, CliError> {
    let err = |reason: String| IoError::Read {
        path: path.to_path_buf(),
        reason,
    };
    let len = fs::metadata(path).map_err(|e| err(e.to_string()))?.len();
    if len > cap as u64 {
        return Err(err(format!("file is {len} bytes; the limit is {cap}")).into());
    }
    Ok(fs::read(path).map_err(|e| err(e.to_string()))?)
}

pub(crate) fn summary(command: &str, output: &Path, doc: &Document) -> Value {
    json!({
        "ok": true,
        "command": command,
        "output": output.display().to_string(),
        "width": doc.width,
        "height": doc.height,
        "frame_count": doc.frames.len(),
        "layer_count": doc.layers.len(),
    })
}

/// `ok` means the command ran; `passed` is the report's verdict.
fn lint_result(report: &LintReport) -> Value {
    json!({
        "ok": true,
        "command": "lint",
        "passed": report.summary.ok,
        "report": report,
    })
}

fn op_type(op: &Op) -> Value {
    serde_json::to_value(op).expect("ops always serialise")["type"].take()
}

/// `--name value` options and bare `--flag`s of one command; anything else is `E_CLI_USAGE`.
struct Opts {
    values: BTreeMap<String, Vec<String>>,
    flags: Vec<String>,
}

impl Opts {
    fn parse(args: &[String], valued: &[&str], flags: &[&str]) -> Result<Opts, CliError> {
        let mut opts = Opts {
            values: BTreeMap::new(),
            flags: Vec::new(),
        };
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            if flags.contains(&arg.as_str()) {
                opts.flags.push(arg.clone());
            } else if valued.contains(&arg.as_str()) {
                let value = it
                    .next()
                    .ok_or_else(|| CliError::usage(format!("{arg} needs a value")))?;
                opts.values
                    .entry(arg.clone())
                    .or_default()
                    .push(value.clone());
            } else {
                return Err(CliError::usage(format!("unknown argument {arg:?}")));
            }
        }
        Ok(opts)
    }

    fn get(&self, name: &str) -> Result<Option<&str>, CliError> {
        match self.values.get(name).map(Vec::as_slice) {
            None => Ok(None),
            Some([one]) => Ok(Some(one)),
            Some(_) => Err(CliError::usage(format!("{name} is given more than once"))),
        }
    }

    fn need(&self, name: &str) -> Result<&str, CliError> {
        self.get(name)?
            .ok_or_else(|| CliError::usage(format!("missing {name}")))
    }

    fn path(&self, name: &str) -> Result<&Path, CliError> {
        self.need(name).map(Path::new)
    }

    fn number(&self, name: &str) -> Result<Option<u32>, CliError> {
        self.get(name)?
            .map(|v| {
                v.parse().map_err(|_| {
                    CliError::usage(format!("{name} must be a whole number, got {v:?}"))
                })
            })
            .transpose()
    }

    fn all(&self, name: &str) -> &[String] {
        self.values.get(name).map_or(&[], Vec::as_slice)
    }

    fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }
}
