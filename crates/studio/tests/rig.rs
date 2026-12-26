use kilnlight_studio::blueprint::{Drawing, Shape, Source};
use kilnlight_studio::generators::drawing::cells;
use kilnlight_studio::research::load_elements;
use kilnlight_studio::scene::{SceneSpec, check_item, parse_scene};
use serde_json::{Value, json};
use std::collections::BTreeSet;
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
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("rig")
        .join(name);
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
    let Shape::Line { pts, .. } = &p.shape else {
        panic!("a line")
    };
    let round = |v: i64| (v + FINE / 2).div_euclid(FINE);
    (
        round(i64::from(pts[0][0])),
        64 - round(i64::from(d.grid) - i64::from(pts[0][1])),
    )
}

fn problems(spec: &SceneSpec) -> Vec<Value> {
    let (_, row) = check_item(spec).unwrap();
    let all = row["problems"].as_array().unwrap().clone();
    // The stub research has no real sizes.
    all.into_iter()
        .filter(|p| p["check"] != "proportions")
        .collect()
}

fn near((u, v): (i64, i64), want: (i64, i64)) {
    assert!(
        (u - want.0).abs() <= 2 && (v - want.1).abs() <= 2,
        "got {:?}, want {want:?}",
        (u, v)
    );
}

#[test]
fn a_posed_body_gets_proportion_misses_as_advice_only() {
    let spec = load(
        "advice",
        &biped(json!({"arm-near": {"turn": 5}}), json!([])),
    )
    .unwrap();
    let (_, row) = check_item(&spec).unwrap();
    let is = |list: &str| {
        row[list]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["check"] == "proportions")
    };
    assert!(is("advice") && !is("problems"), "{row}");
}

#[test]
fn a_pose_is_deterministic() {
    let source = biped(
        json!({"torso": {"turn": 12}, "arm-near": {"to": [10, 30]}}),
        json!([]),
    );
    let (a, b) = (
        load("same-a", &source).unwrap(),
        load("same-b", &source).unwrap(),
    );
    assert_eq!(drawing(&a), drawing(&b));
    assert_eq!(check_item(&a).unwrap().0, check_item(&b).unwrap().0);
}

#[test]
fn a_reach_target_is_reached() {
    let hand = biped(
        json!({"arm-near": {"to": [10, 30]}}),
        json!([mark("forearm-near", [-11, 41])]),
    );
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
    let spec = load(
        "too-far",
        &biped(json!({"arm-near": {"to": [60, 20]}}), json!([])),
    )
    .unwrap();
    let found = problems(&spec);
    let reach = found
        .iter()
        .find(|p| p["check"] == "reach")
        .expect("a reach problem");
    assert_eq!(reach["name"], "arm-near");
    assert!(
        reach["message"].as_str().unwrap().contains("use to ["),
        "{reach}"
    );
}

#[test]
fn a_hand_2_px_short_warns_and_3_px_short_fails() {
    // Move the target outwards a pixel at a time, so that the gap passes through the limit.
    let mut seen = [false; 2];
    for x in 170..=230 {
        let spec = load(
            "edge",
            &biped(json!({"arm-far": {"at": [x, 100]}}), json!([])),
        )
        .unwrap();
        let (_, row) = check_item(&spec).unwrap();
        let problems = row["problems"].as_array().unwrap();
        let Some(reach) = problems.iter().find(|p| p["check"] == "reach") else {
            continue;
        };
        match reach["got"].as_i64().unwrap() {
            2 => {
                assert_eq!(reach["severity"], "warning", "{reach}");
                assert_eq!(row["status"], "ok", "{row}");
                seen[0] = true;
            }
            3 => {
                assert_eq!(reach["severity"], "error", "{reach}");
                assert_eq!(row["status"], "reach", "{row}");
                seen[1] = true;
            }
            _ => {}
        }
    }
    assert_eq!(
        seen,
        [true, true],
        "no target gave a gap of 2 px and of 3 px"
    );
}

#[test]
fn added_clothes_follow_a_joint() {
    let at = |name: &str, joint: &str, to: [i64; 2]| {
        let source = biped(
            json!({"arm-near": {"to": to}}),
            json!([mark(joint, [-11, 41])]),
        );
        marked(&load(name, &source).unwrap())
    };
    let low = at("cuff-low", "forearm-near", [-10, 40]);
    let high = at("cuff-high", "forearm-near", [12, 24]);
    near(high, (12, 24));
    assert_ne!(low, high);
    // A part on a joint that does not move stays.
    assert_eq!(
        at("still-low", "torso", [-10, 40]),
        at("still-high", "torso", [12, 24])
    );
}

#[test]
fn a_level_part_is_carried_without_turning() {
    let pail = |level: bool| {
        let part = json!({"id": "pail", "on": "hand-near", "level": level, "ramp": "brass",
            "shape": {"poly": [[-14, 42], [-8, 42], [-8, 52], [-14, 52]]}});
        let spec = load(
            &format!("level-{level}"),
            &biped(json!({"arm-near": {"to": [16, 24]}}), json!([part])),
        )
        .unwrap();
        let Shape::Poly(v) = &drawing(&spec)
            .parts
            .iter()
            .find(|p| p.id == "pail")
            .unwrap()
            .shape
        else {
            panic!("a poly")
        };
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
    fails(
        "body",
        json!({"kind": "drawing", "body": "horse"}),
        &["\"horse\"", "biped", "quadruped"],
    );
    fails(
        "joint",
        biped(json!({"elbow": {"turn": 5}}), json!([])),
        &["\"elbow\"", "forearm-near"],
    );
    fails(
        "on",
        biped(json!({}), json!([mark("wrist", [0, 0])])),
        &["\"wrist\"", "hand-near"],
    );
    let mut gone = biped(json!({}), json!([]));
    gone["remove"] = json!(["cape"]);
    fails("remove", gone, &["\"cape\"", "torso", "arm-near"]);
    fails(
        "limb",
        biped(json!({"head": {"to": [0, 0]}}), json!([])),
        &["arm-near", "leg-far"],
    );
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
        let row = catalog["bodies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["body"] == name)
            .unwrap();
        let slots = row["variants"].as_object().unwrap();
        let names = |slot: &str| -> Vec<String> {
            let forms = slots.get(slot).and_then(Value::as_array);
            forms
                .into_iter()
                .flatten()
                .map(|v| v.as_str().unwrap().to_string())
                .collect()
        };
        let mut ramps = json!({"main": "fur", "accent": "cream", "dark": "leather"});
        if name != "quadruped" {
            ramps["skin"] = "skin".into();
        }
        let mut check = |variant: Value| {
            let mut ramps = ramps.clone();
            if variant
                .get("hair")
                .or(variant.get("beard"))
                .is_some_and(|v| v != "none")
            {
                ramps["hair"] = "iron".into();
            }
            let source =
                json!({"kind": "drawing", "body": name, "ramps": ramps, "variant": variant});
            let spec = load("variant", &source).unwrap_or_else(|e| panic!("{name} {variant}: {e}"));
            let rigged = spec.items[0].rigged.as_ref().unwrap();
            assert!(
                rigged.problems.is_empty() && rigged.posed,
                "{name} {variant}: {:?}",
                rigged.problems
            );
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

#[test]
fn seated_biped_hair_and_beard_forms_align_with_the_head() {
    let forms: [(&str, &str, &[(&str, [i64; 4])]); 9] = [
        (
            "hair",
            "short",
            &[("hair-back", [-9, 5, -7, 3]), ("hair", [-9, 9, -8, 2])],
        ),
        (
            "hair",
            "long",
            &[("hair-back", [-12, 6, -8, 18]), ("hair", [-10, 10, -9, 13])],
        ),
        (
            "hair",
            "bun",
            &[("hair-back", [-13, -5, -10, -2]), ("hair", [-9, 9, -8, 2])],
        ),
        (
            "hair",
            "curly",
            &[("hair-back", [-13, 10, -13, 7]), ("hair", [-10, 9, -12, 3])],
        ),
        (
            "hair",
            "fringe",
            &[("hair-back", [-9, -3, -2, 6]), ("hair", [-9, -4, -2, 5])],
        ),
        ("hair", "none", &[]),
        ("beard", "full", &[("beard", [-5, 8, 1, 14])]),
        ("beard", "long", &[("beard", [-5, 9, 1, 24])]),
        ("beard", "moustache", &[("beard", [-3, 8, 2, 5])]),
    ];
    let bounds = |shape: &Shape| -> [i64; 4] {
        match shape {
            Shape::Ellipse([x, y, rx, ry]) => [
                i64::from(*x - *rx),
                i64::from(*x + *rx),
                i64::from(*y - *ry),
                i64::from(*y + *ry),
            ],
            other => {
                let points = other.points();
                [
                    i64::from(points.iter().map(|p| p[0]).min().unwrap()),
                    i64::from(points.iter().map(|p| p[0]).max().unwrap()),
                    i64::from(points.iter().map(|p| p[1]).min().unwrap()),
                    i64::from(points.iter().map(|p| p[1]).max().unwrap()),
                ]
            }
        }
    };
    let pixels = |d: &Drawing, ids: &[&str]| -> BTreeSet<(u32, u32)> {
        let mut part_drawing = d.clone();
        part_drawing
            .parts
            .retain(|part| ids.contains(&part.id.as_str()));
        cells(320, 180, &part_drawing, (-1, -1))
            .into_iter()
            .enumerate()
            .filter_map(|(i, cell)| cell.map(|_| (i as u32 % 320, i as u32 / 320)))
            .collect()
    };
    let touches = |a: &BTreeSet<(u32, u32)>, b: &BTreeSet<(u32, u32)>| {
        a.iter().any(|&(x, y)| {
            (-1..=1).any(|dy| {
                (-1..=1).any(|dx| {
                    let (x, y) = (x as i32 + dx, y as i32 + dy);
                    x >= 0 && y >= 0 && x < 320 && y < 180 && b.contains(&(x as u32, y as u32))
                })
            })
        })
    };

    for (slot, form, parts) in forms {
        let source = json!({
            "kind": "drawing",
            "body": "seated-biped",
            "ramps": {
                "main": "coat",
                "accent": "leather",
                "dark": "trousers",
                "skin": "skin",
                "hair": "iron"
            },
            "variant": {slot: form}
        });
        let spec = load(&format!("seated-{slot}-{form}"), &source).unwrap();
        let d = drawing(&spec);
        let head_part = d.parts.iter().find(|part| part.id == "head").unwrap();
        let head_bounds = bounds(&head_part.shape);
        let head_center = [
            (head_bounds[0] + head_bounds[1]) / 2,
            (head_bounds[2] + head_bounds[3]) / 2,
        ];
        let head = pixels(d, &["head", "face", "ear"]);
        assert!(!head.is_empty(), "{slot}:{form} has no head pixels");
        if parts.is_empty() {
            assert!(
                !d.parts
                    .iter()
                    .any(|part| ["hair", "hair-back"].contains(&part.id.as_str())),
                "{slot}:{form} left hair behind"
            );
            continue;
        }
        for (id, expected) in parts {
            let part = d.parts.iter().find(|part| part.id == *id).unwrap();
            let part_bounds = bounds(&part.shape);
            let actual = [
                part_bounds[0] - head_center[0],
                part_bounds[1] - head_center[0],
                part_bounds[2] - head_center[1],
                part_bounds[3] - head_center[1],
            ];
            assert_eq!(
                actual,
                expected.map(|offset| offset * FINE),
                "{slot}:{form}:{id} is misaligned with the head"
            );
            let form_pixels = pixels(d, &[id]);
            assert!(!form_pixels.is_empty(), "{slot}:{form} has no {id} pixels");
            assert!(
                touches(&form_pixels, &head),
                "{slot}:{form} part {id} floats away from the head"
            );
        }
    }
}

/// The forms change the figure, `rest` decides the angles, and the element's own pose comes on top.
#[test]
fn a_variant_is_a_starting_point() {
    let animal = |variant: Value, pose: Value| {
        json!({"kind": "drawing", "body": "quadruped", "ramps": {"main": "fur", "accent": "cream", "dark": "leather"},
            "variant": variant, "pose": pose, "parts": [mark("tail", [-16, 28])]})
    };
    let height = |name: &str, variant: Value| {
        load(name, &animal(variant, json!({}))).unwrap().items[0]
            .rigged
            .as_ref()
            .unwrap()
            .height
    };
    let plain = height("v-plain", json!({}));
    assert!(height("v-tall", json!({"build": "tall", "neck": "long"})) > plain * 5 / 4);
    assert!(height("v-lying", json!({"rest": "lying"})) < plain * 9 / 10);
    // The element's reach wins over the form's legs.
    let spec = load(
        "v-reach",
        &animal(
            json!({"legs": "long"}),
            json!({"leg-near-front": {"to": [20, 64]}}),
        ),
    )
    .unwrap();
    assert!(spec.items[0].rigged.as_ref().unwrap().problems.is_empty());
    let fails = |name: &str, variant: Value, needles: &[&str]| {
        let message = load(name, &animal(variant, json!({}))).expect_err(name);
        for n in needles {
            assert!(message.contains(n), "{name}: {message}");
        }
    };
    fails(
        "v-slot",
        json!({"beak": "long"}),
        &["\"beak\"", "head", "tail"],
    );
    fails(
        "v-form",
        json!({"tail": "fox"}),
        &["\"fox\"", "brush", "tuft"],
    );
}

/// Every `json` block of the element-artist skill is a `source` that loads and passes as written.
#[test]
fn the_skill_examples_pass() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../studio/skills/element-artist/SKILL.md");
    let text = fs::read_to_string(path).unwrap();
    let blocks: Vec<&str> = text
        .split("```json\n")
        .skip(1)
        .map(|b| b.split("```").next().unwrap())
        .collect();
    assert!(
        blocks.len() >= 4,
        "smallest source, two worked examples and cover"
    );
    for (i, block) in blocks.iter().enumerate() {
        let source: Value =
            serde_json::from_str(block).unwrap_or_else(|e| panic!("block {i}: {e}"));
        let spec =
            load(&format!("skill-{i}"), &source).unwrap_or_else(|e| panic!("block {i}: {e}"));
        let found = problems(&spec);
        assert!(found.is_empty(), "block {i}: {found:?}");
    }
}

/// Where the sheet says a hand, foot or tool is on the canvas.
fn end(spec: &SceneSpec, name: &str) -> (i64, i64) {
    let (_, row) = check_item(spec).unwrap();
    let p = &row["ends"][name];
    (
        p[0].as_i64().unwrap_or_else(|| panic!("{name}: {row}")),
        p[1].as_i64().unwrap(),
    )
}

fn close((x, y): (i64, i64), want: (i64, i64)) {
    assert!(
        (x - want.0).abs() <= 1 && (y - want.1).abs() <= 1,
        "got {:?}, want {want:?}",
        (x, y)
    );
}

fn flipped(mut source: Value) -> Value {
    source["flip"] = json!(true);
    source
}

#[test]
fn canvas_targets_are_reached_whatever_the_flip_and_the_lean() {
    let pose = |x: i64| json!({"torso": {"turn": 10}, "arm-far": {"at": [x, 110]}, "leg-near": {"at": [150, 176]}, "leg-far": {"at": [170, 176]}});
    let right = load("at", &biped(pose(192), json!([]))).unwrap();
    close(end(&right, "hand-far"), (192, 110));
    close(end(&right, "foot-near"), (150, 176));
    assert_eq!(problems(&right), Vec::<Value>::new());
    let left = load("at-flip", &flipped(biped(pose(128), json!([])))).unwrap();
    close(end(&left, "hand-far"), (128, 110));
    close(end(&left, "foot-near"), (150, 176));
}

#[test]
fn feet_aimed_a_little_high_do_not_pull_the_body_down() {
    let at = |y| {
        biped(
            json!({"leg-near": {"at": [152, y]}, "leg-far": {"at": [170, y]}}),
            json!([]),
        )
    };
    let (high, level) = (
        load("feet-high", &at(174)).unwrap(),
        load("feet-level", &at(176)).unwrap(),
    );
    let size = |s: &SceneSpec| i64::from(drawing(s).grid);
    assert!(
        (size(&high) - size(&level)).abs() <= FINE,
        "{} {}",
        size(&high),
        size(&level)
    );
    // Far off the ground is a mistake to report.
    let off = load("feet-off", &at(160)).unwrap();
    assert!(
        problems(&off)
            .iter()
            .any(|p| p["message"].as_str().unwrap().contains("ground line"))
    );
}

#[test]
fn the_end_of_a_held_tool_goes_to_its_target() {
    let tool = json!([{"id": "rod", "on": "hand-far", "ramp": "brass", "shape": {"line": {"pts": [[7, 34], [22, 34]], "width": [2, 2]}}}]);
    let pose = json!({"hand-far": {"tip": "rod", "at": [214, 130]}});
    let spec = load("tip", &biped(pose, tool.clone())).unwrap();
    close(end(&spec, "rod"), (214, 130));
    assert_eq!(problems(&spec), Vec::<Value>::new());
    let e = load(
        "tip-wrong",
        &biped(json!({"hand-far": {"tip": "rood", "at": [214, 130]}}), tool),
    )
    .unwrap_err();
    assert!(e.contains("rood") && e.contains("rod"), "{e}");
}

#[test]
fn a_target_out_of_reach_names_a_fix_that_works() {
    let spec = load(
        "far",
        &biped(json!({"arm-far": {"at": [230, 100]}}), json!([])),
    )
    .unwrap();
    let all = problems(&spec);
    let p = all.iter().find(|p| p["check"] == "reach").unwrap();
    let mut moved = spec.clone();
    let x = p["set"]["at"][0].as_i64().unwrap();
    assert!(x > 160 && p["got"].as_i64().unwrap() > 1);
    // The same pose from there: shift the target back by as much.
    moved = load(
        "far-fixed",
        &biped(
            json!({"arm-far": {"at": [230 - (x - 160), 100]}}),
            json!([]),
        ),
    )
    .unwrap_or(moved);
    assert_eq!(problems(&moved), Vec::<Value>::new());
}

#[test]
fn a_target_on_an_element_that_is_not_there_yet() {
    let on = |v: Value| biped(json!({"arm-far": v}), json!([]));
    let e = load("on-wrong", &on(json!({"on": "pot.rim"}))).unwrap_err();
    assert!(e.contains("no item") && e.contains("pot"), "{e}");
    let e = load("on-both", &on(json!({"to": [20, 30], "at": [190, 110]}))).unwrap_err();
    assert!(e.contains("not both"), "{e}");
}

fn held_cloth() -> Value {
    json!({"id": "cloth", "ramp": "scarf", "behind": "arm-near-upper",
        "cloth": {"span": ["hand-near", "hand-far"], "drop": 22, "folds": 3}})
}

fn two_hands() -> Value {
    json!({"arm-near": {"to": [-20, 26]}, "arm-far": {"to": [20, 26]}})
}

/// Pixels of one part that show, without the outline.
fn shows(d: &Drawing, id: &str) -> usize {
    cells(320, 180, d, (-1, -1))
        .iter()
        .flatten()
        .filter(|c| c.body && d.parts[usize::from(c.part)].id == id)
        .count()
}

#[test]
fn a_cloth_hangs_between_both_hands_and_under_them() {
    let spec = load("cloth", &biped(two_hands(), json!([held_cloth()]))).unwrap();
    let mut d = drawing(&spec).clone();
    let Shape::Poly(edge) = &d.parts.iter().find(|p| p.id == "cloth").unwrap().shape else {
        panic!("a polygon")
    };
    let wide = edge.iter().map(|p| p[0]).max().unwrap() - edge.iter().map(|p| p[0]).min().unwrap();
    assert!((36 * FINE..=48 * FINE).contains(&i64::from(wide)), "{wide}");
    let hands = ["hand-near", "hand-far"].map(|h| shows(&d, h));
    d.parts.retain(|p| !p.id.starts_with("cloth"));
    let free = ["hand-near", "hand-far"].map(|h| shows(&d, h));
    // Nearer than the cloth: nothing of either hand is lost.
    assert_eq!(hands, free);
}

#[test]
fn a_cloth_needs_known_joints_and_no_shape() {
    let mut bad = held_cloth();
    bad["cloth"]["span"][1] = json!("paw");
    let e = load("cloth-joint", &biped(json!({}), json!([bad]))).unwrap_err();
    assert!(e.contains("paw") && e.contains("hand-far"), "{e}");
    let mut bad = held_cloth();
    bad["shape"] = json!({"ellipse": [0, 0, 4, 4]});
    let e = load("cloth-shape", &biped(json!({}), json!([bad]))).unwrap_err();
    assert!(e.contains("instead of `shape`"), "{e}");
}

#[test]
fn a_cloth_takes_no_copies() {
    for (key, value) in [("mirror", json!(0)), ("repeat", json!([2, 3, 0])), ("spin", json!([2, 0, 0]))] {
        let mut bad = held_cloth();
        bad[key] = value;
        let e = load(&format!("cloth-{key}"), &biped(json!({}), json!([bad]))).unwrap_err();
        assert!(e.contains("without mirror, repeat or spin"), "{key}: {e}");
    }
}

#[test]
fn a_body_holds_at_most_eight_cloths() {
    let cloths = |n: usize| -> Value {
        (0..n)
            .map(|i| {
                let mut c = held_cloth();
                c["id"] = json!(format!("cloth-{i}"));
                c
            })
            .collect()
    };
    assert!(load("cloths-8", &biped(json!({}), cloths(8))).is_ok());
    let e = load("cloths-9", &biped(json!({}), cloths(9))).unwrap_err();
    assert!(e.contains("9 parts have `cloth`, at most 8"), "{e}");
}

#[test]
fn a_cloth_hem_is_two_body_units_wide() {
    let spec = load("cloth-hem", &biped(two_hands(), json!([held_cloth()]))).unwrap();
    let hem = drawing(&spec).parts.iter().find(|p| p.id == "cloth-hem").unwrap();
    let Shape::Line { width, .. } = &hem.shape else {
        panic!("a line")
    };
    assert_eq!(width.map(i64::from), [2 * FINE; 2]);
}

#[test]
fn form_shade_reports_an_unknown_join_of_the_element() {
    let mut source = biped(json!({}), json!([{"id": "badge", "on": "torso", "ramp": "brass", "join": "torsoo",
        "shape": {"ellipse": [0, 25, 2, 2]}}]));
    source["form_shade"] = json!(true);
    let e = check_item(&load("bad-join", &source).unwrap()).err().unwrap();
    assert!(e.iter().any(|e| e.message.contains("join must name a part")), "{e:?}");
}

#[test]
fn a_limb_without_its_upper_part_joins_nothing() {
    let mut source = biped(json!({}), json!([]));
    source["form_shade"] = json!(true);
    source["remove"] = json!(["arm-near-upper"]);
    let spec = load("no-upper", &source).unwrap();
    let lower = drawing(&spec).parts.iter().find(|p| p.id == "arm-near-lower").unwrap();
    assert_eq!(lower.join, None);
}

#[test]
fn form_shade_joins_limbs_and_dims_the_far_side() {
    let mut source = biped(json!({}), json!([]));
    assert!(drawing(&load("plain", &source).unwrap()).parts.iter().all(|p| p.join.is_none() && !p.dim));
    source["form_shade"] = json!(true);
    let spec = load("formed", &source).unwrap();
    let part = |id: &str| drawing(&spec).parts.iter().find(|p| p.id == id).unwrap().clone();
    assert_eq!(part("arm-far-lower").join.as_deref(), Some("arm-far-upper"));
    assert!(part("arm-far-upper").dim && part("leg-far-lower").dim);
    assert!(part("hand-far").dim && part("foot-far").dim && !part("hand-near").dim);
    assert!(!part("arm-near-lower").dim && part("torso").join.is_none());
}
