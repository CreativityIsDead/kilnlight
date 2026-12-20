use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Document, Frame};
use kilnlight_core::lights::{KeyLight, Lights};
use kilnlight_core::ops::{History, NormalEdit, Op, PixelEdit, apply};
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

fn normal(frame: usize, x: u32, y: u32, color: &str) -> NormalEdit {
    NormalEdit {
        frame,
        x,
        y,
        color: Rgba8::parse_hex(color).unwrap(),
    }
}

fn set_normals(layer: &str, normals: Vec<NormalEdit>) -> Op {
    Op::SetLayerNormals {
        layer: layer.into(),
        normals,
    }
}

#[test]
fn set_layer_normals_builds_the_strip_and_names_its_file() {
    let doc = two_frame_doc_with("a");
    let next = apply(&doc, &set_normals("a", vec![normal(1, 3, 1, "#ff80ff")])).unwrap();
    let layer = &next.layers[0];
    assert_eq!(layer.normals.as_deref(), Some("layers/a_normal.png"));
    let strip = layer.normal_pixels.as_ref().unwrap();
    assert_eq!((strip.width(), strip.height()), (8, 2));
    assert_eq!(strip.get(7, 1), Some(Rgba8::parse_hex("#ff80ff").unwrap()));
    assert_eq!(strip.get(0, 0), Some(Rgba8::TRANSPARENT));
    assert!(doc.layers[0].normal_pixels.is_none());
}

#[test]
fn set_layer_normals_replaces_the_previous_strip() {
    let doc = two_frame_doc_with("a");
    let first = apply(&doc, &set_normals("a", vec![normal(0, 0, 0, "#8080ff")])).unwrap();
    let second = apply(&first, &set_normals("a", vec![normal(0, 1, 0, "#8080ff")])).unwrap();
    let strip = second.layers[0].normal_pixels.as_ref().unwrap();
    assert_eq!(strip.get(0, 0), Some(Rgba8::TRANSPARENT));
    assert_eq!(strip.get(1, 0).unwrap().a, 255);
}

#[test]
fn set_layer_normals_rejects_bad_input_and_changes_nothing() {
    let doc = two_frame_doc_with("a");
    let code = |op: Op| apply(&doc, &op).unwrap_err().code();
    assert_eq!(code(set_normals("a", vec![])), "E_INVALID_DOCUMENT");
    assert_eq!(
        code(set_normals("zz", vec![normal(0, 0, 0, "#8080ff")])),
        "E_LAYER_NOT_FOUND"
    );
    assert_eq!(
        code(set_normals("a", vec![normal(2, 0, 0, "#8080ff")])),
        "E_INDEX_OUT_OF_RANGE"
    );
    assert_eq!(
        code(set_normals("a", vec![normal(0, 4, 0, "#8080ff")])),
        "E_OUT_OF_BOUNDS"
    );
    assert_eq!(
        code(set_normals("a", vec![normal(0, 0, 0, "#8000ff")])),
        "E_NORMAL_INVALID"
    );
}

#[test]
fn set_layer_normals_rejects_a_file_name_another_layer_owns() {
    let doc = apply(&two_frame_doc_with("a"), &add("a_normal")).unwrap();
    let err = apply(&doc, &set_normals("a", vec![normal(0, 0, 0, "#8080ff")])).unwrap_err();
    assert_eq!(err.code(), "E_INVALID_DOCUMENT");
}

#[test]
fn clear_layer_normals_removes_them_and_undo_restores_them() {
    let mut h = History::new(two_frame_doc_with("a"));
    h.apply(&set_normals("a", vec![normal(0, 0, 0, "#8080ff")]))
        .unwrap();
    h.apply(&Op::ClearLayerNormals { layer: "a".into() })
        .unwrap();
    assert!(h.current().layers[0].normals.is_none());
    assert!(h.current().layers[0].normal_pixels.is_none());
    assert!(h.undo());
    assert!(h.current().layers[0].normal_pixels.is_some());
}

#[test]
fn set_and_delete_ramp_undo_and_redo() {
    use kilnlight_core::color::Rgba8;
    let palette = Palette::new(vec![
        Rgba8::parse_hex("#000000").unwrap(),
        Rgba8::parse_hex("#ffffff").unwrap(),
    ])
    .unwrap();
    let mut h = History::new(Document::new(2, 2).unwrap());
    h.apply(&Op::SetPalette { colors: palette }).unwrap();
    h.apply(&Op::SetRamp {
        name: "ember".into(),
        indices: vec![0, 1],
    })
    .unwrap();
    assert_eq!(h.current().ramps["ember"], vec![0, 1]);
    h.apply(&Op::DeleteRamp {
        name: "ember".into(),
    })
    .unwrap();
    assert!(h.current().ramps.is_empty());
    assert!(h.undo());
    assert_eq!(h.current().ramps["ember"], vec![0, 1]);
    assert!(h.redo());
    assert!(h.current().ramps.is_empty());
}

#[test]
fn delete_unknown_ramp_fails_and_shrinking_palette_names_the_ramp() {
    use kilnlight_core::color::Rgba8;
    let mut doc = Document::new(2, 2).unwrap();
    doc = apply(
        &doc,
        &Op::SetPalette {
            colors: Palette::new(vec![
                Rgba8::parse_hex("#000000").unwrap(),
                Rgba8::parse_hex("#ffffff").unwrap(),
            ])
            .unwrap(),
        },
    )
    .unwrap();
    let err = apply(
        &doc,
        &Op::DeleteRamp {
            name: "nope".into(),
        },
    )
    .unwrap_err();
    assert_eq!(err.code(), "E_INVALID_DOCUMENT");
    doc = apply(
        &doc,
        &Op::SetRamp {
            name: "ember".into(),
            indices: vec![0, 1],
        },
    )
    .unwrap();
    let err = apply(
        &doc,
        &Op::SetPalette {
            colors: Palette::new(vec![Rgba8::parse_hex("#000000").unwrap()]).unwrap(),
        },
    )
    .unwrap_err();
    assert_eq!(err.code(), "E_INVALID_DOCUMENT");
    assert!(err.to_string().contains("ember"), "{err}");
}

#[test]
fn set_lights_round_trips_snap_and_dither() {
    use kilnlight_core::lights::{Dither, SnapMode};
    let lights: Lights =
        serde_json::from_str(r#"{"snap":"ramp","dither":"bayer4","bands":4}"#).unwrap();
    assert_eq!(lights.snap, SnapMode::Ramp);
    assert_eq!(lights.dither, Dither::Bayer4);
    let doc = apply(
        &Document::new(2, 2).unwrap(),
        &Op::SetLights {
            lights: lights.clone(),
        },
    )
    .unwrap();
    assert_eq!(doc.lights, lights);
}

mod presets {
    use super::*;
    use kilnlight_core::lights::LightingPreset;

    fn preset(ambient: u8) -> LightingPreset {
        LightingPreset {
            lights: Lights {
                ambient,
                bands: 3,
                ..Lights::default()
            },
            palette: None,
            ramps: None,
        }
    }

    #[test]
    fn set_then_apply_copies_lights_and_palette() {
        let doc = Document::new(4, 4).unwrap();
        let palette = Palette::new(vec![RED]).unwrap();
        let mut with_palette = preset(10);
        with_palette.palette = Some(palette.clone());
        let doc = apply(
            &doc,
            &Op::SetPreset {
                name: "mine".into(),
                preset: with_palette,
            },
        )
        .unwrap();
        let lit = apply(
            &doc,
            &Op::ApplyPreset {
                name: "mine".into(),
            },
        )
        .unwrap();
        assert_eq!(lit.lights.ambient, 10);
        assert_eq!(lit.palette, palette);
    }

    #[test]
    fn delete_and_missing_apply_report_preset_not_found() {
        let doc = Document::new(4, 4).unwrap();
        let err = apply(
            &doc,
            &Op::ApplyPreset {
                name: "nope".into(),
            },
        )
        .unwrap_err();
        assert_eq!(err.code(), "E_PRESET_NOT_FOUND");
        let err = apply(
            &doc,
            &Op::DeletePreset {
                name: "nope".into(),
            },
        )
        .unwrap_err();
        assert_eq!(err.code(), "E_PRESET_NOT_FOUND");
    }

    #[test]
    fn undo_restores_lights_before_apply() {
        let mut h = History::new(Document::new(4, 4).unwrap());
        h.apply(&Op::SetPreset {
            name: "mine".into(),
            preset: preset(5),
        })
        .unwrap();
        h.apply(&Op::ApplyPreset {
            name: "mine".into(),
        })
        .unwrap();
        assert_eq!(h.current().lights.ambient, 5);
        assert!(h.undo());
        assert_eq!(h.current().lights, Lights::default());
    }

    #[test]
    fn invalid_name_and_invalid_lights_are_rejected() {
        let doc = Document::new(4, 4).unwrap();
        let bad_name = apply(
            &doc,
            &Op::SetPreset {
                name: "Hit Flash".into(),
                preset: preset(1),
            },
        );
        assert_eq!(bad_name.unwrap_err().code(), "E_INVALID_DOCUMENT");
        let mut bad = preset(1);
        bad.lights.key = Some(KeyLight {
            direction: [0, 0, 0],
            color: RED,
            intensity: 1,
        });
        let bad_lights = apply(
            &doc,
            &Op::SetPreset {
                name: "ok".into(),
                preset: bad,
            },
        );
        assert_eq!(bad_lights.unwrap_err().code(), "E_INVALID_DOCUMENT");
    }

    #[test]
    fn palette_swap_that_breaks_a_ramp_fails_and_names_it() {
        let mut doc = Document::new(4, 4).unwrap();
        doc.palette = Palette::new(vec![RED, RED]).unwrap();
        doc.ramps.insert("skin".into(), vec![0, 1]);
        let mut p = preset(1);
        p.palette = Some(Palette::new(vec![RED]).unwrap());
        let doc2 = apply(
            &doc,
            &Op::SetPreset {
                name: "small".into(),
                preset: p,
            },
        )
        .unwrap();
        let err = apply(
            &doc2,
            &Op::ApplyPreset {
                name: "small".into(),
            },
        )
        .unwrap_err();
        assert_eq!(err.code(), "E_INVALID_DOCUMENT");
        assert!(err.to_string().contains("\"skin\""), "{err}");
        assert_eq!(
            doc2.palette.colors().len(),
            2,
            "original document unchanged"
        );
    }
}

#[test]
fn set_layer_cinematic_changes_only_the_given_fields() {
    let doc = apply(
        &Document::new(2, 2).unwrap(),
        &Op::AddLayer {
            name: "a".into(),
            index: None,
        },
    )
    .unwrap();
    let next = apply(
        &doc,
        &Op::SetLayerCinematic {
            layer: "a".into(),
            depth: Some(40),
            casts_shadow: Some(true),
            receives_shadow: None,
            is_aperture_mask: None,
            is_emissive: None,
        },
    )
    .unwrap();
    let l = &next.layers[0];
    assert_eq!(
        (
            l.depth,
            l.casts_shadow,
            l.receives_shadow,
            l.is_aperture_mask,
            l.is_emissive
        ),
        (40, true, true, false, false)
    );
}

#[test]
fn set_layer_cinematic_refuses_an_empty_request_and_unknown_layers() {
    let doc = apply(
        &Document::new(2, 2).unwrap(),
        &Op::AddLayer {
            name: "a".into(),
            index: None,
        },
    )
    .unwrap();
    let empty = Op::SetLayerCinematic {
        layer: "a".into(),
        depth: None,
        casts_shadow: None,
        receives_shadow: None,
        is_aperture_mask: None,
        is_emissive: None,
    };
    assert_eq!(
        apply(&doc, &empty).unwrap_err().code(),
        "E_INVALID_DOCUMENT"
    );
    let missing = Op::SetLayerCinematic {
        layer: "nope".into(),
        depth: Some(1),
        casts_shadow: None,
        receives_shadow: None,
        is_aperture_mask: None,
        is_emissive: None,
    };
    assert_eq!(
        apply(&doc, &missing).unwrap_err().code(),
        "E_LAYER_NOT_FOUND"
    );
}

#[test]
fn restoring_default_cinematic_flags_removes_their_keys() {
    let doc = apply(
        &Document::new(2, 2).unwrap(),
        &Op::AddLayer {
            name: "a".into(),
            index: None,
        },
    )
    .unwrap();
    let set = Op::SetLayerCinematic {
        layer: "a".into(),
        depth: Some(40),
        casts_shadow: Some(true),
        receives_shadow: None,
        is_aperture_mask: None,
        is_emissive: None,
    };
    let back = Op::SetLayerCinematic {
        layer: "a".into(),
        depth: Some(128),
        casts_shadow: Some(false),
        receives_shadow: None,
        is_aperture_mask: None,
        is_emissive: None,
    };
    let edited = apply(&apply(&doc, &set).unwrap(), &back).unwrap();
    assert!(edited.to_json().contains("\"name\": \"a\""));
    assert_eq!(edited.to_json(), doc.to_json());
}

#[test]
fn history_undo_restores_cinematic_flags() {
    use kilnlight_core::ops::History;
    let doc = apply(
        &Document::new(2, 2).unwrap(),
        &Op::AddLayer {
            name: "a".into(),
            index: None,
        },
    )
    .unwrap();
    let mut h = History::new(doc);
    h.apply(&Op::SetLayerCinematic {
        layer: "a".into(),
        depth: Some(7),
        casts_shadow: None,
        receives_shadow: None,
        is_aperture_mask: None,
        is_emissive: None,
    })
    .unwrap();
    assert_eq!(h.current().layers[0].depth, 7);
    assert!(h.undo());
    assert_eq!(h.current().layers[0].depth, 128);
}
