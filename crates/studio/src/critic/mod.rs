pub mod diff;
pub mod gate;
pub mod repair;
pub mod report;

use crate::blueprint::Blueprint;
use crate::critic::gate::{Entry, GateOut, State, best_iter, decide, max_iterations};
use crate::critic::report::{AXES, CRITIC_SCHEMA, CriticReport, MAX_NOTE};
use crate::error::StudioError;
use crate::next::{check_failed, folder, quote};
use crate::patch::{Whitelist, apply_patch};
use crate::run::{blueprint_digest, project_digest};
use crate::validate::parse_and_validate;
use kilnlight_core::compose::flatten;
use kilnlight_core::document::Document;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::project::load_project;
use kilnlight_light::render::render_lit;
use kilnlight_lint::lint::lint_document;
use kilnlight_lint::report::CheckId;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// Minimum lit-vs-unlit pixel changes when a blueprint without `air_lift` asks for shafts.
const MIN_SHAFT_PIXELS: u32 = 16;
/// Minimum bloom-changed pixels near emissive sources.
const MIN_BLOOM_PIXELS: u32 = 4;

/// Validate the report, lint the project, snapshot, update state, decide. A `scene.json` beside the blueprint
/// is snapshotted with its element files.
pub fn gate(
    project: &Path,
    blueprint: &Path,
    report_path: &Path,
    state_path: &Path,
    snapshots: &Path,
) -> Result<Value, StudioError> {
    let bp = parse_and_validate(&fs::read(blueprint).map_err(io_err)?).map_err(first)?;
    let restore_command = |n: u8| {
        let q = |p: &Path| quote(&p.display().to_string());
        format!(
            "kilnlight-studio critic restore --snapshots {} --iter {n} --project {} --blueprint {}",
            q(snapshots), q(project), q(blueprint)
        )
    };
    let mut state = load_state(state_path, &bp)?;
    state.max_iterations = max_iterations(bp.quality.max_repair_iterations);
    state.min_score = bp.quality.min_critic_score;

    let report = match load_report(report_path, &bp, &state) {
        Ok(r) => r,
        Err(err) if err.code.starts_with("E_BP_") => return Err(err),
        Err(err) => {
            state.malformed = state.malformed.saturating_add(1);
            write_json(state_path, &state)?;
            if state.malformed >= 3 {
                let best = state.best.unwrap_or(0);
                return Ok(json!({
                    "ok": true,
                    "command": "critic gate",
                    "verdict": "stop_no_progress",
                    "reasons": ["three malformed reports"],
                    "restore": state.best.filter(|b| *b != 0),
                    "best": best,
                    "iterations_left": 0,
                    "next": finish(state.best.filter(|b| *b != 0).map(restore_command)),
                }));
            }
            return Err(err);
        }
    };
    state.malformed = 0;

    let doc = load_project(project)
        .map_err(|e| StudioError::new("E_BUILD_IO", "", e.to_string(), "open the built project"))?;
    let lint = lint_document(&doc).map_err(|e| {
        StudioError::new(
            "E_RUN",
            "",
            e.to_string(),
            "fix the project so lint can run",
        )
    })?;
    let stray = lint
        .checks
        .iter()
        .find(|c| c.id == CheckId::StrayPixel)
        .map(|c| c.measured as u32)
        .unwrap_or(0);
    let digest = blueprint_digest(&bp);
    let (scores, caps) = report.capped(check_failed(folder(blueprint), &format!("{digest:016x}")));
    let cur = Entry {
        iter: report.iteration,
        blueprint_digest: digest,
        project_digest: project_digest(project)?,
        lint_errors: lint.summary.errors as u32,
        lint_warnings: lint.summary.warnings as u32,
        stray,
        composite: scores.composite(),
        scores,
    };

    let snap = snapshots.join(format!("iter_{}", cur.iter));
    keep_replaced(snapshots, &[&snap])?;
    write_snapshot(&snap, blueprint, project)?;
    // Kept with its round, so a restored round can be shown with its own report.
    fs::copy(report_path, snap.join("critic-report.json")).map_err(io_err)?;

    let mut out = decide(&state, &cur);
    let effect_fails = lighting_effect_failures(&bp, &doc);
    if !effect_fails.is_empty() && out.verdict == gate::Verdict::Pass {
        // Never ask for a repair that no iteration is left for.
        out.verdict = if out.iterations_left == 0 {
            gate::Verdict::StopMaxIter
        } else {
            gate::Verdict::Repair
        };
        out.reasons = effect_fails;
        out.restore = None;
    } else if !effect_fails.is_empty() {
        out.reasons.extend(effect_fails);
    }
    if out.verdict == gate::Verdict::Pass && cur.lint_warnings > 0 {
        out.reasons
            .push(format!("lint clean with {} warnings", cur.lint_warnings));
    }
    out.reasons.extend(caps);
    let short = format!("`critic restore --iter {}`", out.best);
    let full = format!("`{}`", restore_command(out.best));
    out.reasons.iter_mut().for_each(|r| *r = r.replace(&short, &full));
    let (axis, score) = cur.scores.each().into_iter().min_by_key(|&(_, s)| s).expect("five axes");
    let fault = if score < state.min_score {
        format!("Lowest: {axis} ({score})")
    } else {
        format!("Scores pass, but: {}", out.reasons.join("; "))
    };
    let next = match out.verdict {
        gate::Verdict::Repair | gate::Verdict::RepairLint => format!(
            "NOT FINISHED: {} round{} left. {fault}. Fix that, then plan, run preview, scene check, new stranger, and gate again with iteration {}.",
            out.iterations_left,
            if out.iterations_left == 1 { "" } else { "s" },
            cur.iter + 1
        ),
        _ => finish(out.restore.map(restore_command)),
    };
    let scores = json!(cur.scores);
    state.history.push(cur);
    state.best = best_iter(&state.history);
    write_json(state_path, &state)?;
    let mut value = gate_json(&out);
    value["scores"] = scores;
    value["next"] = next.into();
    Ok(value)
}

fn finish(restore: Option<String>) -> String {
    let first = restore.map_or_else(String::new, |c| format!("run `{c}`, then "));
    format!("Finish: {first}run `next`, which prints what is left.")
}

/// Puts the blueprint, the project and, when snapshotted, `scene.json` and `elements/` back as they were at
/// gate iteration `iter`. What is replaced is moved or copied to `<snapshots>/replaced_<n>/` first.
pub fn restore(
    snapshots: &Path,
    iter: u8,
    project: &Path,
    blueprint: &Path,
) -> Result<Value, StudioError> {
    let snap = snapshots.join(format!("iter_{iter}"));
    if !snap.join("blueprint.json").is_file() || !snap.join("project").is_dir() {
        return Err(StudioError::new(
            "E_CRITIC_REPORT",
            "",
            format!("snapshot iter_{iter} does not exist"),
            "restore an iteration that gate already wrote",
        ));
    }
    let saved = snap.join(SCENE_DIR);
    let dir = blueprint.parent().unwrap_or(Path::new("."));
    let scene = saved.join(SCENE_FILE).is_file();
    let kept = keep_replaced(snapshots, &[])?;
    if scene {
        copy_scene(dir, &kept.join(SCENE_DIR))?;
    }
    if blueprint.is_file() {
        fs::copy(blueprint, kept.join("blueprint.json")).map_err(io_err)?;
    }
    if project.exists() {
        copy_dir(project, &kept.join("project"))?;
        fs::remove_dir_all(project).map_err(io_err)?;
    }
    fs::copy(snap.join("blueprint.json"), blueprint).map_err(io_err)?;
    copy_dir(&snap.join("project"), project)?;
    if scene {
        // Element files added since the snapshot would be planned again; they are in `kept`.
        for path in element_files(dir)? {
            fs::remove_file(path).map_err(io_err)?;
        }
        copy_scene(&saved, dir)?;
    }
    Ok(json!({
        "ok": true,
        "command": "critic restore",
        "iter": iter,
        "project": project.display().to_string(),
        "blueprint": blueprint.display().to_string(),
        "scene_restored": scene,
        "replaced": kept.display().to_string(),
    }))
}

pub(crate) fn load_report(path: &Path, bp: &Blueprint, state: &State) -> Result<CriticReport, StudioError> {
    let bytes = fs::read(path).map_err(|_| report_err("critic-report.json is missing"))?;
    let report: CriticReport = serde_json::from_slice(&bytes)
        .map_err(|e| report_err(&format!("critic report JSON: {e}")))?;
    if report.schema != CRITIC_SCHEMA {
        return Err(report_err("critic report schema must be 1"));
    }
    let expect = state.history.len() as u8 + 1;
    if report.iteration != expect {
        return Err(report_err(&format!(
            "iteration must be {expect}, got {}",
            report.iteration
        )));
    }
    for (axis, score) in report.scores.each() {
        if !(1..=5).contains(&score) {
            return Err(report_err(&format!("{axis} must be an integer 1..=5")));
        }
        let note = report.notes.get(axis).map(String::as_str).unwrap_or("");
        if (score < bp.quality.min_critic_score || score >= 4) && note.is_empty() {
            return Err(report_err(&format!(
                "{axis} scored {score}; a note is required"
            )));
        }
        if note.chars().count() > MAX_NOTE {
            return Err(report_err(&format!(
                "{axis} note is longer than {MAX_NOTE}"
            )));
        }
    }
    for key in report.notes.keys() {
        if !AXES.contains(&key.as_str()) {
            return Err(report_err(&format!("unknown note axis {key}")));
        }
    }
    if report.stranger_faults.iter().any(|f| f.what.trim().is_empty() || f.what.chars().count() > MAX_NOTE) {
        return Err(report_err(&format!(
            "each stranger_faults entry needs a `what` of 1 to {MAX_NOTE} characters"
        )));
    }
    apply_patch(bp, &report.patches, Whitelist::Critic).map_err(|e| {
        let first = e.into_iter().next().unwrap();
        StudioError::new(first.code, first.path, first.message, first.hint)
    })?;
    Ok(report)
}

pub(crate) fn load_state(path: &Path, bp: &Blueprint) -> Result<State, StudioError> {
    if !path.exists() {
        return Ok(State {
            max_iterations: max_iterations(bp.quality.max_repair_iterations),
            min_score: bp.quality.min_critic_score,
            patience: gate::default_patience(),
            history: Vec::new(),
            best: None,
            malformed: 0,
        });
    }
    serde_json::from_slice(&fs::read(path).map_err(io_err)?)
        .map_err(|e| StudioError::new("E_CRITIC_REPORT", "", e.to_string(), "fix state.json"))
}

const SCENE_DIR: &str = "scene";
const SCENE_FILE: &str = "scene.json";

/// A new `<snapshots>/replaced_<n>/`, with each of `dirs` that exists moved into it.
fn keep_replaced(snapshots: &Path, dirs: &[&Path]) -> Result<PathBuf, StudioError> {
    let n = (1..).find(|n| !snapshots.join(format!("replaced_{n}")).exists()).expect("a free number");
    let kept = snapshots.join(format!("replaced_{n}"));
    let present: Vec<_> = dirs.iter().filter(|d| d.exists()).collect();
    if dirs.is_empty() || !present.is_empty() {
        fs::create_dir_all(&kept).map_err(io_err)?;
    }
    for d in present {
        fs::rename(d, kept.join(d.file_name().expect("a named directory"))).map_err(io_err)?;
    }
    Ok(kept)
}

fn element_files(dir: &Path) -> Result<Vec<PathBuf>, StudioError> {
    let elements = dir.join("elements");
    if !elements.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(elements).map_err(io_err)? {
        let path = entry.map_err(io_err)?.path();
        if path.is_file() && path.extension().is_some_and(|e| e == "json") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// Copies `scene.json` and `elements/*.json` of `from`, when there is a scene file.
fn copy_scene(from: &Path, to: &Path) -> Result<(), StudioError> {
    if !from.join(SCENE_FILE).is_file() {
        return Ok(());
    }
    fs::create_dir_all(to.join("elements")).map_err(io_err)?;
    fs::copy(from.join(SCENE_FILE), to.join(SCENE_FILE)).map_err(io_err)?;
    for path in element_files(from)? {
        fs::copy(&path, to.join("elements").join(path.file_name().expect("a file"))).map_err(io_err)?;
    }
    Ok(())
}

fn write_snapshot(snap: &Path, blueprint: &Path, project: &Path) -> Result<(), StudioError> {
    fs::create_dir_all(snap).map_err(io_err)?;
    fs::copy(blueprint, snap.join("blueprint.json")).map_err(io_err)?;
    copy_dir(project, &snap.join("project"))?;
    copy_scene(blueprint.parent().unwrap_or(Path::new(".")), &snap.join(SCENE_DIR))
}

pub fn copy_dir(src: &Path, dst: &Path) -> Result<(), StudioError> {
    fs::create_dir_all(dst).map_err(io_err)?;
    let mut entries: Vec<PathBuf> = fs::read_dir(src)
        .map_err(io_err)?
        .map(|e| e.map(|e| e.path()).map_err(io_err))
        .collect::<Result<_, _>>()?;
    entries.sort();
    for path in entries {
        let to = dst.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_dir(&path, &to)?;
        } else {
            fs::copy(&path, &to).map_err(io_err)?;
        }
    }
    Ok(())
}

fn gate_json(out: &GateOut) -> Value {
    json!({
        "ok": true,
        "command": "critic gate",
        "verdict": out.verdict,
        "reasons": out.reasons,
        "restore": out.restore,
        "best": out.best,
        "iterations_left": out.iterations_left,
    })
}

fn write_json(path: &Path, value: &impl serde::Serialize) -> Result<(), StudioError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io_err)?;
    }
    let mut text = serde_json::to_string_pretty(value).expect("json");
    text.push('\n');
    fs::write(path, text).map_err(io_err)
}

fn flatten_unlit(doc: &Document) -> PixelBuffer {
    let refs: Vec<_> = doc
        .layers
        .iter()
        .filter(|l| l.visible)
        .map(|l| (&l.pixels, l.opacity))
        .collect();
    flatten(doc.width, doc.height, &refs).expect("flatten")
}

fn flatten_lit(doc: &Document) -> PixelBuffer {
    let lit = render_lit(doc);
    let refs: Vec<_> = doc
        .layers
        .iter()
        .zip(&lit)
        .filter(|(l, _)| l.visible)
        .map(|(l, p)| (p, l.opacity))
        .collect();
    flatten(doc.width, doc.height, &refs).expect("flatten")
}

fn changed_pixels(a: &PixelBuffer, b: &PixelBuffer) -> u32 {
    a.as_bytes()
        .chunks_exact(4)
        .zip(b.as_bytes().chunks_exact(4))
        .filter(|(p, q)| p != q)
        .count() as u32
}

/// What the scene asks of its shafts and glows and the lit picture does not show. Empty when all of it shows.
pub fn lighting_effect_failures(bp: &Blueprint, doc: &Document) -> Vec<String> {
    let mut fails = Vec::new();
    if bp.lighting.shafts.iter().any(|s| s.intensity > 0) {
        // With `air_lift` the beams themselves must show, on one percent of the picture; what the rest of the
        // lighting changes does not count.
        let (n, least, than) = if doc.lights.air_lift {
            // Motes gather in the beams, so removing the shafts would move them: leave dust out of both.
            let mut beams = doc.clone();
            beams.lights.dust.enabled = false;
            let mut dark = beams.clone();
            dark.lights.shafts.clear();
            (
                changed_pixels(&flatten_lit(&dark), &flatten_lit(&beams)),
                doc.width * doc.height / 100,
                "one without shafts",
            )
        } else {
            (changed_pixels(&flatten_unlit(doc), &flatten_lit(doc)), MIN_SHAFT_PIXELS, "unlit")
        };
        if n < least {
            fails.push(format!(
                "shafts requested but lit preview differs from {than} by {n} pixels, needs {least}: start the shaft at the opening, point it (y down) at a surface that is not already at its lightest tone, widen it, raise its intensity, or remove it"
            ));
        }
    }
    let emissive = doc.layers.iter().any(|l| l.visible && l.is_emissive);
    if emissive && bp.lighting.bloom.enabled {
        let mut near = bloom_near(doc, bp.lighting.bloom.radius);
        // A lamp's own light already lifts what is around it one ramp step, the most a glow may do, so
        // the glow cannot add to it. Judge the glow without the lamps.
        if near < MIN_BLOOM_PIXELS && !doc.lights.points.is_empty() {
            let mut unlamped = doc.clone();
            unlamped.lights.points.clear();
            near = bloom_near(&unlamped, bp.lighting.bloom.radius);
        }
        if near < MIN_BLOOM_PIXELS {
            fails.push(format!(
                "emissive bloom requested but bloom changed {near} neighbourhood pixels: give the part that shines a material with \"glow\": true in look.materials, \
                 lower lighting.bloom.threshold, raise bloom.intensity to 128 or more, and keep a surface behind the light (sky, aperture-mask and no-point-light layers get no glow); disable bloom only if nothing should glow"
            ));
        }
    }
    fails
}

/// Pixels near an emissive one that bloom changes.
fn bloom_near(doc: &Document, radius: u8) -> u32 {
    let on = flatten_lit(doc);
    let mut off_doc = doc.clone();
    off_doc.lights.bloom.enabled = false;
    let off = flatten_lit(&off_doc);
    let radius = i32::from(radius.max(1));
    let mut near = 0u32;
    let w = doc.width;
    let h = doc.height;
    let mut seeds = Vec::new();
    for layer in doc.layers.iter().filter(|l| l.visible && l.is_emissive) {
        for y in 0..h {
            for x in 0..w {
                if layer.pixels.get(x, y).is_some_and(|p| p.a != 0) {
                    seeds.push((x as i32, y as i32));
                }
            }
        }
    }
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            if on.as_bytes()[i..i + 4] == off.as_bytes()[i..i + 4] {
                continue;
            }
            if seeds.iter().any(|(sx, sy)| {
                (x as i32 - sx).abs() <= radius && (y as i32 - sy).abs() <= radius
            }) {
                near += 1;
            }
        }
    }
    near
}

fn first(errors: Vec<StudioError>) -> StudioError {
    errors.into_iter().next().unwrap()
}

fn report_err(message: &str) -> StudioError {
    StudioError::new(
        "E_CRITIC_REPORT",
        "",
        message,
        "fix critic-report.json; this does not consume an iteration",
    )
}

fn io_err(e: std::io::Error) -> StudioError {
    StudioError::new("E_BUILD_IO", "", e.to_string(), "check the file path")
}
