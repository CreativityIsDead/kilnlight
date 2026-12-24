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

fn ramp_doc(name: &str, indices: Vec<u8>) -> Document {
    use kilnlight_core::color::Rgba8;
    use kilnlight_core::palette::Palette;
    let mut doc = Document::new(4, 4).unwrap();
    doc.palette = Palette::new(vec![
        Rgba8::parse_hex("#000000").unwrap(),
        Rgba8::parse_hex("#ffffff").unwrap(),
        Rgba8 {
            r: 0,
            g: 0,
            b: 0,
            a: 0,
        },
    ])
    .unwrap();
    doc.ramps.insert(name.into(), indices);
    doc
}

#[test]
fn invalid_ramps_are_rejected_with_the_ramp_named() {
    for doc in [
        ramp_doc("Bad Name", vec![0, 1]),
        ramp_doc("one", vec![0]),
        ramp_doc("long", vec![0; 33]),
        ramp_doc("far", vec![0, 9]),
        ramp_doc("clear", vec![0, 2]),
    ] {
        let err = doc.validate().unwrap_err();
        assert_eq!(err.code(), "E_INVALID_DOCUMENT");
    }
    let msg = ramp_doc("clear", vec![0, 2])
        .validate()
        .unwrap_err()
        .to_string();
    assert!(msg.contains("clear"), "{msg}");
}

#[test]
fn v1_style_document_keeps_its_bytes_and_a_ramp_round_trips() {
    let json = Document::new(8, 8).unwrap().to_json();
    assert!(!json.contains("ramps") && !json.contains("\"snap\"") && !json.contains("\"dither\""));
    assert_eq!(Document::from_json(&json).unwrap().to_json(), json);

    let doc = ramp_doc("ember", vec![0, 1]);
    let back = Document::from_json(&doc.to_json()).unwrap();
    assert_eq!(back.ramps, doc.ramps);
}

#[test]
fn empty_presets_are_omitted_from_json() {
    let doc = Document::new(4, 4).unwrap();
    assert!(!doc.to_json().contains("presets"));
}

#[test]
fn preset_with_bad_ramp_names_the_preset() {
    use kilnlight_core::lights::{LightingPreset, Lights};
    use std::collections::BTreeMap;
    let mut doc = Document::new(4, 4).unwrap();
    let mut ramps = BTreeMap::new();
    ramps.insert("skin".to_string(), vec![0u8, 1]);
    doc.presets.insert(
        "x".into(),
        LightingPreset {
            lights: Lights::default(),
            palette: None,
            ramps: Some(ramps),
        },
    );
    let err = doc.validate().unwrap_err();
    assert_eq!(err.code(), "E_INVALID_DOCUMENT");
    assert!(err.to_string().contains("preset \"x\": ramp"), "{err}");
}

#[test]
fn bad_preset_name_is_rejected_on_load() {
    let json = r#"{"schema":1,"width":4,"height":4,"palette":[],"frames":[{"duration_ms":100}],"presets":{"Bad Name":{"lights":{}}}}"#;
    assert_eq!(
        Document::from_json(json).unwrap_err().code(),
        "E_INVALID_DOCUMENT"
    );
}

#[test]
fn presets_round_trip() {
    use kilnlight_core::lights::{LightingPreset, Lights};
    let mut doc = Document::new(4, 4).unwrap();
    doc.presets.insert(
        "mine".into(),
        LightingPreset {
            lights: Lights {
                ambient: 9,
                ..Lights::default()
            },
            palette: None,
            ramps: None,
        },
    );
    let back = Document::from_json(&doc.to_json()).unwrap();
    assert_eq!(back.presets, doc.presets);
}

#[test]
fn default_cinematic_fields_are_not_serialised() {
    use kilnlight_core::document::Layer;
    use kilnlight_core::lights::Lights;
    use kilnlight_core::pixels::PixelBuffer;
    let json = serde_json::to_string(&Lights::default()).unwrap();
    for key in ["shafts", "bloom", "shadows", "haze", "dust"] {
        assert!(!json.contains(key), "{json}");
    }
    let layer = Layer::new(
        "a".into(),
        "layers/a.png".into(),
        PixelBuffer::new(2, 2).unwrap(),
    );
    let json = serde_json::to_string(&layer).unwrap();
    for key in [
        "depth",
        "casts_shadow",
        "receives_shadow",
        "is_aperture_mask",
        "is_emissive",
    ] {
        assert!(!json.contains(key), "{json}");
    }
}

#[test]
fn cinematic_fields_round_trip() {
    use kilnlight_core::document::Layer;
    use kilnlight_core::lights::{BloomConfig, DepthHaze, DustMotes, LightShaft, ShadowConfig};
    use kilnlight_core::pixels::PixelBuffer;
    let mut doc = Document::new(2, 2).unwrap();
    doc.layers.push(Layer {
        depth: 40,
        casts_shadow: true,
        receives_shadow: false,
        is_aperture_mask: true,
        is_emissive: true,
        ..Layer::new(
            "a".into(),
            "layers/a.png".into(),
            PixelBuffer::new(2, 2).unwrap(),
        )
    });
    doc.lights.shafts = vec![LightShaft::default()];
    doc.lights.bloom = BloomConfig {
        enabled: true,
        ..BloomConfig::default()
    };
    doc.lights.shadows = ShadowConfig {
        enabled: true,
        max_distance: 10,
        strength: 7,
    };
    doc.lights.haze = DepthHaze {
        enabled: true,
        ..DepthHaze::default()
    };
    doc.lights.dust = DustMotes {
        enabled: true,
        count: 5,
        seed: 9,
        ..DustMotes::default()
    };
    let back = Document::from_json(&doc.to_json()).unwrap();
    assert_eq!(back.lights, doc.lights);
    let l = &back.layers[0];
    assert_eq!(
        (
            l.depth,
            l.casts_shadow,
            l.receives_shadow,
            l.is_aperture_mask,
            l.is_emissive
        ),
        (40, true, false, true, true)
    );
}

#[test]
fn v1_1_manifest_reserialises_byte_for_byte() {
    let json = Document::new(2, 2).unwrap().to_json();
    assert_eq!(Document::from_json(&json).unwrap().to_json(), json);
}

#[test]
fn emissive_indices_must_name_opaque_palette_entries() {
    use kilnlight_core::color::Rgba8;
    use kilnlight_core::lights::{BloomConfig, LightingPreset, Lights};
    use kilnlight_core::palette::Palette;
    let mut doc = Document::new(2, 2).unwrap();
    doc.palette = Palette::new(vec![
        Rgba8 {
            r: 1,
            g: 2,
            b: 3,
            a: 255,
        },
        Rgba8 {
            r: 0,
            g: 0,
            b: 0,
            a: 0,
        },
    ])
    .unwrap();
    doc.lights.bloom = BloomConfig {
        emissive_indices: vec![3],
        ..BloomConfig::default()
    };
    let msg = doc.validate().unwrap_err().to_string();
    assert!(msg.contains("lights.bloom.emissive_indices"), "{msg}");
    doc.lights.bloom.emissive_indices = vec![1];
    let msg = doc.validate().unwrap_err().to_string();
    assert!(
        msg.contains("lights.bloom.emissive_indices") && msg.contains("transparent"),
        "{msg}"
    );
    doc.lights.bloom.emissive_indices = vec![];
    doc.presets.insert(
        "glow".into(),
        LightingPreset {
            lights: Lights {
                bloom: BloomConfig {
                    emissive_indices: vec![9],
                    ..BloomConfig::default()
                },
                ..Lights::default()
            },
            palette: None,
            ramps: None,
        },
    );
    let msg = doc.validate().unwrap_err().to_string();
    assert!(
        msg.contains("preset \"glow\"") && msg.contains("lights.bloom.emissive_indices"),
        "{msg}"
    );
}

#[test]
fn a_tint_must_use_palette_colours() {
    let mut doc = ramp_doc("grey", vec![0, 1]);
    let white = doc.palette.colors()[0];
    let last = doc.palette.colors().len() as u8;
    let tint = |near| kilnlight_core::lights::RampTint {
        ramp: "grey".into(),
        light: white,
        near,
        far: vec![],
    };
    doc.lights.tints = vec![tint(vec![0, 1])];
    let json = doc.to_json();
    assert_eq!(
        Document::from_json(&json).unwrap().lights.tints,
        doc.lights.tints
    );
    doc.lights.tints = vec![tint(vec![0, last])];
    let err = Document::from_json(&doc.to_json()).unwrap_err();
    assert!(err.to_string().contains("grey"), "{err}");
}
