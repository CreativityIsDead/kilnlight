//! Deterministic staged runner: blueprint → `.kiln` project → preview/export via `kilnlight_cli::run`.

use crate::blueprint::Blueprint;
use crate::build::{build_project_warnings, digest_hex};
use crate::error::StudioError;
use crate::hash::fnv1a64;
use crate::validate::parse_and_validate;
use kilnlight_io::project::{MANIFEST, project_files};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Preview,
    Export,
    All,
}

impl Stage {
    pub fn parse(s: &str) -> Result<Self, StudioError> {
        match s {
            "preview" => Ok(Stage::Preview),
            "export" => Ok(Stage::Export),
            "all" => Ok(Stage::All),
            _ => Err(StudioError::new(
                "E_CLI_USAGE",
                "",
                format!("stage must be preview, export or all, got {s:?}"),
                "pass --stage preview|export|all",
            )),
        }
    }
}

pub struct RunOptions<'a> {
    pub blueprint: &'a Path,
    pub out: &'a Path,
    pub assets: Option<&'a Path>,
    pub stage: Stage,
}

/// Validates, builds when needed, then drives the same code path as the `kilnlight` binary.
///
/// ```
/// use kilnlight_studio::run::Stage;
/// assert_eq!(Stage::parse("all").unwrap(), Stage::All);
/// ```
pub fn run(opts: &RunOptions) -> Result<Value, StudioError> {
    let bytes = fs::read(opts.blueprint).map_err(io_err)?;
    let bp = parse_and_validate(&bytes).map_err(|e| e.into_iter().next().unwrap())?;
    let digest = blueprint_digest(&bp);
    let project = opts.out.join("project");
    let mut steps = Vec::new();
    let mut outputs = Vec::new();

    match opts.stage {
        Stage::Preview | Stage::All => {
            refuse_foreign_out(opts.out)?;
            fs::create_dir_all(opts.out).map_err(io_err)?;
            build_into(&bp, opts.assets, &project, &mut steps)?;
            verify_presets(&bp, &project, opts.out, &mut steps)?;
            preview(&bp, &project, opts.out, &mut steps, &mut outputs)?;
        }
        Stage::Export => {
            require_matching_preview(opts.out, digest)?;
        }
    }
    if matches!(opts.stage, Stage::Export | Stage::All) {
        if opts.stage == Stage::Export {
            verify_presets(&bp, &project, opts.out, &mut steps)?;
        }
        export_all(&bp, &project, opts.out, &mut steps, &mut outputs)?;
    }

    let lint = last_lint(&steps);
    let log = json!({
        "blueprint_digest": format!("{digest:016x}"),
        "steps": steps,
        "lint": lint,
        "outputs": outputs,
    });
    write_json(&opts.out.join("run-log.json"), &log)?;
    let errors = lint["errors"].as_u64().unwrap_or(0);
    Ok(json!({
        "ok": true,
        "passed": errors == 0,
        "command": "run",
        "stage": match opts.stage {
            Stage::Preview => "preview",
            Stage::Export => "export",
            Stage::All => "all",
        },
        "output": opts.out.display().to_string(),
        "lint": lint,
        "outputs": outputs,
        "log": log,
    }))
}

pub fn blueprint_digest(bp: &Blueprint) -> u64 {
    let bytes = serde_json::to_vec(bp).expect("blueprint serialises");
    fnv1a64(&[&bytes])
}

pub fn project_digest(dir: &Path) -> Result<u64, StudioError> {
    let doc = kilnlight_io::project::load_project(dir)
        .map_err(|e| StudioError::new("E_BUILD_IO", "", e.to_string(), "rebuild the project"))?;
    let files = project_files(&doc)
        .map_err(|e| StudioError::new("E_BUILD_IO", "", e.to_string(), "rebuild the document"))?;
    let mut parts: Vec<u8> = Vec::new();
    for (rel, bytes) in files {
        parts.extend(rel.as_bytes());
        parts.extend(fnv1a64(&[&bytes]).to_le_bytes());
    }
    Ok(fnv1a64(&[&parts]))
}

fn build_into(
    bp: &Blueprint,
    assets: Option<&Path>,
    project: &Path,
    steps: &mut Vec<Value>,
) -> Result<(), StudioError> {
    let force = project.join(MANIFEST).is_file();
    let (digest, warnings) = build_project_warnings(bp, assets, project, force)?;
    steps.push(json!({
        "argv": ["studio", "build"],
        "ok": true,
        "summary": {"digest": digest_hex(&digest), "warnings": warnings, "layers": bp.layers.len()},
    }));
    Ok(())
}

fn verify_presets(
    bp: &Blueprint,
    project: &Path,
    out: &Path,
    steps: &mut Vec<Value>,
) -> Result<(), StudioError> {
    let argv = vec![
        "preset".into(),
        "list".into(),
        "--project".into(),
        project.display().to_string(),
    ];
    let result = kiln(&argv)?;
    let names: Vec<String> = result["presets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["name"].as_str().map(str::to_string))
        .collect();
    for name in bp.variants.keys() {
        if !names.iter().any(|n| n == name) {
            return Err(StudioError::new(
                "E_RUN",
                "",
                format!("preset {name:?} missing after build"),
                "rebuild from the blueprint",
            ));
        }
    }
    steps.push(step(out, &argv, true, json!({"presets": names})));
    Ok(())
}

fn preview(
    bp: &Blueprint,
    project: &Path,
    out: &Path,
    steps: &mut Vec<Value>,
    outputs: &mut Vec<String>,
) -> Result<(), StudioError> {
    let preview = out.join("preview");
    let scale = bp.canvas.export_scale.to_string();
    let argv = vec![
        "export".into(),
        "--project".into(),
        project.display().to_string(),
        "--out".into(),
        preview.display().to_string(),
        "--lit".into(),
        "--scale".into(),
        scale,
    ];
    let result = kiln(&argv)?;
    collect_outputs(out, &preview, outputs)?;
    steps.push(step(out, &argv, true, clip_summary(out, &result)));
    lint_step(project, out, steps)?;
    Ok(())
}

fn export_all(
    bp: &Blueprint,
    project: &Path,
    out: &Path,
    steps: &mut Vec<Value>,
    outputs: &mut Vec<String>,
) -> Result<(), StudioError> {
    let export = out.join("export");
    let scale = bp.canvas.export_scale.to_string();
    let argv = vec![
        "export".into(),
        "--project".into(),
        project.display().to_string(),
        "--out".into(),
        export.display().to_string(),
        "--lit".into(),
        "--scale".into(),
        scale.clone(),
        "--palette".into(),
        "gpl".into(),
        "--normals".into(),
    ];
    let result = kiln(&argv)?;
    collect_outputs(out, &export, outputs)?;
    steps.push(step(out, &argv, true, clip_summary(out, &result)));

    let variants = export.join("variants");
    let variant_list = if bp.variants.is_empty() {
        "moonlight,torch,overcast".into()
    } else {
        bp.variants.keys().cloned().collect::<Vec<_>>().join(",")
    };
    let argv = vec![
        "export".into(),
        "--project".into(),
        project.display().to_string(),
        "--out".into(),
        variants.display().to_string(),
        "--variants".into(),
        variant_list,
        "--variant-grid".into(),
        "--scale".into(),
        scale,
    ];
    let result = kiln(&argv)?;
    collect_outputs(out, &variants, outputs)?;
    steps.push(step(out, &argv, true, clip_summary(out, &result)));
    lint_step(project, out, steps)?;
    Ok(())
}

fn lint_step(project: &Path, out: &Path, steps: &mut Vec<Value>) -> Result<(), StudioError> {
    let argv = vec![
        "lint".into(),
        "--project".into(),
        project.display().to_string(),
    ];
    let result = kiln(&argv)?;
    let errors = result["report"]["summary"]["errors"].as_u64().unwrap_or(0);
    let warnings = result["report"]["summary"]["warnings"]
        .as_u64()
        .unwrap_or(0);
    steps.push(step(
        out,
        &argv,
        true,
        json!({"errors": errors, "warnings": warnings, "passed": result["passed"]}),
    ));
    Ok(())
}

fn last_lint(steps: &[Value]) -> Value {
    steps
        .iter()
        .rev()
        .find(|s| {
            s["argv"]
                .as_array()
                .is_some_and(|a| a.first().and_then(|v| v.as_str()) == Some("lint"))
        })
        .map(|s| s["summary"].clone())
        .unwrap_or(json!({"errors": 0, "warnings": 0}))
}

fn require_matching_preview(out: &Path, digest: u64) -> Result<(), StudioError> {
    let log_path = out.join("run-log.json");
    let project = out.join("project");
    if !project.join(MANIFEST).is_file() || !log_path.is_file() {
        return Err(stale("export needs a preview built from this blueprint"));
    }
    let log: Value = serde_json::from_slice(&fs::read(&log_path).map_err(io_err)?)
        .map_err(|e| StudioError::new("E_RUN_STALE", "", e.to_string(), "rerun --stage preview"))?;
    let want = format!("{digest:016x}");
    if log["blueprint_digest"].as_str() != Some(want.as_str()) {
        return Err(stale("blueprint changed since preview"));
    }
    Ok(())
}

fn refuse_foreign_out(out: &Path) -> Result<(), StudioError> {
    if !out.exists() {
        return Ok(());
    }
    let nonempty = fs::read_dir(out)
        .map(|mut d| d.next().is_some())
        .unwrap_or(true);
    if !nonempty
        || out.join("run-log.json").is_file()
        || out.join("project").join(MANIFEST).is_file()
    {
        return Ok(());
    }
    Err(StudioError::new(
        "E_BUILD_OUT_EXISTS",
        "",
        format!("{} already exists", out.display()),
        "choose an empty folder or a previous run output",
    ))
}

fn kiln(args: &[String]) -> Result<Value, StudioError> {
    kilnlight_cli::run(args).map_err(|e| {
        StudioError::new(
            "E_RUN",
            "",
            e.message,
            "fix the project or the command arguments",
        )
    })
}

fn step(out: &Path, argv: &[String], ok: bool, summary: Value) -> Value {
    json!({
        "argv": argv.iter().map(|a| relativize(out, a)).collect::<Vec<_>>(),
        "ok": ok,
        "summary": summary,
    })
}

fn relativize(out: &Path, arg: &str) -> String {
    let path = Path::new(arg);
    if let Ok(rel) = path.strip_prefix(out) {
        let s = rel.to_string_lossy();
        if s.is_empty() {
            "<out>".into()
        } else {
            format!("<out>/{s}")
        }
    } else {
        arg.to_string()
    }
}

fn clip_summary(out: &Path, result: &Value) -> Value {
    let output = result["output"]
        .as_str()
        .map(|s| relativize(out, s))
        .unwrap_or_default();
    json!({
        "command": result["command"],
        "output": output,
        "variants": result.get("variants").cloned().unwrap_or(Value::Null),
        "grid": result.get("grid").cloned().unwrap_or(Value::Null),
        "normals": result.get("normals").cloned().unwrap_or(Value::Null),
    })
}

fn collect_outputs(root: &Path, dir: &Path, outputs: &mut Vec<String>) -> Result<(), StudioError> {
    walk(dir, &mut |path| {
        if let Ok(rel) = path.strip_prefix(root) {
            outputs.push(rel.to_string_lossy().replace('\\', "/"));
        }
    })?;
    outputs.sort();
    outputs.dedup();
    Ok(())
}

fn walk(dir: &Path, f: &mut impl FnMut(&Path)) -> Result<(), StudioError> {
    if !dir.exists() {
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(io_err)?
        .map(|e| e.map(|e| e.path()).map_err(io_err))
        .collect::<Result<_, _>>()?;
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk(&path, f)?;
        } else {
            f(&path);
        }
    }
    Ok(())
}

fn write_json(path: &Path, value: &Value) -> Result<(), StudioError> {
    let mut text = serde_json::to_string_pretty(value).expect("json");
    text.push('\n');
    fs::write(path, text).map_err(io_err)
}

fn stale(message: &str) -> StudioError {
    StudioError::new(
        "E_RUN_STALE",
        "",
        message,
        "run --stage preview on this blueprint, then --stage export",
    )
}

fn io_err(e: std::io::Error) -> StudioError {
    StudioError::new("E_BUILD_IO", "", e.to_string(), "check the file path")
}
