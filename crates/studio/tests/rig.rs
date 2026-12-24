use kilnlight_studio::blueprint::{Drawing, Shape, Source};
use kilnlight_studio::scene::{SceneSpec, check_item, parse_scene};
use kilnlight_studio::research::load_elements;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

/// Grid units of a posed drawing per body unit, for a figure of ordinary height.
const FINE: i64 = 4;

/// One `prop` whose element file has this `source`. Research is a stub: these tests are about geometry.
fn load(name: &str, source: &Value) -> Result<SceneSpec, String> {
    let scene = json!({"schema": 1, "title": "t", "brief": "a thing", "beat": "b",
        "look": {"canvas": [320, 180], "light": "#ffffff", "shade": "#101030", "materials": {
            "coat": {"colors": ["#3f7f6f"]}, "scarf": {"colors": ["#c8503c"]}, "trousers": {"colors": ["#4a4468"]},
            "skin": {"colors": ["#d8a070"]}, "leather": {"colors": ["#7a5030"]}, "brass": {"colors": ["#d8a840"]},
            "glass": {"colors": ["#c8e0e8"]}, "fur": {"colors": ["#c8a070"]}, "cream": {"colors": ["#e8d8b8"]},
            "iron": {"colors": ["#60687a"]}, "mist": {"colors": ["#d0d8e8"]}}},
        "items": [{"id": "a", "subject": "thing", "role": "prop", "plane": "mid_props", "at": [160, 176], "h": 120,
            "real_cm": 100, "on": "air"}]});
    let plan = source["body"].as_str().unwrap_or("none");
    let part = match plan {
        "none" => source["parts"][0]["id"].as_str().unwrap(),
        "quadruped" => "body",
        _ => "torso",
    };
    let element = json!({
        "research": {"view": "side", "plan": plan, "aspect": 100,
            "proportions": [{"name": "p", "parts": [part], "h": 50, "w": 50}],
            "facts": [{"fact": "f", "source": "own knowledge"}]},
        "traits": [{"name": "t", "parts": [part]}],
        "source": source});
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("rig").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("elements")).unwrap();
    fs::write(dir.join("elements/a.json"), element.to_string()).unwrap();
    let mut spec = parse_scene(scene.to_string().as_bytes()).unwrap();
    load_elements(&mut spec, &dir).map_err(|e| {
        assert_eq!(e[0].code, "E_SCENE_ELEMENT");
        e[0].message.clone()
    })?;
    Ok(spec)
}

fn biped(pose: Value, parts: Value) -> Value {
    json!({"kind": "drawing", "body": "biped",
        "ramps": {"main": "coat", "accent": "leather", "dark": "trousers"}, "pose": pose, "parts": parts})
}

fn drawing(spec: &SceneSpec) -> &Drawing {
    match &spec.items[0].source {
        Some(Source::Drawing(d)) => d,
        other => panic!("not a drawing: {other:?}"),
    }
}

/// A dot that follows `joint`, written at a rest point, so that its posed place can be read back.
fn mark(joint: &str, at: [i64; 2]) -> Value {
    json!({"id": "mark", "on": joint, "ramp": "brass", "shape": {"line": {"pts": [at, at], "width": [1, 1]}}})
}

/// Where the dot ended up, in body units: the lowest point of the figure is on the ground, v 64.
fn marked(spec: &SceneSpec) -> (i64, i64) {
    let d = drawing(spec);
    let p = d.parts.iter().find(|p| p.id == "mark").unwrap();
    let Shape::Line { pts, .. } = &p.shape else { panic!("a line") };
    let round = |v: i64| (v + FINE / 2).div_euclid(FINE);
    (round(i64::from(pts[0][0])), 64 - round(i64::from(d.grid) - i64::from(pts[0][1])))
}

fn problems(spec: &SceneSpec) -> Vec<Value> {
    let (_, row) = check_item(spec).unwrap();
    let all = row["problems"].as_array().unwrap().clone();
    // The stub research has no real sizes.
    all.into_iter().filter(|p| p["check"] != "proportions").collect()
}

fn near((u, v): (i64, i64), want: (i64, i64)) {
    assert!((u - want.0).abs() <= 2 && (v - want.1).abs() <= 2, "got {:?}, want {want:?}", (u, v));
}

#[test]
fn a_posed_body_gets_proportion_misses_as_advice_only() {
    let spec = load("advice", &biped(json!({"arm-near": {"turn": 5}}), json!([]))).unwrap();
    let (_, row) = check_item(&spec).unwrap();
    let is = |list: &str| row[list].as_array().unwrap().iter().any(|p| p["check"] == "proportions");
    assert!(is("advice") && !is("problems"), "{row}");
}

#[test]
fn a_pose_is_deterministic() {
    let source = biped(json!({"torso": {"turn": 12}, "arm-near": {"to": [10, 30]}}), json!([]));
    let (a, b) = (load("same-a", &source).unwrap(), load("same-b", &source).unwrap());
    assert_eq!(drawing(&a), drawing(&b));
    assert_eq!(check_item(&a).unwrap().0, check_item(&b).unwrap().0);
}

#[test]
fn a_reach_target_is_reached() {
    let hand = biped(json!({"arm-near": {"to": [10, 30]}}), json!([mark("forearm-near", [-11, 41])]));
    let spec = load("reach-hand", &hand).unwrap();
    near(marked(&spec), (10, 30));
    assert!(problems(&spec).is_empty(), "{:?}", problems(&spec));

    // Crouching: the hips drop and both soles stay where they are sent.
    let crouch = biped(
        json!({"hips": {"move": [0, 6]}, "leg-near": {"to": [6, 64]}, "leg-far": {"to": [-6, 64]}}),
        json!([mark("foot-near", [-4, 64])]),
    );
    let spec = load("reach-sole", &crouch).unwrap();
    near(marked(&spec), (6, 64));
    assert!(problems(&spec).is_empty(), "{:?}", problems(&spec));
}

#[test]
fn an_unreachable_target_is_reported() {
    let spec = load("too-far", &biped(json!({"arm-near": {"to": [60, 20]}}), json!([]))).unwrap();
    let found = problems(&spec);
    let reach = found.iter().find(|p| p["check"] == "reach").expect("a reach problem");
    assert_eq!(reach["name"], "arm-near");
    assert!(reach["message"].as_str().unwrap().contains("use to ["), "{reach}");
}

#[test]
fn added_clothes_follow_a_joint() {
    let at = |name: &str, joint: &str, to: [i64; 2]| {
        let source = biped(json!({"arm-near": {"to": to}}), json!([mark(joint, [-11, 41])]));
        marked(&load(name, &source).unwrap())
    };
    let low = at("cuff-low", "forearm-near", [-10, 40]);
    let high = at("cuff-high", "forearm-near", [12, 24]);
    near(high, (12, 24));
    assert_ne!(low, high);
    // A part on a joint that does not move stays.
    assert_eq!(at("still-low", "torso", [-10, 40]), at("still-high", "torso", [12, 24]));
}

#[test]
fn a_level_part_is_carried_without_turning() {
    let pail = |level: bool| {
        let part = json!({"id": "pail", "on": "hand-near", "level": level, "ramp": "brass",
            "shape": {"poly": [[-14, 42], [-8, 42], [-8, 52], [-14, 52]]}});
        let spec = load(&format!("level-{level}"), &biped(json!({"arm-near": {"to": [16, 24]}}), json!([part]))).unwrap();
        let Shape::Poly(v) = &drawing(&spec).parts.iter().find(|p| p.id == "pail").unwrap().shape else { panic!("a poly") };
        (v[0], v[1])
    };
    let (a, b) = pail(true);
    assert_eq!(a[1], b[1], "the rim stays flat");
    let (a, b) = pail(false);
    assert_ne!(a[1], b[1], "without level it turns with the arm");
}

#[test]
fn bad_names_list_the_valid_ones() {
    let fails = |name: &str, source: Value, needles: &[&str]| {
        let message = load(name, &source).expect_err(name);
        for n in needles {
            assert!(message.contains(n), "{name}: {message}");
        }
    };
    fails("body", json!({"kind": "drawing", "body": "horse"}), &["\"horse\"", "biped", "quadruped"]);
    fails("joint", biped(json!({"elbow": {"turn": 5}}), json!([])), &["\"elbow\"", "forearm-near"]);
    fails("on", biped(json!({}), json!([mark("wrist", [0, 0])])), &["\"wrist\"", "hand-near"]);
    let mut gone = biped(json!({}), json!([]));
    gone["remove"] = json!(["cape"]);
    fails("remove", gone, &["\"cape\"", "torso", "arm-near"]);
    fails("limb", biped(json!({"head": {"to": [0, 0]}}), json!([])), &["arm-near", "leg-far"]);
    let mut ramp = biped(json!({}), json!([]));
    ramp["ramps"] = json!({"main": "velvet"});
    fails("ramp", ramp, &["\"velvet\"", "coat"]);
}

/// `scene bodies` lists every form. Each loads by its own and with every build and rest, without a problem.
#[test]
fn every_variant_works_with_every_build_and_rest() {
    let catalog = kilnlight_studio::rig::catalog();
    let mut seen = 0;
    for name in ["quadruped", "biped", "seated-biped"] {
        let row = catalog["bodies"].as_array().unwrap().iter().find(|b| b["body"] == name).unwrap();
        let slots = row["variants"].as_object().unwrap();
        let names = |slot: &str| -> Vec<String> {
            let forms = slots.get(slot).and_then(Value::as_array);
            forms.into_iter().flatten().map(|v| v.as_str().unwrap().to_string()).collect()
        };
        let mut ramps = json!({"main": "fur", "accent": "cream", "dark": "leather"});
        if name != "quadruped" {
            ramps["skin"] = "skin".into();
        }
        let mut check = |variant: Value| {
            let mut ramps = ramps.clone();
            if variant.get("hair").or(variant.get("beard")).is_some_and(|v| v != "none") {
                ramps["hair"] = "iron".into();
            }
            let source = json!({"kind": "drawing", "body": name, "ramps": ramps, "variant": variant});
            let spec = load("variant", &source).unwrap_or_else(|e| panic!("{name} {variant}: {e}"));
            let rigged = spec.items[0].rigged.as_ref().unwrap();
            assert!(rigged.problems.is_empty() && rigged.posed, "{name} {variant}: {:?}", rigged.problems);
            seen += 1;
        };
        for slot in slots.keys() {
            for form in names(slot) {
                check(json!({slot: form}));
                for other in ["build", "rest"].iter().filter(|o| *o != slot) {
                    for second in names(other) {
                        check(json!({slot: form, *other: second}));
                    }
                }
            }
        }
    }
    assert!(seen > 400, "{seen}");
}

/// The forms change the figure, `rest` decides the angles, and the element's own pose comes on top.
#[test]
fn a_variant_is_a_starting_point() {
    let animal = |variant: Value, pose: Value| {
        json!({"kind": "drawing", "body": "quadruped", "ramps": {"main": "fur", "accent": "cream", "dark": "leather"},
            "variant": variant, "pose": pose, "parts": [mark("tail", [-16, 28])]})
    };
    let height = |name: &str, variant: Value| load(name, &animal(variant, json!({}))).unwrap().items[0].rigged.as_ref().unwrap().height;
    let plain = height("v-plain", json!({}));
    assert!(height("v-tall", json!({"build": "tall", "neck": "long"})) > plain * 5 / 4);
    assert!(height("v-lying", json!({"rest": "lying"})) < plain * 9 / 10);
    // The element's reach wins over the form's legs.
    let spec = load("v-reach", &animal(json!({"legs": "long"}), json!({"leg-near-front": {"to": [20, 64]}}))).unwrap();
    assert!(spec.items[0].rigged.as_ref().unwrap().problems.is_empty());
    let fails = |name: &str, variant: Value, needles: &[&str]| {
        let message = load(name, &animal(variant, json!({}))).expect_err(name);
        for n in needles {
            assert!(message.contains(n), "{name}: {message}");
        }
    };
    fails("v-slot", json!({"beak": "long"}), &["\"beak\"", "head", "tail"]);
    fails("v-form", json!({"tail": "fox"}), &["\"fox\"", "brush", "tuft"]);
}

/// Every `json` block of the element-artist skill is a `source` that loads and passes as written.
#[test]
fn the_skill_examples_pass() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../studio/skills/element-artist/SKILL.md");
    let text = fs::read_to_string(path).unwrap();
    let blocks: Vec<&str> = text.split("```json\n").skip(1).map(|b| b.split("```").next().unwrap()).collect();
    assert!(blocks.len() >= 4, "smallest source, two worked examples and cover");
    for (i, block) in blocks.iter().enumerate() {
        let source: Value = serde_json::from_str(block).unwrap_or_else(|e| panic!("block {i}: {e}"));
        let spec = load(&format!("skill-{i}"), &source).unwrap_or_else(|e| panic!("block {i}: {e}"));
        let found = problems(&spec);
        assert!(found.is_empty(), "block {i}: {found:?}");
    }
}
