use crate::error::{Error, Result};
use ::png::{BitDepth, ColorType, Compression, Decoder, Encoder, Filter, Limits, Transformations};
use kilnlight_core::document::{Document, Layer};
use kilnlight_core::pixels::PixelBuffer;
use std::io::Cursor;

/// Largest accepted width or height, in pixels.
pub const MAX_SIDE: u32 = 16_384;

/// Decodes any PNG (grey, grey+alpha, RGB, RGBA, indexed with tRNS; 1–16 bit) to straight-alpha RGBA8.
/// Only the first frame of an animated PNG is read. Colour profiles are ignored (pixels are sRGB bytes).
pub fn decode_png(bytes: &[u8]) -> Result<PixelBuffer> {
    let bad = |e: ::png::DecodingError| Error::PngDecode(e.to_string());
    let limits = Limits {
        bytes: (MAX_SIDE as usize).pow(2) * 4,
    };
    let mut decoder = Decoder::new_with_limits(Cursor::new(bytes), limits);
    decoder.set_transformations(Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(bad)?;
    let (width, height) = (reader.info().width, reader.info().height);
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(Error::ImageTooLarge { width, height });
    }
    let size = reader
        .output_buffer_size()
        .ok_or(Error::ImageTooLarge { width, height })?;
    let mut buf = vec![0; size];
    let frame = reader.next_frame(&mut buf).map_err(bad)?;
    buf.truncate(frame.buffer_size());
    let rgba = match frame.color_type {
        ColorType::Rgba => buf,
        ColorType::Rgb => buf
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        ColorType::GrayscaleAlpha => buf
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        ColorType::Grayscale => buf.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        // normalize_to_color8 expands palettes, so this only fires on a decoder bug.
        ColorType::Indexed => return Err(Error::PngDecode("palette was not expanded".into())),
    };
    Ok(PixelBuffer::from_raw(frame.width, frame.height, rgba)?)
}

/// Encodes 8-bit RGBA with fixed settings and no ancillary chunks: same pixels → same bytes
/// for a given `png` version (pinned by `Cargo.lock`, ADR 0004).
///
/// ```
/// use kilnlight_core::{color::Rgba8, pixels::PixelBuffer};
/// use kilnlight_io::png::{decode_png, encode_png};
/// let mut img = PixelBuffer::new(2, 1).unwrap();
/// img.set(0, 0, Rgba8 { r: 255, g: 0, b: 0, a: 128 }).unwrap();
/// let bytes = encode_png(&img).unwrap();
/// assert_eq!(decode_png(&bytes).unwrap(), img);
/// ```
pub fn encode_png(img: &PixelBuffer) -> Result<Vec<u8>> {
    let bad = |e: ::png::EncodingError| Error::PngEncode(e.to_string());
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, img.width(), img.height());
    encoder.set_color(ColorType::Rgba);
    encoder.set_depth(BitDepth::Eight);
    encoder.set_compression(Compression::Balanced);
    encoder.set_filter(Filter::Adaptive);
    let mut writer = encoder.write_header().map_err(bad)?;
    writer.write_image_data(img.as_bytes()).map_err(bad)?;
    writer.finish().map_err(bad)?;
    Ok(out)
}

/// A one-frame document whose single visible layer `image` (`layers/image.png`) holds the decoded PNG; empty
/// palette and default lights. Shared by `kilnlight import-png` and the browser viewer.
///
/// ```
/// use kilnlight_core::pixels::PixelBuffer;
/// use kilnlight_io::png::{encode_png, png_document};
/// let doc = png_document(&encode_png(&PixelBuffer::new(3, 2).unwrap()).unwrap()).unwrap();
/// assert_eq!((doc.width, doc.height, doc.layers[0].name.as_str()), (3, 2, "image"));
/// ```
pub fn png_document(bytes: &[u8]) -> Result<Document> {
    let pixels = decode_png(bytes)?;
    let mut doc = Document::new(pixels.width(), pixels.height())?;
    doc.layers.push(Layer::new(
        "image".into(),
        "layers/image.png".into(),
        pixels,
    ));
    doc.validate()?;
    Ok(doc)
}
