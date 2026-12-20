//! Reader for `.ase` / `.aseprite` files, written from the public file-format specification.

use crate::error::{Error, Result};
use crate::normals::attach_normal_layers;
use crate::paths::{file_stems, unique};
use crate::png::MAX_SIDE;
use flate2::read::ZlibDecoder;
use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Direction, Document, Frame, Layer, Tag};
use kilnlight_core::error::Error as CoreError;
use kilnlight_core::palette::{MAX_COLORS, Palette};
use kilnlight_core::pixels::PixelBuffer;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::io::Read;

/// Most frames accepted in one file.
pub const MAX_FRAMES: usize = 4096;
/// Most pixel bytes all imported layer strips may use together (1 GiB, the PNG decoder's limit).
pub const MAX_IMPORT_BYTES: usize = 1 << 30;

const HEADER_LEN: usize = 128;
const FRAME_HEADER_LEN: usize = 16;
const CHUNK_OLD_PALETTE: u16 = 0x0004;
const CHUNK_OLD_PALETTE_6BIT: u16 = 0x0011;
const CHUNK_LAYER: u16 = 0x2004;
const CHUNK_CEL: u16 = 0x2005;
const CHUNK_TAGS: u16 = 0x2018;
const CHUNK_PALETTE: u16 = 0x2019;
const FLAG_LAYER_OPACITY_VALID: u32 = 1;
const FLAG_GROUP_OPACITY_BLEND_VALID: u32 = 2;
const LAYER_VISIBLE: u16 = 1;
const LAYER_BACKGROUND: u16 = 8;

/// Parses an Aseprite file into a validated document: layers (bottom to top), frames, tags and palette, with each
/// layer's cels painted into its horizontal strip. Layer `source` paths are `layers/<safe name>.png`, ready for
/// [`crate::project::save_project`]. Malformed input fails with `E_ASE_FORMAT` and the byte offset, never a panic.
///
/// ```
/// use kilnlight_io::aseprite::read_aseprite;
/// assert_eq!(read_aseprite(b"not an aseprite file").unwrap_err().code(), "E_ASE_FORMAT");
/// ```
pub fn read_aseprite(bytes: &[u8]) -> Result<Document> {
    read_aseprite_with(bytes, &AseOptions::default())
}

/// Import switches. `Default` reproduces v1.0 behaviour exactly.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AseOptions {
    /// Attach `<name>_normal` layers to layer `<name>` as authored normals (see
    /// [`crate::normals::attach_normal_layers`]).
    pub auto_normal_layers: bool,
}

/// [`read_aseprite`] with import switches.
///
/// ```
/// use kilnlight_io::aseprite::{read_aseprite_with, AseOptions};
/// let opts = AseOptions { auto_normal_layers: true };
/// assert_eq!(read_aseprite_with(b"nope", &opts).unwrap_err().code(), "E_ASE_FORMAT");
/// ```
pub fn read_aseprite_with(bytes: &[u8], opts: &AseOptions) -> Result<Document> {
    let mut b = Bytes::new(bytes);
    let header = Header::read(&mut b)?;
    let chunks = split_chunks(&mut b, header.frames)?;

    let (layers, palette, tags) = read_metadata(&chunks, &header)?;
    let mut doc = Document::new(header.width, header.height)?;
    doc.frames = chunks.iter().map(|f| Frame { duration_ms: f.0 }).collect();
    doc.palette = Palette::new(palette)?;
    doc.tags = tags;

    let strip_w = doc.strip_width();
    if strip_w > MAX_SIDE {
        return Err(Error::ImageTooLarge {
            width: strip_w,
            height: header.height,
        });
    }
    let strip_bytes = strip_w as usize * header.height as usize * 4;
    let image_layers = layers.iter().filter(|l| l.image).count();
    if image_layers.saturating_mul(strip_bytes) > MAX_IMPORT_BYTES {
        return Err(Error::AseUnsupported(format!(
            "{image_layers} layers of {strip_w} x {} px need more than 1 GiB",
            header.height
        )));
    }
    let mut strips: Vec<Option<Vec<u8>>> = layers
        .iter()
        .map(|l| l.image.then(|| vec![0; strip_bytes]))
        .collect();
    let canvas = Canvas {
        width: header.width as usize,
        height: header.height as usize,
        strip_w: strip_w as usize,
    };
    for (frame, (_, frame_chunks)) in chunks.iter().enumerate() {
        for (kind, body) in frame_chunks {
            if *kind == CHUNK_CEL {
                paint_cel(
                    &mut body.clone(),
                    frame,
                    &canvas,
                    &header,
                    &layers,
                    &doc.palette,
                    &mut strips,
                )?;
            }
        }
    }

    let bases: Vec<&str> = layers
        .iter()
        .filter(|l| l.image)
        .map(|l| {
            if l.name.is_empty() {
                "layer"
            } else {
                l.name.as_str()
            }
        })
        .collect();
    let stems = file_stems(&bases);
    let mut names = BTreeSet::new();
    let images = layers
        .iter()
        .zip(strips)
        .filter_map(|(info, s)| Some((info, s?)));
    for (((info, strip), base), stem) in images.zip(&bases).zip(stems) {
        let mut extra = Map::new();
        if info.blend_mode != 0 {
            extra.insert("aseprite_blend_mode".into(), Value::from(info.blend_mode));
        }
        doc.layers.push(Layer {
            visible: info.visible,
            opacity: info.opacity,
            extra,
            ..Layer::new(
                unique(base, &mut names),
                format!("layers/{stem}.png"),
                PixelBuffer::from_raw(strip_w, header.height, strip)?,
            )
        });
    }
    if opts.auto_normal_layers {
        attach_normal_layers(&mut doc);
    }
    doc.validate()?;
    Ok(doc)
}

/// Bounds-checked little-endian cursor; failures report the absolute byte offset.
#[derive(Clone)]
struct Bytes<'a> {
    data: &'a [u8],
    pos: usize,
    base: usize,
}

impl<'a> Bytes<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bytes {
            data,
            pos: 0,
            base: 0,
        }
    }

    fn fail<T>(&self, reason: impl Into<String>) -> Result<T> {
        Err(Error::AseFormat {
            offset: self.base + self.pos,
            reason: reason.into(),
        })
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        match self.data.get(self.pos..self.pos.saturating_add(n)) {
            Some(s) => {
                self.pos += n;
                Ok(s)
            }
            _ => self.fail(format!("needs {n} more bytes, file ends first")),
        }
    }

    /// A sub-cursor over the next `n` bytes, keeping absolute offsets.
    fn sub(&mut self, n: usize) -> Result<Bytes<'a>> {
        let base = self.base + self.pos;
        Ok(Bytes {
            data: self.take(n)?,
            pos: 0,
            base,
        })
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(
            self.take(2)?.try_into().expect("2 bytes"),
        ))
    }

    fn i16(&mut self) -> Result<i16> {
        Ok(self.u16()? as i16)
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }

    fn string(&mut self) -> Result<String> {
        let len = self.u16()? as usize;
        let at = self.pos;
        let raw = self.take(len)?;
        String::from_utf8(raw.to_vec()).or_else(|_| {
            self.pos = at;
            self.fail("string is not UTF-8")
        })
    }
}

struct Header {
    frames: usize,
    width: u32,
    height: u32,
    /// Bytes per pixel: 4 (RGBA), 2 (grey + alpha) or 1 (indexed).
    bpp: usize,
    flags: u32,
    transparent_index: u8,
}

impl Header {
    fn read(b: &mut Bytes) -> Result<Header> {
        let mut h = b.sub(HEADER_LEN)?;
        h.u32()?; // file size: the frame sizes are checked instead
        if h.u16()? != 0xA5E0 {
            h.pos -= 2;
            return h.fail("not an Aseprite file (magic 0xA5E0 missing)");
        }
        let frames = h.u16()? as usize;
        if !(1..=MAX_FRAMES).contains(&frames) {
            h.pos -= 2;
            return h.fail(format!("{frames} frames (allowed 1 to {MAX_FRAMES})"));
        }
        let width = h.u16()? as u32;
        let height = h.u16()? as u32;
        let bpp = match h.u16()? {
            32 => 4,
            16 => 2,
            8 => 1,
            d => {
                h.pos -= 2;
                return h.fail(format!("colour depth {d} is not 8, 16 or 32"));
            }
        };
        let flags = h.u32()?;
        h.take(10)?; // speed (deprecated), two reserved DWORDs
        let transparent_index = h.u8()?;
        if width > MAX_SIDE || height > MAX_SIDE {
            return Err(Error::ImageTooLarge { width, height });
        }
        Ok(Header {
            frames,
            width,
            height,
            bpp,
            flags,
            transparent_index,
        })
    }
}

/// Per frame: its duration and its `(chunk type, body)` list.
type Chunks<'a> = Vec<(u32, Vec<(u16, Bytes<'a>)>)>;

fn split_chunks<'a>(b: &mut Bytes<'a>, frames: usize) -> Result<Chunks<'a>> {
    (0..frames)
        .map(|_| {
            let size = b.u32()? as usize;
            if size < FRAME_HEADER_LEN {
                b.pos -= 4;
                return b.fail(format!("frame size {size} is below {FRAME_HEADER_LEN}"));
            }
            let mut f = b.sub(size - 4)?;
            if f.u16()? != 0xF1FA {
                f.pos -= 2;
                return f.fail("frame magic 0xF1FA missing");
            }
            f.u16()?; // old chunk count: chunks are read until the frame ends instead
            let duration = f.u16()? as u32;
            f.take(6)?; // reserved, new chunk count
            let mut chunks = Vec::new();
            while f.pos < f.data.len() {
                let size = f.u32()? as usize;
                if size < 6 {
                    f.pos -= 4;
                    return f.fail(format!("chunk size {size} is below 6"));
                }
                let kind = f.u16()?;
                chunks.push((kind, f.sub(size - 6)?));
            }
            Ok((duration, chunks))
        })
        .collect()
}

struct LayerInfo {
    name: String,
    /// Image layer (gets a strip); groups do not.
    image: bool,
    background: bool,
    /// Own flag and every ancestor group's.
    visible: bool,
    opacity: u8,
    blend_mode: u16,
}

/// Layers, palette and tags from frame 0.
// shortcut: palette chunks in later frames (per-frame palettes) are ignored; read them if fixtures need it.
fn read_metadata(
    chunks: &Chunks,
    header: &Header,
) -> Result<(Vec<LayerInfo>, Vec<Rgba8>, Vec<Tag>)> {
    let first = &chunks[0].1;
    let mut layers = Vec::new();
    let mut groups: Vec<bool> = Vec::new(); // visibility of the open group at each child level
    let mut tags = Vec::new();
    let mut palette = Vec::new();
    let has_new_palette = first.iter().any(|(k, _)| *k == CHUNK_PALETTE);
    for (kind, body) in first {
        let b = &mut body.clone();
        match *kind {
            CHUNK_LAYER => {
                let flags = b.u16()?;
                let kind = b.u16()?;
                let level = b.u16()? as usize;
                b.take(4)?; // default width and height, ignored by the spec
                let blend_mode = b.u16()?;
                let opacity = b.u8()?;
                b.take(3)?;
                let name = b.string()?;
                if level > groups.len() {
                    return b.fail(format!("layer {name:?} is nested under a missing group"));
                }
                groups.truncate(level);
                let visible = flags & LAYER_VISIBLE != 0 && groups.iter().all(|&v| v);
                match kind {
                    0 => layers.push(LayerInfo {
                        name,
                        image: true,
                        background: flags & LAYER_BACKGROUND != 0,
                        visible,
                        opacity: if header.flags & FLAG_LAYER_OPACITY_VALID != 0 {
                            opacity
                        } else {
                            255
                        },
                        blend_mode,
                    }),
                    1 => {
                        if header.flags & FLAG_GROUP_OPACITY_BLEND_VALID != 0
                            && (opacity != 255 || blend_mode != 0)
                        {
                            return Err(Error::AseUnsupported(format!(
                                "group layer {name:?} has non-default opacity or blend mode; reset the group to 100% Normal"
                            )));
                        }
                        groups.push(visible);
                        layers.push(LayerInfo {
                            name,
                            image: false,
                            background: false,
                            visible,
                            opacity: 255,
                            blend_mode: 0,
                        });
                    }
                    2 => return Err(Error::AseUnsupported(format!("tilemap layer {name:?}"))),
                    k => return b.fail(format!("unknown layer type {k}")),
                }
            }
            CHUNK_PALETTE => {
                let size = b.u32()? as usize;
                let first = b.u32()? as usize;
                let last = b.u32()? as usize;
                b.take(8)?;
                if size > MAX_COLORS {
                    return Err(CoreError::PaletteTooLarge(size).into());
                }
                if first > last || last >= size {
                    return b.fail(format!(
                        "palette range {first}..={last} is outside size {size}"
                    ));
                }
                palette.resize(size, Rgba8::TRANSPARENT);
                for slot in &mut palette[first..=last] {
                    let entry_flags = b.u16()?;
                    let c = b.take(4)?;
                    *slot = Rgba8 {
                        r: c[0],
                        g: c[1],
                        b: c[2],
                        a: c[3],
                    };
                    if entry_flags & 1 != 0 {
                        b.string()?; // colour name: not kept in v1
                    }
                }
            }
            CHUNK_OLD_PALETTE | CHUNK_OLD_PALETTE_6BIT if !has_new_palette => {
                let scale = |v: u8| {
                    if *kind == CHUNK_OLD_PALETTE_6BIT {
                        ((v.min(63) as u32 * 255 + 31) / 63) as u8
                    } else {
                        v
                    }
                };
                let mut index = 0;
                for _ in 0..b.u16()? {
                    index += b.u8()? as usize;
                    let count = match b.u8()? {
                        0 => 256,
                        n => n as usize,
                    };
                    if index + count > MAX_COLORS {
                        return b.fail("old palette packet runs past 256 colours");
                    }
                    if palette.len() < index + count {
                        palette.resize(index + count, Rgba8::TRANSPARENT);
                    }
                    for slot in &mut palette[index..index + count] {
                        let c = b.take(3)?;
                        *slot = Rgba8 {
                            r: scale(c[0]),
                            g: scale(c[1]),
                            b: scale(c[2]),
                            a: 255,
                        };
                    }
                    index += count;
                }
            }
            CHUNK_TAGS => {
                let count = b.u16()?;
                b.take(8)?;
                for _ in 0..count {
                    let from = b.u16()? as usize;
                    let to = b.u16()? as usize;
                    let direction = match b.u8()? {
                        0 => Direction::Forward,
                        1 => Direction::Reverse,
                        2 => Direction::PingPong,
                        3 => Direction::PingPongReverse,
                        d => {
                            b.pos -= 1;
                            return b.fail(format!("unknown loop direction {d}"));
                        }
                    };
                    let repeat = b.u16()?;
                    b.take(10)?; // reserved, deprecated colour, extra byte
                    let name = b.string()?;
                    tags.push(Tag {
                        name,
                        from,
                        to,
                        direction,
                        repeat,
                    });
                }
            }
            _ => {} // every other chunk type is skipped in v1
        }
    }
    Ok((layers, palette, tags))
}

struct Canvas {
    width: usize,
    height: usize,
    strip_w: usize,
}

/// Decodes one cel chunk and copies it into its layer's strip at frame `frame`, clipped to the frame.
fn paint_cel(
    b: &mut Bytes,
    frame: usize,
    canvas: &Canvas,
    header: &Header,
    layers: &[LayerInfo],
    palette: &Palette,
    strips: &mut [Option<Vec<u8>>],
) -> Result<()> {
    let layer = b.u16()? as usize;
    let x = b.i16()? as isize;
    let y = b.i16()? as isize;
    let opacity = b.u8()? as u32;
    let cel_type = b.u16()?;
    b.take(7)?; // z-index (ordering stays layer order in v1), reserved
    let Some(info) = layers.get(layer) else {
        return b.fail(format!(
            "cel names layer {layer}, file has {}",
            layers.len()
        ));
    };
    let Some(strip) = strips[layer].as_mut() else {
        return Ok(()); // cel on a group layer: nothing to paint
    };
    let row = canvas.strip_w * 4;
    let (w, h, raw) = match cel_type {
        1 => {
            let source = b.u16()? as usize;
            if source >= frame {
                return b.fail(format!("cel links to frame {source}, not an earlier one"));
            }
            // A layer has one cel per frame, so the earlier frame's area is exactly the linked cel.
            let (from, to) = (source * canvas.width * 4, frame * canvas.width * 4);
            for y in 0..canvas.height {
                strip.copy_within(
                    y * row + from..y * row + from + canvas.width * 4,
                    y * row + to,
                );
            }
            return Ok(());
        }
        0 | 2 => {
            let w = b.u16()? as usize;
            let h = b.u16()? as usize;
            if w as u32 > MAX_SIDE || h as u32 > MAX_SIDE {
                return Err(Error::ImageTooLarge {
                    width: w as u32,
                    height: h as u32,
                });
            }
            let len = w * h * header.bpp;
            if len >= MAX_IMPORT_BYTES {
                return Err(Error::AseUnsupported(format!(
                    "cel at byte {} needs {len} decoded bytes (limit: less than {MAX_IMPORT_BYTES})",
                    b.base + b.pos
                )));
            }
            let raw = if cel_type == 0 {
                b.take(len)?.to_vec()
            } else {
                inflate(b, len)?
            };
            (w, h, raw)
        }
        t => return b.fail(format!("unsupported cel type {t}")),
    };
    let transparent = (header.bpp == 1 && !info.background).then_some(header.transparent_index);
    // Only the part of the cel inside the frame: an empty range when the cel lies fully outside.
    let visible = |at: isize, len: usize, side: usize| {
        (-at).clamp(0, len as isize) as usize..(side as isize - at).clamp(0, len as isize) as usize
    };
    for cy in visible(y, h, canvas.height) {
        let ty = (y + cy as isize) as usize;
        for cx in visible(x, w, canvas.width) {
            let tx = (x + cx as isize) as usize;
            let p = &raw[(cy * w + cx) * header.bpp..][..header.bpp];
            let c = match p {
                [r, g, b, a] => Rgba8 {
                    r: *r,
                    g: *g,
                    b: *b,
                    a: *a,
                },
                [v, a] => Rgba8 {
                    r: *v,
                    g: *v,
                    b: *v,
                    a: *a,
                },
                [i] if Some(*i) == transparent => Rgba8::TRANSPARENT,
                // An index past the palette end has no colour; it stays transparent.
                [i] => palette
                    .colors()
                    .get(*i as usize)
                    .copied()
                    .unwrap_or(Rgba8::TRANSPARENT),
                _ => unreachable!("bpp is 1, 2 or 4"),
            };
            let a = ((c.a as u32 * opacity + 127) / 255) as u8;
            let at = ty * row + (frame * canvas.width + tx) * 4;
            strip[at..at + 4].copy_from_slice(&[c.r, c.g, c.b, a]);
        }
    }
    Ok(())
}

/// Inflates the rest of `b`; the output must be exactly `expected` bytes. Reads at most `expected + 1` bytes, so
/// a small file cannot make the decoder allocate more than the cel's declared size.
fn inflate(b: &mut Bytes, expected: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let rest = b.take(b.data.len() - b.pos)?;
    let read = ZlibDecoder::new(rest)
        .take(expected as u64 + 1)
        .read_to_end(&mut out);
    match read {
        Ok(n) if n == expected => Ok(out),
        Ok(n) => b.fail(format!("cel inflates to {n} bytes, expected {expected}")),
        Err(e) => b.fail(format!("cel data is not valid zlib: {e}")),
    }
}
