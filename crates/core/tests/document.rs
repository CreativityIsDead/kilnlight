use kilnlight_core::document::{Direction, Document};
use kilnlight_core::pixels::PixelBuffer;

const MANIFEST: &str = r##"{
  "schema": 1,
  "width": 8,
  "height": 8,
  "palette": ["#000000", "#ffffffff"],
  "frames": [{ "duration_ms": 100 }, { "duration_ms": 50 }],
  "layers": [{ "name": "body", "source": "layers/body.png", "blend": "multiply" }],
  "made_with": "aseprite"
}"##;

fn code(json: &str) -> &'static str {
    Document::from_json(json).unwrap_err().code()
}

#[test]
fn json_round_trip_keeps_unknown_fields_and_defaults() {
    let doc = Document::from_json(MANIFEST).unwrap();
    assert_eq!(doc.extra["made_with"], "aseprite");
    assert_eq!(doc.layers[0].extra["blend"], "multiply");
    assert!(doc.layers[0].visible);
    assert_eq!(doc.layers[0].opacity, 255);
    assert_eq!(doc.layers[0].normals, None);
    assert_eq!(doc.lights.ambient, 64);
    let again = Document::from_json(&doc.to_json()).unwrap();
    assert_eq!(again, doc);
    assert_eq!(again.to_json(), doc.to_json());
}

#[test]
fn new_rejects_zero_size() {
    assert_eq!(Document::new(0, 8).unwrap_err().code(), "E_ZERO_SIZE");
}

#[test]
fn rejects_unsupported_schema_version() {
    let json = MANIFEST.replace(r#""schema": 1"#, r#""schema": 2"#);
    assert_eq!(code(&json), "E_UNSUPPORTED_SCHEMA");
}

#[test]
fn rejects_malformed_json_as_invalid_document() {
    assert_eq!(code("{"), "E_INVALID_DOCUMENT");
}

#[test]
fn rejects_duplicate_layer_names() {
    let json = MANIFEST.replace(
        r#""layers": [{ "name": "body", "source": "layers/body.png", "blend": "multiply" }]"#,
        r#""layers": [{ "name": "a", "source": "a.png" }, { "name": "a", "source": "b.png" }]"#,
    );
    assert_eq!(code(&json), "E_DUPLICATE_LAYER");
}

#[test]
fn rejects_empty_frames_and_empty_layer_names() {
    let json = MANIFEST.replace(r#"[{ "duration_ms": 100 }, { "duration_ms": 50 }]"#, "[]");
    assert_eq!(code(&json), "E_INVALID_DOCUMENT");
    let json = MANIFEST.replace(r#""name": "body""#, r#""name": """#);
    assert_eq!(code(&json), "E_INVALID_DOCUMENT");
}

#[test]
fn rejects_strips_wider_than_u32() {
    let json = MANIFEST.replace(r#""width": 8"#, r#""width": 3000000000"#);
    assert_eq!(code(&json), "E_INVALID_DOCUMENT");
}

#[test]
fn tags_are_checked_against_the_frames() {
    let tag = |range: &str| {
        MANIFEST.replace(
            r#""made_with""#,
            &format!(r#""tags": [{{"name": "walk", {range}}}], "made_with""#),
        )
    };
    let doc = Document::from_json(&tag(r#""from": 0, "to": 1"#)).unwrap();
    assert_eq!(doc.tags[0].direction, Direction::Forward);
    assert_eq!(Document::from_json(&doc.to_json()).unwrap(), doc);
    assert_eq!(code(&tag(r#""from": 1, "to": 2"#)), "E_INVALID_DOCUMENT");
    assert_eq!(code(&tag(r#""from": 1, "to": 0"#)), "E_INVALID_DOCUMENT");
}

#[test]
fn rejects_a_zero_key_light_direction() {
    let json = MANIFEST.replace(
        r#""made_with""#,
        r##""lights": {"key": {"direction": [0, 0, 0], "color": "#ffffff", "intensity": 200}}, "made_with""##,
    );
    assert_eq!(code(&json), "E_INVALID_DOCUMENT");
}

#[test]
fn strip_width_and_layer_lookup() {
    let doc = Document::from_json(MANIFEST).unwrap();
    assert_eq!(doc.strip_width(), 16);
    assert_eq!(doc.layer_index("body").unwrap(), 0);
    assert_eq!(
        doc.layer_index("x").unwrap_err().code(),
        "E_LAYER_NOT_FOUND"
    );
}

#[test]
fn validate_requires_pixels_sized_to_the_frame_strip() {
    let mut doc = Document::from_json(MANIFEST).unwrap();
    assert_eq!(doc.validate().unwrap_err().code(), "E_SIZE_MISMATCH");
    doc.layers[0].pixels = PixelBuffer::new(16, 8).unwrap();
    doc.validate().unwrap();
    doc.layers[0].normal_pixels = Some(PixelBuffer::new(8, 8).unwrap());
    assert_eq!(doc.validate().unwrap_err().code(), "E_SIZE_MISMATCH");
    doc.layers[0].normal_pixels = Some(PixelBuffer::new(16, 8).unwrap());
    doc.validate().unwrap();
}
