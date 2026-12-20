use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::png::{decode_png, encode_png, png_document};
use png::{BitDepth, ColorType, Encoder};

/// Writes a PNG with an arbitrary colour type and depth, so no binary fixtures are committed.
fn raw_png(
    w: u32,
    h: u32,
    color: ColorType,
    depth: BitDepth,
    data: &[u8],
    palette: Option<(&[u8], &[u8])>,
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = Encoder::new(&mut out, w, h);
    enc.set_color(color);
    enc.set_depth(depth);
    if let Some((plte, trns)) = palette {
        enc.set_palette(plte.to_vec());
        enc.set_trns(trns.to_vec());
    }
    let mut writer = enc.write_header().unwrap();
    writer.write_image_data(data).unwrap();
    writer.finish().unwrap();
    out
}

fn sample() -> PixelBuffer {
    let bytes = (0..5 * 3 * 4).map(|i| (i * 17 % 256) as u8).collect();
    PixelBuffer::from_raw(5, 3, bytes).unwrap()
}

#[test]
fn round_trip_is_pixel_exact() {
    let img = sample();
    assert_eq!(decode_png(&encode_png(&img).unwrap()).unwrap(), img);
}

#[test]
fn our_encoding_is_a_fixed_point() {
    let once = encode_png(&sample()).unwrap();
    let twice = encode_png(&decode_png(&once).unwrap()).unwrap();
    assert_eq!(once, twice);
}

#[test]
fn decodes_every_colour_type_and_depth_to_rgba8() {
    let cases: [(Vec<u8>, [u8; 8]); 6] = [
        (
            raw_png(
                2,
                1,
                ColorType::Grayscale,
                BitDepth::Eight,
                &[10, 200],
                None,
            ),
            [10, 10, 10, 255, 200, 200, 200, 255],
        ),
        (
            raw_png(
                2,
                1,
                ColorType::GrayscaleAlpha,
                BitDepth::Eight,
                &[10, 0, 200, 99],
                None,
            ),
            [10, 10, 10, 0, 200, 200, 200, 99],
        ),
        (
            raw_png(
                2,
                1,
                ColorType::Rgb,
                BitDepth::Eight,
                &[1, 2, 3, 4, 5, 6],
                None,
            ),
            [1, 2, 3, 255, 4, 5, 6, 255],
        ),
        (
            raw_png(
                2,
                1,
                ColorType::Indexed,
                BitDepth::Eight,
                &[1, 0],
                Some((&[9, 9, 9, 7, 8, 9], &[0])),
            ),
            [7, 8, 9, 255, 9, 9, 9, 0],
        ),
        // 16-bit keeps the high byte: 0x1234 → 0x12.
        (
            raw_png(
                2,
                1,
                ColorType::Rgba,
                BitDepth::Sixteen,
                &[
                    0x12, 0x34, 0, 0, 0, 0, 0xff, 0xff, 0, 0, 0xab, 0xcd, 0, 0, 0x80, 0,
                ],
                None,
            ),
            [0x12, 0, 0, 0xff, 0, 0xab, 0, 0x80],
        ),
        // 1-bit grey scales to full range: 0b10 → white, black.
        (
            raw_png(
                2,
                1,
                ColorType::Grayscale,
                BitDepth::One,
                &[0b1000_0000],
                None,
            ),
            [255, 255, 255, 255, 0, 0, 0, 255],
        ),
    ];
    for (i, (file, want)) in cases.iter().enumerate() {
        assert_eq!(decode_png(file).unwrap().as_bytes(), want, "case {i}");
    }
}

#[test]
fn rejects_images_over_max_side() {
    let file = raw_png(
        16_385,
        1,
        ColorType::Grayscale,
        BitDepth::One,
        &[0; 2049],
        None,
    );
    assert_eq!(decode_png(&file).unwrap_err().code(), "E_IMAGE_TOO_LARGE");
}

#[test]
fn truncated_and_garbage_files_fail_without_panic() {
    let img = sample();
    let file = encode_png(&img).unwrap();
    for len in 0..file.len() {
        // A prefix that only lacks the IEND trailer still holds the whole image; it must decode exactly.
        match decode_png(&file[..len]) {
            Ok(got) => assert_eq!(got, img, "prefix {len}"),
            Err(e) => assert_eq!(e.code(), "E_PNG_DECODE", "prefix {len}"),
        }
    }
    assert!(decode_png(&file[..file.len() / 2]).is_err());
    assert_eq!(decode_png(b"not a png").unwrap_err().code(), "E_PNG_DECODE");
}

#[test]
fn empty_buffer_cannot_be_encoded() {
    assert_eq!(
        encode_png(&PixelBuffer::default()).unwrap_err().code(),
        "E_PNG_ENCODE"
    );
}

#[test]
fn png_document_is_one_image_layer_with_default_lights() {
    let mut img = PixelBuffer::new(3, 2).unwrap();
    img.set(
        1,
        1,
        kilnlight_core::color::Rgba8 {
            r: 9,
            g: 8,
            b: 7,
            a: 255,
        },
    )
    .unwrap();
    let doc = png_document(&encode_png(&img).unwrap()).unwrap();
    assert_eq!((doc.width, doc.height, doc.frames.len()), (3, 2, 1));
    assert_eq!(doc.layers.len(), 1);
    assert_eq!(
        (doc.layers[0].name.as_str(), doc.layers[0].source.as_str()),
        ("image", "layers/image.png")
    );
    assert_eq!(doc.layers[0].pixels, img);
    assert!(doc.palette.colors().is_empty());
    assert_eq!(doc.lights, kilnlight_core::lights::Lights::default());
    assert_eq!(
        png_document(b"not a png").unwrap_err().code(),
        "E_PNG_DECODE"
    );
}
