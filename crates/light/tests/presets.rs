use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Document, Frame};
use kilnlight_core::lights::{LightingPreset, Lights};
use kilnlight_core::ops::{Op, PixelEdit, apply};
use kilnlight_light::presets::{all_names, builtin, builtin_names, op_to_apply, resolve};
use kilnlight_light::render::render_lit;

fn sized(w: u32, h: u32) -> Document {
    let mut doc = Document::new(w, h).unwrap();
    doc.frames = vec![Frame { duration_ms: 100 }];
    doc
}

#[test]
fn every_builtin_is_valid_at_two_sizes() {
    for name in builtin_names() {
        for (w, h) in [(16, 16), (480, 270)] {
            let p = builtin(name, w, h).unwrap_or_else(|| panic!("{name} missing"));
            p.lights.validate().unwrap();
        }
    }
}

#[test]
fn unknown_builtin_is_none_and_names_are_sorted() {
    assert!(builtin("nope", 16, 16).is_none());
    let names = builtin_names();
    let mut sorted = names.to_vec();
    sorted.sort();
    assert_eq!(names, sorted.as_slice());
    for n in names {
        assert!(builtin(n, 16, 16).is_some());
    }
}

#[test]
fn resolve_prefers_document_preset() {
    let mut doc = sized(16, 16);
    doc.presets.insert(
        "torch".into(),
        LightingPreset {
            lights: Lights {
                ambient: 1,
                ..Lights::default()
            },
            palette: None,
            ramps: None,
        },
    );
    assert_eq!(resolve(&doc, "torch").unwrap().lights.ambient, 1);
    assert!(resolve(&doc, "sunset").is_ok());
    assert_eq!(
        resolve(&doc, "nope").unwrap_err().code(),
        "E_PRESET_NOT_FOUND"
    );
}

#[test]
fn all_names_are_sorted_and_deduplicated() {
    let mut doc = sized(16, 16);
    doc.presets.insert(
        "aaa".into(),
        LightingPreset {
            lights: Lights::default(),
            palette: None,
            ramps: None,
        },
    );
    doc.presets.insert(
        "torch".into(),
        LightingPreset {
            lights: Lights::default(),
            palette: None,
            ramps: None,
        },
    );
    let names = all_names(&doc);
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
    assert_eq!(names.iter().filter(|n| *n == "torch").count(), 1);
    assert!(names.contains(&"aaa".to_string()));
}

#[test]
fn op_to_apply_builtin_is_set_lights_and_document_is_apply_preset() {
    let doc = sized(16, 16);
    let op = op_to_apply(&doc, "torch").unwrap();
    assert!(matches!(op, Op::SetLights { .. }));
    let lit = apply(&doc, &op).unwrap();
    assert_eq!(lit.lights.bands, 4);
    assert!(lit.presets.is_empty());

    let mut doc = doc;
    doc.presets.insert(
        "mine".into(),
        LightingPreset {
            lights: Lights::default(),
            palette: None,
            ramps: None,
        },
    );
    assert_eq!(
        op_to_apply(&doc, "mine").unwrap(),
        Op::ApplyPreset {
            name: "mine".into()
        }
    );
}

fn painted() -> Document {
    let mut doc = sized(8, 8);
    doc = apply(
        &doc,
        &Op::AddLayer {
            name: "body".into(),
            index: None,
        },
    )
    .unwrap();
    let grey = Rgba8 {
        r: 200,
        g: 200,
        b: 200,
        a: 255,
    };
    let pixels = (0..8)
        .flat_map(|y| (0..8).map(move |x| PixelEdit { x, y, color: grey }))
        .collect();
    apply(
        &doc,
        &Op::SetPixels {
            layer: "body".into(),
            frame: 0,
            pixels,
        },
    )
    .unwrap()
}

#[test]
fn each_builtin_renders_differently_and_deterministically() {
    let base = painted();
    let plain = render_lit(&base);
    let mut outputs: Vec<Vec<u8>> = Vec::new();
    for name in builtin_names() {
        let lit = apply(&base, &op_to_apply(&base, name).unwrap()).unwrap();
        let first = render_lit(&lit);
        let second = render_lit(&lit);
        assert_eq!(first, second, "{name} is not deterministic");
        let bytes = first[0].as_bytes().to_vec();
        assert_ne!(
            bytes.as_slice(),
            plain[0].as_bytes(),
            "{name} matches the default lights"
        );
        assert!(
            !outputs.contains(&bytes),
            "{name} duplicates another preset"
        );
        outputs.push(bytes);
    }
    assert_eq!(outputs.len(), 6);
}
