//! Command functions behind the `kilnlight` binary. Each returns the JSON object `kilnlight --json` prints, so the
//! binary, tests and other adapters share one implementation. Files and arguments are the trust boundary here.

use kilnlight_core::document::Document;
use kilnlight_core::error::Error as CoreError;
use kilnlight_core::ops::{Op, apply};
use kilnlight_core::palette::Palette;
use kilnlight_io::aseprite::{MAX_IMPORT_BYTES, read_aseprite};
use kilnlight_io::error::Error as IoError;
use kilnlight_io::export::{ExportOptions, export};
use kilnlight_io::palette_formats::{PaletteFormat, parse_palette};
use kilnlight_io::png::decode_png;
use kilnlight_io::project::{load_project, save_project};
use kilnlight_light::render::render_lit;
use kilnlight_lint::lint::{lint, lint_document};
use kilnlight_lint::report::LintReport;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const USAGE: &str = "\
usage: kilnlight [--json] <command> [options]

commands:
  import-aseprite --in <file.aseprite> --out <dir>
  import-png      --in <file.png> [--palette <file.gpl|.hex|.json>] --out <dir>
  op              --project <dir> --json-op '<{\"type\":...,\"params\":{...}}>'
  op              --project <dir> --ops-file <ops.json>   (a JSON array of ops; all or nothing)
  light           --project <dir> --out <dir>
  export          --project <dir> --out <dir> [--lit] [--scale 1..16] [--columns N]
                  [--palette gpl|hex|json]...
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
            let o = Opts::parse(rest, &["--in", "--out"], &[])?;
            import_aseprite(o.path("--in")?, o.path("--out")?)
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
        "light" => {
            let o = Opts::parse(rest, &["--project", "--out"], &[])?;
            light_project(o.path("--project")?, o.path("--out")?)
        }
        "export" => {
            let o = Opts::parse(
                rest,
                &["--project", "--out", "--scale", "--columns", "--palette"],
                &["--lit"],
            )?;
            let palettes = o
                .all("--palette")
                .iter()
                .map(|p| palette_format(p))
                .collect::<Result<_, _>>()?;
            let opts = ExportOptions {
                scale: o.number("--scale")?.unwrap_or(1),
                columns: o.number("--columns")?.unwrap_or(0),
                palettes,
            };
            export_project(
                o.path("--project")?,
                o.path("--out")?,
                o.flag("--lit"),
                &opts,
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

/// Imports an Aseprite file as a new project in `output`.
pub fn import_aseprite(input: &Path, output: &Path) -> Result<Value, CliError> {
    let doc = read_aseprite(&read_file(input)?)?;
    save_project(&doc, output)?;
    Ok(summary("import-aseprite", output, &doc))
}

/// Imports a PNG as a one-frame project with one layer named `image`; `palette` (by extension) becomes the
/// document palette.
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
pub fn light_project(project: &Path, output: &Path) -> Result<Value, CliError> {
    let opts = ExportOptions {
        scale: 1,
        columns: 0,
        palettes: Vec::new(),
    };
    exported("light", project, output, true, &opts)
}

/// Exports source (`lit = false`) or lit strips with `opts`. Refuses an `output` that holds a project, so source
/// layer PNGs are never overwritten.
pub fn export_project(
    project: &Path,
    output: &Path,
    lit: bool,
    opts: &ExportOptions,
) -> Result<Value, CliError> {
    exported("export", project, output, lit, opts)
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
    }))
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

/// Reads a palette file; the format comes from its extension.
pub fn read_palette(path: &Path) -> Result<Palette, CliError> {
    let format = PaletteFormat::from_path(path)?;
    Ok(parse_palette(
        &String::from_utf8_lossy(&read_file(path)?),
        format,
    )?)
}

fn exported(
    command: &str,
    project: &Path,
    output: &Path,
    lit: bool,
    opts: &ExportOptions,
) -> Result<Value, CliError> {
    let project_root = canonicalize_existing_ancestors(project)?;
    let output_path = canonicalize_existing_ancestors(output)?;
    if output_path == project_root || output_path.starts_with(&project_root) {
        return Err(CliError::new(
            "E_OUTPUT_IS_PROJECT",
            format!("{} is inside the project", output.display()),
            "choose an output folder outside the project directory",
        ));
    }
    let doc = load_project(project)?;
    let strips = if lit {
        render_lit(&doc)
    } else {
        doc.layers.iter().map(|l| l.pixels.clone()).collect()
    };
    export(&doc, &strips, output, opts)?;
    Ok(summary(command, output, &doc))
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
    let err = |reason: String| IoError::Read {
        path: path.to_path_buf(),
        reason,
    };
    let len = fs::metadata(path).map_err(|e| err(e.to_string()))?.len();
    if len > MAX_IMPORT_BYTES as u64 {
        return Err(err(format!(
            "file is {len} bytes; the limit is {MAX_IMPORT_BYTES}"
        ))
        .into());
    }
    Ok(fs::read(path).map_err(|e| err(e.to_string()))?)
}

fn summary(command: &str, output: &Path, doc: &Document) -> Value {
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
