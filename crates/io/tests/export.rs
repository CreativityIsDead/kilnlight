use kilnlight_core::color::Rgba8;
use kilnlight_core::compose::scale;
use kilnlight_core::document::{Direction, Document, Frame, Tag};
use kilnlight_core::ops::{Op, apply};
use kilnlight_core::palette::Palette;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::export::{ExportManifest, ExportOptions, export};
use kilnlight_io::palette_formats::PaletteFormat;
use kilnlight_io::png::decode_png;
use std::fs;
use std::path::{Path, PathBuf};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A separate, not-yet-created output folder under this crate, removed when the test ends.
fn scratch(name: &str) -> Scratch {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/.io-test-output")
        .join(format!("export-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    Scratch(dir)
}

/// 3 x 2 frames, 5 frames, layers "body" (opaque, frame i filled with i + 1), "hidden" (hidden), "glow" (half alpha).
fn sample() -> Document {
    let mut doc = Document::new(3, 2).unwrap();
    doc.frames = (0..5)
        .map(|i| Frame {
            duration_ms: 100 + i,
        })
        .collect();
    doc.palette = Palette::new(vec![Rgba8::parse_hex("#102030").unwrap()]).unwrap();
    doc.tags = vec![Tag {
        name: "walk".into(),
        from: 1,
        to: 3,
        direction: Direction::PingPong,
        repeat: 2,
    }];
    for name in ["body", "hidden", "glow"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    doc.layers[0].pixels = PixelBuffer::from_raw(
        15,
        2,
        (0..15 * 2)
            .flat_map(|i| [(i % 15 / 3 + 1) as u8, 0, 0, 255])
            .collect(),
    )
    .unwrap();
    doc.layers[1].pixels = PixelBuffer::from_raw(15, 2, [0, 255, 0, 255].repeat(30)).unwrap();
    doc.layers[1].visible = false;
    doc.layers[2].pixels = PixelBuffer::from_raw(15, 2, [0, 0, 255, 128].repeat(30)).unwrap();
    doc.layers[2].opacity = 200;
    doc
}

fn strips(doc: &Document) -> Vec<PixelBuffer> {
    doc.layers.iter().map(|l| l.pixels.clone()).collect()
}

fn opts(scale: u32, columns: u32) -> ExportOptions {
    ExportOptions {
        scale,
        columns,
        palettes: vec![PaletteFormat::Gpl, PaletteFormat::Hex],
    }
}

/// Every file under `root`, as sorted `/`-separated paths relative to it.
fn listing(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                dirs.push(p);
            } else {
                out.push(
                    p.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    out.sort();
    out
}

fn crop(img: &PixelBuffer, x: u32, y: u32, w: u32, h: u32) -> PixelBuffer {
    let mut out = PixelBuffer::new(w, h).unwrap();
    for dy in 0..h {
        for dx in 0..w {
            out.set(dx, dy, img.get(x + dx, y + dy).unwrap()).unwrap();
        }
    }
    out
}

#[test]
fn writes_the_documented_files() {
    let dir = scratch("files");
    let out = &dir.0;
    export(&sample(), &strips(&sample()), out, &opts(1, 0)).unwrap();
    let got = listing(out);
    let want = [
        "export.json",
        "flat.png",
        "layers/body.png",
        "layers/glow.png",
        "layers/hidden.png",
        "palette.gpl",
        "palette.hex",
    ];
    assert_eq!(got, want);
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("export.json")).unwrap()).unwrap();
    assert_eq!(json["tags"][0]["direction"], "ping_pong");
    assert_eq!(
        json["palettes"],
        serde_json::json!(["palette.gpl", "palette.hex"])
    );
}

#[test]
fn manifest_rects_cover_each_frame() {
    let dir = scratch("rects");
    let doc = sample();
    let m: ExportManifest = export(&doc, &strips(&doc), &dir.0, &opts(2, 2)).unwrap();
    assert_eq!((m.frame_width, m.frame_height, m.columns), (6, 4, 2));
    let body = decode_png(&fs::read(dir.0.join("layers/body.png")).unwrap()).unwrap();
    assert_eq!(
        (body.width(), body.height()),
        (12, 12),
        "2 columns x 3 rows of 6 x 4"
    );
    for (i, f) in m.frames.iter().enumerate() {
        assert_eq!(f.duration_ms, 100 + i as u32);
        let frame = crop(&doc.layers[0].pixels, i as u32 * 3, 0, 3, 2);
        assert_eq!(
            crop(&body, f.x, f.y, f.w, f.h),
            scale(&frame, 2).unwrap(),
            "frame {i}"
        );
    }
}

#[test]
fn hidden_layers_are_exported_but_not_flattened() {
    let dir = scratch("hidden");
    let doc = sample();
    let m = export(&doc, &strips(&doc), &dir.0, &opts(1, 0)).unwrap();
    assert_eq!(m.layers[1].file, "layers/hidden.png");
    assert!(!m.layers[1].visible);
    let hidden = decode_png(&fs::read(dir.0.join("layers/hidden.png")).unwrap()).unwrap();
    assert_eq!(hidden, doc.layers[1].pixels);
    let flat = decode_png(&fs::read(dir.0.join("flat.png")).unwrap()).unwrap();
    // body (1,0,0,255) under glow (0,0,255, alpha 128 x opacity 200 → 100): no green from the hidden layer.
    let px = flat.get(0, 0).unwrap();
    assert_eq!((px.g, px.a), (0, 255));
    assert!(px.b > 0);
}

#[test]
fn exports_are_byte_stable() {
    let (a, b) = (scratch("stable-a"), scratch("stable-b"));
    let doc = sample();
    export(&doc, &strips(&doc), &a.0, &opts(3, 2)).unwrap();
    export(&doc, &strips(&doc), &b.0, &opts(3, 2)).unwrap();
    let files = listing(&a.0);
    assert_eq!(files, listing(&b.0));
    for rel in files {
        assert_eq!(
            fs::read(a.0.join(&rel)).unwrap(),
            fs::read(b.0.join(&rel)).unwrap(),
            "{rel}"
        );
    }
}

#[test]
fn bad_input_is_rejected_and_nothing_is_written() {
    let dir = scratch("reject");
    let doc = sample();
    let s = strips(&doc);
    let code = |strips: &[PixelBuffer], o: &ExportOptions| {
        export(&doc, strips, &dir.0, o).unwrap_err().code()
    };
    assert_eq!(code(&s[..2], &opts(1, 0)), "E_SIZE_MISMATCH");
    let mut wrong = s.clone();
    wrong[0] = PixelBuffer::new(3, 2).unwrap();
    assert_eq!(code(&wrong, &opts(1, 0)), "E_SIZE_MISMATCH");
    assert_eq!(code(&s, &opts(0, 0)), "E_INDEX_OUT_OF_RANGE");
    let mut huge = Document::new(2048, 1).unwrap();
    huge = apply(
        &huge,
        &Op::AddLayer {
            name: "x".into(),
            index: None,
        },
    )
    .unwrap();
    let e = export(&huge, &strips(&huge), &dir.0, &opts(16, 0)).unwrap_err();
    assert_eq!(e.code(), "E_IMAGE_TOO_LARGE");
    assert!(!dir.0.exists());
}

#[test]
fn layer_files_use_safe_unique_stems() {
    let dir = scratch("stems");
    let mut doc = Document::new(1, 1).unwrap();
    for name in ["a b", "a_b", "../up"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    let m = export(&doc, &strips(&doc), &dir.0, &opts(1, 0)).unwrap();
    let files: Vec<_> = m.layers.iter().map(|l| l.file.as_str()).collect();
    assert_eq!(
        files,
        ["layers/a_b.png", "layers/a_b-2.png", "layers/___up.png"]
    );
}
