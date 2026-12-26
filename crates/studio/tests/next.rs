//! `next` walks a work folder from nothing to DONE, using only the commands it prints itself.

use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("next-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("elements")).unwrap();
    dir
}

fn next(dir: &Path) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_kilnlight-studio"))
        .args(["--json", "next", "--scene", "scene.json"])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

/// The state now. It must name an action, and asking again must change nothing.
fn state(dir: &Path) -> String {
    let v = next(dir);
    assert_eq!(v, next(dir));
    assert!(v["done"] == true || !v["do"].as_str().unwrap().is_empty());
    v["state"].as_str().unwrap().into()
}

/// Runs what `next` prints, in a shell, as an agent does.
fn obey(dir: &Path, expect: &str) {
    let v = next(dir);
    assert_eq!(v["state"], expect, "{v}");
    let commands = v["commands"].as_array().unwrap();
    assert!(!commands.is_empty(), "{v}");
    for c in commands {
        let out = Command::new("sh").args(["-c", c.as_str().unwrap()]).current_dir(dir).output().unwrap();
        // 3: ran and found problems.
        assert!(matches!(out.status.code(), Some(0 | 3)), "{c}: {}", String::from_utf8_lossy(&out.stderr));
    }
}

const PLAN: &str = "a snail\nPATHS /w\nHORIZON y 128\nSURFACE ground 128\nBOX snail x 1..2\nTOUCH none\nHIDES none\nLIGHT:\n - lantern at [224, 116]\nVALUE background = dark\nACCENT orange\nCALM x 1..2\nGROUPS one\n";

/// The worked example of the scene-blueprint skill: `scene.json`, lantern, snail.
fn example() -> Vec<String> {
    let text = fs::read_to_string(root().join("studio/skills/scene-blueprint/SKILL.md")).unwrap();
    text.split("```json\n").skip(2).take(3).map(|b| b.split("```").next().unwrap().to_string()).collect()
}

fn edit(path: &Path, f: impl FnOnce(&mut Value)) {
    let mut v: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    f(&mut v);
    fs::write(path, v.to_string()).unwrap();
}

fn picture(dir: &Path) -> String {
    let v = next(dir);
    assert_eq!(v["state"], "stranger_missing", "{v}");
    v["do"].as_str().unwrap().split("PICTURE ").nth(1).unwrap()[..16].into()
}

fn describe(dir: &Path) -> String {
    let hash = picture(dir);
    fs::write(dir.join("stranger.txt"), format!("PICTURE {hash}\n{}", "A snail beside a glowing paper lantern at night. ".repeat(3))).unwrap();
    hash
}

fn score(dir: &Path, iteration: u8, picture: &str, n: u8) {
    let axes = kilnlight_studio::critic::report::AXES;
    let map = |v: Value| axes.iter().map(|a| (a.to_string(), v.clone())).collect::<serde_json::Map<_, _>>();
    let report = json!({"schema": 1, "iteration": iteration, "picture": picture, "scores": map(n.into()), "notes": map("the shell is a flat sheet".into())});
    fs::write(dir.join("critic-report.json"), report.to_string()).unwrap();
}

#[test]
fn next_leads_from_an_empty_folder_to_done() {
    let dir = scratch("walk");
    let write = |name: &str, text: &str| fs::write(dir.join(name), text).unwrap();
    assert_eq!(state(&dir), "plan_missing");
    write("plan.txt", &PLAN.replace("ACCENT orange", "ACCENT <colour>").replace("CALM x 1..2\n", ""));
    let v = next(&dir);
    assert_eq!(v["state"], "plan_incomplete");
    assert!(v["why"].as_str().unwrap().ends_with("no filled line for: ACCENT, CALM"), "{v}");
    write("plan.txt", PLAN);

    let files = example();
    assert_eq!(state(&dir), "scene_missing");
    write("scene.json", &files[0].replace("\"depth\": 70", "\"deep\": 70"));
    let v = next(&dir);
    assert_eq!(v["state"], "scene_invalid");
    assert!(v["why"].as_str().unwrap().contains("unknown field `deep`"), "{v}");
    write("scene.json", &files[0]);

    let v = next(&dir);
    assert_eq!((v["state"].as_str(), v["step"].as_u64()), (Some("elements_missing"), Some(3)));
    assert!(v["why"].as_str().unwrap().ends_with("lantern, snail"), "{v}");
    write("elements/lantern.json", &files[1]);
    // Researched, not drawn.
    write("elements/snail.json", &files[2]);
    edit(&dir.join("elements/snail.json"), |v| { v.as_object_mut().unwrap().remove("source"); });
    assert!(next(&dir)["why"].as_str().unwrap().ends_with(": snail"));
    write("elements/snail.json", &files[2].replace("\"grid\": 34", "\"grit\": 34"));
    let v = next(&dir);
    assert_eq!(v["state"], "elements_invalid");
    assert!(v["why"].as_str().unwrap().contains("elements/snail.json"), "{v}");
    write("elements/snail.json", &files[2]);

    obey(&dir, "sheets_stale");
    assert_eq!(state(&dir), "preview_stale");
    // A redraw makes its own sheet stale, and only that.
    write("elements/snail.json", &files[2].replace("[-5, 15, 16, 15]", "[-5, 15, 16, 14]"));
    assert!(next(&dir)["why"].as_str().unwrap().ends_with(": snail"));
    obey(&dir, "sheets_stale");
    obey(&dir, "preview_stale");
    obey(&dir, "light_unproven");
    assert_eq!(state(&dir), "light_unchanged");
    edit(&dir.join("scene.json"), |v| v["look"]["lighting"]["points"][0]["intensity"] = 250.into());
    obey(&dir, "preview_stale");

    // A problem of the check is told, and goes away with its cause.
    let good = fs::read(dir.join("scene.json")).unwrap();
    edit(&dir.join("scene.json"), |v| v["items"][2]["h"] = 20.into());
    obey(&dir, "preview_stale");
    let v = next(&dir);
    assert_eq!(v["state"], "check_failed");
    assert!(v["why"].as_str().unwrap().contains("[scale] lantern: "), "{v}");
    // The printed lines repair it, and the check passes.
    obey(&dir, "check_failed");
    picture(&dir);
    fs::write(dir.join("scene.json"), &good).unwrap();
    obey(&dir, "preview_stale");

    let first = describe(&dir);
    assert_eq!(state(&dir), "report_missing");
    score(&dir, 1, "0000000000000000", 3);
    assert_eq!(state(&dir), "report_missing");
    score(&dir, 1, &first, 3);
    edit(&dir.join("critic-report.json"), |v| v["stranger_faults"] = json!([{"kind": "light", "what": "lantern glow"}]));
    obey(&dir, "gate_missing");
    let v = next(&dir);
    assert_eq!(v["state"], "repair");
    assert!(v["why"].as_str().unwrap().contains("2 rounds left") && v["why"].as_str().unwrap().contains("Lowest: lighting_consistency (2): the shell"), "{v}");

    // A changed picture needs new eyes and a new report. One worse round does not end the loop.
    edit(&dir.join("scene.json"), |v| v["look"]["lighting"]["ambient"] = 140.into());
    obey(&dir, "preview_stale");
    let second = describe(&dir);
    assert_ne!(first, second);
    assert_eq!(state(&dir), "report_missing");
    score(&dir, 2, &second, 2);
    obey(&dir, "gate_missing");
    assert_eq!(state(&dir), "repair");

    // The third round is the cap: the loop ends and brings the best back.
    edit(&dir.join("scene.json"), |v| v["look"]["lighting"]["ambient"] = 210.into());
    obey(&dir, "preview_stale");
    let third = describe(&dir);
    assert_eq!(state(&dir), "report_missing");
    score(&dir, 3, &third, 2);
    obey(&dir, "gate_missing");
    obey(&dir, "restore");
    obey(&dir, "export_missing");
    // The last check was of round 3, so the restored round 1 is checked before DONE.
    obey(&dir, "check_missing");
    let v = next(&dir);
    assert_eq!((v["done"].as_bool(), v["verdict"].as_str()), (Some(true), Some("stop_max_iter")), "{v}");
    assert!(dir.join(v["paths"]["export"].as_str().unwrap()).is_dir());
    assert_eq!(v["repairs"], 1, "{v}");
    assert_eq!(v["check"]["passed"], true, "{v}");
    assert!(v["paths"]["report"].as_str().unwrap().ends_with("snapshots/iter_1/critic-report.json"), "{v}");
    // A final verdict does not end the work on a version that failed its check. Round 1, the good scene, was restored.
    fs::write(dir.join("scene.json"), &good).unwrap();
    let log: Value = serde_json::from_slice(&fs::read(dir.join("out/run-log.json")).unwrap()).unwrap();
    edit(&dir.join(".studio/check.json"), |v| {
        v["blueprint"] = log["blueprint_digest"].clone();
        v["passed"] = false.into();
    });
    assert_eq!(state(&dir), "check_failed");
    edit(&dir.join(".studio/check.json"), |v| v["passed"] = true.into());
    let text = kilnlight_studio::next::text(&v);
    assert!(text.starts_with("DONE\n") && text.contains("out/preview/flat.png"), "{text}");
    fs::remove_dir_all(dir.join("out/export")).unwrap();
    assert_eq!(state(&dir), "export_missing");
}

/// The example with a word in the brief that nothing shows, so no patch can fix it; built, not yet checked.
fn unfixable(name: &str) -> PathBuf {
    let dir = scratch(name);
    let files = example();
    fs::write(dir.join("plan.txt"), PLAN).unwrap();
    fs::write(dir.join("elements/lantern.json"), &files[1]).unwrap();
    fs::write(dir.join("elements/snail.json"), &files[2]).unwrap();
    fs::write(dir.join("before.png"), "another picture").unwrap();
    fs::write(dir.join("scene.json"), &files[0]).unwrap();
    edit(&dir.join("scene.json"), |v| v["brief"] = "A snail resting by a paper lantern at night, trumpet".into());
    obey(&dir, "sheets_stale");
    obey(&dir, "preview_stale");
    dir
}

#[test]
fn rebuilds_without_a_change_end_the_repair() {
    let dir = unfixable("unchanged");
    obey(&dir, "check_failed");
    for _ in 0..2 {
        assert_eq!(state(&dir), "repair_tasks");
        obey(&dir, "repair_tasks");
    }
    let v = next(&dir);
    assert_eq!(v["state"], "stranger_missing", "{v}");
    assert!(v["why"].as_str().unwrap().contains("still fails with no change to the files"), "{v}");
}

#[test]
fn changing_and_undoing_ends_the_repair_at_the_sixth_check() {
    let dir = unfixable("undo");
    obey(&dir, "check_failed");
    let rebuild = next(&dir)["commands"][0].as_str().unwrap().to_string();
    let run = || Command::new("sh").args(["-c", &rebuild]).current_dir(&dir).output().unwrap();
    let repaired = fs::read(dir.join("scene.json")).unwrap();
    for n in 0..5 {
        assert_eq!(state(&dir), "repair_tasks", "undo {n}");
        edit(&dir.join("scene.json"), |v| v["look"]["seed"] = (20 + n).into());
        run();
        fs::write(dir.join("scene.json"), &repaired).unwrap();
        run();
    }
    assert_eq!(state(&dir), "stranger_missing");
}

#[test]
fn after_three_repair_rounds_the_critic_goes_on() {
    let dir = unfixable("stuck");
    // The first repair only lists the tasks; each of the next three follows an attempt on them.
    for n in 1..=4 {
        obey(&dir, "check_failed");
        assert_eq!(state(&dir), "repair_tasks");
        edit(&dir.join("scene.json"), |v| v["look"]["seed"] = (10 + n).into());
        obey(&dir, "preview_stale");
    }
    obey(&dir, "check_failed");
    let v = next(&dir);
    assert_eq!(v["state"], "stranger_missing", "{v}");
    assert!(v["why"].as_str().unwrap().contains("still fails after 3 repair rounds"), "{v}");
}

#[test]
fn a_faulty_layout_stops_at_step_1() {
    let dir = scratch("layout-bad");
    let fixture = root().join("crates/studio/tests/fixtures/tailor");
    for name in ["layout-plan.json", "scale-table.json"] {
        fs::copy(fixture.join(name), dir.join(name)).unwrap();
    }
    assert_eq!(state(&dir), "plan_check_failed");
    assert_eq!(next(&dir)["step"], 1);
}

#[test]
fn a_passing_layout_needs_no_plan_txt() {
    let dir = scratch("layout-good");
    for name in ["layout-plan", "scale-table"] {
        let example = root().join(format!("studio/skills/scene-blueprint/{name}.example.json"));
        fs::copy(example, dir.join(format!("{name}.json"))).unwrap();
    }
    assert_eq!(state(&dir), "scene_missing");
}

#[test]
fn a_folder_with_spaces_and_text_output() {
    let dir = scratch("a b");
    fs::write(dir.join("plan.txt"), PLAN).unwrap();
    for (name, text) in ["scene.json", "elements/lantern.json", "elements/snail.json"].iter().zip(example()) {
        fs::write(dir.join(name), text).unwrap();
    }
    let v = kilnlight_studio::next::next(&dir.join("scene.json"), None, "kilnlight-studio");
    let text = kilnlight_studio::next::text(&v);
    assert!(text.starts_with("NOT DONE (step 3 of 8): "), "{text}");
    assert!(text.contains("next-a b/scene.json' --item lantern --out '"), "{text}");
}
