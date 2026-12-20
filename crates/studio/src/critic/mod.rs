pub mod diff;
pub mod gate;
pub mod repair;
pub mod report;

use crate::blueprint::Blueprint;
use crate::critic::gate::{Entry, GateOut, State, best_iter, decide, max_iterations};
use crate::critic::report::{AXES, CRITIC_SCHEMA, CriticReport, MAX_NOTE};
use crate::error::StudioError;
use crate::patch::{Whitelist, apply_patch};
use crate::run::{blueprint_digest, project_digest};
use crate::validate::parse_and_validate;
use kilnlight_io::project::load_project;
use kilnlight_lint::lint::lint_document;
use kilnlight_lint::report::CheckId;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// Validate the report, lint the project, snapshot, update state, decide.
pub fn gate(
    project: &Path,
    blueprint: &Path,
    report_path: &Path,
    state_path: &Path,
    snapshots: &Path,
) -> Result<Value, StudioError> {
    let bp = parse_and_validate(&fs::read(blueprint).map_err(io_err)?).map_err(first)?;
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
    let cur = Entry {
        iter: report.iteration,
        blueprint_digest: blueprint_digest(&bp),
        project_digest: project_digest(project)?,
        lint_errors: lint.summary.errors as u32,
        lint_warnings: lint.summary.warnings as u32,
        stray,
        composite: report.scores.composite(),
        scores: report.scores.clone(),
    };

    let snap = snapshots.join(format!("iter_{}", cur.iter));
    write_snapshot(&snap, blueprint, project)?;

    let out = decide(&state, &cur);
    state.history.push(cur);
    state.best = best_iter(&state.history);
    write_json(state_path, &state)?;
    Ok(gate_json(&out))
}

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
    fs::copy(snap.join("blueprint.json"), blueprint).map_err(io_err)?;
    if project.exists() {
        fs::remove_dir_all(project).map_err(io_err)?;
    }
    copy_dir(&snap.join("project"), project)?;
    Ok(json!({
        "ok": true,
        "command": "critic restore",
        "iter": iter,
        "project": project.display().to_string(),
        "blueprint": blueprint.display().to_string(),
    }))
}

fn load_report(path: &Path, bp: &Blueprint, state: &State) -> Result<CriticReport, StudioError> {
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
        if score < bp.quality.min_critic_score {
            let note = report.notes.get(axis).map(String::as_str).unwrap_or("");
            if note.is_empty() {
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
    }
    for key in report.notes.keys() {
        if !AXES.contains(&key.as_str()) {
            return Err(report_err(&format!("unknown note axis {key}")));
        }
    }
    apply_patch(bp, &report.patches, Whitelist::Critic).map_err(|e| {
        let first = e.into_iter().next().unwrap();
        StudioError::new(first.code, first.path, first.message, first.hint)
    })?;
    Ok(report)
}

fn load_state(path: &Path, bp: &Blueprint) -> Result<State, StudioError> {
    if !path.exists() {
        return Ok(State {
            max_iterations: max_iterations(bp.quality.max_repair_iterations),
            min_score: bp.quality.min_critic_score,
            history: Vec::new(),
            best: None,
            malformed: 0,
        });
    }
    serde_json::from_slice(&fs::read(path).map_err(io_err)?)
        .map_err(|e| StudioError::new("E_CRITIC_REPORT", "", e.to_string(), "fix state.json"))
}

fn write_snapshot(snap: &Path, blueprint: &Path, project: &Path) -> Result<(), StudioError> {
    if snap.exists() {
        fs::remove_dir_all(snap).map_err(io_err)?;
    }
    fs::create_dir_all(snap).map_err(io_err)?;
    fs::copy(blueprint, snap.join("blueprint.json")).map_err(io_err)?;
    copy_dir(project, &snap.join("project"))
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
