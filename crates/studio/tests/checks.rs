use kilnlight_studio::build::build_document;
use kilnlight_studio::research::PLANS;
use kilnlight_studio::scene::{base_from_look, check_scene, parse_scene, plan_scene};
use serde_json::{Value, json};

fn rect(id: &str, ramp: &str, [u0, v0, u1, v1]: [i32; 4]) -> Value {
    json!({"id": id, "ramp": ramp, "shape": {"poly": [[u0, v0], [u1, v0], [u1, v1], [u0, v1]]}})
}

/// A drawing item on a 40-unit grid with research that matches a 20 x 40 upright block called `body`.
fn item(id: &str, role: &str, at: [u32; 2], h: u32, parts: Value) -> Value {
    json!({
        "id": id, "subject": id, "role": role, "plane": "mid_props", "real_cm": h, "on": "air",
        "traits": [{"name": "a", "parts": ["body"]}, {"name": "b", "parts": ["body"]}, {"name": "c", "parts": ["body"]}],
        "research": {
            "view": "front", "plan": "none", "aspect": 50,
            "proportions": [{"name": "body", "parts": ["body"], "h": 100, "w": 50}, {"name": "all", "parts": ["body"], "h": 100, "w": 50}],
            "facts": [{"fact": "a", "source": "own knowledge"}, {"fact": "b", "source": "https://example.org/b"}]
        },
        "source": {"kind": "drawing", "x": at[0], "y": at[1], "h": h, "grid": 40, "parts": parts}
    })
}

fn block(ramp: &str) -> Value {
    json!([rect("body", ramp, [-10, 0, 10, 40])])
}

/// A textured backdrop, so that nothing is one flat area, and the given items.
fn scene(items: &[Value]) -> Value {
    let back = json!({
        "id": "back", "subject": "back", "role": "backdrop", "plane": "far_silhouette",
        "traits": [{"name": "boards", "parts": ["wall"]}],
        "research": {"view": "front", "plan": "none", "aspect": 178,
            "proportions": [{"name": "wall", "parts": ["wall"], "h": 100, "w": 178}],
            "facts": [{"fact": "a", "source": "own knowledge"}]},
        "source": {"kind": "drawing", "x": 160, "y": 179, "h": 180, "grid": 180, "outline": false,
            "parts": [{"id": "wall", "ramp": "dark", "tone": 3, "texture": {"planks": 7},
                "shape": {"poly": [[-160, 0], [160, 0], [160, 180], [-160, 180]]}}]}
    });
    let mut all = vec![back];
    all.extend_from_slice(items);
    json!({
        "schema": 1, "title": "t", "brief": "a back", "beat": "b",
        "look": {"canvas": [320, 180], "light": "#ffe0b0", "shade": "#101030",
            "materials": {"dark": {"colors": ["#303048"]}, "pale": {"colors": ["#e8dcc8"]}}},
        "items": all
    })
}

fn check(v: &Value) -> Value {
    let spec = parse_scene(&serde_json::to_vec(v).unwrap()).unwrap();
    let bp = plan_scene(&spec, &base_from_look(&spec).unwrap(), None).unwrap();
    check_scene(&spec, &bp, None).unwrap()
}

/// The checks that fail for the only item besides the backdrop.
fn failed(v: &Value) -> Vec<String> {
    let report = check(v);
    let mut got: Vec<String> = report["items"][1]["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["check"].as_str().unwrap().to_string())
        .collect();
    got.dedup();
    got
}

fn message(v: &Value, check_name: &str) -> String {
    check(v)["items"][1]["problems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["check"] == check_name)
        .unwrap()["message"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn a_good_item_passes_every_check() {
    let report = check(&scene(&[item("man", "character", [100, 170], 80, block("pale"))]));
    assert_eq!(report["passed"], true, "{report}");
    assert_eq!(report["composition"]["status"], "ok");
}

#[test]
fn floating_says_which_part_how_far_and_which_way() {
    let parts = |v: i32| json!([rect("body", "pale", [-10, 0, 10, 40]), rect("hat", "pale", [v, 10, v + 4, 14])]);
    // The hat is 6 units right of the body, one pixel per unit.
    let apart = scene(&[item("man", "creature", [100, 170], 40, parts(16))]);
    assert!(failed(&apart).contains(&"floating".to_string()));
    let m = message(&apart, "floating");
    assert!(m.starts_with("part hat is detached") && m.contains("(part body) is ") && m.contains("px") && m.contains(" left of it"), "{m}");
    let mut loose = apart.clone();
    loose["items"][1]["research"]["loose"] = json!(["hat"]);
    assert!(!failed(&loose).contains(&"floating".to_string()));
    let touching = scene(&[item("man", "creature", [100, 170], 40, parts(9))]);
    assert!(!failed(&touching).contains(&"floating".to_string()));
}

#[test]
fn off_canvas_counts_the_part_outside() {
    let at = |x| scene(&[item("man", "creature", [x, 170], 40, block("pale"))]);
    assert!(failed(&at(2)).contains(&"off_canvas".to_string()));
    assert!(message(&at(2), "off_canvas").contains("past the left edge"));
    assert!(!failed(&at(10)).contains(&"off_canvas".to_string()));
}

#[test]
fn a_hand_drawing_fails_proportions_only_when_clearly_wrong_and_says_it_once() {
    let mut v = scene(&[item("man", "creature", [100, 170], 40, block("pale"))]);
    assert_eq!(failed(&v), Vec::<String>::new());
    // 50% wide against 70%: 1.4 times off, let through.
    v["items"][1]["research"]["aspect"] = 70.into();
    assert_eq!(failed(&v), Vec::<String>::new());
    v["items"][1]["research"]["aspect"] = 120.into();
    v["items"][1]["research"]["proportions"][0]["h"] = 40.into();
    let report = check(&v);
    assert_eq!(report["items"][1]["status"], "proportions");
    let problems = report["items"][1]["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1, "{problems:?}");
    // The worst measure first, the others after it.
    assert_eq!((problems[0]["measure"].as_str(), problems[0]["want"].as_i64()), (Some("h"), Some(40)));
    assert!(message(&v, "proportions").contains("widen"));
}

#[test]
fn a_near_miss_warns_and_passes() {
    // An eye `wide` pixels of a 100 px bee; research says 8%, allowed up to 14%.
    let bee = |wide: i32| {
        let mut side = rect("side", "dark", [5, 0, 25, 100]);
        side["tone"] = 2.into();
        let mut eye = rect("eye", "dark", [-12, 40, -12 + wide, 55]);
        eye["tone"] = 2.into();
        let mut v = scene(&[item(
            "bee",
            "creature",
            [100, 170],
            100,
            json!([rect("body", "pale", [-25, 0, 25, 100]), side, eye]),
        )]);
        v["items"][1]["source"]["grid"] = 100.into();
        v["items"][1]["research"]["proportions"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name": "eye", "parts": ["eye"], "h": 15, "w": 8}));
        check(&v)["items"][1].clone()
    };
    let near = bee(15);
    assert_eq!(near["status"], "ok", "{near}");
    assert_eq!(
        (
            near["problems"][0]["check"].as_str(),
            near["problems"][0]["severity"].as_str()
        ),
        (Some("proportions"), Some("warning")),
        "{near}"
    );
    let far = bee(17);
    assert_eq!(far["status"], "proportions", "{far}");
    assert_eq!(far["problems"][0]["severity"], "error", "{far}");
}

#[test]
fn blank_warns_up_to_22_percent() {
    let patch = |wide: i32, tall: i32| {
        let mut v = scene(&[]);
        let mut p = rect("patch", "pale", [-64, 0, -64 + wide, tall]);
        p["tone"] = 3.into();
        v["items"][0]["source"]["parts"]
            .as_array_mut()
            .unwrap()
            .push(p);
        let c = check(&v)["composition"].clone();
        (
            c["flat_percent"].as_i64().unwrap(),
            c["problems"][0]["severity"].as_str().unwrap().to_string(),
        )
    };
    assert_eq!(patch(128, 99), (22, "warning".to_string()));
    assert_eq!(patch(138, 96), (23, "error".to_string()));
}

#[test]
fn four_large_copies_in_an_even_row_are_advice() {
    let room = |count: i64, width: i32, step: i32| {
        let mut v = scene(&[item("man", "character", [100, 170], 80, block("pale"))]);
        v["items"][0]["source"]["parts"].as_array_mut().unwrap().push(json!({"id": "panel", "ramp": "dark", "tone": 1,
            "repeat": [count, step, 0], "shape": {"poly": [[-150, 20], [-150 + width, 20], [-150 + width, 70], [-150, 70]]}}));
        let report = check(&v);
        let advice = report["advice"].as_array().unwrap().iter().filter(|a| a["check"] == "repeats").count();
        (advice, report["passed"].as_bool().unwrap())
    };
    assert_eq!(room(4, 44, 60), (1, true));
    assert_eq!(room(3, 44, 60).0, 0);
    // Small copies are texture, not a stamped row: 30 wide and 50 tall still counts, 30 by 30 would not.
    assert_eq!(room(6, 30, 40).0, 1);
}

#[test]
fn an_unchanged_body_plan_fails_and_a_reshaped_one_does_not() {
    let (name, text) = PLANS.iter().find(|(n, _)| *n == "quadruped").unwrap();
    let plan: Value = serde_json::from_str(text).unwrap();
    let mut dog = item("dog", "creature", [160, 170], 64, json!([]));
    dog["research"] = plan["research"].clone();
    dog["traits"] = plan["traits"].clone();
    dog["source"]["grid"] = 64.into();
    dog["source"]["parts"] = plan["source"]["parts"].clone();
    let mut v = scene(&[dog]);
    for (from, to) in [("main", "pale"), ("accent", "pale"), ("dark", "dark")] {
        for p in v["items"][1]["source"]["parts"].as_array_mut().unwrap() {
            if p["ramp"] == from {
                p["ramp"] = to.into();
            }
        }
    }
    assert!(failed(&v).contains(&"unchanged_plan".to_string()), "{name}: {}", check(&v));
    // Nudge every shape by one unit.
    for p in v["items"][1]["source"]["parts"].as_array_mut().unwrap() {
        let (kind, shape) = p["shape"].as_object_mut().unwrap().iter_mut().next().unwrap();
        let first = match kind.as_str() {
            "ellipse" => &mut shape[0],
            "line" | "curve" => &mut shape["pts"][0][0],
            _ => &mut shape[0][0],
        };
        *first = (first.as_i64().unwrap() + 1).into();
    }
    assert!(!failed(&v).contains(&"unchanged_plan".to_string()));
}

#[test]
fn small_depends_on_the_role() {
    // A plain block is also one tone, which is not this test's subject.
    let of = |role, h| {
        let mut got = failed(&scene(&[item("man", role, [100, 170], h, block("pale"))]));
        got.retain(|c| c != "flat_tones");
        got
    };
    assert_eq!(of("character", 30), ["small"]);
    assert_eq!(of("creature", 30), Vec::<String>::new());
    assert_eq!(of("creature", 16), ["small"]);
    assert_eq!(of("prop", 16), Vec::<String>::new());
}

#[test]
fn merged_means_the_outline_matches_the_background() {
    let of = |ramp| {
        let mut v = scene(&[item("man", "creature", [100, 170], 80, block(ramp))]);
        v["items"][1]["source"]["outline"] = false.into();
        // A plain backdrop in the same tone.
        v["items"][0]["source"]["parts"][0].as_object_mut().unwrap().remove("texture");
        v["items"][1]["source"]["parts"][0]["tone"] = 3.into();
        failed(&v)
    };
    assert!(of("dark").contains(&"merged".to_string()));
    assert!(!of("pale").contains(&"merged".to_string()));
}

#[test]
fn no_focal_needs_a_tall_living_subject_only_when_there_is_one() {
    let status = |items: &[Value]| check(&scene(items))["composition"]["status"].clone();
    assert_eq!(status(&[item("man", "creature", [100, 170], 40, block("pale"))]), "no_focal");
    assert_eq!(status(&[item("man", "creature", [100, 170], 60, block("pale"))]), "ok");
    assert_eq!(status(&[item("box", "prop", [100, 170], 40, block("pale"))]), "ok");
}

#[test]
fn blank_names_the_flat_area() {
    let mut v = scene(&[]);
    v["items"][0]["source"]["parts"][0].as_object_mut().unwrap().remove("texture");
    let report = check(&v);
    assert_eq!(report["passed"], false);
    assert_eq!(report["composition"]["status"], "blank");
    let m = report["composition"]["problems"][0]["message"].as_str().unwrap();
    assert!(m.contains("100%") && m.contains("x 0..319"), "{m}");
    assert!(m.contains("painted by back") && m.contains("Draw 6 or more shapes"), "{m}");
    assert_eq!(check(&scene(&[]))["composition"]["status"], "ok");
}

#[test]
fn open_sky_may_be_flat() {
    let mut v = scene(&[]);
    v["items"][0]["source"]["parts"][0].as_object_mut().unwrap().remove("texture");
    // A drawn sky.
    v["items"][0]["plane"] = "sky_backdrop".into();
    let report = check(&v);
    assert_eq!(report["composition"]["status"], "ok", "{report}");
    assert_eq!(report["composition"]["flat_percent"], 0);
    // The `sky` source, with flat ground that is still counted.
    v["items"] = json!([
        {"id": "sky", "subject": "back", "role": "backdrop", "plane": "sky_backdrop",
         "source": {"kind": "sky", "ramp": "dark", "bands": 2}},
    ]);
    assert_eq!(check(&v)["composition"]["status"], "ok");
    let mut ground = scene(&[])["items"][0].clone();
    ground["id"] = "ground".into();
    ground["source"]["parts"][0].as_object_mut().unwrap().remove("texture");
    ground["source"]["parts"][0]["shape"] = json!({"poly": [[-160, 120], [160, 120], [160, 180], [-160, 180]]});
    ground["research"]["proportions"][0]["h"] = 100.into();
    v["items"].as_array_mut().unwrap().push(ground);
    assert_eq!(check(&v)["composition"]["status"], "blank");
}

#[test]
fn every_body_plan_draws_and_passes_geometry_but_fails_as_a_plain_copy() {
    assert_eq!(PLANS.len(), 10);
    for (name, text) in PLANS {
        let plan: Value = serde_json::from_str(text).unwrap();
        // `room` fills the canvas, the others stand in the middle.
        let room = *name == "room";
        // It is checked as a creature here, because backdrops get no geometry checks.
        let (y, h) = if room { (179, 180) } else { (150, 96) };
        let mut element = item("plan", "creature", [160, y], h, plan["source"]["parts"].clone());
        element["research"] = plan["research"].clone();
        element["traits"] = plan["traits"].clone();
        element["source"]["grid"] = plan["source"]["grid"].clone();
        if let Some(outline) = plan["source"].get("outline") {
            element["source"]["outline"] = outline.clone();
        }
        let mut v = scene(&[element]);
        v["items"].as_array_mut().unwrap().remove(0);
        let ramps: Vec<String> = plan["source"]["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["ramp"].as_str().unwrap().to_string())
            .collect();
        for ramp in ramps {
            v["look"]["materials"][ramp] = json!({"colors": ["#b08060"]});
        }
        let report = check(&v);
        assert!(
            report["items"][0]["opaque_px"].as_u64().unwrap_or_default() > 0,
            "{name} drew no pixels: {report}"
        );
        let got: Vec<&str> = report["items"][0]["problems"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["check"].as_str().unwrap())
            .filter(|c| ["floating", "off_canvas", "proportions", "unchanged_plan"].contains(c))
            .collect();
        assert_eq!(got, ["unchanged_plan"], "{name}: {report}");
    }
}

#[test]
fn body_plan_proportions_follow_construction_facts() {
    let size = |plan: &str, part: &str| -> (f64, f64) {
        let (_, text) = PLANS.iter().find(|(name, _)| *name == plan).unwrap();
        let body: Value = serde_json::from_str(text).unwrap();
        let measures = body["research"]["proportions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == part)
            .unwrap();
        (
            measures["h"].as_f64().unwrap(),
            measures["w"].as_f64().unwrap(),
        )
    };
    // Approximate numeric relationships in Plan 0019's construction-facts.md.
    let (adult_head, _) = size("biped", "head");
    let (adult_legs, _) = size("biped", "legs");
    let (seated_head, _) = size("seated-biped", "head");
    assert!((20.0..=25.0).contains(&adult_head), "{adult_head}");
    assert!((45.0..=55.0).contains(&adult_legs), "{adult_legs}");
    assert!((20.0..=25.0).contains(&seated_head), "{seated_head}");

    // The full leg silhouette includes the upper segment above the elbow-to-ground measure.
    let quadruped_front = size("quadruped", "front-leg").0;
    let quadruped_hind = size("quadruped", "hind-leg").0;
    assert!(
        (55.0..=60.0).contains(&quadruped_front),
        "{quadruped_front}"
    );
    assert!((55.0..=60.0).contains(&quadruped_hind), "{quadruped_hind}");

    let seated: Value = serde_json::from_str(
        PLANS
            .iter()
            .find(|(name, _)| *name == "seated-biped")
            .unwrap()
            .1,
    )
    .unwrap();
    let joints = seated["rig"]["joints"].as_array().unwrap();
    let joint = |name| joints.iter().find(|joint| joint["name"] == name).unwrap();
    let near_leg = joint("leg-near");
    let grid = seated["source"]["grid"].as_f64().unwrap();
    let hip = near_leg["at"].as_array().unwrap();
    let knee = near_leg["end"].as_array().unwrap();
    let dx = knee[0].as_f64().unwrap() - hip[0].as_f64().unwrap();
    let dy = knee[1].as_f64().unwrap() - hip[1].as_f64().unwrap();
    let thigh_percent = dx.hypot(dy) / grid * 100.0;
    let thigh_angle = dy.atan2(dx).to_degrees().abs();
    let far_leg = joint("leg-far");
    let far_hip = far_leg["at"].as_array().unwrap();
    let far_knee = far_leg["end"].as_array().unwrap();
    let far_dx = far_knee[0].as_f64().unwrap() - far_hip[0].as_f64().unwrap();
    let far_dy = far_knee[1].as_f64().unwrap() - far_hip[1].as_f64().unwrap();
    let far_thigh_percent = far_dx.hypot(far_dy) / grid * 100.0;
    let far_thigh_angle = far_dy.atan2(far_dx).to_degrees().abs();
    let sitting_height_percent = (joint("chair")["end"][1].as_f64().unwrap()
        - joint("head")["end"][1].as_f64().unwrap())
        / grid
        * 100.0;
    let knee_height_percent = (grid - knee[1].as_f64().unwrap()) / grid * 100.0;
    let shin = joint("shin-near");
    let shin_start = shin["at"].as_array().unwrap();
    let shin_end = shin["end"].as_array().unwrap();
    let shin_dx = shin_end[0].as_f64().unwrap() - shin_start[0].as_f64().unwrap();
    let shin_dy = shin_end[1].as_f64().unwrap() - shin_start[1].as_f64().unwrap();
    let knee_angle = (dx * shin_dy - dy * shin_dx)
        .abs()
        .atan2(dx * shin_dx + dy * shin_dy)
        .to_degrees();
    assert!(
        (52.0..=55.0).contains(&sitting_height_percent),
        "{sitting_height_percent}"
    );
    assert!((28.0..=33.0).contains(&thigh_percent), "{thigh_percent}");
    assert!(thigh_angle <= 5.0, "{thigh_angle} degrees");
    assert!(
        (28.0..=33.0).contains(&far_thigh_percent),
        "{far_thigh_percent}"
    );
    assert!(far_thigh_angle <= 5.0, "{far_thigh_angle} degrees");
    assert!((85.0..=95.0).contains(&knee_angle), "{knee_angle} degrees");
    assert!(
        (25.0..=31.0).contains(&knee_height_percent),
        "{knee_height_percent}"
    );

    let (bird_head, _) = size("bird", "head");
    assert!((40.0..=44.0).contains(&bird_head), "{bird_head}");
    let (fish_depth, fish_length) = size("fish", "body");
    assert!(
        (2.0..=3.0).contains(&(fish_length / fish_depth)),
        "{fish_length}/{fish_depth}"
    );
    let (shell_depth, shell_width) = size("many-legged", "body");
    assert!(
        (1.5..=2.0).contains(&(shell_width / shell_depth)),
        "{shell_width}/{shell_depth}"
    );
    // This is the cargo-truck choice documented separately from cart and steam-driver ratios.
    let (wheel, _) = size("wheeled-vehicle", "wheel");
    assert!((35.0..=45.0).contains(&wheel), "{wheel}");

    let (storey, _) = size("building", "front-wall");
    let (door_height, _) = size("building", "door");
    let (window_height, _) = size("building", "window");
    assert!(
        (0.65..=0.75).contains(&(door_height / storey)),
        "{door_height}/{storey}"
    );
    assert!(
        (0.38..=0.52).contains(&(window_height / storey)),
        "{window_height}/{storey}"
    );
    let (_, crown_width) = size("tree", "crown");
    assert!((90.0..=110.0).contains(&crown_width), "{crown_width}");

    let room = |part| size("room", part);
    let room_body: Value =
        serde_json::from_str(PLANS.iter().find(|(name, _)| *name == "room").unwrap().1).unwrap();
    let frame_width = room_body["research"]["aspect"].as_f64().unwrap();
    let (_, back_wall_width) = room("back-wall");
    let (floor_height, _) = room("floor");
    let (_, window_width) = room("window");
    let (_, door_width) = room("door");
    assert!((0.38..=0.42).contains(&(back_wall_width / frame_width)));
    assert!((29.0..=31.0).contains(&floor_height), "{floor_height}");
    assert!(
        (0.25..=0.40).contains(&(window_width / back_wall_width)),
        "{window_width}/{back_wall_width}"
    );
    assert!(
        (0.45..=0.55).contains(&(door_width / back_wall_width)),
        "{door_width}/{back_wall_width}"
    );

    let part = |id: &str| {
        room_body["source"]["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|part| part["id"] == id)
            .unwrap()
    };
    let wall = part("wall-left")["shape"]["poly"].as_array().unwrap();
    let wall_point = |index: usize| {
        [
            wall[index][0].as_f64().unwrap(),
            wall[index][1].as_f64().unwrap(),
        ]
    };
    let ceiling_line = [wall_point(1), wall_point(2)];
    let wall_floor = [wall_point(3), wall_point(4)];
    let (a, b) = (ceiling_line[0], ceiling_line[1]);
    let (c, d) = (wall_floor[0], wall_floor[1]);
    let r = [b[0] - a[0], b[1] - a[1]];
    let s = [d[0] - c[0], d[1] - c[1]];
    let denominator = r[0] * s[1] - r[1] * s[0];
    let q = [c[0] - a[0], c[1] - a[1]];
    let t = (q[0] * s[1] - q[1] * s[0]) / denominator;
    let vanishing_point = [a[0] + t * r[0], a[1] + t * r[1]];
    assert!(
        (0.0..=3.0).contains(&vanishing_point[0]),
        "{vanishing_point:?}"
    );
    assert!(
        (78.0..=82.0).contains(&vanishing_point[1]),
        "{vanishing_point:?}"
    );

    let frame = part("door-frame")["shape"]["poly"].as_array().unwrap();
    let frame_point = |index: usize| {
        [
            frame[index][0].as_f64().unwrap(),
            frame[index][1].as_f64().unwrap(),
        ]
    };
    for bottom in [frame_point(2), frame_point(3)] {
        let t = (bottom[0] - wall_floor[0][0]) / (wall_floor[1][0] - wall_floor[0][0]);
        let line_y = wall_floor[0][1] + t * (wall_floor[1][1] - wall_floor[0][1]);
        assert!((bottom[1] - line_y).abs() <= 1.0, "{bottom:?} / {line_y}");
    }
    for id in ["door-frame", "door", "door-panel-top", "door-panel-low"] {
        let poly = part(id)["shape"]["poly"].as_array().unwrap();
        for (a, b) in [(0, 1), (3, 2)] {
            let p = |i: usize| {
                [
                    poly[i][0].as_f64().unwrap() - vanishing_point[0],
                    poly[i][1].as_f64().unwrap() - vanishing_point[1],
                ]
            };
            let (a, b) = (p(a), p(b));
            let cross = a[0] * b[1] - a[1] * b[0];
            assert!(
                cross.abs() <= 400.0,
                "{id} edge misses vanishing point: {cross}"
            );
        }
    }
}

#[test]
fn the_report_is_repeatable_and_a_scene_without_a_look_has_no_new_fields() {
    let v = scene(&[item("man", "character", [100, 170], 30, block("dark"))]);
    assert_eq!(check(&v).to_string(), check(&v).to_string());
    let read = |name: &str| std::fs::read(format!("{}/../../studio/scenes/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let spec = parse_scene(&read("pirate-cove.scene.json")).unwrap();
    let base = kilnlight_studio::validate::parse_and_validate(&read("pirate-cove.base.blueprint.json")).unwrap();
    let report = check_scene(&spec, &plan_scene(&spec, &base, None).unwrap(), None).unwrap();
    assert!(report.get("composition").is_none());
    assert!(report["items"].as_array().unwrap().iter().all(|i| i.get("problems").is_none()));
}

#[test]
fn merged_applies_to_props_too() {
    let of = |ramp| {
        let mut v = scene(&[item("box", "prop", [100, 170], 80, block(ramp))]);
        v["items"][1]["source"]["outline"] = false.into();
        v["items"][0]["source"]["parts"][0].as_object_mut().unwrap().remove("texture");
        v["items"][1]["source"]["parts"][0]["tone"] = 3.into();
        failed(&v)
    };
    assert!(of("dark").contains(&"merged".to_string()));
    assert!(!of("pale").contains(&"merged".to_string()));
}

#[test]
fn flat_tones_catches_one_dark_and_one_bright_mass() {
    let flat = |ramp: &str| {
        let mut v = scene(&[item("man", "creature", [100, 170], 80, block(ramp))]);
        v["items"][1]["source"]["parts"][0]["tone"] = 2.into();
        v
    };
    assert!(message(&flat("dark"), "flat_tones").contains("dark mass"));
    assert!(message(&flat("pale"), "flat_tones").contains("bright mass"));
    // A part two tones away gives the form a second value.
    let mut two = flat("pale");
    two["items"][1]["source"]["parts"].as_array_mut().unwrap().push({
        let mut p = rect("side", "dark", [0, 0, 10, 40]);
        p["tone"] = 2.into();
        p
    });
    assert!(!failed(&two).contains(&"flat_tones".to_string()), "{}", check(&two));
}

#[test]
fn solid_weather_is_reported_and_see_through_weather_is_not() {
    let weather = |cover: Option<u8>| {
        let mut dust = item("dust", "backdrop", [160, 179], 80, json!([rect("body", "pale", [-30, 0, 30, 40])]));
        dust["plane"] = "lighting_fx".into();
        if let Some(c) = cover {
            dust["source"]["parts"][0]["cover"] = c.into();
        }
        scene(&[dust])
    };
    assert!(failed(&weather(None)).contains(&"opaque_weather".to_string()));
    assert!(!failed(&weather(Some(40))).contains(&"opaque_weather".to_string()));
}

/// A ground shadow is a darker version of what is under it, in palette colours, and is painted over nothing else.
#[test]
fn ground_shadows_darken_the_surface_beneath() {
    let mut v = scene(&[item("box", "prop", [100, 170], 40, block("pale"))]);
    v["items"][1]["on"] = "back".into();
    let spec = parse_scene(&serde_json::to_vec(&v).unwrap()).unwrap();
    let bp = plan_scene(&spec, &base_from_look(&spec).unwrap(), None).unwrap();
    let doc = build_document(&bp, None).unwrap();
    let at = |name: &str| doc.layers.iter().find(|l| l.name == name).unwrap();
    let (shadow, back) = (&at("ground-shadows").pixels, &at("back").pixels);
    let luma = |c: kilnlight_core::color::Rgba8| u32::from(c.r) + u32::from(c.g) + u32::from(c.b);
    let mut painted = 0;
    for y in 0..180 {
        for x in 0..320 {
            let s = shadow.get(x, y).unwrap();
            if s.a != 0 {
                painted += 1;
                assert_eq!(s.a, 255);
                assert!(doc.palette.colors().contains(&s));
                assert!(luma(s) < luma(back.get(x, y).unwrap()), "{x},{y}");
            }
        }
    }
    assert!(painted > 40, "{painted}");
    // Solid under the middle of the box, checkered at the rim.
    let row: Vec<bool> = (0..320).map(|x| shadow.get(x, 171).unwrap().a != 0).collect();
    assert!(row[96..105].iter().all(|&p| p));
    let edge = row.iter().position(|&p| p).unwrap();
    assert!(!row[edge + 1] && row[edge + 2], "{edge}");
}

/// Scenery keeps its seams but loses the tint of whole rows; short narrow ramps of subjects gain shadow tones.
#[test]
fn a_look_quiets_backdrop_textures_and_deepens_narrow_subject_ramps() {
    let mut v = scene(&[item("man", "creature", [100, 170], 80, block("white"))]);
    v["look"]["materials"]["white"] = json!({"colors": ["#c8ccd4", "#dde0e6", "#f0f2f5"]});
    let spec = parse_scene(&serde_json::to_vec(&v).unwrap()).unwrap();
    let bp = plan_scene(&spec, &base_from_look(&spec).unwrap(), None).unwrap();
    assert_eq!(bp.palette.ramps["white"].len(), 5);
    let back = bp.layers.iter().find(|l| l.id == "back").unwrap();
    assert!(matches!(&back.source, kilnlight_studio::blueprint::Source::Drawing(d) if d.quiet));
    let doc = build_document(&bp, None).unwrap();
    let wall = &doc.layers[0].pixels;
    let mut colors: Vec<[u8; 3]> = (0..320 * 180).map(|i| wall.get(i % 320, i / 320).unwrap()).map(|c| [c.r, c.g, c.b]).collect();
    colors.sort_unstable();
    colors.dedup();
    assert_eq!(colors.len(), 2, "the face and the seam");
}

#[test]
fn unpainted_canvas_says_where_and_which_backdrop_to_widen() {
    let mut v = scene(&[]);
    v["items"][0]["source"]["parts"][0]["shape"] = json!({"poly": [[-150, 0], [160, 0], [160, 170], [-150, 170]]});
    let report = check(&v);
    assert_eq!(report["passed"], false);
    assert_eq!(report["composition"]["status"], "uncovered", "{report}");
    let m = report["composition"]["problems"][0]["message"].as_str().unwrap();
    assert!(m.contains("left edge, x 0..9: widen back") && m.contains("bottom edge, y 17"), "{m}");
    assert!(report["next"].as_str().unwrap().contains("uncovered"), "{report}");
    assert!(check(&scene(&[]))["next"].as_str().unwrap().starts_with("PASSED"));
}

#[test]
fn a_tool_drawn_as_its_own_item_is_advised_into_the_holders_element() {
    let mut tool = item("tool", "prop", [120, 130], 30, block("pale"));
    tool["on"] = "air".into();
    tool["touches"] = json!(["man"]);
    let advised = |tool: &Value| {
        let v = scene(&[item("man", "character", [100, 170], 80, block("pale")), tool.clone()]);
        check(&v)["advice"].as_array().unwrap().iter().any(|a| a["check"] == "held")
    };
    assert!(advised(&tool));
    // Standing on something, it is furniture rather than a held thing.
    tool["on"] = "back".into();
    assert!(!advised(&tool));
}

#[test]
fn a_head_too_small_for_a_face_is_advice() {
    let advised = |head: i32, face: bool| {
        let mut parts = vec![rect("body", "pale", [-10, 0, 10, 40]), rect("head", "dark", [-4, 2, 4, 2 + head])];
        if face {
            parts.push(rect("eye", "pale", [0, 3, 2, 5]));
        }
        let report = check(&scene(&[item("a", "character", [160, 170], 60, json!(parts))]));
        report["items"][1]["advice"].as_array().unwrap().iter().any(|a| a["check"] == "face_small")
    };
    assert!(advised(3, true));
    assert!(!advised(8, true));
    // Seen from behind, or masked.
    assert!(!advised(3, false));
}
