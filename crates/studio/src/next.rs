//! `next`: the one thing to do now, read from the files of a work folder. The folder is where `scene.json` is.
//! Pure: it writes nothing and uses no clock. What cannot be read from the files themselves (which version of an
//! element a sheet shows, what the last check said, which picture was gated) is left in `.studio/` by the
//! commands that did it, as content hashes.

use crate::blueprint::Blueprint;
use crate::critic::{self, gate::Verdict};
use crate::error::StudioError;
use crate::hash::fnv1a64;
use crate::repair_scene::{self, MAX_ROUNDS};
use crate::research::ELEMENT_MAX_BYTES;
use crate::run::blueprint_digest;
use crate::scene::{SceneItem, base_from_look, in_catalog, parse_scene, plan_scene};
use crate::validate::parse_and_validate;
use crate::validate_scene::{load_scene, validate_scene};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const NOTES: &str = ".studio";
const STEPS: u8 = 8;
/// The lines of the layout block in `plan.txt`.
const LAYOUT: [&str; 11] =
    ["PATHS", "HORIZON", "SURFACE", "BOX", "TOUCH", "HIDES", "LIGHT", "VALUE", "ACCENT", "CALM", "GROUPS"];

pub(crate) fn folder(file: &Path) -> &Path {
    file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

fn same_folder(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(folder(a)), fs::canonicalize(folder(b))), (Ok(a), Ok(b)) if a == b)
}

fn hex(bytes: &[u8]) -> String {
    format!("{:016x}", fnv1a64(&[bytes]))
}

fn hash_file(path: &Path) -> Option<String> {
    fs::read(path).ok().map(|b| hex(&b))
}

pub(crate) fn read_json(path: &Path) -> Value {
    fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
}

pub(crate) fn note(dir: &Path, name: &str, value: &Value) -> Result<(), StudioError> {
    let io = |e: std::io::Error| StudioError::new("E_BUILD_IO", "", format!("{NOTES}/{name}: {e}"), "make the work folder writable");
    fs::create_dir_all(dir.join(NOTES)).map_err(io)?;
    fs::write(dir.join(NOTES).join(name), format!("{value}\n")).map_err(io)
}

/// Hash of the element file of `item`, taken before its sheet is drawn.
pub fn element_hash(scene: &Path, item: &str) -> Option<String> {
    hash_file(&folder(scene).join("elements").join(format!("{item}.json")))
}

/// Notes which version of an element its sheet shows. Only for a sheet written beside the scene.
pub fn note_sheet(scene: &Path, item: &str, element: Option<String>, sheet: &Path) -> Result<(), StudioError> {
    match element.filter(|_| same_folder(scene, sheet)) {
        Some(hash) => note(folder(scene), &format!("sheet-{item}.json"), &json!({"element": hash})),
        None => Ok(()),
    }
}

/// Notes the outcome of `scene check`; a pass also starts the repair rounds afresh. Only for a scene with a `look`
/// whose blueprint is beside it.
pub fn note_check(scene: &Path, blueprint: &Path, bp: &Blueprint, report: &Value) -> Result<(), StudioError> {
    let Some(problems) = report["problems"].as_array().filter(|_| same_folder(scene, blueprint)) else {
        return Ok(());
    };
    let first = problems.iter().find(|p| crate::checks::is_error(p));
    let dir = folder(scene);
    let digest = format!("{:016x}", blueprint_digest(bp));
    let passed = report["passed"] == true;
    let mut fixes = read_json(&dir.join(NOTES).join("repair.json"));
    // A repaired version that fails again with nobody changing it: the third time in a row ends the repair. The sixth
    // time in all does too, so that changing and undoing cannot go on for ever.
    let repaired = fixes["to"].as_str().is_some_and(|t| !t.is_empty());
    if !passed && repaired && fixes["closed"] != true {
        let same = repair_scene::version(scene).is_some_and(|v| fixes["to"] == v.as_str());
        let seen = if same { fixes["seen"].as_u64().unwrap_or(0) + 1 } else { 0 };
        let checks = fixes["checks"].as_u64().unwrap_or(0) + u64::from(same);
        fixes["seen"] = seen.into();
        fixes["checks"] = checks.into();
        fixes["closed"] = (seen >= 3 || checks >= 6).into();
        note(dir, "repair.json", &fixes)?;
    }
    if passed && (repaired || fixes["closed"] == true) {
        note(dir, "repair.json", &json!({"round": 0, "total": fixes["total"].as_u64().unwrap_or(0), "to": "", "errors": 0, "closed": false}))?;
    }
    note(dir, "check.json", &json!({"blueprint": digest, "passed": passed, "errors": report["errors"], "warnings": report["warnings"], "first": first}))
}

/// Notes the verdict of `critic gate`, with the state it wrote and the picture it judged. Only beside a `scene.json`.
pub fn note_gate(state: &Path, project: &Path, result: &Value) -> Result<(), StudioError> {
    let dir = folder(state);
    if !dir.join("scene.json").is_file() {
        return Ok(());
    }
    let picture = hash_file(&folder(project).join("preview/flat.png"));
    note(dir, "gate.json", &json!({"state": hash_file(state), "picture": picture, "gate": result}))
}

struct Work<'a> {
    dir: &'a Path,
    scene: &'a Path,
    assets: Option<&'a Path>,
    tool: String,
}

impl Work<'_> {
    fn at(&self, name: &str) -> PathBuf {
        if self.dir == Path::new(".") { PathBuf::from(name) } else { self.dir.join(name) }
    }

    fn arg(&self, name: &str) -> String {
        quote(&self.at(name).display().to_string())
    }

    fn scene_arg(&self) -> String {
        quote(&self.scene.display().to_string())
    }

    fn assets_arg(&self) -> String {
        self.assets.map_or_else(String::new, |a| format!(" --assets {}", quote(&a.display().to_string())))
    }

    /// Plan, preview and check in one line.
    fn rebuild(&self) -> String {
        let (t, s, b, a) = (&self.tool, self.scene_arg(), self.arg("scene-blueprint.json"), self.assets_arg());
        format!(
            "{t} scene plan --scene {s} --out {b}{a} && {t} run --blueprint {b} --out {}{a} --stage preview && {t} scene check --scene {s} --blueprint {b}{a}",
            self.arg("out")
        )
    }
}

pub(crate) fn quote(s: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+=:@%,~".contains(c);
    if !s.is_empty() && s.chars().all(plain) { s.into() } else { format!("'{}'", s.replace('\'', "'\\''")) }
}

fn todo(step: u8, state: &str, why: String, action: String, commands: Vec<String>) -> Value {
    json!({"ok": true, "command": "next", "done": false, "step": step, "steps": STEPS, "state": state,
        "why": why, "do": action, "commands": commands})
}

/// The next action for the scene in the folder of `scene`: `{done, step, steps, state, why, do, commands}`, or
/// `{done: true, paths}`. `tool` is how the caller names this program.
///
/// ```
/// use kilnlight_studio::next::next;
/// use std::path::Path;
/// let v = next(Path::new("no-such-folder/scene.json"), None, "kilnlight-studio");
/// assert_eq!((v["done"].as_bool(), v["state"].as_str()), (Some(false), Some("plan_missing")));
/// ```
pub fn next(scene: &Path, assets: Option<&Path>, tool: &str) -> Value {
    let w = Work { dir: folder(scene), scene, assets, tool: quote(tool) };
    let gate = gated(&w);
    if let Some(g) = gate.as_ref().filter(|g| is_final(&g["gate"]) && !open_failure(&w)) {
        return finish(&w, &g["gate"]);
    }
    plan_text(&w)
        .or_else(|| scene_file(&w))
        .or_else(|| elements(&w))
        .or_else(|| sheets(&w))
        .unwrap_or_else(|| picture(&w, gate.as_ref()))
}

/// The last `scene check` in this folder was of the blueprint with this digest, and failed.
pub(crate) fn check_failed(dir: &Path, digest: &str) -> bool {
    let check = read_json(&dir.join(NOTES).join("check.json"));
    check["passed"] == false && check["blueprint"].as_str() == Some(digest)
}

/// The version that is built failed its check, and its repair rounds are not used up.
fn open_failure(w: &Work) -> bool {
    digest_of(&w.at("scene-blueprint.json")).is_some_and(|d| check_failed(w.dir, &d))
        && read_json(&w.at(NOTES).join("repair.json"))["closed"] != true
}

fn is_final(gate: &Value) -> bool {
    let verdict = serde_json::from_value::<Verdict>(gate["verdict"].clone());
    verdict.is_ok_and(|v| !matches!(v, Verdict::Repair | Verdict::RepairLint))
}

/// The last gate result, if `critic-state.json` is still the one it wrote.
fn gated(w: &Work) -> Option<Value> {
    let g = read_json(&w.at(NOTES).join("gate.json"));
    let state = hash_file(&w.at("critic-state.json"))?;
    (g["state"] == state.as_str()).then_some(g)
}

fn plan_text(w: &Work) -> Option<Value> {
    let layout = w.at("layout-plan.json");
    if layout.is_file() {
        let command = format!("{} scene plan-check --layout {} --scale {}", w.tool, w.arg("layout-plan.json"), w.arg("scale-table.json"));
        let why = match crate::plan_check::check_files(&layout, &w.at("scale-table.json")) {
            Ok(v) if v["passed"] == true => return None,
            Ok(v) => format!("the layout has {} errors. First: {}", v["errors"], v["problems"][0]["message"].as_str().unwrap_or_default()),
            Err(e) => e.first().map_or_else(String::new, |e| format!("{} ({})", e.message, e.hint)),
        };
        return Some(todo(1, "plan_check_failed", why, "fix layout-plan.json or scale-table.json; the command lists all".into(), vec![command]));
    }
    let Ok(bytes) = fs::read(w.at("plan.txt")) else {
        return Some(todo(1, "plan_missing", "layout-plan.json is missing".into(), "write layout-plan.json and scale-table.json (step 1)".into(), vec![]));
    };
    let missing = missing_lines(&String::from_utf8_lossy(&bytes));
    (!missing.is_empty()).then(|| {
        todo(1, "plan_incomplete", format!("the layout block of plan.txt has no filled line for: {}", missing.join(", ")),
            "write each of these lines, starting with its word in capitals (`none` if there is none)".into(), vec![])
    })
}

/// Layout words with nothing after them, on their line or the lines below it. `<...>` is not filled in.
fn missing_lines(text: &str) -> Vec<&'static str> {
    let mut filled = [false; LAYOUT.len()];
    let mut current = None;
    for line in text.lines() {
        let line = line.trim_start_matches(|c: char| !c.is_ascii_alphanumeric() && c != '<');
        let word = LAYOUT.iter().position(|k| {
            line.strip_prefix(k).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphanumeric()))
        });
        let rest = match word {
            Some(k) => {
                current = Some(k);
                &line[LAYOUT[k].len()..]
            }
            None => line,
        };
        let open = rest.split_once('<').is_some_and(|(_, r)| r.contains('>'));
        if let Some(k) = current {
            filled[k] |= !open && rest.chars().any(char::is_alphanumeric);
        }
    }
    LAYOUT.iter().zip(filled).filter(|(_, f)| !f).map(|(k, _)| *k).collect()
}

fn told(faults: &[&Value]) -> String {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let rows: Vec<String> = faults
        .iter()
        .take(3)
        .map(|f| format!("{} {}: {} (fix: {})", s(&f["file"]), s(&f["path"]), s(&f["message"]), s(&f["fix"])))
        .collect();
    let more = if faults.len() > 3 { format!("; and {} more", faults.len() - 3) } else { String::new() };
    format!("{}{more}", rows.join("; "))
}

/// Faults of the scene file itself, or of the element files. A missing source is told by [`elements`].
fn faults(w: &Work, of_scene: bool) -> Vec<Value> {
    let name = w.scene.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let all = validate_scene(w.scene, None).unwrap_or_default();
    all.into_iter().filter(|f| f["code"] != "E_SCENE_NO_SOURCE" && (f["file"] == name.as_str()) == of_scene).collect()
}

fn scene_file(w: &Work) -> Option<Value> {
    if !w.scene.is_file() {
        return Some(todo(2, "scene_missing", "scene.json is missing".into(), "write scene.json with the numbers of the layout (step 2)".into(), vec![]));
    }
    let bad = faults(w, true);
    if !bad.is_empty() {
        let why = format!("scene.json has {} faults: {}", bad.len(), told(&bad.iter().collect::<Vec<_>>()));
        let all = format!("{} scene validate --scene {}", w.tool, w.scene_arg());
        return Some(todo(2, "scene_invalid", why, "fix them in scene.json; the command lists all".into(), vec![all]));
    }
    let spec = parse_scene(&fs::read(w.scene).unwrap_or_default()).ok();
    spec.is_none_or(|s| s.look.is_none()).then(|| {
        todo(2, "scene_without_look", "scene.json has no `look`".into(), "add `look`: canvas, light, shade, materials and lighting".into(), vec![])
    })
}

/// The items that take their drawing from an element file.
fn drawn(w: &Work) -> Vec<SceneItem> {
    let spec = fs::read(w.scene).ok().and_then(|b| parse_scene(&b).ok());
    spec.map_or_else(Vec::new, |s| s.items).into_iter().filter(|i| i.source.is_none()).collect()
}

fn elements(w: &Work) -> Option<Value> {
    let file = |id: &str| w.at("elements").join(format!("{id}.json"));
    let has_source = |id: &str| {
        let small = fs::metadata(file(id)).is_ok_and(|m| m.len() <= ELEMENT_MAX_BYTES);
        // A file that is not JSON is a fault, told below.
        !small || fs::read(file(id)).is_ok_and(|b| serde_json::from_slice::<Value>(&b).map_or(true, |v| !v["source"].is_null()))
    };
    let missing: Vec<String> = drawn(w)
        .into_iter()
        .filter(|i| if file(&i.id).exists() { !has_source(&i.id) } else { !in_catalog(&i.subject) })
        .map(|i| i.id)
        .collect();
    if !missing.is_empty() {
        return Some(todo(3, "elements_missing", format!("these elements are not drawn yet: {}", missing.join(", ")),
            "start one agent per drawing job with the brief of step 3, all at once; each writes elements/<id>.json with `research`, `traits` and `source`, and its sheet".into(), vec![]));
    }
    let bad = faults(w, false);
    (!bad.is_empty()).then(|| {
        let mut files: Vec<&str> = bad.iter().filter_map(|f| f["file"].as_str()).collect();
        files.dedup();
        let all = format!("{} scene validate --scene {}", w.tool, w.scene_arg());
        todo(3, "elements_invalid", format!("faults in {}: {}", files.join(", "), told(&bad.iter().collect::<Vec<_>>())), "fix them; the command lists all".into(), vec![all])
    })
}

fn sheets(w: &Work) -> Option<Value> {
    let stale: Vec<String> = drawn(w)
        .into_iter()
        .filter(|i| {
            element_hash(w.scene, &i.id).is_some_and(|now| {
                let seen = read_json(&w.at(NOTES).join(format!("sheet-{}.json", i.id)));
                seen["element"] != now.as_str() || !w.at(&format!("sheet-{}.png", i.id)).is_file()
            })
        })
        .map(|i| i.id)
        .collect();
    (!stale.is_empty()).then(|| {
        let commands = stale
            .iter()
            .map(|id| format!("{} scene sheet --scene {} --item {id} --out {}", w.tool, w.scene_arg(), w.arg(&format!("sheet-{id}.png"))))
            .collect();
        todo(3, "sheets_stale", format!("no sheet shows the present drawing of: {}", stale.join(", ")),
            "make each sheet, open it, and fix the problems it prints".into(), commands)
    })
}

/// Steps 4 to 7: everything that depends on the preview.
fn picture(w: &Work, gate: Option<&Value>) -> Value {
    let planned = load_scene(w.scene, None).and_then(|spec| {
        let base = base_from_look(&spec).ok_or_else(Vec::new)?;
        plan_scene(&spec, &base, w.assets)
    });
    let bp = match planned {
        Ok(bp) => bp,
        Err(e) => {
            let why = e.first().map_or_else(|| "the scene cannot be planned".into(), |e| format!("the scene cannot be planned: {} ({})", e.message, e.hint));
            return todo(2, "scene_invalid", why, "fix it".into(), vec![w.rebuild()]);
        }
    };
    let digest = format!("{:016x}", blueprint_digest(&bp));
    let on_disk = digest_of(&w.at("scene-blueprint.json"));
    let shown = read_json(&w.at("out/run-log.json"));
    let flat = w.at("out/preview/flat.png");
    let png = fs::read(&flat).ok();
    let fresh = on_disk.as_deref() == Some(digest.as_str()) && shown["blueprint_digest"] == digest.as_str();
    let Some(png) = png.filter(|_| fresh) else {
        return todo(4, "preview_stale", "the preview does not show the present scene and elements".into(),
            "run this line, open out/preview/flat.png and compare it with the layout".into(), vec![w.rebuild()]);
    };
    // The light is compared once, before the first gate.
    if gate.is_none() {
        match fs::read(w.at("before.png")) {
            Err(_) => return todo(5, "light_unproven", "there is no before.png to compare the light with".into(),
                "keep a copy, then set `look.lighting`: a recipe, and one point light at each visible lamp, fire or window".into(),
                vec![format!("cp {} {}", quote(&flat.display().to_string()), w.arg("before.png"))]),
            Ok(b) if b == png => return todo(5, "light_unchanged", "before.png and the preview are the same picture".into(),
                "change `look.lighting` (another recipe, a point light, or one value by 60 or more) until you see it on the subject and on the nearest surface".into(), vec![w.rebuild()]),
            Ok(_) => {}
        }
    }
    let check = read_json(&w.at(NOTES).join("check.json"));
    if check["blueprint"] != digest.as_str() {
        let c = format!("{} scene check --scene {} --blueprint {}{}", w.tool, w.scene_arg(), w.arg("scene-blueprint.json"), w.assets_arg());
        return todo(6, "check_missing", "this scene has not been checked".into(), "run the check".into(), vec![c]);
    }
    let first = &check["first"];
    let problem = format!("[{}] {}: {}", first["check"].as_str().unwrap_or("check"), first["item"].as_str().unwrap_or("scene"), first["message"].as_str().unwrap_or("see scene check"));
    let failing = check["passed"] != true;
    let fixes = read_json(&w.at(NOTES).join("repair.json"));
    if failing && fixes["closed"] != true {
        let round = fixes["round"].as_u64().unwrap_or(0);
        if repair_scene::version(w.scene).is_some_and(|v| fixes["to"] == v.as_str()) {
            return todo(6, "repair_tasks", format!("repair round {} of {MAX_ROUNDS} left {} errors. First: {problem}", round.max(1), check["errors"]),
                "start one agent with studio/agents/repair-agent.md on repair-plan.json (or follow it yourself), then run this line; running it again without a change ends the repair".into(), vec![w.rebuild()]);
        }
        let fix = format!("{} scene repair --scene {}{} --apply", w.tool, w.scene_arg(), w.assets_arg());
        return todo(6, "check_failed", format!("the check has {} errors. First: {problem}", check["errors"]),
            "run both lines: the first applies the exact fixes and lists the rest".into(), vec![fix, w.rebuild()]);
    }
    let hash = hex(&png);
    if let Some(g) = gate.filter(|g| g["picture"] == hash.as_str()) {
        return repair(w, &g["gate"]);
    }
    let mut v = judge(w, &bp, &hash);
    if failing {
        let rounds = fixes["round"].as_u64().unwrap_or(0);
        let after = match rounds {
            0 => "with no change to the files".into(),
            1 => "after 1 repair round".into(),
            n => format!("after {n} repair rounds"),
        };
        v["why"] = format!("{}. The check still fails {after}, so go on with it: {problem}", v["why"].as_str().unwrap_or_default()).into();
    }
    v
}

fn digest_of(path: &Path) -> Option<String> {
    let bp = parse_and_validate(&fs::read(path).ok()?).ok()?;
    Some(format!("{:016x}", blueprint_digest(&bp)))
}

/// The stranger's words, the report and the gate, for the picture with this hash.
fn judge(w: &Work, bp: &Blueprint, hash: &str) -> Value {
    let line = format!("PICTURE {hash}");
    let text = fs::read(w.at("stranger.txt")).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let words = text.replace(&line, "");
    if !text.contains(&line) || words.trim().chars().count() < 80 {
        let why = if text.is_empty() { "stranger.txt is missing" } else { "stranger.txt does not describe this picture" };
        return todo(7, "stranger_missing", why.into(),
            format!("let a new agent describe look-0.png (art-critic, section 1) and write its answer to stranger.txt, first line exactly `{line}`. Then fix what it did not name"),
            vec![format!("cp {} {}", w.arg("out/preview/flat.png"), w.arg("look-0.png"))]);
    }
    let state = critic::load_state(&w.at("critic-state.json"), bp);
    let round = state.as_ref().map_or(1, |s| s.history.len() + 1);
    let report = state.and_then(|s| critic::load_report(&w.at("critic-report.json"), bp, &s));
    let why = match &report {
        Err(e) => Some(e.message.clone()),
        Ok(r) if r.picture.as_deref() != Some(hash) => Some("critic-report.json is not about this picture".into()),
        Ok(_) => None,
    };
    if let Some(why) = why {
        return todo(7, "report_missing", why,
            format!("score the picture you see now (art-critic, sections 2 and 3) in critic-report.json with \"iteration\": {round} and \"picture\": \"{hash}\""), vec![]);
    }
    let gate = format!("{} critic gate --project {} --blueprint {} --report {} --state {}",
        w.tool, w.arg("out/project"), w.arg("scene-blueprint.json"), w.arg("critic-report.json"), w.arg("critic-state.json"));
    todo(7, "gate_missing", "this picture has a report and no verdict".into(), "run the gate".into(), vec![gate])
}

fn repair(w: &Work, gate: &Value) -> Value {
    let report = read_json(&w.at("critic-report.json"));
    // The gate may have lowered a score; the report still has what the critic gave.
    let low = gate["scores"].as_object().or_else(|| report["scores"].as_object()).and_then(|s| {
        critic::report::AXES.iter().filter_map(|a| Some((*a, s.get(*a)?.as_u64()?))).min_by_key(|(_, n)| *n)
    });
    let axis = low.map_or_else(String::new, |(axis, n)| {
        format!("Lowest: {axis} ({n}): {}", report["notes"][axis].as_str().unwrap_or("no note"))
    });
    let reasons: Vec<&str> = gate["reasons"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let left = gate["iterations_left"].as_u64().unwrap_or(0);
    let s = if left == 1 { "" } else { "s" };
    todo(7, "repair", format!("the gate says {}, {left} round{s} left ({}). {axis}", gate["verdict"].as_str().unwrap_or("repair"), reasons.join("; ")),
        "make one visible change that fixes this (redraw, size, place, material or light)".into(), vec![w.rebuild()])
}

fn finish(w: &Work, gate: &Value) -> Value {
    let now = digest_of(&w.at("scene-blueprint.json"));
    let verdict = gate["verdict"].as_str().unwrap_or_default();
    if let Some(n) = gate["restore"].as_u64() {
        let snaps = w.at("snapshots");
        let best = digest_of(&snaps.join(format!("iter_{n}/blueprint.json")));
        if best.is_some() && best != now {
            let c = format!("{} critic restore --snapshots {} --iter {n} --project {} --blueprint {}",
                w.tool, quote(&snaps.display().to_string()), w.arg("out/project"), w.arg("scene-blueprint.json"));
            return todo(8, "restore", format!("the verdict is {verdict}, and round {n} was the best"), "bring it back; do not plan the scene again".into(), vec![c]);
        }
    }
    let log = read_json(&w.at("out/run-log.json"));
    let exports: Vec<&str> = log["outputs"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|o| o.starts_with("export/")).collect();
    let made = !exports.is_empty() && exports.iter().all(|o| w.at("out").join(o).is_file());
    if now.is_none() || log["blueprint_digest"].as_str() != now.as_deref() || !made {
        let c = format!("{} run --blueprint {} --out {}{} --stage all", w.tool, w.arg("scene-blueprint.json"), w.arg("out"), w.assets_arg());
        return todo(8, "export_missing", format!("the verdict is {verdict}, and the final files are not made"), "make them".into(), vec![c]);
    }
    let path = |p: &str| w.at(p).display().to_string();
    let mut check = read_json(&w.at(NOTES).join("check.json"));
    // A restore can bring back a version other than the one checked last. `scene check` notes this blueprint, so
    // this is asked once; a scene that no longer loads cannot be checked and ends as "not checked".
    if check["blueprint"].as_str() != now.as_deref() {
        if load_scene(w.scene, None).is_ok() {
            let c = format!("{} scene check --scene {} --blueprint {}{}", w.tool, w.scene_arg(), w.arg("scene-blueprint.json"), w.assets_arg());
            return todo(8, "check_missing", "the final version has not been checked".into(), "run the check".into(), vec![c]);
        }
        check = Value::Null;
    }
    // After a restore the report in the work folder is the last round's; the snapshot keeps the best round's.
    let report = gate["restore"]
        .as_u64()
        .map(|n| format!("snapshots/iter_{n}/critic-report.json"))
        .filter(|p| w.at(p).is_file())
        .unwrap_or_else(|| "critic-report.json".into());
    let repairs = read_json(&w.at(NOTES).join("repair.json"))["total"].as_u64().unwrap_or(0);
    json!({"ok": true, "command": "next", "done": true, "step": STEPS, "steps": STEPS, "state": "done", "verdict": verdict,
        "check": {"passed": check["passed"], "errors": check["errors"], "warnings": check["warnings"]}, "repairs": repairs,
        "paths": {"picture": path("out/preview/flat.png"), "export": path("out/export"), "project": path("out/project"),
            "report": path(&report)}})
}

/// The result as text: `NOT DONE (step k of n): ...`, or `DONE` with the paths.
pub fn text(v: &Value) -> String {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    if v["done"] == true {
        let paths: Vec<String> = v["paths"].as_object().into_iter().flatten().map(|(k, p)| format!("\n{k}: {}", s(p))).collect();
        let c = &v["check"];
        let checked = if c["passed"].is_null() {
            "not checked".into()
        } else {
            format!("passed {}, {} errors, {} warnings", c["passed"], c["errors"], c["warnings"])
        };
        return format!("DONE\nverdict: {}\ncheck: {checked}\nrepairs: {}{}", s(&v["verdict"]), v["repairs"], paths.concat());
    }
    let commands: Vec<String> = v["commands"].as_array().into_iter().flatten().map(|c| format!("\n  {}", s(c))).collect();
    format!(
        "NOT DONE (step {} of {}): {}.\nDo now: {}.{}\nThen run `next` again. Do not stop or ask before it prints DONE.",
        v["step"], v["steps"], s(&v["why"]).trim_end_matches('.'), s(&v["do"]), commands.concat()
    )
}
