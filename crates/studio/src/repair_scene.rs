//! `scene repair`: applies the fixes a failed check spells out, keeps only those that lower the number of errors, and
//! lists the rest as tasks. Works on a copy in `.studio/`; the scene and element files are written once, at the end.

use crate::blueprint::is_slug;
use crate::checks::{cut_off, is_error};
use crate::error::StudioError;
use crate::hash::fnv1a64;
use crate::next::{NOTES, folder, note, read_json};
use crate::run::blueprint_digest;
use crate::scene::{base_from_look, check_scene, plan_scene};
use crate::validate_scene::load_scene;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub const REPAIR_SCHEMA: u32 = 1;
pub const MAX_ROUNDS: u8 = 3;
/// Patches tried in one call: each costs a full check.
const MAX_TRIES: usize = 24;

/// What `scene repair` writes to `repair-plan.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RepairPlan {
    pub schema: u32,
    pub attempt: u8,
    pub max_attempts: u8,
    pub source_blueprint_digest: String,
    pub auto_applied: Vec<Applied>,
    pub agent_tasks: Vec<Task>,
    pub warnings_ignored: Vec<Ignored>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Applied {
    pub check: String,
    pub item: String,
    pub target_file: String,
    pub field: String,
    pub old_value: Value,
    pub new_value: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    BackdropCoverage,
    BriefCoverage,
    RedrawContact,
    RedrawElement,
    Relight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Lever {
    Figures,
    Cloth,
    Focal,
    Plain,
    Light,
    Framing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub kind: Kind,
    pub priority: u8,
    pub check: String,
    pub item: String,
    pub target_file: String,
    pub message: String,
    pub suggested_lever: Lever,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ignored {
    pub check: String,
    pub item: String,
    pub message: String,
}

/// `.studio/repair.json`.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Note {
    round: u8,
    total: u32,
    /// [`version`] of the files the last round left.
    to: String,
    errors: usize,
    closed: bool,
    /// Failed checks of exactly those files; `next::note_check` counts them and closes at the third.
    seen: u32,
}

/// The scene file and the `elements/*.json` it uses, by path below the work folder.
type Files = BTreeMap<String, Value>;

fn io(e: std::io::Error) -> StudioError {
    StudioError::new("E_BUILD_IO", "", e.to_string(), "make the work folder readable and writable")
}

fn read(path: &Path) -> Result<Value, StudioError> {
    serde_json::from_slice(&fs::read(path).map_err(io)?).map_err(|e| {
        StudioError::new("E_SCENE_ELEMENT", path.display().to_string(), e.to_string(), "fix the JSON; `scene validate` lists all faults")
    })
}

/// Reads what the loader reads: an element file only for an item without a `source`. Other files in
/// `elements/` are never touched.
fn read_files(dir: &Path, scene: &str) -> Result<Files, StudioError> {
    let spec = read(&dir.join(scene))?;
    let mut files = Files::new();
    for item in spec["items"].as_array().into_iter().flatten() {
        let Some(id) = item["id"].as_str().filter(|id| item["source"].is_null() && is_slug(id)) else {
            continue;
        };
        let name = format!("elements/{id}.json");
        if dir.join(&name).exists() {
            let value = read(&dir.join(&name))?;
            files.insert(name, value);
        }
    }
    files.insert(scene.to_string(), spec);
    Ok(files)
}

fn hash(files: &Files) -> String {
    format!("{:016x}", fnv1a64(&[&serde_json::to_vec(files).expect("json")]))
}

fn file_name(scene: &Path) -> String {
    scene.file_name().map_or_else(|| "scene.json".into(), |n| n.to_string_lossy().into_owned())
}

/// Hash of the scene and element files as they are now. Unlike the blueprint digest it also changes with fields
/// that are not drawn, such as `expressed` or `real_cm`.
pub(crate) fn version(scene: &Path) -> Option<String> {
    read_files(folder(scene), &file_name(scene)).ok().map(|f| hash(&f))
}

/// Writes what differs from the disk, each file in one step. The scene is indented, since agents edit it by
/// hand, unless that would pass its size limit; elements stay compact, as indented numbers could pass theirs.
fn write_files(dir: &Path, files: &Files) -> Result<(), StudioError> {
    for (name, value) in files {
        let path = dir.join(name);
        if read(&path).is_ok_and(|old| old == *value) {
            continue;
        }
        fs::create_dir_all(path.parent().expect("below the folder")).map_err(io)?;
        let new = dir.join(format!("{name}.tmp"));
        let indented = (!name.starts_with("elements/"))
            .then(|| serde_json::to_string_pretty(value).expect("json") + "\n")
            .filter(|t| t.len() <= crate::scene::SCENE_MAX_BYTES);
        fs::write(&new, indented.unwrap_or_else(|| format!("{value}\n"))).map_err(io)?;
        fs::rename(&new, &path).map_err(io)?;
    }
    Ok(())
}

fn clear(dir: &Path) -> Result<(), StudioError> {
    if dir.exists() { fs::remove_dir_all(dir).map_err(io) } else { Ok(()) }
}

/// Copies the files of `names` that are on disk, byte for byte, into a folder that did not exist.
fn keep_rejected(dir: &Path, first: u32, names: &BTreeSet<String>) -> Result<(), StudioError> {
    let folder = |n: u32| -> PathBuf { dir.join(NOTES).join(format!("repair-rejected-{n}")) };
    let mut n = first;
    while folder(n).exists() {
        n += 1;
    }
    let to = folder(n);
    for name in names.iter().filter(|name| dir.join(name).exists()) {
        let copy = to.join(name);
        fs::create_dir_all(copy.parent().expect("below the folder")).map_err(io)?;
        fs::copy(dir.join(name), copy).map_err(io)?;
    }
    Ok(())
}

struct Checked {
    digest: String,
    ambient: u8,
    errors: usize,
    report: Value,
    /// Pixels the canvas cuts off each item.
    cut: Vec<usize>,
}

fn evaluate(work: &Path, scene: &str, files: &Files, assets: Option<&Path>) -> Result<Checked, Vec<StudioError>> {
    clear(work).map_err(|e| vec![e])?;
    write_files(work, files).map_err(|e| vec![e])?;
    let spec = load_scene(&work.join(scene), None)?;
    let base = base_from_look(&spec).ok_or_else(|| {
        vec![StudioError::new("E_SCENE_LOOK", "/look", "only a scene with a usable `look` can be repaired", "add or fix `look`")]
    })?;
    let bp = plan_scene(&spec, &base, assets)?;
    let report = check_scene(&spec, &bp, assets)?;
    let errors = report["errors"].as_u64().unwrap_or(0) as usize;
    let cut = spec.items.iter().map(|i| cut_off(i, (bp.canvas.width, bp.canvas.height))).collect();
    Ok(Checked { digest: format!("{:016x}", blueprint_digest(&bp)), ambient: bp.lighting.ambient, errors, report, cut })
}

#[derive(Clone, PartialEq)]
enum Patch {
    Set { item: String, field: String, value: Value },
    Pose { item: String, joint: String, value: Value },
    Ambient(u8),
}

fn rank(check: &str) -> usize {
    match check {
        "order" => 0,
        "scale" | "small" | "too_small" | "no_focal" => 1,
        "unsupported" => 2,
        "apart" | "off_canvas" | "reach" => 3,
        "hidden" => 4,
        "tone" => 5,
        _ => 6,
    }
}

fn errors_of(report: &Value) -> Vec<&Value> {
    let mut all: Vec<&Value> = report["problems"].as_array().into_iter().flatten().filter(|p| is_error(p)).collect();
    all.sort_by_key(|p| rank(p["check"].as_str().unwrap_or_default()));
    all
}

fn patch_of(p: &Value, now: &Checked) -> Option<Patch> {
    if p["check"] == "tone" {
        let dark = now.report["tone"]["status"] == "too_dark" && now.ambient < 255;
        return dark.then(|| Patch::Ambient(now.ambient.saturating_add(25)));
    }
    let hint = |v: &Value| -> Option<(String, String, Value)> {
        let map = v.as_object()?;
        let (field, value) = map.iter().find(|(k, _)| *k != "item")?;
        Some((map.get("item")?.as_str()?.to_string(), field.clone(), value.clone()))
    };
    if let Some((item, joint, value)) = hint(&p["pose"]) {
        return Some(Patch::Pose { item, joint, value });
    }
    let (item, field, value) = hint(&p["set"])?;
    matches!(field.as_str(), "at" | "h" | "depth").then_some(Patch::Set { item, field, value })
}

/// Applies a patch: the file, the field, and its old and new value. `None` when the files have no place for it.
fn put(files: &mut Files, scene: &str, patch: &Patch) -> Option<(String, String, Value, Value)> {
    match patch {
        Patch::Set { item, field, value } => {
            let items = files.get_mut(scene)?.get_mut("items")?.as_array_mut()?;
            let entry = items.iter_mut().find(|i| i["id"] == item.as_str())?;
            let old = entry[field.as_str()].clone();
            entry[field.as_str()] = value.clone();
            // An inline drawing carries its own place.
            if entry.get("source").is_some_and(|s| s["kind"] == "drawing") {
                match field.as_str() {
                    "at" => {
                        entry["source"]["x"] = value[0].clone();
                        entry["source"]["y"] = value[1].clone();
                    }
                    "h" => entry["source"]["h"] = value.clone(),
                    _ => {}
                }
            }
            Some((scene.into(), format!("{item}.{field}"), old, value.clone()))
        }
        Patch::Pose { item, joint, value } => {
            let file = format!("elements/{item}.json");
            let source = files.get_mut(&file)?.get_mut("source")?.as_object_mut()?;
            let pose = source.entry("pose").or_insert_with(|| json!({})).as_object_mut()?;
            let entry = pose.entry(joint.clone()).or_insert_with(|| json!({}));
            let old = entry.clone();
            let map = entry.as_object_mut()?;
            for k in ["to", "on", "at", "tip"] {
                map.remove(k);
            }
            for (k, v) in value.as_object()? {
                map.insert(k.clone(), v.clone());
            }
            let new = entry.clone();
            Some((file, format!("source.pose.{joint}"), old, new))
        }
        Patch::Ambient(n) => {
            // Adding `lighting` where there is none would drop the default key light.
            let light = files.get_mut(scene)?.get_mut("look")?.get_mut("lighting")?.as_object_mut()?;
            let old = light.insert("ambient".into(), (*n).into()).unwrap_or(Value::Null);
            Some((scene.into(), "look.lighting.ambient".into(), old, (*n).into()))
        }
    }
}

fn task_of(check: &str, item: &str, message: &str) -> (Kind, u8, Lever) {
    match check {
        "uncovered" | "blank" => (Kind::BackdropCoverage, 1, Lever::Plain),
        "order" | "scale" | "small" | "too_small" | "no_focal" | "unsupported" | "off_canvas" => {
            (Kind::RedrawElement, 2, Lever::Framing)
        }
        "apart" | "reach" | "hidden" => {
            let cloth = item.contains("cloth") || message.contains("cloth");
            (Kind::RedrawContact, 2, if cloth { Lever::Cloth } else { Lever::Figures })
        }
        "brief" => (Kind::BriefCoverage, 3, Lever::Focal),
        "tone" => (Kind::Relight, 4, Lever::Light),
        _ => (Kind::RedrawElement, 3, Lever::Figures),
    }
}

fn plan_of(now: &Checked, files: &Files, scene: &str, round: u8, source: String, applied: Vec<Applied>) -> RepairPlan {
    let text = |v: &Value, or: &str| v.as_str().unwrap_or(or).to_string();
    let agent_tasks = errors_of(&now.report)
        .into_iter()
        .enumerate()
        .map(|(n, p)| {
            let (check, item) = (text(&p["check"], "check"), text(&p["item"], "scene"));
            let message = text(&p["message"], "");
            let (kind, priority, suggested_lever) = task_of(&check, &item, &message);
            let element = format!("elements/{item}.json");
            // Size, place and depth are fields of the scene file, so a framing task is done there.
            let redraw = matches!(kind, Kind::RedrawContact | Kind::RedrawElement) && suggested_lever != Lever::Framing;
            let target_file = if redraw && files.contains_key(&element) { element } else { scene.to_string() };
            Task { id: format!("t{}", n + 1), kind, priority, check, item, target_file, message, suggested_lever }
        })
        .collect();
    let warnings_ignored = now.report["problems"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["severity"] == "warning")
        .map(|p| Ignored { check: text(&p["check"], "check"), item: text(&p["item"], "scene"), message: text(&p["message"], "") })
        .collect();
    RepairPlan {
        schema: REPAIR_SCHEMA,
        attempt: round.max(1),
        max_attempts: MAX_ROUNDS,
        source_blueprint_digest: source,
        auto_applied: applied,
        agent_tasks,
        warnings_ignored,
    }
}

/// Repairs the scene of a work folder. Without `apply` it only says what it would do.
///
/// ```
/// use kilnlight_studio::repair_scene::repair;
/// use std::path::Path;
/// assert!(repair(Path::new("no-such-folder/scene.json"), None, false).is_err());
/// ```
pub fn repair(scene: &Path, assets: Option<&Path>, apply: bool) -> Result<Value, Vec<StudioError>> {
    let one = |e: StudioError| vec![e];
    let dir = folder(scene);
    let name = file_name(scene);
    let notes = dir.join(NOTES);
    let (work, best) = (notes.join("repair-work"), notes.join("repair-best"));
    // Read first: a missing or broken scene leaves no `.studio/` behind.
    let mut files = read_files(dir, &name).map_err(one)?;
    let was: Note = serde_json::from_value(read_json(&notes.join("repair.json"))).unwrap_or_default();
    let mut now = evaluate(&work, &name, &files, assets)?;
    let source = now.digest.clone();
    let idle = now.errors == 0 || was.closed || (!was.to.is_empty() && hash(&files) == was.to);
    // Files that differ from what the last repair left are an attempt on its tasks.
    let attempted = !was.to.is_empty() && hash(&files) != was.to;
    let closing = was.round >= MAX_ROUNDS;
    // The names of the present version, if it is put aside for the best one.
    let mut rejected: Option<BTreeSet<String>> = None;
    if !idle && !was.to.is_empty() && now.errors >= was.errors && best.join(&name).is_file() {
        // A best version that can no longer be read or planned is not restored.
        let kept = read_files(&best, &name).map_err(one).and_then(|kept| {
            let checked = evaluate(&work, &name, &kept, assets)?;
            Ok((kept, checked))
        });
        if let Ok((kept, checked)) = kept {
            rejected = Some(files.keys().cloned().collect());
            (files, now) = (kept, checked);
        }
    }
    let mut applied = Vec::new();
    let mut tried: Vec<Patch> = Vec::new();
    while !idle && !closing && tried.len() < MAX_TRIES {
        let next = errors_of(&now.report)
            .into_iter()
            .find_map(|p| patch_of(p, &now).filter(|patch| !tried.contains(patch)).map(|patch| (p.clone(), patch)));
        let Some((p, patch)) = next else { break };
        tried.push(patch.clone());
        let mut changed = files.clone();
        let Some((target_file, field, old_value, new_value)) = put(&mut changed, &name, &patch) else { continue };
        // A patch that cannot be planned is as bad as one that does not help.
        let Ok(after) = evaluate(&work, &name, &changed, assets) else { continue };
        if after.errors < now.errors && after.cut.iter().zip(&now.cut).all(|(a, b)| a <= b) {
            let text = |v: &Value| v.as_str().unwrap_or("scene").to_string();
            applied.push(Applied { check: text(&p["check"]), item: text(&p["item"]), target_file, field, old_value, new_value });
            (files, now) = (changed, after);
        }
    }
    clear(&work).map_err(one)?;
    let reverted = rejected.is_some();
    // A round is used by a fix, a revert or an attempt on the tasks, not by only listing them.
    let used = !idle && !closing && (!applied.is_empty() || reverted || attempted);
    let round = was.round + u8::from(used);
    let changed = apply && (!applied.is_empty() || reverted);
    let closed = was.closed || (closing && !idle);
    let plan = plan_of(&now, &files, &name, round, source, applied);
    if apply && !idle {
        if let Some(present) = &rejected {
            // The whole present version is copied before anything is overwritten or removed.
            let all: BTreeSet<String> = present.iter().chain(files.keys()).cloned().collect();
            keep_rejected(dir, was.total, &all).map_err(one)?;
        }
        write_files(dir, &files).map_err(one)?;
        for extra in rejected.iter().flatten().filter(|n| !files.contains_key(*n)) {
            fs::remove_file(dir.join(extra)).map_err(|e| vec![io(e)])?;
        }
        let next_best = notes.join("repair-best.new");
        clear(&next_best).map_err(one)?;
        write_files(&next_best, &files).map_err(one)?;
        clear(&best).map_err(one)?;
        fs::rename(&next_best, &best).map_err(|e| vec![io(e)])?;
        let text = serde_json::to_string_pretty(&plan).expect("json");
        fs::write(dir.join("repair-plan.json"), format!("{text}\n")).map_err(|e| vec![io(e)])?;
        let total = was.total + u32::from(used);
        let state = Note { round, total, to: hash(&files), errors: now.errors, closed, seen: 0 };
        note(dir, "repair.json", &json!(state)).map_err(one)?;
    }
    Ok(json!({
        "ok": true,
        "passed": now.errors == 0,
        "command": "scene repair",
        "applied": changed,
        "round": round,
        "rounds": MAX_ROUNDS,
        "reverted": reverted,
        "closed": closed,
        "errors": now.errors,
        "auto_applied": plan.auto_applied,
        "agent_tasks": plan.agent_tasks,
        "warnings_ignored": plan.warnings_ignored,
        "next": "run scene plan, preview and scene check, then `next`",
    }))
}
