use kilnlight_core::color::Rgba8;
use kilnlight_core::document::Document;
use kilnlight_core::lights::{KeyLight, Lights};
use kilnlight_core::ops::{Op, apply};
use kilnlight_core::palette::Palette;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_light::render::render_lit;
use kilnlight_light::snap::snap_to_palette;

fn palette(hex: &[&str]) -> Palette {
    Palette::new(hex.iter().map(|h| Rgba8::parse_hex(h).unwrap()).collect()).unwrap()
}

/// 8 x 8 fixed gradient, all opaque.
fn gradient() -> PixelBuffer {
    let bytes = (0..64u32)
        .flat_map(|i| {
            [
                (i * 4) as u8,
                (255 - i * 3) as u8,
                (i * 37 % 256) as u8,
                255,
            ]
        })
        .collect();
    PixelBuffer::from_raw(8, 8, bytes).unwrap()
}

#[test]
fn every_opaque_pixel_is_a_palette_colour() {
    let p = palette(&["#000000", "#ff0000", "#00ff00", "#2040c0"]);
    let mut img = gradient();
    snap_to_palette(&mut img, &p);
    for px in img.as_bytes().chunks(4) {
        assert!(
            p.colors().iter().any(|c| [c.r, c.g, c.b] == px[..3]),
            "{px:?}"
        );
    }
}

#[test]
fn alpha_and_transparent_pixels_are_kept() {
    let mut img = PixelBuffer::from_raw(2, 1, vec![9, 9, 9, 0, 250, 5, 5, 100]).unwrap();
    snap_to_palette(&mut img, &palette(&["#ff0000"]));
    assert_eq!(img.as_bytes(), &[9, 9, 9, 0, 255, 0, 0, 100]);
}

#[test]
fn empty_palette_leaves_image_unchanged() {
    let mut img = gradient();
    snap_to_palette(&mut img, &Palette::default());
    assert_eq!(img, gradient());
}

#[test]
fn render_uses_author_normals_over_derived() {
    let mut doc = Document::new(8, 8).unwrap();
    doc = apply(
        &doc,
        &Op::AddLayer {
            name: "a".into(),
            index: None,
        },
    )
    .unwrap();
    doc.layers[0].pixels = PixelBuffer::from_raw(8, 8, [200, 200, 200, 255].repeat(64)).unwrap();
    doc.lights = Lights {
        ambient: 0,
        key: Some(KeyLight {
            direction: [1, 0, 1],
            color: Rgba8::parse_hex("#ffffff").unwrap(),
            intensity: 255,
        }),
        ..Lights::default()
    };
    let derived = render_lit(&doc);
    // Author map: every pixel faces right, towards the light.
    doc.layers[0].normals = Some("layers/a.normals.png".into());
    doc.layers[0].normal_pixels =
        Some(PixelBuffer::from_raw(8, 8, [255, 128, 128, 255].repeat(64)).unwrap());
    let authored = render_lit(&doc);
    assert_eq!(derived.len(), 1);
    assert_ne!(derived, authored);
    // Left edge: derived normal tilts away from the light; author normal faces it.
    assert!(authored[0].get(0, 4).unwrap().r > derived[0].get(0, 4).unwrap().r);
}
