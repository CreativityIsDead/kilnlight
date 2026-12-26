//! Every fix a check suggests is applied and the scene checked again: the problem must be gone and no other may
//! have come. `set` in a problem is the fix in machine form. Where a message is all there is, it is followed by hand.

use kilnlight_studio::scene::{base_from_look, check_scene, parse_scene, plan_scene};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// A block figure 20 wide and 40 tall on a 40-unit grid, dark on one side, so it has tones of its own.
fn item(id: &str, role: &str, at: [i32; 2], h: u32, cm: u32) -> Value {
    json!({
        "id": id, "subject": id, "role": role, "plane": "mid_props", "depth": 90, "real_cm": cm, "on": "ground",
        "at": at, "h": h,
        "traits": [{"name": "a", "parts": ["body"]}, {"name": "b", "parts": ["body"]}, {"name": "c", "parts": ["side"]}],
        "research": {
            "view": "front", "plan": "none", "aspect": 50,
            "proportions": [{"name": "body", "parts": ["body"], "h": 100, "w": 50}, {"name": "all", "parts": ["body"], "h": 100, "w": 50}],
            "facts": [{"fact": "a", "source": "own knowledge"}, {"fact": "b", "source": "own knowledge"}]
        },
        "source": {"kind": "drawing", "x": at[0], "y": at[1], "h": h, "grid": 40, "parts": [
            {"id": "body", "ramp": "pale", "shape": {"poly": [[-10, 0], [10, 0], [10, 40], [-10, 40]]}},
            {"id": "side", "ramp": "clay", "tone": 2, "shape": {"poly": [[2, 0], [10, 0], [10, 40], [2, 40]]}}
        ]}
    })
}

/// Night sky over open ground from row 100, with `items`. `floor` is the style of the ground.
fn scene(floor: &str, items: &[Value]) -> Value {
    let mut all = vec![
        json!({"id": "sky", "subject": "sky", "role": "backdrop", "plane": "sky_backdrop", "depth": 250,
            "source": {"kind": "sky", "ramp": "night", "bands": 5, "horizon": 100, "stars": 20}}),
        json!({"id": "ground", "subject": "ground", "role": "backdrop", "plane": "far_silhouette", "depth": 220,
            "source": {"kind": "ground", "ramp": "soil", "style": floor, "rect": [0, 100, 320, 80]}}),
    ];
    all.extend_from_slice(items);
    json!({
        "schema": 1, "title": "t", "brief": "a sky", "beat": "b",
        "look": {"canvas": [320, 180], "light": "#ffe0b0", "shade": "#101030",
            "materials": {"night": {"colors": ["#1a2050", "#252f68", "#324080", "#405298", "#4f66ae"]},
                "soil": {"colors": ["#1e2a20", "#263428", "#304034"]},
                "pale": {"colors": ["#e8dcc8"]}, "clay": {"colors": ["#a86848"]}}},
        "items": all
    })
}

fn check(v: &Value) -> Value {
    let spec = parse_scene(v.to_string().as_bytes()).unwrap();
    let bp = plan_scene(&spec, &base_from_look(&spec).unwrap(), None)
        .unwrap_or_else(|e| panic!("{e:?}"));
    check_scene(&spec, &bp, None).unwrap()
}

fn kinds(report: &Value) -> BTreeSet<(String, String)> {
    let s = |v: &Value| v.as_str().unwrap().to_string();
    report["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (s(&p["check"]), s(&p["item"])))
        .collect()
}

fn find<'a>(report: &'a Value, kind: &str) -> &'a Value {
    let all = report["problems"].as_array().unwrap();
    all.iter()
        .find(|p| p["check"] == kind)
        .unwrap_or_else(|| panic!("no {kind}: {:?}", report["problems"]))
}

fn apply(v: &mut Value, set: &Value) {
    let id = &set["item"];
    let item = v["items"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|i| i["id"] == *id)
        .unwrap();
    for (field, value) in set
        .as_object()
        .unwrap()
        .iter()
        .filter(|(k, _)| *k != "item")
    {
        item[field] = value.clone();
        if item["source"].is_object() && item["source"]["kind"] == "drawing" {
            match field.as_str() {
                "at" => {
                    (item["source"]["x"], item["source"]["y"]) =
                        (value[0].clone(), value[1].clone())
                }
                "h" => item["source"]["h"] = value.clone(),
                _ => {}
            }
        }
    }
}

/// Applies the fix of the first problem of this kind. Returns the scene after it.
fn fixed(name: &str, mut v: Value, kind: &str, field: &str) -> Value {
    let before = check(&v);
    let p = find(&before, kind).clone();
    assert!(p["set"][field] != Value::Null, "{name}: {p}");
    let told = match &p["set"][field] {
        Value::Array(a) => format!("[{}, {}]", a[0], a[1]),
        Value::String(s) => s.clone(),
        n => n.to_string(),
    };
    assert!(
        p["message"].as_str().unwrap().contains(&told),
        "{name}: the text says the same: {p}"
    );
    apply(&mut v, &p["set"]);
    let after = check(&v);
    let (old, new) = (kinds(&before), kinds(&after));
    let same = (kind.to_string(), p["item"].as_str().unwrap().to_string());
    assert!(
        !new.contains(&same),
        "{name}: still there: {p}\n{:?}",
        after["problems"]
    );
    let extra: Vec<_> = new.difference(&old).collect();
    assert!(
        extra.is_empty(),
        "{name}: {p} made {extra:?}: {:?}",
        after["problems"]
    );
    v
}

fn hero() -> Value {
    let mut hero = item("hero", "character", [160, 160], 100, 175);
    hero["depth"] = 40.into();
    hero
}

#[test]
fn a_plain_hero_scene_is_clean() {
    let r = check(&scene("plain", &[hero()]));
    assert_eq!(r["passed"], true, "{:?}", r["problems"]);
}

/// A 40 cm rabbit `h` px tall beside a 170 cm hero of 105 px, where it is about 25 px.
fn rabbit(h: u32) -> Value {
    let mut man = item("hero", "character", [160, 160], 105, 170);
    man["depth"] = 40.into();
    scene(
        "plain",
        &[man, item("rabbit", "creature", [60, 160], h, 40)],
    )
}

#[test]
fn a_gross_scale_error_fails() {
    let r = check(&rabbit(56));
    assert_eq!(
        find(&r, "scale")["severity"],
        "error",
        "{:?}",
        r["problems"]
    );
    assert_eq!(r["passed"], false);
}

#[test]
fn a_near_miss_in_scale_warns_and_passes() {
    let r = check(&rabbit(36));
    assert_eq!(
        find(&r, "scale")["severity"],
        "warning",
        "{:?}",
        r["problems"]
    );
    assert_eq!(r["passed"], true, "{:?}", r["problems"]);
    assert!(
        r["next"].as_str().unwrap().starts_with("PASSED. Warnings"),
        "{}",
        r["next"]
    );
}

#[test]
fn warnings_are_listed_after_errors() {
    let mut v = rabbit(36);
    v["items"]
        .as_array_mut()
        .unwrap()
        .push(item("crate", "prop", [260, 160], 90, 60));
    let r = check(&v);
    let all = r["problems"].as_array().unwrap();
    assert_eq!(all[0]["severity"], "error", "{all:?}");
    assert_eq!(all.last().unwrap()["severity"], "warning", "{all:?}");
    assert_eq!(
        r["errors"].as_u64().unwrap() + r["warnings"].as_u64().unwrap(),
        all.len() as u64
    );
}

#[test]
fn scale_fixes_change_the_other_thing() {
    let with = |other: Value| scene("plain", &[hero(), other]);
    fixed(
        "a crate too big",
        with(item("crate", "prop", [60, 160], 90, 60)),
        "scale",
        "h",
    );
    fixed(
        "a crate too small",
        with(item("crate", "prop", [60, 160], 20, 100)),
        "scale",
        "h",
    );
    fixed(
        "a far thing too big",
        with(item("crate", "prop", [60, 120], 60, 50)),
        "scale",
        "h",
    );
    fixed(
        "a small animal too big",
        with(item("pet", "creature", [60, 160], 70, 25)),
        "scale",
        "h",
    );
    // 9 m beside a figure of 100 px would be 514 px: it goes to where its size is right.
    let v = fixed(
        "a tree too small",
        with(item("tree", "prop", [60, 158], 40, 900)),
        "scale",
        "at",
    );
    assert!(
        v["items"][3]["at"][1].as_u64().unwrap() < 110,
        "{}",
        v["items"][3]["at"]
    );
    // In a room there is no horizon to move it to.
    let v = scene(
        "boards",
        &[hero(), item("tree", "prop", [60, 158], 40, 900)],
    );
    fixed("a tree in a room", v, "scale", "plane");
    // The other way out: large, and cropped by the canvas.
    let v = with(item("tree", "prop", [60, 158], 514, 900));
    assert!(
        kinds(&check(&v))
            .iter()
            .all(|(k, _)| k != "scale" && k != "off_canvas"),
        "{:?}",
        check(&v)["problems"]
    );
}

#[test]
fn the_main_subject_never_shrinks_and_far_things_pass() {
    // The case that stopped an agent: small far trees near the horizon and a flat thing lying in front.
    let mut near = item("stick", "prop", [40, 176], 40, 120);
    near["plane"] = "foreground_frame".into();
    near["depth"] = 5.into();
    near["source"]["parts"] = json!([
        {"id": "body", "ramp": "pale", "shape": {"poly": [[-30, 30], [30, 30], [30, 35], [-30, 35]]}},
        {"id": "side", "ramp": "clay", "tone": 2, "shape": {"poly": [[-30, 35], [30, 35], [30, 40], [-30, 40]]}}]);
    near["research"]["aspect"] = 600.into();
    near["research"]["proportions"] =
        json!([{"name": "body", "parts": ["body"], "h": 50, "w": 600}]);
    let far = |id: &str, x, y, h| {
        let mut t = item(id, "prop", [x, y], h, 900);
        t["depth"] = 180.into();
        t
    };
    let mut pet = item("pet", "creature", [230, 160], 24, 25);
    pet["depth"] = 41.into();
    let r = check(&scene(
        "plain",
        &[
            hero(),
            near,
            far("tree-a", 30, 104, 40),
            far("tree-b", 280, 103, 32),
            pet,
        ],
    ));
    assert!(
        kinds(&r).iter().all(|(k, _)| k != "scale" && k != "small"),
        "{:?}",
        r["problems"]
    );
    // Far by depth but standing beside the subject: may be meant, so it is advice.
    let r = check(&scene("plain", &[hero(), far("tree", 60, 158, 40)]));
    assert!(kinds(&r).iter().all(|(k, _)| k != "scale"));
    assert!(
        r["advice"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["check"] == "scale" && a["item"] == "tree"),
        "{}",
        r["advice"]
    );
    // On the far plane any size passes without a word.
    let mut t = far("tree", 60, 158, 40);
    t["plane"] = "far_silhouette".into();
    let r = check(&scene("plain", &[hero(), t]));
    assert!(
        r["advice"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["check"] != "scale")
            && kinds(&r).iter().all(|(k, _)| k != "scale")
    );
}

#[test]
fn placement_fixes() {
    let crate_at = |at, h| item("crate", "prop", at, h, 60);
    let with = |other: Value| scene("plain", &[hero(), other]);

    let mut up = crate_at([60, 80], 34);
    up["on"] = "ground".into();
    fixed("in the air", with(up), "unsupported", "at");

    let mut apart = crate_at([60, 160], 34);
    apart["touches"] = json!(["hero"]);
    fixed("beside, not touching", with(apart.clone()), "apart", "at");
    (apart["on"], apart["at"], apart["source"]["y"]) = ("air".into(), json!([60, 40]), 40.into());
    fixed("above, not touching", with(apart), "apart", "at");

    let mut behind = crate_at([160, 158], 34);
    behind["depth"] = 60.into();
    fixed("behind the hero", with(behind), "hidden", "at");
    let mut stack = crate_at([60, 160], 34);
    stack["depth"] = 60.into();
    stack["touches"] = json!(["box"]);
    let mut front = item("box", "prop", [60, 162], 40, 60);
    front["depth"] = 50.into();
    fixed(
        "behind a box it touches",
        scene("plain", &[hero(), stack.clone(), front]),
        "hidden",
        "at",
    );
    // On a shelf it cannot step aside, so it comes forward.
    let mut shelf = item("shelf", "prop", [60, 160], 40, 70);
    shelf["depth"] = 80.into();
    (
        stack["on"],
        stack["touches"],
        stack["at"],
        stack["source"]["y"],
    ) = ("shelf".into(), json!([]), json!([60, 122]), 122.into());
    (stack["h"], stack["source"]["h"], stack["real_cm"]) = (20.into(), 20.into(), 35.into());
    let mut sheet = item("sheet", "prop", [60, 124], 70, 122);
    (sheet["depth"], sheet["on"]) = (50.into(), "air".into());
    (
        sheet["source"]["parts"][0]["ramp"],
        sheet["source"]["parts"][1]["ramp"],
    ) = ("soil".into(), "soil".into());
    fixed(
        "behind a sheet, on a shelf",
        scene("plain", &[hero(), shelf, stack, sheet]),
        "hidden",
        "depth",
    );

    fixed(
        "past the left edge",
        with(crate_at([2, 160], 34)),
        "off_canvas",
        "at",
    );
    let mut wide = item("beast", "creature", [160, 170], 100, 60);
    wide["source"]["grid"] = 40.into();
    wide["source"]["parts"][0]["shape"] = json!({"poly": [[-80, 0], [80, 0], [80, 40], [-80, 40]]});
    wide["research"]["aspect"] = 400.into();
    wide["research"]["proportions"][0]["w"] = 400.into();
    wide["research"]["proportions"][1]["w"] = 400.into();
    fixed(
        "wider than the canvas",
        scene("plain", &[wide]),
        "off_canvas",
        "h",
    );

    let mut sky = with(crate_at([60, 160], 34));
    sky["items"][0]["depth"] = 200.into();
    fixed("sky before the ground", sky, "order", "depth");
    let mut deep = with(crate_at([60, 160], 34));
    deep["items"][3]["depth"] = 255.into();
    fixed("a thing deeper than the sky can be", deep, "order", "depth");
}

#[test]
fn size_and_tone_fixes() {
    let beast = |h| item("beast", "creature", [80, 160], h, 60);
    fixed(
        "no main subject",
        scene("plain", &[beast(40)]),
        "no_focal",
        "h",
    );
    let mut child = item("child", "character", [80, 160], 36, 63);
    child["depth"] = 45.into();
    fixed(
        "a second figure too small",
        scene("plain", &[hero(), child]),
        "small",
        "h",
    );
    let mut pet = item("pet", "creature", [80, 160], 16, 28);
    pet["depth"] = 45.into();
    fixed(
        "a pet at true size",
        scene("plain", &[hero(), pet]),
        "small",
        "h",
    );
    let mut cup = item("cup", "prop", [80, 160], 8, 14);
    cup["source"]["outline"] = false.into();
    cup["source"]["parts"][0]["shape"] = json!({"poly": [[-10, 8], [10, 8], [10, 40], [-10, 40]]});
    cup["source"]["parts"][1]["shape"] = json!({"poly": [[2, 8], [10, 8], [10, 40], [2, 40]]});
    fixed(
        "a cup of a few pixels",
        scene("plain", &[hero(), cup]),
        "too_small",
        "h",
    );

    let mut tree = item("tree", "prop", [60, 104], 40, 900);
    tree["depth"] = 180.into();
    tree["source"]["parts"] = json!([
        {"id": "body", "ramp": "clay", "tone": 1, "shape": {"poly": [[-10, 0], [10, 0], [10, 40], [-10, 40]]}},
        {"id": "side", "ramp": "clay", "tone": 1, "shape": {"poly": [[2, 0], [10, 0], [10, 40], [2, 40]]}}]);
    fixed(
        "a far tree of one tone",
        scene("plain", &[hero(), tree]),
        "flat_tones",
        "plane",
    );
}

/// `blank` says how many shapes break up the flat area: that many are enough.
#[test]
fn the_number_of_shapes_that_blank_asks_for_is_enough() {
    let mut v = scene("plain", &[]);
    v["items"] = json!([{"id": "wall", "subject": "sky", "role": "backdrop", "plane": "far_silhouette",
        "research": {"view": "front", "plan": "none", "aspect": 178, "proportions": [{"name": "wall", "parts": ["wall"], "h": 100, "w": 178}],
            "facts": [{"fact": "a", "source": "own knowledge"}]},
        "traits": [{"name": "wall", "parts": ["wall"]}],
        "source": {"kind": "drawing", "x": 160, "y": 179, "h": 180, "grid": 180, "outline": false,
            "parts": [{"id": "wall", "ramp": "clay", "tone": 2, "shape": {"poly": [[-165, -5], [165, -5], [165, 185], [-165, 185]]}}]}}]);
    let report = check(&v);
    let m = find(&report, "blank")["message"]
        .as_str()
        .unwrap()
        .to_string();
    let n: i32 = m
        .split("Draw ")
        .nth(1)
        .unwrap()
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    for k in 1..=n {
        let u = -160 + 320 * k / (n + 1);
        let post = json!({"id": format!("post-{k}"), "ramp": "pale", "tone": 2, "shape": {"poly": [[u - 3, -5], [u + 3, -5], [u + 3, 185], [u - 3, 185]]}});
        v["items"][0]["source"]["parts"]
            .as_array_mut()
            .unwrap()
            .push(post);
    }
    let after = check(&v);
    assert!(
        kinds(&after).iter().all(|(k, _)| k != "blank"),
        "{:?}",
        after["problems"]
    );
}

fn trait_message(v: &Value) -> Option<String> {
    let report = check(v);
    let p = report["problems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["check"] == "missing_traits")?;
    Some(p["message"].as_str().unwrap().to_string())
}

#[test]
fn a_lost_trait_says_why_and_the_change_shows_it() {
    let marked = |parts: Value| {
        let mut h = hero();
        h["traits"][0] = json!({"name": "badge", "parts": ["badge"]});
        for p in parts.as_array().unwrap() {
            h["source"]["parts"].as_array_mut().unwrap().push(p.clone());
        }
        h
    };
    let square = |id: &str, ramp: &str, [u, v, s]: [i32; 3]| json!({"id": id, "ramp": ramp, "tone": 1, "shape": {"poly": [[u, v], [u + s, v], [u + s, v + s], [u, v + s]]}});
    let one = |parts: Value| scene("plain", &[marked(parts)]);

    // Covered by another part of the same drawing.
    let (badge, cloth) = (
        square("badge", "clay", [-6, 10, 4]),
        square("cloth", "pale", [-8, 8, 8]),
    );
    let m = trait_message(&one(json!([badge, cloth]))).unwrap();
    assert!(
        m.contains("trait \"badge\" does not show: part badge: ")
            && m.contains(" px drawn, 0 visible, 3 needed"),
        "{m}"
    );
    assert!(
        m.contains("Part cloth is painted over it")
            && m.contains("move badge after cloth in `parts`"),
        "{m}"
    );
    assert_eq!(trait_message(&one(json!([cloth, badge]))), None);

    // Too small at this height.
    let small = |side: i32| {
        let mut cup = item("cup", "prop", [60, 160], 20, 35);
        cup["traits"][0] = json!({"name": "badge", "parts": ["badge"]});
        cup["source"]["parts"].as_array_mut().unwrap().push(square(
            "badge",
            "clay",
            [-8, 10, side],
        ));
        trait_message(&scene("plain", &[hero(), cup]))
    };
    let m = small(2).unwrap();
    assert!(
        m.contains("too small at h 20: make it at least 6 x 6 grid units"),
        "{m}"
    );
    assert_eq!(small(6), None);

    // Cut away by its own clip.
    let mut cut = square("badge", "clay", [-9, 10, 4]);
    cut["clip"] = "side".into();
    let m = trait_message(&one(json!([cut]))).unwrap();
    assert!(
        m.contains("Its `clip` cuts it away") && m.contains("move its points onto side"),
        "{m}"
    );
    cut["shape"] = square("badge", "clay", [4, 10, 4])["shape"].clone();
    assert_eq!(trait_message(&one(json!([cut]))), None);

    // Behind another item: it moves by the units the message gives.
    let mut front = item("box", "prop", [148, 164], 34, 60);
    front["depth"] = 20.into();
    let behind = |v: i32| {
        scene(
            "plain",
            &[
                marked(json!([square("badge", "clay", [-6, v, 4])])),
                front.clone(),
            ],
        )
    };
    let m = trait_message(&behind(32)).unwrap();
    assert!(m.contains("Item box is in front of it"), "{m}");
    let number = |after: &str, before: &str| -> i32 {
        m.split(after)
            .nth(1)
            .unwrap()
            .split(before)
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    let (du, dv) = (
        number("carries it, by ", " in u"),
        number("in u and ", " in v"),
    );
    let mut moved = behind(32 + dv);
    let part = moved["items"][2]["source"]["parts"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap();
    *part = square("badge", "clay", [-6 + du, 32 + dv, 4]);
    assert_eq!(trait_message(&moved), None, "{m}");
}

/// Coats and flocks: a surface shows through its own markings, and a set does not need every member.
#[test]
fn a_coat_under_its_markings_and_most_of_a_flock_count_as_shown() {
    let mut h = hero();
    h["traits"][0] = json!({"name": "coat", "parts": ["body"]});
    let cover = json!({"id": "nap", "ramp": "clay", "tone": 3, "clip": "body", "shape": {"poly": [[-12, -2], [12, -2], [12, 42], [-12, 42]]}});
    h["source"]["parts"]
        .as_array_mut()
        .unwrap()
        .insert(1, cover);
    assert_eq!(trait_message(&scene("plain", &[h.clone()])), None);
    // The same cover, not clipped and of another material, is a thing on top.
    h["source"]["parts"][1]
        .as_object_mut()
        .unwrap()
        .remove("clip");
    assert!(trait_message(&scene("plain", &[h])).is_some());

    let mut flock = hero();
    let spot = |n: i32| json!({"id": format!("bird-{n}"), "ramp": "clay", "tone": 1, "shape": {"ellipse": [-6, 6 + n * 5, 2, 2]}});
    flock["traits"][0] =
        json!({"name": "flock", "parts": ["bird-0", "bird-1", "bird-2", "bird-3"]});
    let parts = flock["source"]["parts"].as_array_mut().unwrap();
    parts.extend((0..4).map(spot));
    let hide = |rows: i32| json!({"id": "lid", "ramp": "pale", "shape": {"poly": [[-10, 0], [0, 0], [0, rows], [-10, rows]]}});
    parts.push(hide(14));
    assert_eq!(trait_message(&scene("plain", &[flock.clone()])), None);
    *flock["source"]["parts"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap() = hide(19);
    let m = trait_message(&scene("plain", &[flock]));
    assert!(m.is_some_and(|m| m.contains("bird-0") && m.contains("bird-2")));
}

/// A posed figure beside a block, both with element files, in `dir`.
fn with_files(name: &str, pose: Value, touches: Value, block: bool) -> (Value, std::path::PathBuf) {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fixes")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("elements")).unwrap();
    let file = |id: &str, plan: &str, part: &str, source: Value| {
        let element = json!({
            "research": {"view": "side", "plan": plan, "aspect": 50,
                "proportions": [{"name": "a", "parts": [part], "h": 50, "w": 50}, {"name": "b", "parts": [part], "h": 50, "w": 50}],
                "facts": [{"fact": "a", "source": "own knowledge"}, {"fact": "b", "source": "own knowledge"}]},
            "traits": [{"name": "a", "parts": [part]}, {"name": "b", "parts": [part]}, {"name": "c", "parts": [part]}],
            "source": source});
        std::fs::write(dir.join(format!("elements/{id}.json")), element.to_string()).unwrap();
    };
    file(
        "hero",
        "biped",
        "torso",
        json!({"kind": "drawing", "body": "biped",
        "ramps": {"main": "clay", "accent": "pale", "dark": "clay", "skin": "pale"}, "pose": pose}),
    );
    if block {
        file(
            "block",
            "none",
            "body",
            json!({"kind": "drawing", "grid": 40, "parts": [
            {"id": "body", "ramp": "pale", "shape": {"poly": [[-10, 6], [10, 6], [10, 40], [-10, 40]]}},
            {"id": "top", "ramp": "clay", "shape": {"poly": [[-12, 0], [12, 0], [12, 6], [-12, 6]]}}]}),
        );
    }
    let row = |id: &str, role: &str, x: i32, h: i32| {
        json!({"id": id, "subject": id, "role": role, "plane": "mid_props",
        "depth": 90, "real_cm": h, "on": "ground", "at": [x, 170], "h": h})
    };
    let mut hero = row("hero", "character", 130, 110);
    hero["touches"] = touches;
    (scene("plain", &[hero, row("block", "prop", 186, 60)]), dir)
}

#[test]
fn a_hand_that_misses_a_named_part_gets_the_pose_that_reaches_it() {
    let run = |pose: Value, touches: &str| {
        let (v, dir) = with_files("contact", pose, json!([touches]), true);
        let mut spec = parse_scene(v.to_string().as_bytes()).unwrap();
        kilnlight_studio::research::load_elements(&mut spec, &dir)
            .unwrap_or_else(|e| panic!("{e:?}"));
        let bp = plan_scene(&spec, &base_from_look(&spec).unwrap(), None)
            .map_err(|e| e[0].message.clone())?;
        Ok::<Value, String>(check_scene(&spec, &bp, None).unwrap())
    };
    let part = "hand-far on block.top";
    let before = run(json!({"arm-far": {"at": [160, 90]}}), part).unwrap();
    let p = find(&before, "apart");
    assert!(
        p["message"].as_str().unwrap().contains("part hand-far") && p["got"].as_i64().unwrap() > 1
    );
    let entry = p["pose"]["arm-far"].clone();
    assert!(entry["at"].is_array(), "{p}");
    let after = run(json!({"arm-far": entry}), part).unwrap();
    assert!(
        !kinds(&after)
            .iter()
            .any(|(k, _)| k == "apart" || k == "reach"),
        "{:?}",
        after["problems"]
    );
    let e = run(json!({}), "hand-far on block.lid").unwrap_err();
    assert!(e.contains("lid") && e.contains("top"), "{e}");
}

#[test]
fn a_target_on_another_element_follows_it() {
    let sheet = |pose: Value, block: bool| {
        let (v, dir) = with_files("on", pose, json!([]), block);
        let mut spec = parse_scene(v.to_string().as_bytes()).unwrap();
        spec.items.retain(|i| i.id != "sky" && i.id != "ground");
        kilnlight_studio::research::load_elements(&mut spec, &dir)
            .unwrap_or_else(|e| panic!("{e:?}"));
        spec.items.retain(|i| i.id == "hero");
        kilnlight_studio::scene::check_item(&spec).unwrap().1
    };
    let drawn = sheet(json!({"arm-far": {"on": "block.top"}}), true);
    let y = drawn["ends"]["hand-far"][1].as_i64().unwrap();
    assert!((109..=121).contains(&y), "{drawn}");
    // Not drawn yet: `at` counts, and without it the sheet asks for one.
    let waits = sheet(
        json!({"arm-far": {"on": "block.top", "at": [166, 112]}}),
        false,
    );
    assert_eq!(waits["ends"]["hand-far"], json!([166, 112]));
    let asks = sheet(json!({"arm-far": {"on": "block.top"}}), false);
    assert!(
        asks["problems"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["message"].as_str().unwrap().contains("add `at`")),
        "{asks}"
    );
}
