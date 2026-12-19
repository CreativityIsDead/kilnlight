use kilnlight_core::document::{Direction, Document, Frame, Tag};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::aseprite::read_aseprite;
use kilnlight_io::export::{ExportOptions, export};
use kilnlight_io::png::decode_png;
use kilnlight_io::project::{MANIFEST, project_files};
use kilnlight_light::render::render_lit;
use kilnlight_web::session::{Session, ViewError};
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
    for name in ["walker", "crate", "night"] {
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
