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
    let mut pixels = PixelBuffer::new(8, 8).unwrap();
    for y in 1..7 {
        for x in 1..7 {
            pixels
                .set(
                    x,
                    y,
                    Rgba8 {
                        r: 200,
                        g: 200,
                        b: 200,
                        a: 255,
                    },
                )
                .unwrap();
        }
    }
    doc.layers[0].pixels = pixels;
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
    // Left edge of the inset sprite: derived normal tilts away from the light; author normal faces it.
    assert!(authored[0].get(1, 4).unwrap().r > derived[0].get(1, 4).unwrap().r);
}

#[test]
fn snap_to_oklab_keeps_alpha_and_emits_palette_colours() {
    use kilnlight_light::snap::snap_to_oklab;
    let p = palette(&["#000000", "#555555", "#aaaaaa", "#ffffff"]);
    let mut img = gradient();
    snap_to_oklab(&mut img, &p);
    let allowed: Vec<u8> = p.colors().iter().map(|c| c.r).collect();
    for px in img.as_bytes().chunks(4) {
        assert!(allowed.contains(&px[0]));
        assert_eq!(px[3], 255);
    }
}

#[test]
fn ramp_shift_follows_the_light_factor() {
    use kilnlight_light::shade::FULL;
    use kilnlight_light::snap::snap_to_ramps;
    let p = palette(&["#000000", "#555555", "#aaaaaa", "#ffffff"]);
    let ramps = std::collections::BTreeMap::from([("g".to_string(), vec![0u8, 1, 2, 3])]);
    let base = PixelBuffer::from_raw(1, 1, vec![255, 255, 255, 255]).unwrap();
    for (f, want) in [(FULL as u32, 3u8), ((FULL / 2) as u32, 1), (0, 0)] {
        let mut lit = base.clone();
        snap_to_ramps(&mut lit, &base, &[f], &p, &ramps);
        assert_eq!(
            lit.as_bytes()[0],
            p.colors()[usize::from(want)].r,
            "factor {f}"
        );
    }
}

#[test]
fn base_in_no_ramp_falls_back_to_oklab_of_the_lit_colour() {
    use kilnlight_light::snap::snap_to_ramps;
    let p = palette(&["#000000", "#555555", "#aaaaaa", "#ffffff"]);
    let ramps = std::collections::BTreeMap::from([("g".to_string(), vec![0u8, 1])]);
    let base = PixelBuffer::from_raw(1, 1, vec![0xaa, 0xaa, 0xaa, 255]).unwrap();
    let mut lit = PixelBuffer::from_raw(1, 1, vec![0x60, 0x60, 0x60, 255]).unwrap();
    snap_to_ramps(&mut lit, &base, &[65025], &p, &ramps);
    assert_eq!(lit.as_bytes(), &[0x55, 0x55, 0x55, 255]);
}

#[test]
fn first_ramp_in_name_order_wins_for_a_shared_colour() {
    use kilnlight_light::snap::snap_to_ramps;
    let p = palette(&["#000000", "#555555", "#aaaaaa", "#ffffff"]);
    let ramps = std::collections::BTreeMap::from([
        ("a".to_string(), vec![2u8, 3]),
        ("b".to_string(), vec![0u8, 3]),
    ]);
    let base = PixelBuffer::from_raw(1, 1, vec![255, 255, 255, 255]).unwrap();
    let mut lit = base.clone();
    snap_to_ramps(&mut lit, &base, &[0], &p, &ramps);
    assert_eq!(lit.as_bytes()[0], 0xaa);
}

#[test]
fn ramp_mode_without_ramps_equals_oklab_through_render_lit() {
    use kilnlight_core::lights::SnapMode;
    let mut doc = Document::new(8, 8).unwrap();
    doc = apply(
        &doc,
        &Op::AddLayer {
            name: "ink".into(),
            index: None,
        },
    )
    .unwrap();
    doc.palette = palette(&["#000000", "#555555", "#aaaaaa", "#ffffff"]);
    doc.layers[0].pixels = gradient();
    doc.lights = Lights {
        ambient: 40,
        bands: 3,
        snap: SnapMode::Oklab,
        ..Lights::default()
    };
    let oklab = render_lit(&doc);
    doc.lights.snap = SnapMode::Ramp;
    assert_eq!(render_lit(&doc), oklab);
}
