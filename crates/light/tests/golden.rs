//! Lit renders must match the committed PNGs byte for byte on every OS.
//! Regenerate with `KILN_BLESS=1 cargo test -p kilnlight-light --test golden`, then look at the PNGs before committing.

use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Document, Frame};
use kilnlight_core::lights::{KeyLight, Lights, PointLight};
use kilnlight_core::ops::{Op, apply};
use kilnlight_core::palette::Palette;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::png::encode_png;
use kilnlight_light::render::render_lit;
use std::path::Path;

fn hex(h: &str) -> Rgba8 {
    Rgba8::parse_hex(h).unwrap()
}

/// 16 x 16 frames, one layer whose every frame holds a disc of radius 7, and a 4-colour ramp palette.
fn disc_doc(frames: usize) -> Document {
    let mut doc = Document::new(16, 16).unwrap();
    doc.frames = vec![Frame { duration_ms: 100 }; frames];
    doc = apply(
        &doc,
        &Op::AddLayer {
            name: "disc".into(),
            index: None,
        },
    )
    .unwrap();
    doc.palette = Palette::new(
        ["#1a1c2c", "#5d275d", "#b13e53", "#ef7d57"]
            .map(hex)
            .to_vec(),
    )
    .unwrap();
    let mut px = PixelBuffer::new(16 * frames as u32, 16).unwrap();
    for f in 0..frames as i32 {
        for y in 0..16i32 {
            for x in 0..16i32 {
                if (2 * x - 15).pow(2) + (2 * y - 15).pow(2) <= 15 * 15 {
                    px.set((f * 16 + x) as u32, y as u32, hex("#ef7d57"))
                        .unwrap();
                }
            }
        }
    }
    doc.layers[0].pixels = px;
    doc
}

fn check(scene: &str, doc: &Document) {
    let strip = &render_lit(doc)[0];
    let bytes = encode_png(strip).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/golden/{scene}.png"));
    if std::env::var_os("KILN_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &bytes).unwrap();
    }
    let committed = std::fs::read(&path).unwrap_or_default();
    assert!(
        committed == bytes,
        "{scene}.png differs; rerun with KILN_BLESS=1 and review the image"
    );
}

#[test]
fn disc_key_light() {
    let mut doc = disc_doc(1);
    doc.lights = Lights {
        ambient: 48,
        key: Some(KeyLight {
            direction: [-1, 1, 1],
            color: hex("#ffffff"),
            intensity: 255,
        }),
        points: Vec::new(),
        bands: 3,
    };
    check("disc_key_light", &doc);
}

#[test]
fn author_hint_two_points() {
    let mut doc = disc_doc(2);
    // Hand-built bevel: left half faces left, right half faces right, in both frames.
    let mut n = PixelBuffer::new(32, 16).unwrap();
    for x in 0..32 {
        for y in 0..16 {
            let c = if x % 16 < 8 { "#0180ff" } else { "#ff80ff" };
            n.set(x, y, hex(c)).unwrap();
        }
    }
    doc.layers[0].normals = Some("layers/disc.normals.png".into());
    doc.layers[0].normal_pixels = Some(n);
    doc.lights = Lights {
        ambient: 32,
        key: None,
        points: vec![
            PointLight {
                x: 2,
                y: 4,
                height: 4,
                radius: 14,
                color: hex("#ff8040"),
                intensity: 255,
            },
            PointLight {
                x: 14,
                y: 12,
                height: 3,
                radius: 10,
                color: hex("#4080ff"),
                intensity: 200,
            },
        ],
        bands: 0,
    };
    check("author_hint_two_points", &doc);
}
