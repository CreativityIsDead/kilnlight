use kilnlight_core::color::Rgba8;
use kilnlight_core::document::Document;
use kilnlight_core::lights::{KeyLight, Lights};
use kilnlight_core::ops::{Op, apply};
use kilnlight_core::palette::Palette;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::export::{ExportOptions, export};
use kilnlight_io::png::decode_png;
use kilnlight_light::render::render_lit;
use std::fs;
use std::path::Path;

#[test]
fn lit_export_differs_from_unlit_and_uses_palette() {
    let hex = |h| Rgba8::parse_hex(h).unwrap();
    let mut doc = apply(
        &Document::new(8, 8).unwrap(),
        &Op::AddLayer {
            name: "ball".into(),
            index: None,
        },
    )
    .unwrap();
    doc.palette = Palette::new(
        ["#222034", "#45283c", "#d95763", "#fbf236"]
            .map(hex)
            .to_vec(),
    )
    .unwrap();
    let mut ball = PixelBuffer::new(8, 8).unwrap();
    for y in 0..8i32 {
        for x in 0..8i32 {
            if (2 * x - 7).pow(2) + (2 * y - 7).pow(2) <= 7 * 7 {
                ball.set(x as u32, y as u32, hex("#fbf236")).unwrap();
            }
        }
    }
    doc.layers[0].pixels = ball;
    doc.lights = Lights {
        ambient: 40,
        key: Some(KeyLight {
            direction: [-1, 1, 1],
            color: hex("#ffffff"),
            intensity: 255,
        }),
        ..Lights::default()
    };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("tests/.export-lit-{}", std::process::id()));
    let opts = ExportOptions {
        scale: 1,
        columns: 0,
        palettes: vec![],
        ..ExportOptions::default()
    };
    export(&doc, &render_lit(&doc), &dir, &opts).unwrap();
    let flat = decode_png(&fs::read(dir.join("flat.png")).unwrap());
    fs::remove_dir_all(&dir).unwrap();
    let flat = flat.unwrap();
    assert_ne!(flat, doc.layers[0].pixels);
    for px in flat.as_bytes().chunks(4) {
        if px[3] == 0 {
            continue;
        }
        assert!(
            doc.palette
                .colors()
                .iter()
                .any(|c| [c.r, c.g, c.b, c.a] == px[..]),
            "{px:?}"
        );
    }
}
