use kilnlight_io::png::decode_png;
use kilnlight_light::render::render_lit;
use kilnlight_studio::animate::{Animation, animate};
use kilnlight_studio::blueprint::Blueprint;
use kilnlight_studio::build::{build_document, build_project};
use kilnlight_studio::scene::{base_from_look, plan_scene};
use kilnlight_studio::validate::parse_and_validate;
use kilnlight_studio::validate_scene::load_scene;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn out(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("animate-{name}"));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn octopus() -> Blueprint {
    let spec = load_scene(&root().join("studio/scenes/octopus-bar.scene.json"), None).unwrap();
    plan_scene(&spec, &base_from_look(&spec).unwrap(), None).unwrap()
}

/// The blank template with one more layer.
fn blank(source: Value) -> Blueprint {
    let file = root().join("studio/blueprints/blank.blueprint.json");
    let mut v: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    v["layers"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "it", "plane": "mid_props", "source": source}));
    parse_and_validate(&serde_json::to_vec(&v).unwrap()).unwrap()
}

fn motion(motions: Value) -> Vec<u8> {
    json!({"schema": 1, "frames": 8, "duration_ms": 100, "motions": motions})
        .to_string()
        .into_bytes()
}

#[test]
fn the_octopus_loop_keeps_its_hashes_and_its_seam() {
    let (bp, dir) = (octopus(), out("octopus"));
    let motion = fs::read(root().join("studio/scenes/octopus-bar.motion.json")).unwrap();
    let v = animate(&bp, &motion, None, &dir).unwrap();

    let golden =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/octopus-bar-loop.json");
    let made = fs::read_to_string(dir.join("loop.json")).unwrap();
    if std::env::var_os("KILN_BLESS").is_some() {
        fs::write(&golden, &made).unwrap();
    }
    assert_eq!(
        made,
        fs::read_to_string(&golden).unwrap_or_default(),
        "rerun with KILN_BLESS=1 if meant"
    );

    // The step from the last frame to the first is no bigger than the steps inside the loop.
    let steps: Vec<u64> = v["changed_px"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_u64().unwrap())
        .collect();
    let (seam, inner) = steps.split_last().unwrap();
    assert!(seam <= inner.iter().max().unwrap(), "{steps:?}");

    // The first frame is the still picture, layer by layer.
    let doc = build_document(&bp, None).unwrap();
    for (layer, still) in doc.layers.iter().zip(render_lit(&doc)) {
        let sheet =
            decode_png(&fs::read(dir.join(format!("layers/{}.png", layer.name))).unwrap()).unwrap();
        assert_eq!((sheet.width(), sheet.height()), (320 * 8, 180));
        assert_eq!(
            kilnlight_core::compose::crop_frame(&sheet, 320, 0).unwrap(),
            still,
            "{}",
            layer.name
        );
    }
    assert!(
        fs::read(dir.join("loop.gif"))
            .unwrap()
            .starts_with(b"GIF89a\xc0\x03\x1c\x02")
    );
}

#[test]
fn a_scrolled_layer_comes_round() {
    let bp = blank(json!({"kind": "rain", "ramp": "gray"}));
    // Half a canvas per frame.
    let v = animate(
        &bp,
        &motion(json!([{"kind": "scroll", "layer": "it", "turns": [0, 4]}])),
        None,
        &out("rain"),
    )
    .unwrap();
    let hash = |i: usize| v["frame_hashes"][i].as_str().unwrap();
    assert!(hash(0) != hash(1) && hash(0) == hash(2) && hash(1) == hash(7));
}

#[test]
fn sways_add_up_and_take_clipped_parts_along() {
    let bp = blank(
        json!({"kind": "drawing", "x": 32, "y": 47, "h": 32, "grid": 32, "outline": false, "parts": [
            {"id": "box", "ramp": "gray", "tone": 0, "shape": {"poly": [[-8, 0], [8, 0], [8, 32], [-8, 32]]}},
            {"id": "stripe", "ramp": "gray", "tone": 4, "clip": "box", "shape": {"poly": [[-8, 8], [8, 8], [8, 16], [-8, 16]]}}
        ]}),
    );
    let dir = out("clip");
    animate(
        &bp,
        &motion(
            json!([{"kind": "sway", "layer": "it", "parts": ["box"], "move": [6, 0]},
        {"kind": "sway", "layer": "it", "move": [4, 0]}]),
        ),
        None,
        &dir,
    )
    .unwrap();
    let sheet = decode_png(&fs::read(dir.join("layers/it.png")).unwrap()).unwrap();
    // Frame 2 of 8 is the far end.
    for (x, y) in (0..54).flat_map(|x| (0..64).map(move |y| (x, y))) {
        assert_eq!(sheet.get(x, y), sheet.get(128 + x + 10, y), "{x},{y}");
    }
}

#[test]
fn a_bad_motion_file_names_every_fault_and_writes_nothing() {
    let (bp, dir) = (octopus(), out("bad"));
    let faults = |motions: Value| animate(&bp, &motion(motions), None, &dir).unwrap_err();
    let paths: Vec<String> = faults(json!([
        {"kind": "sway", "layer": "lamp-a", "parts": ["bulb"], "turn": 50, "cycles": 3, "phase": 360},
        {"kind": "sway", "layer": "nobody", "move": [0, 0]},
        {"kind": "scroll", "layer": "ground-shadows", "turns": [0, 0]},
        {"kind": "flicker", "light": 2, "amount": 0}
    ])).into_iter().map(|e| e.path.replace("/motions/", "")).collect();
    assert_eq!(
        paths,
        [
            "0/parts", "0/turn", "0/about", "0/cycles", "0/phase", "1/layer", "1/turn", "2/layer",
            "2/turns", "3/light", "3/amount"
        ]
    );

    assert!(!dir.exists());

    // Level bands that run sideways: nothing to see.
    let bands = motion(json!([{"kind": "scroll", "layer": "sky", "turns": [1, 0]}]));
    let e = animate(&blank(json!({"kind": "empty"})), &bands, None, &dir).unwrap_err();
    assert!(e[0].message.contains("no pixel changes") && !dir.exists());

    let project = out("project");
    build_project(&bp, None, &project, false).unwrap();
    let e = animate(
        &bp,
        &motion(json!([{"kind": "flicker", "light": 0, "amount": 9}])),
        None,
        &project,
    )
    .unwrap_err();
    assert_eq!(e[0].code, "E_BUILD_OUT_EXISTS");
}

#[test]
fn a_loop_too_big_for_memory_is_refused() {
    let (mut bp, dir) = (octopus(), out("big"));
    let flicker = motion(json!([{"kind": "flicker", "light": 0, "amount": 9}]));
    (bp.canvas.width, bp.canvas.height) = (1024, 1024);
    let refused = |bp: &Blueprint| {
        let e = animate(bp, &flicker, None, &dir).unwrap_err();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].code, "E_MOTION");
        e[0].message.clone()
    };

    bp.canvas.export_scale = 16;
    bp.layers.truncate(1);
    assert!(refused(&bp).contains("export_scale"));

    bp.canvas.export_scale = 1;
    bp.layers.resize(24, bp.layers[0].clone());
    assert!(refused(&bp).contains("layers"));
    assert!(!dir.exists());
}

#[test]
fn schema_is_current() {
    let path = root().join("schemas/animation.v1.schema.json");
    let generated = serde_json::to_string_pretty(&schemars::schema_for!(Animation)).unwrap() + "\n";
    if std::env::var_os("KILN_BLESS").is_some() {
        fs::write(&path, &generated).unwrap();
    }
    let committed = fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == generated,
        "animation.v1.schema.json is stale; rerun with KILN_BLESS=1"
    );
}
