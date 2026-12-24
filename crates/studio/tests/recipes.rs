//! Named light recipes: each keeps a mid-tone subject readable, expands at plan time and yields to given fields.

use kilnlight_light::render::render_lit;
use kilnlight_studio::blueprint::Blueprint;
use kilnlight_studio::build::build_document;
use kilnlight_studio::look::Recipe;
use kilnlight_studio::scene::{base_from_look, check_scene, parse_scene, plan_scene};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn name(r: Recipe) -> String {
    serde_json::to_value(r).unwrap().as_str().unwrap().into()
}

/// A round mid-tone figure of one material in front of a wall, sky or night.
fn scene(lighting: Value, light: &str, color: &str, back: &str) -> Value {
    json!({
        "schema": 1, "title": "t", "brief": "ball", "beat": "b",
        "look": {"canvas": [160, 120], "light": light, "shade": "#1c2044",
            "materials": {"skin": {"colors": [color]}, "wall": {"colors": [back]}}, "lighting": lighting},
        "items": [
            {"id": "back", "subject": "back", "role": "backdrop", "plane": "far_silhouette",
             "source": {"kind": "ground", "ramp": "wall", "style": "plain", "rect": [0, 0, 160, 120]}},
            {"id": "ball", "subject": "ball", "role": "prop", "plane": "mid_props", "at": [80, 100], "h": 80, "real_cm": 80, "on": "air",
             "traits": [{"name": "round", "parts": ["body"]}],
             "research": {"view": "side", "plan": "none", "aspect": 80,
                "proportions": [{"name": "body", "parts": ["body"], "h": 100, "w": 80}],
                "facts": [{"fact": "a", "source": "own knowledge"}]},
             "source": {"kind": "drawing", "grid": 80, "x": 80, "y": 100, "h": 80,
                "parts": [{"id": "body", "ramp": "skin", "shape": {"ellipse": [0, 40, 30, 38]}}]}}
        ]
    })
}

fn plan(v: &Value) -> (Blueprint, Value) {
    let spec = parse_scene(v.to_string().as_bytes()).unwrap();
    let bp = plan_scene(&spec, &base_from_look(&spec).unwrap(), None).unwrap();
    let report = check_scene(&spec, &bp, None).unwrap();
    (bp, report)
}

/// Luma of the tones that fill at least a twentieth of the lit subject, each 10 or more above the last.
fn tones(bp: &Blueprint) -> Vec<u32> {
    let doc = build_document(bp, None).unwrap();
    let idx = doc.layers.iter().position(|l| l.name == "ball").unwrap();
    let lit = &render_lit(&doc)[idx];
    let mut n: BTreeMap<u32, usize> = BTreeMap::new();
    for i in 0..doc.width * doc.height {
        let p = lit.get(i % doc.width, i / doc.width).unwrap();
        if p.a != 0 {
            *n.entry((u32::from(p.r) * 54 + u32::from(p.g) * 183 + u32::from(p.b) * 19) / 256).or_default() += 1;
        }
    }
    let all: usize = n.values().sum();
    let mut out: Vec<u32> = Vec::new();
    for (luma, _) in n.into_iter().filter(|(_, c)| c * 20 >= all) {
        if out.last().is_none_or(|l| luma >= l + 10) {
            out.push(luma);
        }
    }
    out
}

const MID_TONES: [&str; 5] = ["#8a6448", "#5a8058", "#8c8c94", "#a85038", "#5870a0"];

#[test]
fn every_recipe_keeps_a_mid_tone_subject_readable() {
    let mut bad = Vec::new();
    for r in Recipe::ALL {
        let night = matches!(r, Recipe::Dusk | Recipe::NightLamp | Recipe::NightMoon | Recipe::IndoorFire);
        let back = if night { "#2a3056" } else { "#c8d4dc" };
        for color in MID_TONES {
            let (bp, report) = plan(&scene(json!({"recipe": name(r)}), "#ffe0b0", color, back));
            let got = tones(&bp);
            let faults: Vec<&Value> = report["items"][1]["problems"].as_array().unwrap().iter().map(|p| &p["check"]).collect();
            if got.len() < 3 || got[got.len() - 1] - got[0] < 40 || !faults.is_empty() || report["tone"]["status"] != "ok" {
                bad.push(format!("{} {color}: {got:?} {faults:?} {}", name(r), report["tone"]));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The blueprint holds plain numbers: the same as when they are written out by hand.
#[test]
fn a_recipe_expands_at_plan_time_and_given_fields_win() {
    let look = |lighting: Value| plan(&scene(lighting, "#ffe0b0", MID_TONES[0], "#c8d4dc")).0;
    for r in Recipe::ALL {
        let bp = look(json!({"recipe": name(r)}));
        let written = serde_json::to_value(&bp).unwrap();
        assert!(!written.to_string().contains("recipe"));
        let mut by_hand = written["lighting"].clone();
        by_hand.as_object_mut().unwrap().retain(|k, _| ["ambient", "key", "bands", "haze", "shadows", "bloom"].contains(&k.as_str()));
        assert_eq!(look(by_hand).lighting, bp.lighting, "{}", name(r));
    }
    let golden = look(json!({"recipe": "golden"})).lighting;
    let mixed = look(json!({"recipe": "golden", "ambient": 90,
        "points": [{"x": 5, "y": 6, "height": 20, "radius": 30, "color": "#ffffff", "intensity": 99}]})).lighting;
    assert_eq!((mixed.ambient, mixed.points.len()), (90, 1));
    assert_eq!((mixed.key, mixed.haze, mixed.bands), (golden.key, golden.haze, golden.bands));
}

#[test]
fn an_unknown_recipe_is_refused() {
    let v = scene(json!({"recipe": "gloomy"}), "#ffe0b0", MID_TONES[0], "#c8d4dc");
    assert_eq!(parse_scene(v.to_string().as_bytes()).unwrap_err()[0].code, "E_SCENE_PARSE");
}
