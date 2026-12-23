use kilnlight_core::color::Rgba8;
use kilnlight_core::document::Document;
use kilnlight_core::lights::{BloomConfig, Lights};
use kilnlight_core::ops::{Op, apply};
use kilnlight_core::palette::Palette;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_light::bloom::{box_sum, screen, weight, weight_multi};
use kilnlight_light::render::render_lit;

fn hex(h: &str) -> Rgba8 {
    Rgba8::parse_hex(h).unwrap()
}

fn cfg() -> BloomConfig {
    BloomConfig {
        enabled: true,
        radius: 1,
        intensity: 255,
        bands: 0,
        threshold: 0,
        emissive_indices: vec![],
    }
}

fn scene(bloom: BloomConfig, palette: bool) -> Document {
    let mut doc = Document::new(5, 5).unwrap();
    for name in ["wall", "lamp", "front"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    if palette {
        doc.palette = Palette::new(
            ["#643200", "#c8c8c8", "#714416", "#1e1e1e"]
                .map(hex)
                .to_vec(),
        )
        .unwrap();
    }
    let fill = |f: &dyn Fn(u32, u32) -> Option<&'static str>| {
        let mut p = PixelBuffer::new(5, 5).unwrap();
        for y in 0..5 {
            for x in 0..5 {
                if let Some(c) = f(x, y) {
                    p.set(x, y, hex(c)).unwrap();
                }
            }
        }
        p
    };
    doc.layers[0].pixels = fill(&|_, _| Some("#643200"));
    doc.layers[1].pixels = fill(&|x, y| (x == 2 && y == 2).then_some("#c8c8c8"));
    doc.layers[2].pixels = fill(&|x, y| (x == 1 && y == 2).then_some("#1e1e1e"));
    (
        doc.layers[0].depth,
        doc.layers[1].depth,
        doc.layers[2].depth,
    ) = (10, 5, 0);
    doc.layers[1].is_emissive = true;
    doc.lights = Lights {
        ambient: 255,
        bloom,
        ..Lights::default()
    };
    doc.validate().unwrap();
    doc
}

fn off(doc: &Document) -> Document {
    let mut d = doc.clone();
    d.lights.bloom.enabled = false;
    d
}

#[test]
fn box_sum_matches_hand_windows_at_edges_and_for_oversized_radius() {
    assert_eq!(box_sum(&[1, 2, 3, 4], 4, 1, 1), vec![3, 6, 9, 7]);
    assert_eq!(box_sum(&[1, 2, 3, 4], 1, 4, 1), vec![3, 6, 9, 7]);
    assert_eq!(box_sum(&[1, 2], 2, 1, 5), vec![3, 3]);
    assert_eq!(box_sum(&[1; 9], 3, 3, 1), vec![4, 6, 4, 6, 9, 6, 4, 6, 4]);
}

#[test]
fn weight_rounds_once_scales_by_intensity_and_bands_never_exceed_it() {
    assert_eq!(
        (
            weight(1, 1, 255, 0),
            weight(3, 1, 255, 0),
            weight(9, 1, 255, 0)
        ),
        (28, 85, 255)
    );
    assert_eq!(weight(1, 1, 128, 0), 14);
    assert_eq!(weight(3, 1, 255, 2), 128);
    assert_eq!(weight(3, 1, 100, 2), 0);
    assert!((0..=9).all(|c| weight(c, 1, 200, 3) <= 200));
    // Combined scales, then band once. A one-pixel gem stays visible at bands=2 when intensity is high.
    assert_eq!(weight_multi([1, 1, 1], 1, 255, 0), 84);
    assert_eq!(weight_multi([1, 1, 1], 3, 255, 2), 128);
    assert_eq!(weight_multi([0, 0, 0], 3, 255, 2), 0);
}

#[test]
fn screen_is_identity_at_black_and_saturates_at_white() {
    assert_eq!(
        (screen(100, 200), screen(0, 77), screen(255, 9)),
        (222, 77, 255)
    );
}

#[test]
fn glow_screens_the_source_colour_into_neighbours_of_farther_layers_only() {
    let doc = scene(cfg(), false);
    let (on, plain) = (render_lit(&doc), render_lit(&off(&doc)));
    assert_eq!(plain[0].get(1, 1), Some(hex("#643200")));
    assert_ne!(on[0].get(1, 1), plain[0].get(1, 1));
    assert_eq!(on[1], plain[1]);
    assert_eq!(on[2], plain[2]);
}

#[test]
fn palette_index_sources_and_threshold_select_what_glows() {
    let mut doc = scene(cfg(), true);
    doc.layers[1].is_emissive = false;
    doc.validate().unwrap();
    assert_eq!(render_lit(&doc), render_lit(&off(&doc)));
    doc.lights.bloom.emissive_indices = vec![1];
    doc.validate().unwrap();
    assert_ne!(render_lit(&doc), render_lit(&off(&doc)));
    doc.lights.bloom.threshold = 201;
    assert_eq!(render_lit(&doc), render_lit(&off(&doc)));
}

#[test]
fn one_pixel_gem_survives_bands_two() {
    let mut bloom = cfg();
    bloom.radius = 3;
    bloom.intensity = 255;
    bloom.bands = 2;
    let doc = scene(bloom, false);
    let (on, plain) = (render_lit(&doc), render_lit(&off(&doc)));
    assert_ne!(on[0].get(1, 1), plain[0].get(1, 1));
    assert_eq!(on[1], plain[1], "source pixels themselves are skipped");
}

#[test]
fn hidden_emissive_layers_and_zero_radius_change_nothing() {
    let mut doc = scene(cfg(), false);
    assert_ne!(render_lit(&doc), render_lit(&off(&doc)));
    doc.layers[1].visible = false;
    assert_eq!(render_lit(&doc), render_lit(&off(&doc)));
    doc.layers[1].visible = true;
    doc.lights.bloom.radius = 0;
    assert_eq!(render_lit(&doc), render_lit(&off(&doc)));
}
