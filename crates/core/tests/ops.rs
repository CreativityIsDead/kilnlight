use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Document, Frame};
use kilnlight_core::lights::{KeyLight, Lights};
use kilnlight_core::ops::{History, Op, PixelEdit, apply};
use kilnlight_core::palette::Palette;

const RED: Rgba8 = Rgba8 {
    r: 255,
    g: 0,
    b: 0,
    a: 255,
};

fn add(name: &str) -> Op {
    Op::AddLayer {
        name: name.into(),
        index: None,
    }
}

fn two_frame_doc_with(layer: &str) -> Document {
    let mut doc = Document::new(4, 2).unwrap();
    doc.frames.push(Frame { duration_ms: 100 });
    apply(&doc, &add(layer)).unwrap()
}

#[test]
fn parses_agent_json_and_rejects_unknown_params() {
    let op: Op = serde_json::from_str(
        r##"{"type":"set_pixels","params":{"layer":"a","frame":1,"pixels":[{"x":0,"y":0,"color":"#ff0000"}]}}"##,
    )
    .unwrap();
    assert!(matches!(op, Op::SetPixels { frame: 1, .. }));
    let bad = r#"{"type":"remove_layer","params":{"name":"a","force":true}}"#;
    assert!(serde_json::from_str::<Op>(bad).is_err());
}

#[test]
fn set_pixels_writes_into_the_chosen_frame_of_the_strip() {
    let doc = two_frame_doc_with("a");
    let op = Op::SetPixels {
        layer: "a".into(),
        frame: 1,
        pixels: vec![PixelEdit {
            x: 0,
            y: 1,
            color: RED,
        }],
    };
    let next = apply(&doc, &op).unwrap();
    assert_eq!(next.layers[0].pixels.get(4, 1), Some(RED));
    assert_eq!(next.layers[0].pixels.get(0, 1), Some(Rgba8::TRANSPARENT));
    assert_eq!(
        doc.layers[0].pixels.get(4, 1),
        Some(Rgba8::TRANSPARENT),
        "input unchanged"
    );
}

#[test]
fn set_pixels_rejects_coordinates_outside_the_frame() {
    let doc = two_frame_doc_with("a");
    let op = Op::SetPixels {
        layer: "a".into(),
        frame: 0,
        pixels: vec![PixelEdit {
            x: 4,
            y: 0,
            color: RED,
        }],
    };
    assert_eq!(apply(&doc, &op).unwrap_err().code(), "E_OUT_OF_BOUNDS");
    let op = Op::SetPixels {
        layer: "a".into(),
        frame: 2,
        pixels: vec![],
    };
    assert_eq!(apply(&doc, &op).unwrap_err().code(), "E_INDEX_OUT_OF_RANGE");
}

#[test]
fn layer_ops_enforce_names_and_indices() {
    let doc = two_frame_doc_with("a");
    let add_at = |name: &str, index| {
        apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index,
            },
        )
    };
    assert_eq!(add_at("a", None).unwrap_err().code(), "E_DUPLICATE_LAYER");
    assert_eq!(
        add_at("b", Some(2)).unwrap_err().code(),
        "E_INDEX_OUT_OF_RANGE"
    );
    assert_eq!(add_at("b", Some(0)).unwrap().layers[0].name, "b");
    let rename = Op::RenameLayer {
        name: "missing".into(),
        to: "x".into(),
    };
    assert_eq!(
        apply(&doc, &rename).unwrap_err().code(),
        "E_LAYER_NOT_FOUND"
    );
}

#[test]
fn simple_layer_ops_edit_only_the_named_layer() {
    let doc = apply(&two_frame_doc_with("a"), &add("b")).unwrap();
    let hide = Op::SetLayerVisible {
        name: "a".into(),
        visible: false,
    };
    let doc = apply(&doc, &hide).unwrap();
    assert!(!doc.layers[0].visible && doc.layers[1].visible);
    let rename = |name: &str, to: &str| Op::RenameLayer {
        name: name.into(),
        to: to.into(),
    };
    let doc = apply(&doc, &rename("a", "c")).unwrap();
    assert_eq!(doc.layers[0].name, "c");
    assert_eq!(
        apply(&doc, &rename("c", "b")).unwrap_err().code(),
        "E_DUPLICATE_LAYER"
    );
    let doc = apply(&doc, &Op::RemoveLayer { name: "c".into() }).unwrap();
    assert_eq!(doc.layers.len(), 1);
    assert_eq!(doc.layers[0].name, "b");
}

#[test]
fn set_palette_and_set_lights_replace_whole_values() {
    let doc = Document::new(2, 2).unwrap();
    let palette = Palette::new(vec![RED]).unwrap();
    let doc = apply(
        &doc,
        &Op::SetPalette {
            colors: palette.clone(),
        },
    )
    .unwrap();
    assert_eq!(doc.palette, palette);
    let lights = Lights {
        ambient: 10,
        bands: 4,
        ..Lights::default()
    };
    let doc = apply(
        &doc,
        &Op::SetLights {
            lights: lights.clone(),
        },
    )
    .unwrap();
    assert_eq!(doc.lights, lights);
    let bad = Lights {
        key: Some(KeyLight {
            direction: [0, 0, 0],
            color: RED,
            intensity: 1,
        }),
        ..Lights::default()
    };
    assert_eq!(
        apply(&doc, &Op::SetLights { lights: bad })
            .unwrap_err()
            .code(),
        "E_INVALID_DOCUMENT"
    );
}

#[test]
fn undo_and_redo_restore_exact_documents() {
    let start = two_frame_doc_with("a");
    let mut h = History::new(start.clone());
    h.apply(&Op::SetLayerOpacity {
        name: "a".into(),
        opacity: 10,
    })
    .unwrap();
    let edited = h.current().clone();
    assert!(
        h.apply(&Op::RemoveLayer {
            name: "nope".into()
        })
        .is_err()
    );
    assert_eq!(h.current(), &edited, "failed op changes nothing");
    assert!(h.undo());
    assert_eq!(h.current(), &start);
    assert!(!h.undo());
    assert!(h.redo());
    assert_eq!(h.current(), &edited);
    assert!(!h.redo());
}

#[test]
fn new_edit_after_undo_clears_redo() {
    let mut h = History::new(Document::new(2, 2).unwrap());
    h.apply(&add("a")).unwrap();
    assert!(h.undo());
    h.apply(&add("b")).unwrap();
    assert!(!h.redo());
    assert_eq!(h.current().layers[0].name, "b");
}
