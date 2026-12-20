use kilnlight_core::color::Rgba8;
use kilnlight_core::document::Document;
use kilnlight_core::ops::{Op, apply};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::normals::{attach_normal_layers, normal_edits_for, normal_edits_from_strip};
use kilnlight_io::png::encode_png;

const PIXEL: Rgba8 = Rgba8 {
    r: 128,
    g: 128,
    b: 255,
    a: 255,
};

fn strip(w: u32, h: u32, px: &[Rgba8]) -> PixelBuffer {
    let bytes: Vec<u8> = px.iter().flat_map(|c| [c.r, c.g, c.b, c.a]).collect();
    PixelBuffer::from_raw(w, h, bytes).unwrap()
}

fn code<T: std::fmt::Debug>(r: Result<T, kilnlight_io::error::Error>) -> &'static str {
    r.unwrap_err().code()
}

#[test]
fn edits_skip_transparent_pixels() {
    let clear = Rgba8 {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };
    let s = strip(2, 1, &[clear, PIXEL]);
    let edits = normal_edits_from_strip(&s, 2).unwrap();
    assert_eq!(edits.len(), 1);
    assert_eq!((edits[0].x, edits[0].y), (1, 0));
}

#[test]
fn zero_channels_are_raised_to_one() {
    let s = strip(
        1,
        1,
        &[Rgba8 {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        }],
    );
    let c = normal_edits_from_strip(&s, 1).unwrap()[0].color;
    assert_eq!((c.r, c.g, c.b, c.a), (1, 1, 1, 255));
}

#[test]
fn frame_and_x_split_on_a_two_frame_strip() {
    let s = strip(4, 1, &[PIXEL, PIXEL, PIXEL, PIXEL]);
    let edits = normal_edits_from_strip(&s, 2).unwrap();
    let at: Vec<(usize, u32)> = edits.iter().map(|e| (e.frame, e.x)).collect();
    assert_eq!(at, [(0, 0), (0, 1), (1, 0), (1, 1)]);
}

#[test]
fn zero_or_non_divisor_frame_width_is_invalid() {
    let s = strip(4, 1, &[PIXEL; 4]);
    assert_eq!(code(normal_edits_from_strip(&s, 0)), "E_INVALID_DOCUMENT");
    assert_eq!(code(normal_edits_from_strip(&s, 3)), "E_INVALID_DOCUMENT");
}

#[test]
fn normal_edits_for_rejects_wrong_size_empty_and_garbage() {
    let doc = Document::new(2, 1).unwrap();
    let png = |w, h, px: &[Rgba8]| encode_png(&strip(w, h, px)).unwrap();
    assert_eq!(
        code(normal_edits_for(&doc, &png(1, 1, &[PIXEL]))),
        "E_SIZE_MISMATCH"
    );
    let clear = Rgba8 {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };
    assert_eq!(
        code(normal_edits_for(&doc, &png(2, 1, &[clear, clear]))),
        "E_INVALID_DOCUMENT"
    );
    assert_eq!(code(normal_edits_for(&doc, b"not a png")), "E_PNG_DECODE");
    let ok = normal_edits_for(&doc, &png(2, 1, &[PIXEL, PIXEL])).unwrap();
    assert_eq!(ok.len(), 2);
}

#[test]
fn attach_moves_matching_normal_layer_and_keeps_unmatched_ones() {
    let mut doc = Document::new(2, 1).unwrap();
    for name in ["hero", "hero_normal", "ghost_normal", "hero_normal_normal"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    doc.layers[1].pixels = strip(
        2,
        1,
        &[
            Rgba8 {
                r: 0,
                g: 128,
                b: 255,
                a: 255,
            },
            PIXEL,
        ],
    );
    let attached = attach_normal_layers(&mut doc);
    assert_eq!(attached, ["hero"]);
    let names: Vec<&str> = doc.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["hero", "ghost_normal", "hero_normal_normal"]);
    let hero = &doc.layers[0];
    assert_eq!(hero.normals.as_deref(), Some("layers/hero_normal.png"));
    let authored = hero.normal_pixels.as_ref().unwrap();
    assert_eq!(authored.get(0, 0).unwrap().r, 1);
    doc.validate().unwrap();
}

#[test]
fn attach_leaves_a_base_that_already_has_normals_untouched() {
    let mut doc = Document::new(1, 1).unwrap();
    for name in ["hero", "hero_normal"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    doc.layers[0].normals = Some("layers/other.png".into());
    doc.layers[0].normal_pixels = Some(strip(1, 1, &[PIXEL]));
    assert!(attach_normal_layers(&mut doc).is_empty());
    assert_eq!(doc.layers.len(), 2);
    assert_eq!(doc.layers[0].normals.as_deref(), Some("layers/other.png"));
}
