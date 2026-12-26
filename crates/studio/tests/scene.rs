use kilnlight_studio::blueprint::Blueprint;
use kilnlight_studio::scene::{
    base_from_look, check_scene, element_sheet, parse_scene, plan_scene,
};
use kilnlight_studio::validate::parse_and_validate;
use kilnlight_studio::validate_scene::load_scene;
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
fn octopus_bar_passes_picture_checks_and_reports_edge_weakness() {
    let spec = load_scene(&root().join("studio/scenes/octopus-bar.scene.json"), None).unwrap();
    let bp = plan_scene(&spec, &base_from_look(&spec).unwrap(), Some(&assets())).unwrap();
    let report = check_scene(&spec, &bp, Some(&assets())).unwrap();
    assert_eq!(report["passed"], true, "{report}");
    assert_eq!(report["composition"]["status"], "ok", "{report}");
    assert!(
        report["composition"]["problems"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| !["no_focal", "blank"].contains(&p["check"].as_str().unwrap())),
        "{report}"
    );
    let rows = report["items"].as_array().unwrap();
    assert!(
        rows.iter().all(|row| row["problems"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| !["small", "merged"].contains(&p["check"].as_str().unwrap()))),
        "{report}"
    );
    let measured: Vec<(&str, i64)> = rows
        .iter()
        .filter_map(|row| Some((row["id"].as_str()?, row["weak_edge_percent"].as_i64()?)))
        .collect();
    assert_eq!(
        measured,
        [
            ("octopus", 33),
            ("lamp-a", 15),
            ("lamp-b", 5),
            ("counter", 3),
            ("crab", 18)
        ]
    );
    assert_eq!(measured.iter().map(|(_, p)| p).max(), Some(&33));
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
fn a_sheet_of_a_whole_catalog_scene_is_drawn() {
    for name in ["night-camp", "pirate-cove"] {
        let read = |end: &str| fs::read(root().join(format!("studio/scenes/{name}{end}"))).unwrap();
        let spec = parse_scene(&read(".scene.json")).unwrap();
        let base = parse_and_validate(&read(".base.blueprint.json")).unwrap();
        let bp = plan_scene(&spec, &base, Some(&assets())).unwrap();
        let sheet = element_sheet(&spec, &bp);
        assert!(sheet.is_ok(), "{name}: {sheet:?}");
    }
}

#[test]
fn what_a_catalog_figure_holds_covers_its_brief_word() {
    let read = |name: &str| fs::read(root().join("studio/scenes").join(name)).unwrap();
    let spec = parse_scene(&read("night-camp.scene.json")).unwrap();
    let base = parse_and_validate(&read("night-camp.base.blueprint.json")).unwrap();
    let bp = plan_scene(&spec, &base, Some(&assets())).unwrap();
    let report = check_scene(&spec, &bp, Some(&assets())).unwrap();
    let unclaimed = report["brief"]["unclaimed_words"].as_array().unwrap();
    assert!(!unclaimed.contains(&json!("lantern")), "{unclaimed:?}");
}

#[test]
fn a_part_id_covers_its_brief_word() {
    let mut v = scene_value();
    v["brief"] = "A porter with a lantern and an octopus".into();
    v["items"].as_array_mut().unwrap().push(json!({
        "id": "porter", "subject": "porter", "role": "character", "plane": "mid_props",
        "source": {"kind": "drawing", "x": 100, "y": 160, "h": 30, "grid": 8, "parts": [
            {"id": "lantern", "ramp": "gold", "shape": {"ellipse": [0, 4, 4, 4]}}]}
    }));
    let brief = check(&v, None)["brief"].clone();
    assert_eq!(brief["missing_subjects"], json!([]));
    let unclaimed = brief["unclaimed_words"].as_array().unwrap();
    assert!(!unclaimed.contains(&json!("lantern")), "{unclaimed:?}");
    assert!(unclaimed.contains(&json!("octopus")), "{unclaimed:?}");
}

#[test]
fn a_split_part_id_is_not_the_subject_it_mentions() {
    let mut v = scene_value();
    v["brief"] = "A porter and her cat".into();
    v["items"].as_array_mut().unwrap().push(json!({
        "id": "porter", "subject": "porter", "role": "character", "plane": "mid_props",
        "source": {"kind": "drawing", "x": 100, "y": 160, "h": 30, "grid": 8, "parts": [
            {"id": "cat_collar", "ramp": "gold", "shape": {"ellipse": [0, 4, 4, 4]}}]}
    }));
    // Items of the fixture cover no cat.
    let brief = check(&v, None)["brief"].clone();
    assert_eq!(brief["missing_subjects"], json!(["cat"]));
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

#[test]
fn lamp_colours_fit_the_palette_and_leave_the_sky_alone() {
    let hue = [
        "#ff8030", "#30ff80", "#8030ff", "#ffff40", "#40ffff", "#ff40c0",
    ];
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
    let build = |lamps: usize| {
        let points: Vec<_> = hue[..lamps]
            .iter()
            .enumerate()
            .map(|(n, c)| {
                json!({"x": if lamps == 1 { 160 } else { 30 + 50 * n }, "y": 120, "height": 30,
                "radius": if lamps == 1 { 240 } else { 150 }, "color": c, "intensity": 220})
            })
            .collect();
        let mut materials = json!({"night": {"colors": ["#1a2050", "#252f68", "#324080"]}});
        for (n, name) in names.iter().enumerate() {
            materials[*name] = json!({"colors": [format!("#{:02x}7060", 40 + n * 20)]});
        }
        let block = |n: usize| {
            json!({"id": names[n], "subject": "block", "role": "prop", "plane": "mid_props", "at": [20 + 30 * n, 170], "h": 60,
            "real_cm": 60, "on": "air", "traits": [{"name": "t", "parts": ["body"]}],
            "research": {"view": "front", "plan": "none", "aspect": 45,
                "proportions": [{"name": "body", "parts": ["body"], "h": 100, "w": 45}],
                "facts": [{"fact": "an upright elliptical block", "source": "own knowledge"}]},
            "source": {"kind": "drawing", "x": 20 + 30 * n, "y": 170, "h": 60, "grid": 40, "parts": [
                {"id": "body", "ramp": names[n], "shape": {"ellipse": [0, 20, 9, 20]}}]}})
        };
        let mut items = vec![
            json!({"id": "sky", "subject": "sky", "role": "backdrop", "plane": "sky_backdrop",
            "source": {"kind": "sky", "ramp": "night", "bands": 3, "horizon": 180}}),
        ];
        items.extend((0..names.len()).map(block));
        let scene = json!({"schema": 1, "title": "t", "brief": "blocks", "beat": "b", "items": items,
            "look": {"canvas": [320, 180], "light": "#ffe0b0", "shade": "#101030", "materials": materials, "ground_shadows": false,
                "lighting": {"ambient": 120, "points": points}}});
        let spec = kilnlight_studio::scene::parse_scene(scene.to_string().as_bytes()).unwrap();
        let bp = kilnlight_studio::scene::plan_scene(
            &spec,
            &kilnlight_studio::scene::base_from_look(&spec).unwrap(),
            None,
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        kilnlight_studio::build::build_document(&bp, None).unwrap()
    };
    let one = build(1);
    assert_eq!(one.lights.tints.len(), names.len());
    assert!(
        one.lights
            .tints
            .iter()
            .all(|t| t.near.len() == one.ramps[&t.ramp].len()
                && !t.far.is_empty()
                && t.ramp != "night")
    );
    let sky = &one.layers.iter().find(|l| l.name == "sky").unwrap();
    assert!(sky.no_point_light && !sky.receives_shadow);
    // Six kinds of lamp do not fit: what is left out keeps its plain ramps.
    let six = build(6);
    assert!(six.palette.colors().len() <= 256 && !six.lights.tints.is_empty());
    assert!(
        six.lights.tints.len() < 6 * names.len()
            || six.lights.tints.iter().any(|t| t.far.is_empty())
    );
}
