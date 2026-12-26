use kilnlight_studio::error::StudioError;
use kilnlight_studio::research::{PLANS, load_elements};
use kilnlight_studio::scene::{SceneSpec, base_from_look, parse_scene, plan_scene};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn octopus() -> Value {
    serde_json::from_slice(&fs::read(root().join("studio/scenes/octopus-bar.scene.json")).unwrap()).unwrap()
}

fn spec(v: &Value) -> SceneSpec {
    parse_scene(&serde_json::to_vec(v).unwrap()).unwrap()
}

/// A fresh directory with an empty `elements/`.
fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("research-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("elements")).unwrap();
    d
}

/// Moves every drawing of the octopus scene into an element file, leaving placement on the item.
fn split(name: &str) -> (PathBuf, Value) {
    let d = dir(name);
    let mut v = octopus();
    for item in v["items"].as_array_mut().unwrap() {
        let item = item.as_object_mut().unwrap();
        let mut source = item.remove("source").unwrap();
        let s = source.as_object_mut().unwrap();
        let (x, y, h) = (s.remove("x").unwrap(), s.remove("y").unwrap(), s.remove("h").unwrap());
        item.insert("at".into(), json!([x, y]));
        item.insert("h".into(), h);
        let element = json!({"research": item.remove("research").unwrap(), "traits": item.remove("traits").unwrap(), "source": source});
        let path = d.join(format!("elements/{}.json", item["id"].as_str().unwrap()));
        fs::write(path, serde_json::to_vec(&element).unwrap()).unwrap();
    }
    (d, v)
}

fn plan_bytes(spec: &SceneSpec) -> Vec<u8> {
    serde_json::to_vec(&plan_scene(spec, &base_from_look(spec).unwrap(), None).unwrap()).unwrap()
}

#[test]
fn element_files_plan_the_same_bytes_as_inline() {
    let (d, v) = split("same");
    let mut merged = spec(&v);
    load_elements(&mut merged, &d).unwrap();
    assert_eq!(plan_bytes(&merged), plan_bytes(&spec(&octopus())));
}

#[test]
fn the_item_flip_mirrors_an_element_drawing() {
    let (d, mut v) = split("flip");
    v["items"][5]["flip"] = true.into();
    let mut merged = spec(&v);
    load_elements(&mut merged, &d).unwrap();
    assert_ne!(plan_bytes(&merged), plan_bytes(&spec(&octopus())));
}

#[test]
fn a_missing_research_names_the_item() {
    let mut v = octopus();
    v["items"][5].as_object_mut().unwrap().remove("research");
    let s = spec(&v);
    let errors = plan_scene(&s, &base_from_look(&s).unwrap(), None).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, "E_SCENE_RESEARCH");
    assert!(errors[0].message.contains("\"crab\""), "{}", errors[0].message);
}

#[test]
fn all_research_faults_of_an_item_are_reported_at_once() {
    let mut v = octopus();
    let r = &mut v["items"][5]["research"];
    r["plan"] = "dragon".into();
    r["aspect"] = 0.into();
    r["proportions"] = json!([{"name": "wings", "parts": ["wing"], "h": 10, "w": 10}]);
    r["facts"] = json!([{"fact": "x", "source": "a book"}]);
    let s = spec(&v);
    let errors = plan_scene(&s, &base_from_look(&s).unwrap(), None).unwrap_err();
    let m = &errors[0].message;
    for want in ["research.plan", "research.aspect", "has 1 entries; want 2 to 8", "wing", "research.facts has 1", "facts[0]"] {
        assert!(m.contains(want), "{want} not in {m}");
    }
}

#[test]
fn element_file_faults_have_stable_codes() {
    let (d, mut v) = split("faults");
    let code = |v: &Value, id: &str| {
        let errors = load_elements(&mut spec(v), &d).unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].message.contains(id), "{}", errors[0].message);
        errors[0].code
    };
    // Traits both inline and in the file.
    v["items"][5]["traits"] = json!([{"name": "claws", "parts": ["claw"]}]);
    assert_eq!(code(&v, "crab"), "E_SCENE_ELEMENT");
    v["items"][5].as_object_mut().unwrap().remove("traits");
    // No place for the drawing.
    let at = v["items"][5].as_object_mut().unwrap().remove("at").unwrap();
    assert_eq!(code(&v, "crab"), "E_SCENE_ELEMENT");
    v["items"][5]["at"] = at;
    let path = d.join("elements/crab.json");
    fs::write(&path, "{").unwrap();
    assert_eq!(code(&v, "crab"), "E_SCENE_ELEMENT");
    fs::write(&path, format!("{{}}{}", " ".repeat(64 * 1024))).unwrap();
    assert_eq!(code(&v, "crab"), "E_SCENE_ELEMENT");
    // Researched but not drawn yet: the item is missing, even if the catalog knows the subject.
    fs::write(&path, r#"{"research": null}"#).unwrap();
    let mut s = spec(&v);
    load_elements(&mut s, &d).unwrap();
    let errors = plan_scene(&s, &base_from_look(&s).unwrap(), None).unwrap_err();
    assert!(errors.iter().any(|e| e.code == "E_SCENE_NO_SOURCE" && e.message.contains("crab")), "{errors:?}");
}

/// Loads the octopus scene with the biped body file, changed by `edit`, as the crab's element file.
fn load_biped_copy(name: &str, edit: impl FnOnce(&mut Value)) -> Result<(), Vec<StudioError>> {
    let (d, v) = split(name);
    let (_, text) = PLANS.iter().find(|(n, _)| *n == "biped").unwrap();
    let mut element: Value = serde_json::from_str(text).unwrap();
    edit(&mut element);
    fs::write(d.join("elements/crab.json"), element.to_string()).unwrap();
    load_elements(&mut spec(&v), &d)
}

#[test]
fn an_unchanged_copy_of_the_body_rig_loads() {
    let got = load_biped_copy("rig-same", |e| assert!(e["rig"].is_object()));
    assert!(got.is_ok(), "{got:?}");
}

#[test]
fn a_changed_joint_is_rejected() {
    let errors = load_biped_copy("rig-changed", |e| {
        e["rig"]["joints"][0]["at"] = json!([0, 36]);
    })
    .unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].code, "E_ELEMENT_RIG");
}

#[test]
fn a_rig_without_a_body_plan_is_rejected() {
    let errors = load_biped_copy("rig-none", |e| e["research"]["plan"] = "none".into()).unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].code, "E_ELEMENT_RIG");
}

#[test]
fn sheet_of_one_item_needs_no_other_element_file_and_no_blueprint() {
    let (d, v) = split("sheet");
    for item in v["items"].as_array().unwrap() {
        let id = item["id"].as_str().unwrap();
        if id != "crab" {
            fs::remove_file(d.join(format!("elements/{id}.json"))).unwrap();
        }
    }
    let scene = d.join("scene.json");
    fs::write(&scene, serde_json::to_vec(&v).unwrap()).unwrap();
    let run = |out: &str| {
        let got = Command::new(env!("CARGO_BIN_EXE_kilnlight-studio"))
            .args(["--json", "scene", "sheet", "--item", "crab", "--scene"])
            .arg(&scene)
            .arg("--out")
            .arg(d.join(out))
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&got.stdout).unwrap();
        assert!(got.status.success(), "{report}");
        assert_eq!((&report["id"], &report["status"], &report["problems"]), (&json!("crab"), &json!("ok"), &json!([])));
        fs::read(d.join(out)).unwrap()
    };
    assert_eq!(run("a.png"), run("b.png"));
}

#[test]
fn every_body_plan_is_named_after_its_file() {
    for (name, text) in PLANS {
        let v: Value = serde_json::from_str(text).unwrap();
        assert_eq!(v["research"]["plan"], *name);
        assert!(v["source"]["parts"].as_array().is_some_and(|p| !p.is_empty()));
    }
}
