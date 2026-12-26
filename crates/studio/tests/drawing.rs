use kilnlight_core::color::Rgba8;
use kilnlight_core::lights::SnapMode;
use kilnlight_studio::blueprint::{Blueprint, Drawing, Source};
use kilnlight_studio::build::build_document;
use kilnlight_studio::generators::drawing::{Cell, cells};
use kilnlight_studio::look::ramp_of;
use kilnlight_studio::scene::{
    SceneSpec, base_from_look, check_item, check_scene, element_sheet, parse_scene, plan_scene,
};
use kilnlight_studio::validate::parse_and_validate;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn octopus() -> Value {
    serde_json::from_slice(&fs::read(root().join("studio/scenes/octopus-bar.scene.json")).unwrap())
        .unwrap()
}

fn plan(v: &Value) -> (SceneSpec, Blueprint) {
    let spec = parse_scene(&serde_json::to_vec(v).unwrap()).unwrap();
    let bp = plan_scene(&spec, &base_from_look(&spec).unwrap(), None).unwrap();
    (spec, bp)
}

fn plan_codes(v: &Value) -> Vec<String> {
    let spec = parse_scene(&serde_json::to_vec(v).unwrap()).unwrap();
    plan_scene(&spec, &base_from_look(&spec).unwrap(), None)
        .unwrap_err()
        .iter()
        .map(|e| format!("{} {}", e.code, e.path))
        .collect()
}

fn paint(parts: Value, light: (i64, i64)) -> Vec<Option<Cell>> {
    let d: Drawing = serde_json::from_value(
        json!({"x": 16, "y": 31, "h": 32, "grid": 32, "outline": false, "parts": parts}),
    )
    .unwrap();
    cells(33, 32, &d, light)
}

fn at(c: &[Option<Cell>], x: usize, y: usize) -> Option<Cell> {
    c[y * 33 + x]
}

fn luma(c: Rgba8) -> i32 {
    (i32::from(c.r) * 54 + i32::from(c.g) * 183 + i32::from(c.b) * 19) / 256
}

#[test]
fn a_scene_outside_the_catalog_plans_and_checks_clean_without_a_base() {
    let (spec, bp) = plan(&octopus());
    let report = check_scene(&spec, &bp, None).unwrap();
    assert_eq!(report["passed"], true, "{report}");
    assert_eq!(bp.lighting.snap, SnapMode::Ramp);
    parse_and_validate(&serde_json::to_vec(&bp).unwrap()).unwrap();
}

#[test]
fn a_drawing_uses_only_its_own_materials_and_is_repeatable() {
    let (_, bp) = plan(&octopus());
    let (a, b) = (build_document(&bp, None).unwrap(), build_document(&bp, None).unwrap());
    let layer = bp.layers.iter().position(|l| l.id == "crab").unwrap();
    assert_eq!(a.layers[layer].pixels.as_bytes(), b.layers[layer].pixels.as_bytes());
    let Source::Drawing(d) = &bp.layers[layer].source else { panic!("crab is a drawing") };
    let allowed: BTreeSet<_> = d
        .parts
        .iter()
        .flat_map(|p| &bp.palette.ramps[&p.ramp])
        .map(|&i| bp.palette.colors[usize::from(i)].to_hex())
        .collect();
    let px = &a.layers[layer].pixels;
    for y in 0..px.height() {
        for x in 0..px.width() {
            let p = px.get(x, y).unwrap();
            assert!(p.a == 0 || allowed.contains(&p.to_hex()), "{x},{y}");
        }
    }
}

#[test]
fn shading_follows_the_key_light() {
    let ball = json!([{"id": "ball", "ramp": "r", "shape": {"ellipse": [0, 16, 14, 14]}}]);
    let left = paint(ball.clone(), (-1, -1));
    let right = paint(ball, (1, -1));
    let (l, r) = (4, 28);
    assert!(at(&left, l, 16).unwrap().level > at(&left, r, 16).unwrap().level);
    assert!(at(&right, l, 16).unwrap().level < at(&right, r, 16).unwrap().level);
}

#[test]
fn clip_mirror_and_repeat() {
    let c = paint(
        json!([
            {"id": "body", "ramp": "r", "shape": {"poly": [[-8, 8], [8, 8], [8, 24], [-8, 24]]}},
            {"id": "stripe", "ramp": "r", "tone": 4, "clip": "body", "shape": {"poly": [[-16, 12], [16, 12], [16, 14], [-16, 14]]}},
            {"id": "ear", "ramp": "r", "tone": 3, "mirror": 0, "shape": {"poly": [[-14, 2], [-10, 2], [-10, 6], [-14, 6]]}},
            {"id": "dot", "ramp": "r", "tone": 0, "repeat": [3, 5, 0], "shape": {"poly": [[-14, 26], [-12, 26], [-12, 28], [-14, 28]]}}
        ]),
        (-1, -1),
    );
    let part = |x, y| at(&c, x, y).map(|c| c.part);
    assert_eq!((part(16, 13), part(2, 13), part(30, 13)), (Some(1), None, None));
    assert_eq!((part(4, 4), part(27, 4)), (Some(2), Some(2)));
    assert_eq!((part(3, 27), part(8, 27), part(13, 27)), (Some(3), Some(3), Some(3)));
}

#[test]
fn spin_turns_copies_around_a_point_and_small_dots_are_round() {
    let c = paint(
        json!([
            {"id": "petal", "ramp": "r", "tone": 2, "spin": [4, 0, 16], "shape": {"poly": [[-2, 4], [2, 4], [2, 8], [-2, 8]]}},
            {"id": "dot", "ramp": "r", "tone": 0, "shape": {"ellipse": [0, 16, 1, 1]}}
        ]),
        (-1, -1),
    );
    for (x, y) in [(16, 5), (26, 15), (16, 25), (6, 15)] {
        assert_eq!(at(&c, x, y).map(|c| c.part), Some(0), "{x},{y}");
    }
    assert!(at(&c, 24, 7).is_none());
    let dots: Vec<_> = (0..33 * 32).filter(|&i| c[i].is_some_and(|c| c.part == 1)).collect();
    let (xs, ys): (BTreeSet<_>, BTreeSet<_>) = dots.iter().map(|i| (i % 33, i / 33)).unzip();
    assert!(xs.len() >= 2 && ys.len() >= 2, "a dash, not a dot: {dots:?}");
}

#[test]
fn derived_ramps_always_rise() {
    let c = |s: &str| Rgba8::parse_hex(s).unwrap();
    let samples = ["#000000", "#ffffff", "#ff0000", "#0000ff", "#101018", "#f4f0e8", "#b5562c", "#ffff00"];
    for color in samples {
        for (light, shade) in [("#ffd9a0", "#1c1a3c"), ("#000000", "#ffffff"), ("#9ac0ff", "#2a1020")] {
            for glow in [false, true] {
                let r = ramp_of(c(color), c(light), c(shade), 60, glow);
                assert!(r.windows(2).all(|w| luma(w[0]) < luma(w[1])), "{color} {light} {glow}: {r:?}");
            }
        }
    }
}

#[test]
fn drawing_limits_are_reported_with_the_part() {
    let mut v = octopus();
    let parts = &mut v["items"][1]["source"]["parts"];
    parts[0]["ramp"] = "nope".into();
    parts[1]["tone"] = 9.into();
    parts[2]["clip"] = "later".into();
    parts[3]["texture"] = json!({"fur": 0});
    let codes = plan_codes(&v).join("\n");
    for want in ["E_BP_RAMP", "parts/1/tone", "parts/2/clip", "parts/3/texture"] {
        assert!(codes.contains(want), "{want} not in {codes}");
    }
}

#[test]
fn a_look_over_the_colour_limit_is_refused() {
    let mut v = octopus();
    for i in 0..4 {
        v["look"]["materials"][format!("extra-{i}")] = json!({"colors": [format!("#{i}0a0c0")]});
    }
    let spec = parse_scene(&serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(base_from_look(&spec).is_none());
    assert_eq!(spec.look.unwrap().palette("x").unwrap_err()[0].code, "E_SCENE_LOOK");
}

#[test]
fn a_drawing_needs_traits_that_name_real_parts() {
    let mut v = octopus();
    v["items"][5]["traits"] = json!([{"name": "claws", "parts": ["claw", "wing"]}]);
    let codes = plan_codes(&v);
    assert_eq!(codes, vec!["E_SCENE_TRAITS /items/5/traits"; 2]);
}

#[test]
fn a_covered_trait_and_an_unexplained_word_fail_the_check() {
    let mut v = octopus();
    v["brief"] = "An octopus bartender mixing drinks for a crab in a cozy underwater bar at midnight".into();
    // A box over the crab's stalk eyes, nearer than the crab.
    let mut cover = v["items"][5].clone();
    cover["id"] = "crate".into();
    cover["subject"] = "crate".into();
    cover["depth"] = 10.into();
    cover["source"]["parts"] = json!([{"id": "box", "ramp": "wood", "shape": {"poly": [[-12, -2], [12, -2], [12, 9], [-12, 9]]}}]);
    cover["traits"] = json!([{"name": "a", "parts": ["box"]}, {"name": "b", "parts": ["box"]}, {"name": "c", "parts": ["box"]}]);
    for p in cover["research"]["proportions"].as_array_mut().unwrap() {
        p["parts"] = json!(["box"]);
    }
    v["items"].as_array_mut().unwrap().push(cover);
    let (spec, bp) = plan(&v);
    let report = check_scene(&spec, &bp, None).unwrap();
    assert_eq!(report["passed"], false);
    assert_eq!(report["brief"]["status"], "unexplained_words");
    assert_eq!(report["brief"]["unclaimed_words"], json!(["midnight"]));
    assert_eq!(report["items"][5]["status"], "missing_traits");
    assert_eq!(report["items"][5]["missing_traits"], json!(["stalk eyes"]));
    let lost = report["items"][5]["problems"].as_array().unwrap().iter().find(|p| p["check"] == "missing_traits").unwrap();
    assert_eq!((lost["got"].as_i64(), lost["want"].as_i64()), (Some(2), Some(3)), "{lost}");
}

#[test]
fn one_item_gets_its_sheet_in_a_scene_with_light_shafts() {
    let mut v = octopus();
    v["look"]["lighting"]["shafts"] = json!([{"origin": [40, 0], "direction": [1, 2], "length": 120, "intensity": 90}]);
    v["items"] = json!([v["items"][5]]);
    v["items"][0]["on"] = "air".into();
    let spec = parse_scene(&serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(check_item(&spec).is_ok(), "{:?}", check_item(&spec).err());
}

#[test]
fn a_sheet_does_not_name_its_item() {
    let sheet = |id: &str| {
        let mut v = octopus();
        v["items"] = json!([v["items"][5]]);
        v["items"][0]["on"] = "air".into();
        v["items"][0]["id"] = id.into();
        check_item(&parse_scene(&serde_json::to_vec(&v).unwrap()).unwrap()).unwrap().0
    };
    assert!(sheet("crab") == sheet("heron"), "the caption gives the subject away");
}

#[test]
fn the_sheet_has_two_tiles_per_drawn_element() {
    let (spec, bp) = plan(&octopus());
    let sheet = element_sheet(&spec, &bp).unwrap();
    // 6 drawings, 2 tiles each, 4 columns.
    assert_eq!(sheet.width(), 2 + 4 * 322);
    assert!(sheet.height() > 3 * 320);
}

#[test]
fn the_skill_example_works_as_written() {
    let text = fs::read_to_string(root().join("studio/skills/scene-blueprint/SKILL.md")).unwrap();
    let body = text.split("```json\n").nth(1).unwrap().split("```").next().unwrap();
    let (spec, bp) = plan(&serde_json::from_str(body).unwrap());
    let report = check_scene(&spec, &bp, None).unwrap();
    assert_eq!(report["passed"], true, "{report}");
}

/// `cover` is vapour: about the asked density inside, thinning evenly to nothing at the edge with no jump from
/// clear to dense, and the same bytes each time.
#[test]
fn cover_reads_as_soft_vapour() {
    let d: kilnlight_studio::blueprint::Drawing = serde_json::from_value(serde_json::json!({
        "x": 60, "y": 104, "h": 100, "grid": 100, "outline": false,
        "parts": [{"id": "mist", "ramp": "r", "cover": 50, "shape": {"poly": [[-50, 0], [50, 0], [50, 100], [-50, 100]]}}]
    }))
    .unwrap();
    // A canvas wider than the shape, so that its edges are real edges.
    let draw = || kilnlight_studio::generators::drawing::cells(120, 110, &d, (-1, -1));
    let cells = draw();
    assert_eq!(cells, draw());
    let veil = |x: usize, y: usize| cells[y * 120 + x].map_or(0, |c| i32::from(c.veil));
    let mean = |xs: std::ops::Range<usize>, ys: std::ops::Range<usize>| {
        let n = (xs.len() * ys.len()) as i32;
        xs.flat_map(|x| ys.clone().map(move |y| (x, y))).map(|(x, y)| veil(x, y)).sum::<i32>() / n
    };
    let (edge, half, core) = (mean(12..16, 20..90), mean(20..26, 20..90), mean(45..75, 40..70));
    assert!((35..=65).contains(&core), "{core}");
    assert!(edge <= 4 && edge < half && half < core, "{edge} {half} {core}");
    // Neighbours differ by one strength at most: no hard scraps.
    let step = |v: i32| kilnlight_studio::generators::drawing::VEILS.iter().position(|&s| i32::from(s) == v).unwrap();
    for y in 0..109 {
        for x in 0..119 {
            assert!(step(veil(x, y)).abs_diff(step(veil(x + 1, y))) <= 1, "at {x}, {y}");
        }
    }
}

/// A see-through pixel is a mixture of its colour and what is beneath, with a ramp of its own, so light moves it
/// like the surface under it.
#[test]
fn cover_tints_what_is_behind_it() {
    let v = json!({"schema": 1, "title": "t", "brief": "mist", "beat": "still", "expressed": {},
        "look": {"canvas": [64, 64], "light": "#ffc878", "shade": "#161a3c",
            "materials": {"wall": {"colors": ["#203040", "#304860"]}, "mist": {"colors": ["#e0e0f0", "#f0f0ff"]}}},
        "items": [
            {"id": "wall", "subject": "wall", "role": "backdrop", "plane": "sky_backdrop", "source": {"kind": "sky", "ramp": "wall", "bands": 2}},
            {"id": "mist", "subject": "mist", "role": "prop", "plane": "lighting_fx", "at": [32, 60], "h": 56, "real_cm": 100, "on": "air",
                "research": {"view": "front", "plan": "none", "aspect": 100, "proportions": [{"name": "m", "parts": ["m"], "h": 100, "w": 100}], "facts": [{"fact": "mist is soft", "source": "own knowledge"}]},
                "traits": [{"name": "soft", "parts": ["m"]}],
                "source": {"kind": "drawing", "x": 32, "y": 60, "h": 56, "grid": 56, "outline": false,
                    "parts": [{"id": "m", "ramp": "mist", "cover": 60, "shape": {"ellipse": [0, 28, 28, 28]}}]}}]});
    let (_, bp) = plan(&v);
    let doc = kilnlight_studio::build::build_document(&bp, None).unwrap();
    let layer = doc.layers.iter().find(|l| l.name == "mist").unwrap();
    let p = layer.pixels.get(32, 32).unwrap();
    assert!(p.r > 0x30 && p.r < 0xe0, "a mixture, got {p:?}");
    let index = doc.palette.colors().iter().position(|&c| c == p).unwrap() as u8;
    assert!(doc.ramps.iter().any(|(name, r)| name.starts_with("veil-on-") && r.contains(&index)));
}

/// Small drawings once asked for a scale above the engine's 16 (`index 21 is outside 0..=16`).
#[test]
fn a_tiny_element_still_gets_a_sheet() {
    for h in [8, 14, 16, 18] {
        let v = json!({"schema": 1, "title": "t", "brief": "pebble", "beat": "still", "expressed": {},
            "look": {"canvas": [320, 180], "light": "#ffc878", "shade": "#161a3c", "materials": {"rock": {"colors": ["#808890"]}}},
            "items": [{"id": "pebble", "subject": "pebble", "role": "prop", "plane": "mid_props", "at": [100, 100], "h": h,
                "real_cm": 5, "on": "air",
                "research": {"view": "front", "plan": "none", "aspect": 100, "proportions": [{"name": "body", "parts": ["body"], "h": 100, "w": 100}], "facts": [{"fact": "a pebble is round", "source": "own knowledge"}]}, "traits": [{"name": "round", "parts": ["body"]}],
                "source": {"kind": "drawing", "x": 100, "y": 100, "h": h, "grid": 8,
                    "parts": [{"id": "body", "ramp": "rock", "shape": {"ellipse": [0, 4, 4, 4]}}]}}]});
        let (spec, bp) = plan(&v);
        assert!(element_sheet(&spec, &bp).unwrap().width() > 0, "h {h}");
    }
}

fn formed(parts: Value) -> Drawing {
    serde_json::from_value(json!({"x": 40, "y": 79, "h": 80, "grid": 80, "outline": false, "form_shade": true, "parts": parts})).unwrap()
}

fn tones(d: &Drawing) -> Vec<Option<(u16, u8)>> {
    cells(80, 80, d, (-1, 0)).iter().map(|c| c.map(|c| (c.part, c.level))).collect()
}

#[test]
fn form_shade_gives_thin_parts_fewer_tones_than_wide_ones() {
    let bar = |w: i64| {
        let d = formed(json!([{"id": "bar", "ramp": "r", "shape": {"poly": [[-w, 10], [w, 10], [w, 70], [-w, 70]]}}]));
        tones(&d).into_iter().flatten().map(|c| c.1).collect::<BTreeSet<_>>().len()
    };
    assert_eq!([bar(1), bar(3), bar(12)], [2, 4, 5]);
}

#[test]
fn form_shade_draws_a_seam_unless_the_parts_are_joined() {
    let scene = |join: bool| {
        let mut front = json!({"id": "front", "ramp": "r", "shape": {"poly": [[-4, 30], [4, 30], [4, 50], [-4, 50]]}});
        if join {
            front["join"] = json!("back");
        }
        tones(&formed(json!([{"id": "back", "ramp": "r", "shape": {"poly": [[-20, 10], [20, 10], [20, 70], [-20, 70]]}}, front])))
    };
    let dark = |t: &[Option<(u16, u8)>]| t.iter().filter(|c| **c == Some((0, 0)) ).count();
    let (apart, one) = (scene(false), scene(true));
    // Just above the front part, away from the edges of the back one.
    let above = 40 + 80 * 29;
    assert_eq!((apart[above], one[above]), (Some((0, 0)), Some((0, 2))));
    assert!(dark(&apart) > dark(&one));
}

#[test]
fn parts_that_join_each_other_are_one_mass() {
    let scene = |back: Option<&str>| {
        let shape = |w: i64, a: i64, b: i64| json!({"poly": [[-w, a], [w, a], [w, b], [-w, b]]});
        tones(&formed(json!([{"id": "back", "ramp": "r", "join": back, "shape": shape(20, 10, 70)},
            {"id": "front", "ramp": "r", "join": "back", "shape": shape(4, 30, 50)}])))
    };
    assert_eq!(scene(Some("front")), scene(None));
}

#[test]
fn a_backdrop_alone_that_is_no_drawing_has_no_sheet() {
    let (spec, bp) = plan(&json!({"schema": 1, "title": "t", "brief": "sky", "beat": "still", "expressed": {},
        "look": {"canvas": [64, 64], "light": "#ffc878", "shade": "#161a3c",
            "materials": {"wall": {"colors": ["#203040", "#304860", "#406080", "#5078a0"]}}},
        "items": [{"id": "wall", "subject": "wall", "role": "backdrop", "plane": "sky_backdrop",
            "source": {"kind": "sky", "ramp": "wall", "bands": 2}}]}));
    assert_eq!(element_sheet(&spec, &bp).err().unwrap().code, "E_SCENE_SHEET");
}

#[test]
fn a_marking_takes_the_form_of_the_part_under_it() {
    let bar = json!({"id": "bar", "ramp": "r", "shape": {"poly": [[-12, 10], [12, 10], [12, 70], [-12, 70]]}});
    let plain = tones(&formed(json!([bar])));
    let striped = tones(&formed(json!([bar, {"id": "band", "ramp": "s", "clip": "bar", "shape": {"poly": [[-14, 30], [14, 30], [14, 40], [-14, 40]]}}])));
    assert!(plain.iter().zip(&striped).all(|(a, b)| a.map(|c| c.1) == b.map(|c| c.1)));
    assert!(striped.iter().flatten().any(|c| c.0 == 1));
}

#[test]
fn calm_textures_have_few_tones_and_no_single_specks() {
    for (texture, count) in [("soft", 2), ("streaks", 3)] {
        let d: Drawing = serde_json::from_value(json!({"x": 80, "y": 159, "h": 160, "grid": 160, "outline": false, "quiet": true,
            "parts": [{"id": "wall", "ramp": "r", "tone": 2, "texture": {texture: 12}, "shape": {"poly": [[-90, -5], [90, -5], [90, 165], [-90, 165]]}}]})).unwrap();
        let t: Vec<u8> = cells(160, 160, &d, (-1, -1)).iter().flatten().map(|c| c.level).collect();
        assert_eq!(t.iter().collect::<BTreeSet<_>>().len(), count, "{texture}");
        let at = |x: usize, y: usize| t[y * 160 + x];
        for y in 0..160 {
            for x in 1..159 {
                assert!(at(x, y) == 2 || at(x - 1, y) == at(x, y) || at(x + 1, y) == at(x, y), "{texture} {x},{y}");
            }
        }
    }
}
