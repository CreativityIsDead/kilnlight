//! `scene repair` on the worked example of the scene-blueprint skill: a lantern and a snail.

use kilnlight_studio::repair_scene::{RepairPlan, repair};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The example's `scene.json`, lantern and snail in a new folder.
fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("repair-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("elements")).unwrap();
    let text = fs::read_to_string(root().join("studio/skills/scene-blueprint/SKILL.md")).unwrap();
    let blocks = text.split("```json\n").skip(2).map(|b| b.split("```").next().unwrap());
    for (file, block) in ["scene.json", "elements/lantern.json", "elements/snail.json"].iter().zip(blocks) {
        fs::write(dir.join(file), block).unwrap();
    }
    dir
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn edit(path: &Path, f: impl FnOnce(&mut Value)) {
    let mut v = read(path);
    f(&mut v);
    fs::write(path, v.to_string()).unwrap();
}

fn run(dir: &Path, apply: bool) -> Value {
    repair(&dir.join("scene.json"), None, apply).unwrap()
}

/// A word of the brief that nothing shows: no patch can fix it.
fn add_trumpet(dir: &Path) {
    edit(&dir.join("scene.json"), |v| v["brief"] = "A snail resting by a paper lantern at night, trumpet".into());
}

/// A trait of the lantern whose only part is painted over: no patch can fix it either.
fn hide_a_trait(dir: &Path) {
    edit(&dir.join("elements/lantern.json"), |v| {
        let handle = json!({"id": "handle", "ramp": "shell", "shape": {"ellipse": [0, 18, 2, 2]}});
        v["source"]["parts"].as_array_mut().unwrap().insert(0, handle);
        v["traits"].as_array_mut().unwrap().push(json!({"name": "handle", "parts": ["handle"]}));
    });
}

fn checks(list: &Value) -> Vec<&str> {
    list.as_array().unwrap().iter().map(|t| t["check"].as_str().unwrap()).collect()
}

#[test]
fn an_exact_fix_is_applied_to_the_scene_only() {
    let dir = work("h");
    edit(&dir.join("scene.json"), |v| v["items"][2]["h"] = 20.into());
    let elements = [fs::read(dir.join("elements/lantern.json")).unwrap(), fs::read(dir.join("elements/snail.json")).unwrap()];
    let v = run(&dir, true);
    assert_eq!(checks(&v["auto_applied"]), ["scale"], "{v}");
    assert_eq!(v["auto_applied"][0]["old_value"], 20);
    assert_eq!((v["errors"].as_u64(), v["passed"].as_bool(), v["round"].as_u64()), (Some(0), Some(true), Some(1)), "{v}");
    assert_eq!(read(&dir.join("scene.json"))["items"][2]["h"], v["auto_applied"][0]["new_value"]);
    assert_ne!(read(&dir.join("scene.json"))["items"][2]["h"], 20);
    assert_eq!(elements, [fs::read(dir.join("elements/lantern.json")).unwrap(), fs::read(dir.join("elements/snail.json")).unwrap()]);
    assert!(dir.join("repair-plan.json").is_file());
}

#[test]
fn without_apply_nothing_of_the_user_changes() {
    let dir = work("dry");
    edit(&dir.join("scene.json"), |v| v["items"][2]["h"] = 20.into());
    let before = fs::read(dir.join("scene.json")).unwrap();
    let v = run(&dir, false);
    assert_eq!(checks(&v["auto_applied"]), ["scale"], "{v}");
    assert_eq!(fs::read(dir.join("scene.json")).unwrap(), before);
    assert!(!dir.join(".studio/repair.json").exists() && !dir.join("repair-plan.json").exists());
}

#[test]
fn warnings_alone_leave_the_scene_as_it_is() {
    let dir = work("warn");
    // From a height that is a `scale` error (20) up to the shipped one (72): the warning band of the check,
    // 15% beyond the bound, lies between.
    let found = (20..=72).find(|h| {
        edit(&dir.join("scene.json"), |v| v["items"][2]["h"] = (*h).into());
        let v = run(&dir, false);
        v["errors"] == 0 && !v["warnings_ignored"].as_array().unwrap().is_empty()
    });
    assert!(found.is_some(), "no lantern height in 20..=72 gives warnings and no error; choose another scene");
    let before = fs::read(dir.join("scene.json")).unwrap();
    let v = run(&dir, true);
    assert_eq!(v["passed"], true, "{v}");
    assert!(v["auto_applied"].as_array().unwrap().is_empty(), "{v}");
    assert!(!v["warnings_ignored"].as_array().unwrap().is_empty(), "{v}");
    assert_eq!(fs::read(dir.join("scene.json")).unwrap(), before);
}

#[test]
fn a_drawing_off_the_canvas_is_moved_back() {
    let dir = work("off");
    edit(&dir.join("scene.json"), |v| v["items"][3]["at"] = json!([4, 166]));
    let v = run(&dir, true);
    let moved = v["auto_applied"].as_array().unwrap().iter().any(|a| a["check"] == "off_canvas" && a["field"] == "snail.at");
    assert!(moved, "{v}");
    assert_ne!(read(&dir.join("scene.json"))["items"][3]["at"], json!([4, 166]));
}

#[test]
fn what_no_patch_fixes_becomes_a_task() {
    let dir = work("brief");
    add_trumpet(&dir);
    let v = run(&dir, true);
    assert_eq!(v["auto_applied"], json!([]), "{v}");
    // Listing tasks changes no file and uses no round.
    assert_eq!((v["applied"].as_bool(), v["round"].as_u64()), (Some(false), Some(0)), "{v}");
    assert_eq!(checks(&v["agent_tasks"]), ["brief"], "{v}");
    let task = &v["agent_tasks"][0];
    assert_eq!((task["kind"].as_str(), task["target_file"].as_str()), (Some("brief_coverage"), Some("scene.json")));
    assert_eq!(v["passed"], false);
}

#[test]
fn a_framing_task_is_done_in_the_scene_file() {
    let dir = work("framing");
    edit(&dir.join("scene.json"), |v| v["items"][2]["h"] = 20.into());
    // With the rounds used up the call patches nothing, so the size stays a task.
    fs::create_dir_all(dir.join(".studio")).unwrap();
    fs::write(dir.join(".studio/repair.json"), json!({"round": 3}).to_string()).unwrap();
    let v = run(&dir, false);
    assert_eq!(v["auto_applied"], json!([]), "{v}");
    let task = &v["agent_tasks"][0];
    assert_eq!((task["check"].as_str(), task["suggested_lever"].as_str()), (Some("scale"), Some("framing")), "{v}");
    assert_eq!(task["target_file"], "scene.json");
}

#[test]
fn the_same_version_does_not_use_a_round() {
    let dir = work("same");
    add_trumpet(&dir);
    assert_eq!(run(&dir, true)["round"], 0);
    assert_eq!(run(&dir, true)["round"], 0);
}

#[test]
fn a_fix_never_cuts_an_item_off_the_canvas() {
    let dir = work("cut");
    // Too small, and so high up that growing it where it is would push its top off the canvas.
    edit(&dir.join("scene.json"), |v| {
        v["items"][2]["h"] = 20.into();
        v["items"][2]["at"] = json!([224, 35]);
    });
    run(&dir, true);
    let lantern = read(&dir.join("scene.json"))["items"][2].clone();
    assert!(lantern["at"][1].as_i64() >= lantern["h"].as_i64(), "{lantern}");
}

#[test]
fn a_version_that_is_no_better_is_put_aside() {
    let dir = work("revert");
    add_trumpet(&dir);
    run(&dir, true);
    let best = read(&dir.join("scene.json"));
    edit(&dir.join("scene.json"), |v| v["look"]["seed"] = 9.into());
    let v = run(&dir, true);
    assert_eq!((v["reverted"].as_bool(), v["round"].as_u64()), (Some(true), Some(1)), "{v}");
    assert_eq!(read(&dir.join("scene.json")), best);
    assert_eq!(read(&dir.join(".studio/repair-rejected-0/scene.json"))["look"]["seed"], 9);
}

#[test]
fn a_better_version_is_kept() {
    let dir = work("better");
    add_trumpet(&dir);
    hide_a_trait(&dir);
    let v = run(&dir, true);
    assert_eq!(v["errors"], 2, "{v}");
    let traits = v["agent_tasks"].as_array().unwrap().iter().find(|t| t["check"] == "missing_traits").unwrap();
    assert_eq!(traits["target_file"], "elements/lantern.json");
    edit(&dir.join("elements/lantern.json"), |v| {
        v["traits"].as_array_mut().unwrap().pop();
    });
    let v = run(&dir, true);
    assert_eq!((v["reverted"].as_bool(), v["round"].as_u64(), v["errors"].as_u64()), (Some(false), Some(1), Some(1)), "{v}");
    assert_eq!(read(&dir.join("elements/lantern.json"))["traits"].as_array().unwrap().len(), 3);
}

#[test]
fn a_patch_that_does_not_help_is_dropped() {
    let dir = work("dark");
    // Black materials: more ambient light cannot make this picture bright enough.
    edit(&dir.join("scene.json"), |v| {
        v["look"]["lighting"] = json!({"ambient": 0});
        for (i, material) in v["look"]["materials"].as_object_mut().unwrap().values_mut().enumerate() {
            // Two colours of its own each: a palette needs at least four.
            *material = json!({"colors": [format!("#0404{:02x}", 6 + 2 * i), format!("#0404{:02x}", 7 + 2 * i)]});
        }
    });
    let v = run(&dir, true);
    let lit = v["auto_applied"].as_array().unwrap().iter().any(|a| a["field"] == "look.lighting.ambient");
    assert!(!lit, "{v}");
    assert!(checks(&v["agent_tasks"]).contains(&"tone"), "{v}");
    assert_eq!(read(&dir.join("scene.json"))["look"]["lighting"]["ambient"], 0);
}

#[test]
fn schema_is_current() {
    let path = root().join("schemas/repair-plan.v1.schema.json");
    let generated = serde_json::to_string_pretty(&schemars::schema_for!(RepairPlan)).unwrap() + "\n";
    if std::env::var_os("KILN_BLESS").is_some() {
        fs::write(&path, &generated).unwrap();
    }
    let committed = fs::read_to_string(&path).unwrap_or_default();
    assert!(committed == generated, "repair-plan.v1.schema.json is stale; rerun with KILN_BLESS=1");
}
