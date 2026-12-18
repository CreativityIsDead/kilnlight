//! Timing probe for ADR 0002 (flip condition: > ~2 s). Run:
//! `cargo test --release -p kilnlight-light --test perf -- --ignored --nocapture`

use kilnlight_core::color::Rgba8;
use kilnlight_core::document::Document;
use kilnlight_core::lights::{KeyLight, Lights, PointLight};
use kilnlight_core::ops::{Op, apply};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_light::render::render_lit;
use std::time::Instant;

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
    };
    let start = Instant::now();
    let lit = render_lit(&doc);
    println!("2048 x 2048, key + 4 points: {:?}", start.elapsed());
    assert_eq!(lit.len(), 1);
}
