//! Timing probe for ADR 0002 (flip condition: > ~2 s). Run:
//! `cargo test --release -p kilnlight-light --test perf -- --ignored --nocapture`

use kilnlight_core::color::Rgba8;
use kilnlight_core::document::Document;
use kilnlight_core::lights::{KeyLight, Lights, PointLight};
use kilnlight_core::ops::{Op, apply};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_light::render::render_lit;
use std::time::Instant;

fn best(d: &Document, layers: usize) -> std::time::Duration {
    let _ = render_lit(d);
    (0..9)
        .map(|_| {
            let start = Instant::now();
            let lit = render_lit(d);
            assert_eq!(lit.len(), layers);
            start.elapsed()
        })
        .min()
        .unwrap()
}

#[test]
#[ignore = "timing only"]
fn render_2048_square_with_key_and_four_points() {
    let white = Rgba8::parse_hex("#ffffff").unwrap();
    let mut doc = apply(
        &Document::new(2048, 2048).unwrap(),
        &Op::AddLayer {
            name: "big".into(),
            index: None,
        },
    )
    .unwrap();
    doc.layers[0].pixels =
        PixelBuffer::from_raw(2048, 2048, [180, 120, 60, 255].repeat(2048 * 2048)).unwrap();
    doc.lights = Lights {
        ambient: 40,
        key: Some(KeyLight {
            direction: [-1, 1, 2],
            color: white,
            intensity: 220,
        }),
        points: (0..4)
            .map(|i| PointLight {
                x: 400 + i * 400,
                y: 1024,
                height: 64,
                radius: 600,
                color: white,
                intensity: 180,
            })
            .collect(),
        bands: 4,
        ..Lights::default()
    };
    let start = Instant::now();
    let lit = render_lit(&doc);
    println!("2048 x 2048, key + 4 points: {:?}", start.elapsed());
    assert_eq!(lit.len(), 1);
}

/// Plan 0014 04a: the shaft pass alone (render with minus render without shafts), best of nine, release build.
const SHAFT_BUDGET_MS: u128 = 12;

#[test]
#[ignore = "timing only"]
fn shafts_at_480_by_270() {
    use kilnlight_core::lights::LightShaft;
    let mut doc = Document::new(480, 270).unwrap();
    for name in ["scene", "mask", "bar"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    let rect = |x0: u32, x1: u32, y0: u32, y1: u32| {
        let mut p = PixelBuffer::new(480, 270).unwrap();
        for y in y0..y1 {
            for x in x0..x1 {
                p.set(x, y, Rgba8::parse_hex("#ffffff").unwrap()).unwrap();
            }
        }
        p
    };
    doc.layers[0].pixels = rect(0, 480, 0, 270);
    doc.layers[1].pixels = rect(100, 104, 100, 170); // 4 × 70 opening
    doc.layers[2].pixels = rect(300, 304, 120, 150); // caster in the beam
    (
        doc.layers[0].depth,
        doc.layers[1].depth,
        doc.layers[1].is_aperture_mask,
    ) = (200, 0, true);
    (doc.layers[2].depth, doc.layers[2].casts_shadow) = (10, true);
    doc.lights = Lights {
        ambient: 255,
        shafts: vec![LightShaft {
            origin: [0, 135],
            direction: [1, 0],
            spread: 30,
            length: 400,
            depth_range: [100, 255],
            ..LightShaft::default()
        }],
        ..Lights::default()
    };
    doc.validate().unwrap();
    let mut plain = doc.clone();
    plain.lights.shafts.clear();
    let (with, without) = (best(&doc, 3), best(&plain, 3));
    let share = with.saturating_sub(without);
    println!("480 x 270: with shaft {with:?}, without {without:?}, shaft share {share:?}");
    assert!(
        share.as_millis() < SHAFT_BUDGET_MS,
        "shaft share budget is {SHAFT_BUDGET_MS} ms in release (plan 0014 04a); measured {share:?}"
    );
}

#[test]
#[ignore = "timing only"]
fn bloom_at_480_by_270() {
    use kilnlight_core::lights::BloomConfig;
    let mut doc = Document::new(480, 270).unwrap();
    for name in ["scene", "lamps"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    let mut scene = PixelBuffer::new(480, 270).unwrap();
    let mut lamps = PixelBuffer::new(480, 270).unwrap();
    for y in 0..270 {
        for x in 0..480 {
            scene
                .set(x, y, Rgba8::parse_hex("#643200").unwrap())
                .unwrap();
            if x % 60 < 4 && y % 45 < 4 {
                lamps
                    .set(x, y, Rgba8::parse_hex("#ffd070").unwrap())
                    .unwrap();
            }
        }
    }
    doc.layers[0].pixels = scene;
    doc.layers[1].pixels = lamps;
    (
        doc.layers[0].depth,
        doc.layers[1].depth,
        doc.layers[1].is_emissive,
    ) = (200, 100, true);
    doc.lights = Lights {
        ambient: 255,
        bloom: BloomConfig {
            enabled: true,
            radius: 8,
            intensity: 160,
            bands: 3,
            threshold: 0,
            emissive_indices: vec![],
        },
        ..Lights::default()
    };
    doc.validate().unwrap();
    let mut plain = doc.clone();
    plain.lights.bloom.enabled = false;
    let (with, without) = (best(&doc, 2), best(&plain, 2));
    let share = with.saturating_sub(without);
    println!("480 x 270: with bloom {with:?}, without {without:?}, bloom share {share:?}");
    assert!(
        share.as_millis() < 8,
        "bloom share budget 8 ms; measured {share:?}"
    );
}

#[test]
#[ignore = "timing only"]
fn shadows_at_480_by_270() {
    let mut doc = Document::new(480, 270).unwrap();
    for name in ["wall", "caster"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    let wall = PixelBuffer::from_raw(480, 270, [180, 120, 60, 255].repeat(480 * 270)).unwrap();
    let mut caster = PixelBuffer::new(480, 270).unwrap();
    for y in 40..230 {
        for x in 200..220 {
            caster
                .set(
                    x,
                    y,
                    Rgba8 {
                        r: 20,
                        g: 20,
                        b: 20,
                        a: 255,
                    },
                )
                .unwrap();
        }
    }
    doc.layers[0].pixels = wall;
    doc.layers[1].pixels = caster;
    doc.layers[0].depth = 200;
    doc.layers[1].depth = 50;
    doc.layers[1].casts_shadow = true;
    doc.lights = Lights {
        ambient: 64,
        key: Some(KeyLight {
            direction: [127, 0, 64],
            color: Rgba8::parse_hex("#ffffff").unwrap(),
            intensity: 255,
        }),
        shadows: kilnlight_core::lights::ShadowConfig {
            enabled: true,
            max_distance: 64,
            strength: 255,
        },
        ..Lights::default()
    };
    doc.validate().unwrap();
    let mut plain = doc.clone();
    plain.lights.shadows.enabled = false;
    let (with, without) = (best(&doc, 2), best(&plain, 2));
    let share = with.saturating_sub(without);
    println!("480 x 270: with shadows {with:?}, without {without:?}, shadow share {share:?}");
    assert!(
        share.as_millis() < 10,
        "shadow share budget 10 ms; measured {share:?}"
    );
}

#[test]
#[ignore = "timing only"]
fn dust_at_480_by_270() {
    let mut doc = Document::new(480, 270).unwrap();
    doc = apply(
        &doc,
        &Op::AddLayer {
            name: "scene".into(),
            index: None,
        },
    )
    .unwrap();
    doc.layers[0].pixels =
        PixelBuffer::from_raw(480, 270, [120, 140, 160, 255].repeat(480 * 270)).unwrap();
    doc.lights = Lights {
        ambient: 255,
        dust: kilnlight_core::lights::DustMotes {
            enabled: true,
            count: 2048,
            seed: 0,
            ..kilnlight_core::lights::DustMotes::default()
        },
        ..Lights::default()
    };
    doc.validate().unwrap();
    let _ = render_lit(&doc);
    println!("480 x 270 dust render warm-up completed");
}

#[test]
#[ignore = "timing only"]
fn full_pipeline_at_480_by_270() {
    let mut doc = Document::new(480, 270).unwrap();
    for name in ["wall", "emitter"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    doc.layers[0].pixels =
        PixelBuffer::from_raw(480, 270, [100, 120, 140, 255].repeat(480 * 270)).unwrap();
    doc.layers[1].pixels =
        PixelBuffer::from_raw(480, 270, [255, 200, 100, 255].repeat(480 * 270)).unwrap();
    doc.layers[1].is_emissive = true;
    doc.lights = Lights {
        ambient: 255,
        bloom: kilnlight_core::lights::BloomConfig {
            enabled: true,
            radius: 8,
            intensity: 160,
            bands: 3,
            threshold: 0,
            emissive_indices: vec![],
        },
        dust: kilnlight_core::lights::DustMotes {
            enabled: true,
            count: 48,
            seed: 0,
            ..kilnlight_core::lights::DustMotes::default()
        },
        shafts: vec![kilnlight_core::lights::LightShaft {
            origin: [0, 135],
            direction: [1, 0],
            spread: 30,
            length: 400,
            depth_range: [0, 255],
            ..kilnlight_core::lights::LightShaft::default()
        }],
        ..Lights::default()
    };
    doc.validate().unwrap();
    let elapsed = best(&doc, 2);
    println!("480 x 270: full pipeline minimum {elapsed:?}");
    assert!(
        elapsed.as_millis() < 40,
        "full pipeline budget 40 ms; measured {elapsed:?}"
    );
}
