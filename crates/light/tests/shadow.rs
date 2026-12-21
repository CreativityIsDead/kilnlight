use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Document, Frame};
use kilnlight_core::lights::{KeyLight, Lights, PointLight, ShadowConfig};
use kilnlight_core::ops::{Op, apply};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_light::{passes::ShadowStage, shadow::Shadows};

const OPAQUE: [u8; 4] = [200, 200, 200, 255];

fn white() -> Rgba8 {
    Rgba8::parse_hex("#ffffff").unwrap()
}

fn key(direction: [i16; 3]) -> KeyLight {
    KeyLight {
        direction,
        color: white(),
        intensity: 255,
    }
}

fn lights(key_light: Option<KeyLight>, strength: u8, max_distance: u16) -> Lights {
    Lights {
        key: key_light,
        shadows: ShadowConfig {
            enabled: true,
            max_distance,
            strength,
        },
        ..Lights::default()
    }
}

/// 8x8 frames: layer 0 "wall" (receiver, opaque, depth 200), layer 1 "post" (caster, depth 10) with opaque
/// pixels at `posts` of frame `frame`.
fn scene(frames: usize, frame: usize, posts: &[(u32, u32)]) -> Document {
    let mut doc = Document::new(8, 8).unwrap();
    doc.frames = vec![Frame { duration_ms: 100 }; frames];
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
    let strip = 8 * frames as u32;
    doc.layers[0].pixels =
        PixelBuffer::from_raw(strip, 8, OPAQUE.repeat(strip as usize * 8)).unwrap();
    let mut post = PixelBuffer::new(strip, 8).unwrap();
    for &(x, y) in posts {
        post.set(
            frame as u32 * 8 + x,
            y,
            Rgba8::parse_hex("#503c28").unwrap(),
        )
        .unwrap();
    }
    doc.layers[1].pixels = post;
    doc.layers[0].depth = 200;
    doc.layers[1].depth = 10;
    doc.layers[1].casts_shadow = true;
    doc
}

fn masks(doc: &Document) -> Vec<Option<Vec<u8>>> {
    Shadows::new(&doc.lights).masks(doc)
}

fn row(doc: &Document, y: usize) -> Vec<u8> {
    let m = masks(doc)[0].clone().expect("receiver has a mask");
    let strip = doc.strip_width() as usize;
    m[y * strip..y * strip + 8].to_vec()
}

#[test]
fn horizontal_key_shadows_the_pixels_behind_the_caster() {
    let mut doc = scene(1, 0, &[(2, 3), (3, 3)]);
    doc.lights = lights(Some(key([127, 0, 0])), 255, 64);
    assert_eq!(row(&doc, 3), vec![0, 0, 0, 255, 255, 255, 255, 255]);
    for y in [0, 2, 4, 7] {
        assert_eq!(row(&doc, y), vec![255; 8]);
    }
    assert_eq!(
        masks(&doc)[1],
        None,
        "the nearest layer has no nearer caster"
    );
}

#[test]
fn distance_and_strength_shape_the_mask() {
    let mut doc = scene(1, 0, &[(2, 3), (3, 3)]);
    doc.lights = lights(Some(key([127, 0, 0])), 255, 1);
    assert_eq!(row(&doc, 3), vec![255, 0, 0, 255, 255, 255, 255, 255]);
    doc.lights = lights(Some(key([127, 0, 0])), 128, 64);
    assert_eq!(row(&doc, 3)[0], 127);
    doc.lights = lights(Some(key([127, 0, 0])), 160, 64);
    assert_eq!(row(&doc, 3)[0], 95);
}

#[test]
fn ineligible_pairs_get_no_mask() {
    let mut doc = scene(1, 0, &[(2, 3)]);
    doc.lights = lights(Some(key([127, 0, 0])), 255, 64);
    assert!(masks(&doc)[0].is_some());
    let edits: [fn(&mut Document); 6] = [
        |d| d.layers[1].depth = 250,
        |d| d.layers[1].depth = 200,
        |d| d.layers[0].receives_shadow = false,
        |d| d.layers[1].visible = false,
        |d| d.layers[1].casts_shadow = false,
        |d| d.lights.shadows.strength = 0,
    ];
    for edit in edits {
        let mut d = doc.clone();
        edit(&mut d);
        assert_eq!(masks(&d)[0], None);
    }
}

#[test]
fn point_light_and_key_light_block_differently() {
    let mut doc = scene(1, 0, &[(2, 3), (3, 3)]);
    doc.lights = lights(Some(key([127, 0, 0])), 255, 64);
    assert_eq!(row(&doc, 5)[2], 255);
    doc.lights = lights(None, 255, 64);
    doc.lights.points = vec![PointLight {
        x: 2,
        y: 0,
        height: 4,
        radius: 64,
        color: white(),
        intensity: 255,
    }];
    assert_eq!(row(&doc, 5)[2], 0);
    doc.lights = lights(None, 255, 64);
    assert_eq!(row(&doc, 3), vec![255; 8], "no light, nothing to block");
}

#[test]
fn blocked_share_follows_light_weights() {
    let mut doc = scene(1, 0, &[(2, 3), (3, 3)]);
    doc.lights = lights(Some(key([-127, 0, 0])), 160, 64);
    doc.lights.points = vec![PointLight {
        x: 7,
        y: 3,
        height: 4,
        radius: 64,
        color: white(),
        intensity: 255,
    }];
    assert_eq!(row(&doc, 3)[5], 173);
}

#[test]
fn frames_are_independent_and_masks_are_strip_wide_and_deterministic() {
    let mut doc = scene(2, 1, &[(2, 3), (3, 3)]);
    doc.lights = lights(Some(key([127, 0, 0])), 255, 64);
    let m = masks(&doc)[0].clone().unwrap();
    assert_eq!(m.len(), 16 * 8);
    assert_eq!(&m[3 * 16..3 * 16 + 8], &[255; 8]);
    assert_eq!(
        &m[3 * 16 + 8..3 * 16 + 16],
        &[0, 0, 0, 255, 255, 255, 255, 255]
    );
    assert_eq!(masks(&doc), masks(&doc));
}
