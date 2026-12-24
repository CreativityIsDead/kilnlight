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
