use kilnlight_studio::blueprint::Blueprint;
use kilnlight_studio::scene::{check_scene, parse_scene, plan_scene};
use kilnlight_studio::validate::parse_and_validate;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scene_bytes() -> Vec<u8> {
    fs::read(root().join("studio/scenes/pirate-cove.scene.json")).unwrap()
}

fn scene_value() -> Value {
    serde_json::from_slice(&scene_bytes()).unwrap()
}

fn base() -> Blueprint {
    parse_and_validate(
        &fs::read(root().join("studio/scenes/pirate-cove.base.blueprint.json")).unwrap(),
    )
    .unwrap()
}

fn assets() -> PathBuf {
    root().join("studio/assets")
}

fn status_of(report: &Value, id: &str) -> String {
    report["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id)
        .unwrap_or_else(|| panic!("no report row for {id}"))["status"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn missing_subjects_are_listed_once() {
    let mut v = scene_value();
    let items = v["items"].as_array_mut().unwrap();
    items.push(
        json!({"id": "beast-1", "subject": "dragon", "role": "creature", "plane": "mid_props"}),
    );
    items.push(
        json!({"id": "beast-2", "subject": "unicorn", "role": "creature", "plane": "mid_props"}),
    );
    let spec = parse_scene(&serde_json::to_vec(&v).unwrap()).unwrap();
    let errors = plan_scene(&spec, &base(), Some(&assets())).unwrap_err();
    let missing: Vec<_> = errors
        .iter()
        .filter(|e| e.code == "E_SCENE_NO_SOURCE")
        .collect();
    assert_eq!(missing.len(), 1);
    assert!(missing[0].message.contains("dragon") && missing[0].message.contains("unicorn"));
}

#[test]
fn plan_is_valid_and_depth_ordered() {
    let spec = parse_scene(&scene_bytes()).unwrap();
    let bp = plan_scene(&spec, &base(), Some(&assets())).unwrap();
    let depths: Vec<u8> = bp.layers.iter().map(|l| l.effective_depth()).collect();
    assert!(depths.windows(2).all(|w| w[0] >= w[1]), "{depths:?}");
    assert_eq!(bp.meta.prompt, spec.brief);
    assert_eq!(bp.meta.title, spec.title);
    let bytes = serde_json::to_vec(&bp).unwrap();
    parse_and_validate(&bytes).unwrap();
}

#[test]
fn explicit_missing_raster_does_not_fall_back_to_catalog() {
    let mut v = scene_value();
    let captain = v["items"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|i| i["id"] == "captain")
        .unwrap();
    captain["source"] = json!({"kind": "raster", "file": "nope/captain.png", "bbox": [0, 0, 40, 40], "outline": true});
    let spec = parse_scene(&serde_json::to_vec(&v).unwrap()).unwrap();
    let errors = plan_scene(&spec, &base(), Some(&assets())).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.code == "E_SCENE_NO_SOURCE" && e.message.contains("captain"))
    );
}

#[test]
fn pirate_cove_checks_clean_after_plan() {
    let spec = parse_scene(&scene_bytes()).unwrap();
    let bp = plan_scene(&spec, &base(), Some(&assets())).unwrap();
    let report = check_scene(&spec, &bp, Some(&assets())).unwrap();
    assert_eq!(report["passed"], true, "{report}");
}

#[test]
fn check_flags_a_removed_layer() {
    let spec = parse_scene(&scene_bytes()).unwrap();
    let mut bp = plan_scene(&spec, &base(), Some(&assets())).unwrap();
    bp.layers.retain(|l| l.id != "captain");
    let report = check_scene(&spec, &bp, Some(&assets())).unwrap();
    assert_eq!(report["passed"], false);
    assert_eq!(status_of(&report, "captain"), "missing_layer");
}

#[test]
fn check_flags_a_hidden_item() {
    let mut v = scene_value();
    v["items"].as_array_mut().unwrap().push(json!({
        "id": "crate-cover", "subject": "crate", "role": "prop", "plane": "mid_props", "depth": 10,
        "at": [28, 165], "h": 48, "ramp": "wood", "accent": "stone"
    }));
    let spec = parse_scene(&serde_json::to_vec(&v).unwrap()).unwrap();
    let bp = plan_scene(&spec, &base(), Some(&assets())).unwrap();
    let report = check_scene(&spec, &bp, Some(&assets())).unwrap();
    assert_eq!(report["passed"], false);
    assert_eq!(status_of(&report, "barrel-1"), "hidden");
}

#[test]
fn unknown_keys_are_rejected() {
    let mut v = scene_value();
    v["mood"] = "dark".into();
    let errors = parse_scene(&serde_json::to_vec(&v).unwrap()).unwrap_err();
    assert_eq!(errors[0].code, "E_SCENE_PARSE");
}

#[test]
fn catalog_item_without_at_names_the_field() {
    let mut v = scene_value();
    v["items"].as_array_mut().unwrap().push(json!({
        "id": "lonely-cat", "subject": "cat", "role": "creature", "plane": "mid_props",
        "h": 24, "ramp": "plumage", "accent": "gold"
    }));
    let spec = parse_scene(&serde_json::to_vec(&v).unwrap()).unwrap();
    let errors = plan_scene(&spec, &base(), Some(&assets())).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.code == "E_SCENE_ITEM" && e.path.ends_with("/at"))
    );
}

#[test]
fn schema_is_current() {
    let path = root().join("schemas/scene-spec.v1.schema.json");
    let generated =
        serde_json::to_string_pretty(&schemars::schema_for!(kilnlight_studio::scene::SceneSpec))
            .unwrap()
            + "\n";
    if std::env::var_os("KILN_BLESS").is_some() {
        fs::write(&path, &generated).unwrap();
    }
    let committed = fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == generated,
        "scene-spec.v1.schema.json is stale; rerun with KILN_BLESS=1"
    );
}

fn check(v: &Value, light: Option<(u8, u8)>) -> Value {
    let spec = parse_scene(&serde_json::to_vec(v).unwrap()).unwrap();
    let mut bp = plan_scene(&spec, &base(), Some(&assets())).unwrap();
    if let Some((ambient, key)) = light {
        bp.lighting.ambient = ambient;
        bp.lighting.bands = 0;
        bp.lighting.key.as_mut().unwrap().intensity = key;
    }
    check_scene(&spec, &bp, Some(&assets())).unwrap()
}

#[test]
fn check_fails_an_almost_black_scene() {
    let v = scene_value();
    assert_eq!(check(&v, None)["tone"]["status"], "ok");
    let dark = check(&v, Some((10, 20)));
    assert_eq!(dark["passed"], false);
    assert_eq!(dark["tone"]["status"], "too_dark");
    assert_eq!(status_of(&dark, "captain"), "unreadable");
}

#[test]
fn check_names_a_brief_subject_with_no_item() {
    let mut v = scene_value();
    v["items"]
        .as_array_mut()
        .unwrap()
        .retain(|i| i["id"] != "lighthouse" && i["id"] != "pier");
    let report = check(&v, None);
    assert_eq!(report["passed"], false);
    assert_eq!(
        report["brief"]["missing_subjects"],
        json!(["lighthouse", "pier"])
    );
    v["omit"] = json!(["lighthouse", "pier"]);
    assert_eq!(check(&v, None)["brief"]["status"], "ok");
}

#[test]
fn check_matches_plurals_synonyms_and_lists_unknown_words() {
    let mut v = scene_value();
    v["brief"] =
        "Two boats, barrels, a parrot, a captain, a pier, a lighthouse and an octopus".into();
    let report = check(&v, None);
    assert_eq!(report["brief"]["missing_subjects"], json!([]));
    assert_eq!(report["passed"], true);
    assert!(
        report["brief"]["unclaimed_words"]
            .as_array()
            .unwrap()
            .contains(&json!("octopus"))
    );
}

#[test]
fn omit_applies_synonyms_and_plurals_to_both_brief_lists() {
    let mut v = scene_value();
    v["brief"] = "A captain, two ships, signs, octopuses and a hooded figure".into();
    v["items"]
        .as_array_mut()
        .unwrap()
        .retain(|i| i["id"] == "captain");
    v["omit"] = json!(["Boat", "sign", "octopus"]);
    let brief = check(&v, None)["brief"].clone();
    assert_eq!(brief["missing_subjects"], json!([]));
    assert_eq!(brief["unclaimed_words"], json!(["figure", "hooded", "two"]));
}

#[test]
fn night_camp_checks_clean_after_plan() {
    let read = |name: &str| fs::read(root().join("studio/scenes").join(name)).unwrap();
    let spec = parse_scene(&read("night-camp.scene.json")).unwrap();
    let base = parse_and_validate(&read("night-camp.base.blueprint.json")).unwrap();
    let bp = plan_scene(&spec, &base, Some(&assets())).unwrap();
    let report = check_scene(&spec, &bp, Some(&assets())).unwrap();
    assert_eq!(report["passed"], true, "{report}");
}

#[test]
fn trim_on_a_non_figure_names_the_field() {
    let mut v = scene_value();
    v["items"].as_array_mut().unwrap().push(json!({
        "id": "trimmed-cat", "subject": "cat", "role": "creature", "plane": "mid_props",
        "at": [100, 160], "h": 24, "ramp": "plumage", "accent": "gold", "trim": "gold"
    }));
    let spec = parse_scene(&serde_json::to_vec(&v).unwrap()).unwrap();
    let errors = plan_scene(&spec, &base(), Some(&assets())).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.code == "E_SCENE_ITEM" && e.path.ends_with("/trim"))
    );
}
