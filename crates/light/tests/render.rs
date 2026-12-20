use kilnlight_core::color::Rgba8;
use kilnlight_core::compose::NormalY;
use kilnlight_core::document::Document;
use kilnlight_core::lights::{KeyLight, Lights};
use kilnlight_core::ops::{NormalEdit, Op, apply};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_light::render::{
    normal_strips, render_lit, render_lit_with, render_lit_with_effects,
};

fn lit_doc() -> Document {
    let mut doc = apply(
        &Document::new(3, 3).unwrap(),
        &Op::AddLayer {
            name: "a".into(),
            index: None,
        },
    )
    .unwrap();
    doc.layers[0].pixels = PixelBuffer::from_raw(3, 3, [200, 200, 200, 255].repeat(9)).unwrap();
    doc.lights = Lights {
        ambient: 0,
        key: Some(KeyLight {
            direction: [1, 0, 0],
            color: Rgba8::parse_hex("#ffffff").unwrap(),
            intensity: 255,
        }),
        ..Lights::default()
    };
    doc
}

#[test]
fn authored_normals_replace_the_derived_ones() {
    let doc = lit_doc();
    let derived = render_lit(&doc);
    let facing_light = Rgba8::parse_hex("#ff8080").unwrap();
    let normals = (0..3)
        .flat_map(|y| (0..3).map(move |x| (x, y)))
        .map(|(x, y)| NormalEdit {
            frame: 0,
            x,
            y,
            color: facing_light,
        })
        .collect();
    let authored = apply(
        &doc,
        &Op::SetLayerNormals {
            layer: "a".into(),
            normals,
        },
    )
    .unwrap();
    let lit = render_lit(&authored);
    assert_ne!(lit, derived);
    assert_eq!(lit[0].get(1, 1).unwrap().r, 200);
    let cleared = apply(&authored, &Op::ClearLayerNormals { layer: "a".into() }).unwrap();
    assert_eq!(render_lit(&cleared), derived);
}

#[test]
fn normal_strips_follow_the_authored_derived_flat_rules() {
    let mut doc = lit_doc();
    doc.layers[0]
        .pixels
        .set(
            2,
            2,
            Rgba8 {
                r: 0,
                g: 0,
                b: 0,
                a: 0,
            },
        )
        .unwrap();
    let derived = normal_strips(&doc, NormalY::Up);
    assert_eq!(
        derived[0].get(2, 2),
        Some(Rgba8 {
            r: 0,
            g: 0,
            b: 0,
            a: 0
        })
    );
    assert_eq!(derived[0].get(1, 1).unwrap().a, 255);
    let authored = apply(
        &doc,
        &Op::SetLayerNormals {
            layer: "a".into(),
            normals: vec![NormalEdit {
                frame: 0,
                x: 0,
                y: 0,
                color: Rgba8::parse_hex("#80c0ff").unwrap(),
            }],
        },
    )
    .unwrap();
    let up = normal_strips(&authored, NormalY::Up);
    let down = normal_strips(&authored, NormalY::Down);
    assert_eq!(
        up[0].get(0, 0),
        Some(Rgba8 {
            r: 0x80,
            g: 0xc0,
            b: 0xff,
            a: 255
        })
    );
    assert_eq!(
        down[0].get(0, 0),
        Some(Rgba8 {
            r: 0x80,
            g: 0x40,
            b: 0xff,
            a: 255
        })
    );
    // opaque pixel without an authored normal: FLAT, alpha of the base
    assert_eq!(
        up[0].get(1, 0),
        Some(Rgba8 {
            r: 0x80,
            g: 0x80,
            b: 0xff,
            a: 255
        })
    );
    assert_eq!(down[0].get(1, 0), up[0].get(1, 0));
    assert_eq!(normal_strips(&authored, NormalY::Down), down); // pure function of the document
}

struct ZeroMasks;

impl kilnlight_light::passes::ShadowStage for ZeroMasks {
    fn masks(&self, doc: &Document) -> Vec<Option<Vec<u8>>> {
        doc.layers
            .iter()
            .map(|_| Some(vec![0; (doc.strip_width() * doc.height) as usize]))
            .collect()
    }
}

struct WrongLength;

impl kilnlight_light::passes::ShadowStage for WrongLength {
    fn masks(&self, _: &Document) -> Vec<Option<Vec<u8>>> {
        Vec::new()
    }
}

#[test]
fn pipeline_registers_nothing_by_default() {
    use kilnlight_light::passes::Pipeline;
    assert!(Pipeline::from_lights(&Lights::default()).is_empty());
}

#[test]
fn cinematic_settings_without_a_nearer_caster_change_no_pixel() {
    let base = lit_doc();
    let mut fx = lit_doc();
    // Equal depths: no layer is nearer than another, so cinematic settings cannot apply here.
    for l in &mut fx.layers {
        l.depth = 40;
        l.casts_shadow = true;
        l.is_emissive = true;
    }
    fx.validate().unwrap();
    assert_eq!(render_lit(&fx), render_lit(&base));
}

#[test]
fn haze_disabled_changes_no_pixel_and_enabled_only_beyond_near() {
    use kilnlight_core::lights::DepthHaze;
    let base = lit_doc();
    let mut fx = lit_doc();
    fx.layers[0].depth = 255;
    fx.lights.haze = DepthHaze {
        enabled: false,
        near: 0,
        far: 255,
        max_strength: 255,
        ..DepthHaze::default()
    };
    assert_eq!(render_lit(&fx), render_lit(&base));
    fx.lights.haze.enabled = true;
    assert_ne!(render_lit(&fx), render_lit(&base));
    fx.layers[0].depth = 0; // at or below near: untouched
    assert_eq!(render_lit(&fx), render_lit(&base));
}

#[test]
fn empty_explicit_pipeline_equals_render_lit() {
    use kilnlight_light::passes::Pipeline;
    use kilnlight_light::render::render_lit_with;
    let doc = lit_doc();
    let none = Pipeline {
        shadows: None,
        passes: Vec::new(),
    };
    assert_eq!(render_lit_with(&doc, &none), render_lit(&doc));
}

#[test]
fn zero_shadow_masks_equal_the_ambient_only_render() {
    use kilnlight_light::passes::Pipeline;
    use kilnlight_light::render::render_lit_with;
    let mut doc = lit_doc();
    doc.lights.ambient = 40;
    let mut ambient = doc.clone();
    ambient.lights.key = None;
    let p = Pipeline {
        shadows: Some(Box::new(ZeroMasks)),
        passes: Vec::new(),
    };
    assert_eq!(render_lit_with(&doc, &p), render_lit(&ambient));
}

#[test]
#[should_panic(expected = "one entry per layer")]
fn shadow_stage_with_wrong_list_length_panics() {
    use kilnlight_light::passes::Pipeline;
    use kilnlight_light::render::render_lit_with;
    let p = Pipeline {
        shadows: Some(Box::new(WrongLength)),
        passes: Vec::new(),
    };
    render_lit_with(&lit_doc(), &p);
}

/// Two layers: "wall" (depth 200, opaque 6x6) and "post" (depth 10, caster, opaque at x 3..=4, row 2).
fn shadow_doc() -> Document {
    let mut doc = Document::new(6, 6).unwrap();
    for name in ["wall", "post"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    doc.layers[0].pixels = PixelBuffer::from_raw(6, 6, [200, 200, 200, 255].repeat(36)).unwrap();
    let mut post = PixelBuffer::new(6, 6).unwrap();
    for x in 3..=4 {
        post.set(x, 2, Rgba8::parse_hex("#503c28").unwrap())
            .unwrap();
    }
    doc.layers[1].pixels = post;
    doc.layers[0].depth = 200;
    doc.layers[1].depth = 10;
    doc.layers[1].casts_shadow = true;
    doc.lights = Lights {
        ambient: 40,
        key: Some(KeyLight {
            direction: [127, 0, 64],
            color: Rgba8::parse_hex("#ffffff").unwrap(),
            intensity: 255,
        }),
        ..Lights::default()
    };
    doc
}

#[test]
fn shadows_off_or_without_an_eligible_caster_change_no_byte() {
    use kilnlight_core::lights::ShadowConfig;
    let off = shadow_doc();
    let on = ShadowConfig {
        enabled: true,
        ..ShadowConfig::default()
    };
    let mut disabled = shadow_doc();
    disabled.lights.shadows = ShadowConfig {
        enabled: false,
        ..on.clone()
    };
    assert_eq!(render_lit(&disabled), render_lit(&off));
    for edit in [
        (|d: &mut Document| d.layers[1].casts_shadow = false) as fn(&mut Document),
        |d| d.layers[1].depth = 250,
        |d| d.layers[0].receives_shadow = false,
    ] {
        let mut d = shadow_doc();
        d.lights.shadows = on.clone();
        edit(&mut d);
        assert_eq!(render_lit(&d), render_lit(&off));
    }
}

#[test]
fn full_strength_shadow_equals_ambient_only_and_leaves_the_lit_side_alone() {
    use kilnlight_core::lights::ShadowConfig;
    let plain = render_lit(&shadow_doc());
    let mut doc = shadow_doc();
    doc.lights.shadows = ShadowConfig {
        enabled: true,
        max_distance: 64,
        strength: 255,
    };
    let shadowed = render_lit(&doc);
    let mut ambient = shadow_doc();
    ambient.lights.key = None;
    let ambient = render_lit(&ambient);
    // Row 2: pixels left of the post (x 0..=2) and under it (x 3) are shadowed (light comes from +x); x 4 and 5 are not.
    for x in 0..=3 {
        assert_eq!(shadowed[0].get(x, 2), ambient[0].get(x, 2), "x={x}");
    }
    for x in 4..=5 {
        assert_eq!(shadowed[0].get(x, 2), plain[0].get(x, 2), "x={x}");
    }
    for y in [0, 1, 3, 4, 5] {
        for x in 0..6 {
            assert_eq!(shadowed[0].get(x, y), plain[0].get(x, y), "({x},{y})");
        }
    }
    assert_eq!(
        shadowed[1], plain[1],
        "the caster layer is not shadowed by itself"
    );
}

#[test]
fn pipeline_registers_shadows_only_with_the_toggle_and_a_light() {
    use kilnlight_core::lights::ShadowConfig;
    use kilnlight_light::passes::Pipeline;
    let mut l = shadow_doc().lights;
    assert!(Pipeline::from_lights(&l).shadows.is_none());
    l.shadows = ShadowConfig {
        enabled: true,
        ..ShadowConfig::default()
    };
    assert!(Pipeline::from_lights(&l).shadows.is_some());
    l.key = None;
    assert!(Pipeline::from_lights(&l).shadows.is_none());
}

#[test]
fn effects_off_equals_v11_shading() {
    use kilnlight_core::lights::{BloomConfig, DustMotes};
    use kilnlight_light::passes::Pipeline;
    let mut doc = lit_doc();
    doc.lights.bloom = BloomConfig {
        enabled: true,
        radius: 3,
        intensity: 160,
        bands: 3,
        threshold: 0,
        emissive_indices: vec![],
    };
    doc.lights.dust = DustMotes {
        enabled: true,
        count: 48,
        seed: 7,
        ..DustMotes::default()
    };
    doc.layers[0].is_emissive = true;
    let off = render_lit_with_effects(&doc, false);
    let empty = Pipeline {
        shadows: None,
        passes: Vec::new(),
    };
    let shading = render_lit_with(&doc, &empty);
    assert_eq!(off, shading);
    for (a, b) in off.iter().zip(&doc.layers) {
        for (pixel, source) in a
            .as_bytes()
            .chunks_exact(4)
            .zip(b.pixels.as_bytes().chunks_exact(4))
        {
            assert_eq!(pixel[3], source[3]);
        }
    }
}

#[test]
fn full_pipeline_is_deterministic() {
    let mut doc = lit_doc();
    doc.lights.dust = kilnlight_core::lights::DustMotes {
        enabled: true,
        count: 48,
        seed: 0,
        ..kilnlight_core::lights::DustMotes::default()
    };
    let first = render_lit(&doc);
    let second = render_lit(&doc);
    assert_eq!(first, second);
    let first_png: Vec<_> = first
        .iter()
        .map(|strip| kilnlight_io::png::encode_png(strip).unwrap())
        .collect();
    let second_png: Vec<_> = second
        .iter()
        .map(|strip| kilnlight_io::png::encode_png(strip).unwrap())
        .collect();
    assert_eq!(first_png, second_png);
}

#[test]
fn dust_on_golden() {
    use kilnlight_core::lights::{DustMotes, Lights};
    use std::path::Path;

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
            count: 12,
            seed: 1405,
            ..DustMotes::default()
        },
        ..Lights::default()
    };
    doc.validate().unwrap();

    let bytes = kilnlight_io::png::encode_png(&render_lit(&doc)[0]).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/dust_on.png");
    if std::env::var_os("KILN_BLESS").is_some() {
        std::fs::write(&path, &bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(path).unwrap_or_default(),
        bytes,
        "dust_on.png differs; rerun with KILN_BLESS=1 and review the image"
    );
}
