use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Direction, Document, Frame, Tag};
use kilnlight_core::lights::{DustMotes, Lights};
use kilnlight_core::ops::{Op, apply};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::aseprite::read_aseprite;
use kilnlight_io::export::{ExportOptions, export};
use kilnlight_io::png::{decode_png, encode_png};
use kilnlight_io::project::{MANIFEST, project_files};
use kilnlight_light::presets::builtin;
use kilnlight_light::render::{render_lit, render_lit_with_effects};
use kilnlight_web::session::{STARTER_PRESET, Session, ViewError};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const FIXTURE: &str = "../io/tests/fixtures/aseprite/generated-rgba.aseprite";

/// The generated RGBA fixture (6x6, 2 frames, layers shell/shine/shadow with shadow hidden).
fn fixture() -> Document {
    read_aseprite(&fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE)).unwrap()).unwrap()
}

fn files_of(doc: &Document) -> (String, BTreeMap<String, Vec<u8>>) {
    let files: BTreeMap<_, _> = project_files(doc).unwrap().into_iter().collect();
    (String::from_utf8(files[MANIFEST].clone()).unwrap(), files)
}

fn open(doc: &Document) -> Session {
    let (manifest, files) = files_of(doc);
    Session::open(&manifest, &files).unwrap()
}

const HIDE_SHINE: &str =
    r#"{"type":"set_layer_visible","params":{"name":"shine","visible":false}}"#;
const FADE_SHELL: &str = r#"{"type":"set_layer_opacity","params":{"name":"shell","opacity":100}}"#;

#[test]
fn opens_saved_project_from_file_map() {
    let doc = fixture();
    assert_eq!(open(&doc).document(), &doc);
}

#[test]
fn missing_layer_file_is_read_error_naming_it() {
    let doc = fixture();
    let (manifest, mut files) = files_of(&doc);
    let gone = doc.layers[1].source.clone();
    files.remove(&gone);
    let err = Session::open(&manifest, &files).unwrap_err();
    assert_eq!(err.code, "E_READ");
    assert!(err.message.contains(&gone), "{}", err.message);
}

#[test]
fn frames_match_export_flat_strip() {
    let doc = fixture();
    let mut session = open(&doc);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("tests/.web-test-output-{}", std::process::id()));
    let opts = ExportOptions {
        scale: 1,
        columns: 0,
        palettes: Vec::new(),
        ..ExportOptions::default()
    };
    for lit in [false, true] {
        let strips: Vec<PixelBuffer> = if lit {
            render_lit(&doc)
        } else {
            doc.layers.iter().map(|l| l.pixels.clone()).collect()
        };
        let _ = fs::remove_dir_all(&dir);
        export(&doc, &strips, &dir, &opts).unwrap();
        let flat = decode_png(&fs::read(dir.join("flat.png")).unwrap()).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        for i in 0..doc.frames.len() {
            let frame = session.frame(i, lit).unwrap();
            for y in 0..doc.height {
                for x in 0..doc.width {
                    assert_eq!(
                        frame.get(x, y),
                        flat.get(i as u32 * doc.width + x, y),
                        "lit={lit} frame {i} ({x},{y})"
                    );
                }
            }
        }
    }
    assert_ne!(
        session.frame(0, true).unwrap(),
        session.frame(0, false).unwrap()
    );
    assert_eq!(
        session.frame(2, false).unwrap_err().code,
        "E_INDEX_OUT_OF_RANGE"
    );
}

#[test]
fn effects_toggle_invalidates_lit_cache_without_changing_history() {
    let mut doc = apply(
        &Document::new(8, 8).unwrap(),
        &Op::AddLayer {
            name: "wall".into(),
            index: None,
        },
    )
    .unwrap();
    doc.layers[0].pixels = PixelBuffer::from_raw(8, 8, [32, 53, 74, 255].repeat(64)).unwrap();
    doc.lights = Lights {
        ambient: 255,
        dust: DustMotes {
            enabled: true,
            count: 1,
            seed: 0,
            color: Rgba8 {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
            ..DustMotes::default()
        },
        ..Lights::default()
    };
    doc.validate().unwrap();

    let mut session = open(&doc);
    let with_effects = session.frame(0, true).unwrap();
    session.set_effects(false);
    let without_effects = session.frame(0, true).unwrap();
    assert_eq!(without_effects, render_lit_with_effects(&doc, false)[0]);
    assert_ne!(with_effects, without_effects);
    assert_eq!(session.document(), &doc);
    assert_eq!(session.ops_json(), "[]");
    assert!(!session.undo());
    assert!(!session.redo());
}

#[test]
fn apply_undo_redo_keeps_ops_log_and_redraws() {
    let mut session = open(&fixture());
    let before = session.frame(0, false).unwrap();
    session.apply(HIDE_SHINE).unwrap();
    session.apply(FADE_SHELL).unwrap();
    assert_ne!(session.frame(0, false).unwrap(), before);
    assert!(session.undo());
    assert!(session.undo());
    assert!(!session.undo());
    assert_eq!(session.frame(0, false).unwrap(), before);
    assert!(session.redo());
    assert_eq!(session.ops_json(), format!("[{HIDE_SHINE}]"));
    session.apply(FADE_SHELL).unwrap();
    assert!(!session.redo());
    assert_eq!(session.ops_json(), format!("[{HIDE_SHINE},{FADE_SHELL}]"));
    let (manifest, files) = files_of(session.document());
    let saved: BTreeMap<_, _> = session.files().unwrap().into_iter().collect();
    assert_eq!(saved, files);
    assert_eq!(
        Session::open(&manifest, &files).unwrap().document(),
        session.document()
    );
}

#[test]
fn failed_op_changes_nothing() {
    let mut session = open(&fixture());
    let doc = session.document().clone();
    let frame = session.frame(0, true).unwrap();
    let missing = r#"{"type":"set_layer_visible","params":{"name":"nope","visible":false}}"#;
    assert_eq!(
        session.apply(missing).unwrap_err().code,
        "E_LAYER_NOT_FOUND"
    );
    let malformed = r#"{"type":"set_layer_visible","params":{"name":"shell","extra":1}}"#;
    assert_eq!(session.apply(malformed).unwrap_err().code, "E_BAD_OP");
    assert_eq!(session.document(), &doc);
    assert_eq!(session.ops_json(), "[]");
    assert!(!session.undo());
    assert_eq!(session.frame(0, true).unwrap(), frame);
}

#[test]
fn playback_follows_tag_direction() {
    let mut doc = Document::new(2, 2).unwrap();
    doc.frames = (1..=5)
        .map(|i| Frame {
            duration_ms: i * 10,
        })
        .collect();
    let tag = |name: &str, direction| Tag {
        name: name.into(),
        from: 1,
        to: 4,
        direction,
        repeat: 0,
    };
    doc.tags = vec![
        tag("f", Direction::Forward),
        tag("r", Direction::Reverse),
        tag("p", Direction::PingPong),
        tag("pr", Direction::PingPongReverse),
        Tag {
            name: "one".into(),
            from: 2,
            to: 2,
            direction: Direction::PingPong,
            repeat: 0,
        },
    ];
    let session = open(&doc);
    let order = |tag| -> Vec<usize> {
        session
            .playback(tag)
            .unwrap()
            .into_iter()
            .map(|(i, _)| i)
            .collect()
    };
    assert_eq!(order(None), [0, 1, 2, 3, 4]);
    assert_eq!(order(Some("f")), [1, 2, 3, 4]);
    assert_eq!(order(Some("r")), [4, 3, 2, 1]);
    assert_eq!(order(Some("p")), [1, 2, 3, 4, 3, 2]);
    assert_eq!(order(Some("pr")), [4, 3, 2, 1, 2, 3]);
    assert_eq!(order(Some("one")), [2]);
    assert_eq!(session.playback(Some("f")).unwrap()[0], (1, 20));
    assert_eq!(
        session.playback(Some("x")).unwrap_err().code,
        "E_TAG_NOT_FOUND"
    );
}

#[test]
fn save_file_index_errors_are_structured() {
    let error = ViewError::index_out_of_range(0, 0);
    let json: serde_json::Value = serde_json::from_str(&error.to_json()).unwrap();
    assert_eq!(json["code"], "E_INDEX_OUT_OF_RANGE");
    assert!(
        json["message"]
            .as_str()
            .unwrap()
            .contains("0 prepared files")
    );
    assert!(json["hint"].as_str().unwrap().contains("prepare_save"));
}

#[test]
fn bundled_demos_open_and_render_lit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/demos");
    for name in ["walker", "crate", "night", "conservatory", "clocktower"] {
        let dir = root.join(name);
        let manifest = fs::read_to_string(dir.join(MANIFEST)).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        let mut files = BTreeMap::new();
        for layer in doc["layers"].as_array().unwrap() {
            let src = layer["source"].as_str().unwrap();
            files.insert(src.to_string(), fs::read(dir.join(src)).unwrap());
        }
        let mut session = Session::open(&manifest, &files).unwrap();
        session.frame(0, true).unwrap();
    }
}

fn strip_png(doc: &Document, px: [u8; 4]) -> Vec<u8> {
    let n = doc.strip_width() as usize * doc.height as usize;
    let img = PixelBuffer::from_raw(doc.strip_width(), doc.height, px.repeat(n)).unwrap();
    encode_png(&img).unwrap()
}

#[test]
fn normals_set_undo_redo_round_trip() {
    let doc = fixture();
    let mut session = open(&doc);
    session
        .set_layer_normals_png("shell", &strip_png(&doc, [128, 128, 255, 255]))
        .unwrap();
    assert!(session.has_authored_normals("shell").unwrap());
    assert!(session.undo());
    assert!(!session.has_authored_normals("shell").unwrap());
    assert!(session.redo());
    assert!(session.has_authored_normals("shell").unwrap());
}

#[test]
fn wrong_size_normal_png_changes_nothing() {
    let doc = fixture();
    let mut session = open(&doc);
    let ops_before = session.ops_json();
    let small =
        encode_png(&PixelBuffer::from_raw(1, 1, vec![128, 128, 255, 255]).unwrap()).unwrap();
    let error = session.set_layer_normals_png("shell", &small).unwrap_err();
    assert_eq!(error.code, "E_SIZE_MISMATCH");
    assert_eq!(session.ops_json(), ops_before);
    assert!(!session.has_authored_normals("shell").unwrap());
    assert!(!session.undo());
}

#[test]
fn normals_frame_falls_back_to_derived_then_matches_authored() {
    let doc = fixture();
    let mut session = open(&doc);
    let derived = session.normals_frame("shell", 1).unwrap();
    assert_eq!((derived.width(), derived.height()), (doc.width, doc.height));
    session
        .set_layer_normals_png("shell", &strip_png(&doc, [128, 128, 255, 255]))
        .unwrap();
    let authored = session.normals_frame("shell", 1).unwrap();
    assert_ne!(authored, derived);
    assert!(
        authored
            .as_bytes()
            .chunks(4)
            .all(|c| c == [128, 128, 255, 255])
    );
}

#[test]
fn apply_preset_is_one_undo_step_for_builtin_and_document_preset() {
    use kilnlight_core::lights::{LightingPreset, Lights};
    use kilnlight_core::ops::Op;
    let mut session = open(&fixture());
    session.apply_preset("torch").unwrap();
    assert_eq!(session.document().lights.bands, 4);
    assert!(session.undo());
    assert_eq!(session.document().lights, Lights::default());
    assert!(session.redo());

    let mut doc = fixture();
    doc.presets.insert(
        "mine".into(),
        LightingPreset {
            lights: Lights {
                ambient: 7,
                ..Lights::default()
            },
            palette: None,
            ramps: None,
        },
    );
    let mut session = open(&doc);
    session.apply_preset("mine").unwrap();
    assert_eq!(session.document().lights.ambient, 7);
    assert!(session.undo());
    assert_ne!(session.document().lights.ambient, 7);
    assert!(session.redo());
    let ops: Vec<Op> = serde_json::from_str(&session.ops_json()).unwrap();
    assert_eq!(
        ops,
        vec![Op::ApplyPreset {
            name: "mine".into()
        }]
    );
    assert_eq!(
        session.apply_preset("nope").unwrap_err().code,
        "E_PRESET_NOT_FOUND"
    );
}

#[test]
fn preview_frame_matches_applied_preset_and_leaves_history() {
    let mut preview = open(&fixture());
    let mut applied = open(&fixture());
    applied.apply_preset("torch").unwrap();
    let want = applied.frame(0, true).unwrap();
    assert_eq!(preview.preview_frame(0, "torch").unwrap(), want);

    assert!(!preview.undo());
    assert_eq!(preview.ops_json(), "[]");
    assert_eq!(preview.document(), &fixture());

    let before = preview.preview_frame(0, "torch").unwrap();
    preview.apply(FADE_SHELL).unwrap();
    let after = preview.preview_frame(0, "torch").unwrap();
    assert_ne!(before, after, "an edit must invalidate the preview");

    assert_eq!(
        preview.preview_frame(0, "nope").unwrap_err().code,
        "E_PRESET_NOT_FOUND"
    );
    assert_eq!(
        preview.preview_frame(9, "torch").unwrap_err().code,
        "E_INDEX_OUT_OF_RANGE"
    );
}

fn fixture_bytes() -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE)).unwrap()
}

#[test]
fn import_aseprite_applies_starter_lights_as_one_undo_step() {
    let mut session = Session::import_aseprite(&fixture_bytes()).unwrap();
    let doc = fixture();
    let starter = builtin(STARTER_PRESET, doc.width, doc.height)
        .unwrap()
        .lights;
    assert_eq!(session.document().lights, starter);
    assert_eq!(session.document().layers.len(), doc.layers.len());
    assert!(session.can_undo() && !session.can_redo());
    assert!(session.undo());
    assert_eq!(session.document(), &doc);
    assert!(!session.can_undo() && session.can_redo());
    assert!(session.ops_json().starts_with("[]"));
}

#[test]
fn opening_a_project_never_applies_starter_lights() {
    let doc = fixture();
    let session = open(&doc);
    assert_eq!(session.document().lights, doc.lights);
    assert!(!session.can_undo());
}

#[test]
fn import_png_with_palette_and_without() {
    let mut img = PixelBuffer::new(4, 3).unwrap();
    img.set(
        1,
        1,
        Rgba8 {
            r: 200,
            g: 40,
            b: 40,
            a: 255,
        },
    )
    .unwrap();
    let png = encode_png(&img).unwrap();
    let bare = Session::import_png(&png, None).unwrap();
    assert!(bare.document().palette.colors().is_empty());
    assert_eq!(bare.document().layers[0].pixels, img);
    let palette = kilnlight_web::session::palette_from_file("p.hex", "ff0000\n000000\n").unwrap();
    let mut with = Session::import_png(&png, Some(palette)).unwrap();
    assert_eq!(with.document().palette.colors().len(), 2);
    assert_eq!(
        with.frame(0, true).unwrap().get(1, 1).unwrap().g,
        0,
        "lit pixel is snapped to the palette"
    );
    assert_eq!(
        Session::import_png(b"nope", None).unwrap_err().code,
        "E_PNG_DECODE"
    );
}

#[test]
fn palette_files_are_checked_and_one_undo_step() {
    let err = kilnlight_web::session::palette_from_file("p.txt", "ff0000").unwrap_err();
    assert_eq!(err.code, "E_UNKNOWN_FORMAT");
    let err = kilnlight_web::session::palette_from_file("p.hex", "\n").unwrap_err();
    assert_eq!(err.code, "E_PALETTE_PARSE");
    let mut session = open(&fixture());
    let before = session.document().clone();
    assert_eq!(
        session
            .load_palette("p.gpl", "GIMP Palette\n255 0 0\n0 0 255\n")
            .unwrap(),
        2
    );
    assert_eq!(session.document().palette.colors().len(), 2);
    assert!(session.undo());
    assert_eq!(session.document(), &before);
    assert!(session.load_palette("p.hex", "zz\n").is_err());
    assert!(!session.can_undo(), "a failed palette load changes nothing");
}

#[test]
fn preview_lights_matches_applied_lights_and_leaves_history() {
    let mut session = open(&fixture());
    let mut lights = session.document().lights.clone();
    lights.ambient = 200;
    let json = serde_json::to_string(&lights).unwrap();
    let preview = session.preview_lights(1, &json).unwrap();
    assert!(!session.can_undo());
    session
        .apply(&serde_json::json!({"type": "set_lights", "params": {"lights": lights}}).to_string())
        .unwrap();
    assert_eq!(preview, session.frame(1, true).unwrap());
    assert_eq!(session.preview_lights(0, "{").unwrap_err().code, "E_BAD_OP");
    let bad = r##"{"key":{"direction":[0,0,0],"color":"#ffffffff","intensity":1}}"##;
    assert_eq!(
        session.preview_lights(0, bad).unwrap_err().code,
        "E_INVALID_DOCUMENT"
    );
    assert_eq!(
        session.preview_lights(9, &json).unwrap_err().code,
        "E_INDEX_OUT_OF_RANGE"
    );
}

#[test]
fn frame_png_is_the_scaled_frame() {
    let mut session = open(&fixture());
    let frame = session.frame(1, true).unwrap();
    let png = session.frame_png(1, true, 4).unwrap();
    assert_eq!(
        decode_png(&png).unwrap(),
        kilnlight_core::compose::scale(&frame, 4).unwrap()
    );
    assert_eq!(
        session.frame_png(1, true, 17).unwrap_err().code,
        "E_INDEX_OUT_OF_RANGE"
    );
}

#[test]
fn export_sheet_is_lit_frames_in_a_row_with_manifest_last() {
    let doc = fixture();
    let mut session = open(&doc);
    let files = session.export_sheet(2, true).unwrap();
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["flat.png", "normals.png", "export.json"]);
    let sheet = decode_png(&files[0].1).unwrap();
    assert_eq!(
        (sheet.width(), sheet.height()),
        (doc.strip_width() * 2, doc.height * 2)
    );
    for i in 0..doc.frames.len() {
        let frame = kilnlight_core::compose::scale(&session.frame(i, true).unwrap(), 2).unwrap();
        let x0 = i as u32 * doc.width * 2;
        for y in 0..frame.height() {
            for x in 0..frame.width() {
                assert_eq!(frame.get(x, y), sheet.get(x0 + x, y), "frame {i} ({x},{y})");
            }
        }
    }
    let manifest: serde_json::Value = serde_json::from_slice(&files[2].1).unwrap();
    assert_eq!(manifest["scale"], 2);
    let plain: Vec<String> = session
        .export_sheet(1, false)
        .unwrap()
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    assert_eq!(plain, ["flat.png", "export.json"]);
}
