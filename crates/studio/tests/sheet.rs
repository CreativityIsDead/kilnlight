use kilnlight_studio::research::load_elements;
use kilnlight_studio::scene::{check_item, parse_scene};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

#[test]
fn the_sheet_of_one_posed_element_adds_its_true_size_and_both_hands() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let body: Value = serde_json::from_slice(&fs::read(root.join("studio/bodies/biped.json")).unwrap()).unwrap();
    let scene = json!({"schema": 1, "title": "t", "brief": "a person", "beat": "b",
        "look": {"canvas": [320, 180], "light": "#ffffff", "shade": "#101030", "materials": {
            "main": {"colors": ["#3f7f6f"]}, "dark": {"colors": ["#4a4468"]},
            "accent": {"colors": ["#7a5030"]}, "skin": {"colors": ["#d8a070"]}}},
        "items": [{"id": "a", "subject": "person", "role": "character", "plane": "mid_props", "at": [160, 176],
            "h": 120, "real_cm": 170, "on": "air"}]});
    let element = json!({"research": body["research"],
        "traits": [{"name": "a", "parts": ["torso"]}, {"name": "b", "parts": ["head"]}, {"name": "c", "parts": ["hips"]}],
        "source": {"kind": "drawing", "body": "biped", "pose": {"arm-near": {"to": [-20, 26]}, "arm-far": {"to": [20, 26]}}}});
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sheet");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("elements")).unwrap();
    fs::write(dir.join("elements/a.json"), element.to_string()).unwrap();
    let mut spec = parse_scene(scene.to_string().as_bytes()).unwrap();
    load_elements(&mut spec, &dir).unwrap();
    let (sheet, _) = check_item(&spec).unwrap();
    // Lit, shape, 1x, near hand; then the far hand. Tiles are 320 px, four to a row.
    assert_eq!(sheet.width(), 2 + 4 * 322);
    assert!(sheet.height() > 2 * 320);
    // The hand is in the middle of its tile, in 4 px blocks.
    let at = |x: u32, y: u32| sheet.get(2 + 3 * 322 + x, 2 + y).unwrap();
    assert_ne!(at(160, 160), at(0, 0));
    assert!((160..164).all(|x| (160..164).all(|y| at(x, y) == at(160, 160))));
}
