//! `scene validate`, fractional numbers and the command help.

use kilnlight_studio::blueprint::Drawing;
use kilnlight_studio::validate_scene::validate_scene;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn write(name: &str, scene: &Value, element: &Value) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("validate-{name}"));
    fs::create_dir_all(dir.join("elements")).unwrap();
    fs::write(dir.join("scene.json"), scene.to_string()).unwrap();
    fs::write(dir.join("elements/pebble.json"), element.to_string()).unwrap();
    dir.join("scene.json")
}

fn scene() -> Value {
    json!({"schema": 1, "title": "t", "brief": "pebble", "beat": "still", "expressed": {},
        "look": {"canvas": [320, 180], "light": "#ffc878", "shade": "#161a3c", "materials": {"rock": {"colors": ["#808890"]}}},
        "items": [{"id": "pebble", "subject": "pebble", "role": "prop", "plane": "mid_props",
            "at": [100, 100], "h": 20, "real_cm": 5, "on": "air"}]})
}

fn element() -> Value {
    json!({
        "research": {"view": "front", "plan": "none", "aspect": 100,
            "proportions": [{"name": "body", "parts": ["body"], "h": 100, "w": 100}],
            "facts": [{"fact": "a pebble is round", "source": "own knowledge"}]},
        "traits": [{"name": "round", "parts": ["body"]}],
        "source": {"kind": "drawing", "grid": 8, "parts": [{"id": "body", "ramp": "rock", "shape": {"ellipse": [0, 4, 4, 4]}}]}
    })
}

#[test]
fn a_sound_scene_has_no_faults() {
    assert_eq!(validate_scene(&write("sound", &scene(), &element()), None).unwrap(), Vec::<Value>::new());
}

#[test]
fn an_element_file_may_hang_cloth_between_the_hands() {
    let mut e = element();
    e["research"]["proportions"][0]["parts"] = json!(["silk"]);
    e["traits"][0]["parts"] = json!(["silk"]);
    e["source"] = json!({"kind": "drawing", "body": "biped",
        "parts": [{"id": "silk", "ramp": "rock", "cloth": {"span": ["hand-near", "hand-far"], "drop": 22}}]});
    let faults = validate_scene(&write("cloth", &scene(), &e), None).unwrap();
    assert!(faults.iter().all(|f| !f["message"].as_str().unwrap().contains("cloth")), "{faults:#?}");
    assert!(faults.iter().all(|f| !f["message"].as_str().unwrap().contains("shape")), "{faults:#?}");
}

#[test]
fn a_rig_that_is_not_the_body_plans_is_a_fault() {
    let mut e = element();
    e["rig"] = json!({"head": [0, 0]});
    let faults = validate_scene(&write("rig", &scene(), &e), None).unwrap();
    assert!(faults.iter().any(|f| f["code"] == "E_ELEMENT_RIG" && f["file"] == "elements/pebble.json"), "{faults:#?}");
}

#[test]
fn a_texture_name_without_its_size_shows_the_form_to_write() {
    let mut e = element();
    e["source"]["parts"][0]["texture"] = "speckle".into();
    let faults = validate_scene(&write("speckle", &scene(), &e), None).unwrap();
    let fault = faults.iter().find(|f| f["path"] == "/source/parts/0/texture").expect("a texture fault");
    assert_eq!(fault["message"], "\"speckle\" needs a value", "{faults:#?}");
    assert!(fault["fix"].as_str().unwrap().contains("{\"speckle\": 5}"), "{fault}");
}

#[test]
fn every_fault_is_reported_at_once_with_file_path_and_fix() {
    let (mut s, mut e) = (scene(), element());
    s["items"][0]["grid"] = 8.into();
    s["items"][0]["plane"] = "middle".into();
    s["items"].as_array_mut().unwrap().push(json!({"id": "other", "subject": "other", "role": "prop", "plane": "mid_props",
        "on": "pebble", "touches": ["ghost"], "at": [10, 10], "h": 10}));
    e["source"]["parts"][0]["colour"] = "red".into();
    e["research"]["views"] = 1.into();
    let faults = validate_scene(&write("faults", &s, &e), None).unwrap();
    let at: Vec<(&str, &str)> = faults.iter().map(|f| (f["file"].as_str().unwrap(), f["path"].as_str().unwrap())).collect();
    for want in [
        ("scene.json", "/items/0/grid"),
        ("scene.json", "/items/0/plane"),
        ("scene.json", "/items/1/touches"),
        ("scene.json", "/items/1"),
    ] {
        assert!(at.contains(&want), "{want:?} in {faults:#?}");
    }
    // `on: pebble` is right even though pebble itself does not parse.
    assert!(!at.contains(&("scene.json", "/items/1/on")), "{faults:#?}");
    let grid = faults.iter().find(|f| f["path"] == "/items/0/grid").unwrap();
    assert!(grid["fix"].as_str().unwrap().contains("`source` in elements/<id>.json"), "{grid}");
    let plane = faults.iter().find(|f| f["path"] == "/items/0/plane").unwrap();
    assert!(plane["allowed"].as_str().unwrap().contains("mid_props"));

    s["items"][0]["plane"] = "mid_props".into();
    let faults = validate_scene(&write("elements", &s, &e), Some("pebble")).unwrap();
    for path in ["/research/views", "/source/parts/0/colour"] {
        assert!(faults.iter().any(|f| f["file"] == "elements/pebble.json" && f["path"] == path), "{path} in {faults:#?}");
    }
    assert!(faults.iter().all(|f| !f["path"].as_str().unwrap().starts_with("/items/1")), "{faults:#?}");
}

#[test]
fn fractions_round_at_the_parse_boundary() {
    let parse = |v: Value| serde_json::from_value::<Drawing>(v);
    let base = |x: Value, pt: Value, w: Value| {
        json!({"x": x, "y": 9, "h": 16.4, "grid": 16, "parts": [{"id": "a", "ramp": "r", "mirror": 0.4,
            "shape": {"line": {"pts": [pt, [4, 4]], "width": [w, 1]}}}]})
    };
    let whole = parse(base(3.into(), json!([-3, 2]), 2.into())).unwrap();
    let parts = parse(base(2.5.into(), json!([-2.5, 1.6]), 1.5.into())).unwrap();
    assert_eq!(serde_json::to_string(&whole).unwrap(), serde_json::to_string(&parts).unwrap());
    assert!(parse(base(1e18.into(), json!([0, 0]), 1.into())).is_err());
    assert!(parse(base(1.into(), json!([40000.5, 0]), 1.into())).is_err());
    assert!(parse(base(1.into(), json!([0, 0]), (-1.0).into())).is_err());
    assert!(serde_json::from_str::<Value>("NaN").is_err());

    let mut e = element();
    e["source"] = json!({"kind": "drawing", "body": "biped", "pose": {"head": {"turn": 4.5, "move": [0.6, 0]}}});
    let faults = validate_scene(&write("pose", &scene(), &e), None).unwrap();
    assert!(faults.iter().all(|f| !f["message"].as_str().unwrap().contains("type")), "{faults:#?}");
}

#[test]
fn help_of_one_command_shows_only_that_command() {
    let out = Command::new(env!("CARGO_BIN_EXE_kilnlight-studio")).args(["scene", "validate", "--help"]).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success() && text.contains("scene validate --scene"), "{text}");
    assert!(!text.contains("blueprint") && !text.contains("scene sheet"), "{text}");
    assert_eq!(text.split("example:\n").nth(1).unwrap().trim_end().lines().count(), 2, "{text}");
}

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cli(args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_kilnlight-studio")).arg("--json").args(args).output().unwrap();
    serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{args:?}: {}", String::from_utf8_lossy(&out.stderr)))
}

/// Runs `validate`, `plan` and `sheet --item` on a scene and demands one verdict from all three. A `sheet`
/// reads one item, so a fault is seen by at least one of them.
fn verdict(path: &std::path::Path) -> (bool, Value) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let scene: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let name = path.to_str().unwrap();
    let out = dir.join(format!("verdict-{:?}", std::thread::current().id()));
    let out = out.to_str().unwrap();
    let report = cli(&["scene", "validate", "--scene", name]);
    let valid = report["passed"] == true;
    let mut plan = vec!["scene", "plan", "--scene", name, "--out", out];
    let base = repo().join("studio/scenes/pirate-cove.base.blueprint.json");
    let look = !scene["look"].is_null();
    if !look {
        let night = path.with_file_name(path.file_name().unwrap().to_str().unwrap().replace(".scene.", ".base.blueprint."));
        let base = if night.is_file() && night != path { night } else { base };
        plan.extend(["--base", base.to_str().unwrap()]);
        assert_eq!(cli(&plan)["ok"], true, "{name}");
        assert!(valid, "{name}: {report}");
        return (valid, report);
    }
    let planned = cli(&plan);
    assert_eq!(planned["ok"] == true, valid, "{name}: validate {report}\nplan {planned}");
    let sheets = scene["items"].as_array().unwrap().iter().map(|item| {
        let sheet = cli(&["scene", "sheet", "--scene", name, "--item", item["id"].as_str().unwrap(), "--out", out]);
        // A backdrop without a drawing has no sheet.
        let fine = sheet["command"] == "scene sheet"
            || (item["role"] == "backdrop" && sheet["errors"][0]["code"] == "E_SCENE_SHEET");
        (fine, sheet)
    });
    let sheets: Vec<_> = sheets.collect();
    assert_eq!(sheets.iter().all(|s| s.0), valid, "{name}: validate {report}\nsheets {sheets:?}");
    (valid, report)
}

fn blocks(file: &str) -> Vec<Value> {
    let text = fs::read_to_string(repo().join(file)).unwrap();
    text.split("```json\n").skip(1).map(|b| serde_json::from_str(b.split("```").next().unwrap()).unwrap()).collect()
}

fn ramps_of(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            if let Some(r) = m.get("ramp").and_then(Value::as_str) {
                out.push(r.into());
            }
            if let Some(r) = m.get("ramps").and_then(Value::as_object) {
                out.extend(r.values().filter_map(Value::as_str).map(String::from));
            }
            m.values().for_each(|v| ramps_of(v, out));
        }
        Value::Array(a) => a.iter().for_each(|v| ramps_of(v, out)),
        _ => {}
    }
}

/// A scene around one `source` (or a whole element file), so that a fragment can be run.
fn around(name: &str, element: &Value, part: &str) -> PathBuf {
    let mut element = element.clone();
    if element.get("kind").is_some() {
        element = json!({"source": element});
        element["research"] = json!({"view": "side", "plan": "none", "aspect": 100,
            "proportions": [{"name": "p", "parts": [part], "h": 50, "w": 50}],
            "facts": [{"fact": "a", "source": "own knowledge"}]});
        element["traits"] = json!([{"name": "p", "parts": [part]}]);
    }
    let mut ramps = Vec::new();
    ramps_of(&element, &mut ramps);
    if let Some(body) = element["source"]["body"].as_str() {
        // An unknown body has no file.
        let text = fs::read_to_string(repo().join(format!("studio/bodies/{body}.json"))).unwrap_or("{}".into());
        ramps_of(&serde_json::from_str(&text).unwrap(), &mut ramps);
    }
    let materials: serde_json::Map<_, _> = ramps.into_iter().map(|r| (r, json!({"colors": ["#808890"]}))).collect();
    let mut s = scene();
    s["look"]["materials"] = materials.into();
    s["items"][0]["h"] = 100.into();
    s["items"][0]["at"] = json!([160, 170]);
    write(name, &s, &element)
}

#[test]
fn every_example_gets_one_verdict_from_validate_sheet_and_plan() {
    for entry in fs::read_dir(repo().join("studio/scenes")).unwrap() {
        let path = entry.unwrap().path();
        if path.to_str().unwrap().ends_with(".scene.json") {
            assert!(verdict(&path).0, "{path:?}");
        }
    }
    for entry in fs::read_dir(repo().join("studio/bodies")).unwrap() {
        let path = entry.unwrap().path();
        let body = path.file_stem().unwrap().to_str().unwrap().to_string();
        let file: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let part = file["source"]["parts"][0]["id"].as_str().unwrap();
        // The plan by name, and its file used as an element file (no research: rejected by all).
        verdict(&around(&format!("file-{body}"), &file, part));
        let mut source = json!({"kind": "drawing", "body": body});
        let ramps: Vec<String> = {
            let mut r = Vec::new();
            ramps_of(&file, &mut r);
            r
        };
        source["ramps"] = ramps.iter().map(|r| (r.clone(), Value::from(r.as_str()))).collect::<serde_json::Map<_, _>>().into();
        let (valid, report) = verdict(&around(&format!("body-{body}"), &source, part));
        assert!(valid, "{body}: {report}");
    }

    let skill = blocks("studio/skills/scene-blueprint/SKILL.md");
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("validate-worked");
    fs::create_dir_all(dir.join("elements")).unwrap();
    for (name, scene, elements) in [("smallest", &skill[0], &[][..]), ("worked", &skill[1], &[("lantern", 2), ("snail", 3)][..])] {
        let path = dir.join(format!("{name}.json"));
        fs::write(&path, scene.to_string()).unwrap();
        for (id, block) in elements {
            fs::write(dir.join(format!("elements/{id}.json")), skill[*block].to_string()).unwrap();
        }
        let (valid, report) = verdict(&path);
        assert!(valid, "{name}: {report}");
    }
    let (valid, report) = verdict(&around("crate", &skill[5], "box"));
    assert!(valid, "{report}");
    let mut with_item = scene();
    with_item["look"]["materials"] = json!({"wood": {"colors": ["#806040"]}});
    with_item["items"] = json!([skill[4], {"id": "ground", "subject": "ground", "role": "backdrop", "plane": "far_silhouette",
        "source": {"kind": "ground", "ramp": "wood", "rect": [0, 150, 320, 30]}}]);
    // The item example without its element file: rejected by all three.
    let path = dir.join("item.json");
    fs::write(&path, with_item.to_string()).unwrap();
    assert!(!verdict(&path).0);

    for (i, source) in blocks("studio/skills/element-artist/SKILL.md").iter().enumerate() {
        let part = match source["body"].as_str() {
            Some("biped") => "torso",
            Some(_) => "body",
            None => "pot",
        };
        let (valid, report) = verdict(&around(&format!("artist-{i}"), source, part));
        assert!(valid, "element-artist block {i}: {report}");
    }
    let mut researched = blocks("studio/agents/researcher.md")[0].clone();
    researched["source"] = json!({"kind": "drawing", "body": "biped"});
    verdict(&around("researcher", &researched, "torso"));
}

#[test]
fn what_the_loader_rejects_validate_rejects_too() {
    let posed = |parts: Value| json!({"kind": "drawing", "body": "biped", "parts": parts});
    let coat = |extra: (&str, Value)| {
        let mut part = json!({"id": "coat", "ramp": "main", "shape": {"ellipse": [0, 24, 8, 8]}});
        part[extra.0] = extra.1;
        posed(json!([part]))
    };
    let mut held = coat(("on", "hand-near".into()));
    held["parts"][0]["behind"] = "torso".into();
    held["parts"][0]["level"] = true.into();
    held["ramps"] = json!({"main": "main", "accent": "accent", "dark": "dark", "skin": "skin"});
    let (valid, report) = verdict(&around("held", &held, "torso"));
    assert!(valid, "on, behind and level are the loader's: {report}");
    for (name, source) in [
        ("colour", coat(("colour", "red".into()))),
        ("joint", coat(("on", "wing".into()))),
        ("behind", coat(("behind", "nothing".into()))),
        ("level", coat(("level", 3.into()))),
        ("body", json!({"kind": "drawing", "body": "dragon"})),
        ("flat", json!({"kind": "drawing", "grid": 8, "parts": [{"id": "a", "on": "torso", "ramp": "main", "shape": {"ellipse": [0, 4, 4, 4]}}]})),
    ] {
        let (valid, report) = verdict(&around(&format!("bad-{name}"), &source, "torso"));
        assert!(!valid, "{name}: {report}");
    }
    for (name, change) in [
        ("real-cm", ("real_cm", Value::Null)),
        ("support", ("on", "ghost".into())),
        ("field", ("grid", 8.into())),
    ] {
        let mut s = scene();
        s["items"][0][change.0] = change.1;
        let (valid, report) = verdict(&write(&format!("bad-{name}"), &s, &element()));
        assert!(!valid, "{name}: {report}");
    }
    let mut e = element();
    e["traits"][0]["parts"] = json!(["wing"]);
    assert!(!verdict(&write("bad-trait", &scene(), &e)).0);
    let mut e = element();
    e.as_object_mut().unwrap().remove("research");
    assert!(!verdict(&write("bad-research", &scene(), &e)).0);
}
