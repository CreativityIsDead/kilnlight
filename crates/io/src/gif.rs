use crate::error::{Error, Result};
use kilnlight_core::pixels::PixelBuffer;
use std::collections::{BTreeSet, HashMap};

/// Encodes equally sized frames as an endlessly looping GIF: same frames, same bytes. Every frame keeps its exact
/// colours in a table of its own, so it may hold at most 256 (`E_GIF`). A pixel is transparent when its alpha is 0
/// and solid otherwise. `delay_ms` is rounded down to hundredths of a second, the finest a GIF can hold.
///
/// ```
/// use kilnlight_core::pixels::PixelBuffer;
/// use kilnlight_io::gif::encode_gif;
/// let gif = encode_gif(&[PixelBuffer::new(2, 2).unwrap()], 100).unwrap();
/// assert!(gif.starts_with(b"GIF89a") && gif.ends_with(&[0x3b]));
/// ```
pub fn encode_gif(frames: &[PixelBuffer], delay_ms: u32) -> Result<Vec<u8>> {
    let bad = |m: &str| Error::Gif(m.into());
    let first = frames.first().ok_or_else(|| bad("there are no frames"))?;
    let (width, height) = (first.width(), first.height());
    if frames
        .iter()
        .any(|f| (f.width(), f.height()) != (width, height))
    {
        return Err(bad("the frames differ in size"));
    }
    let side = |v: u32| u16::try_from(v).map_err(|_| Error::ImageTooLarge { width, height });
    let size = [side(width)?.to_le_bytes(), side(height)?.to_le_bytes()].concat();
    let delay = u16::try_from(delay_ms / 10).map_err(|_| bad("a frame lasts over 655 s"))?;

    let mut out = b"GIF89a".to_vec();
    out.extend(&size);
    out.extend([0x70, 0, 0]);
    out.extend(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00");
    // Disposal says what happens before the next frame, the first one again included: with a hole anywhere,
    // clear after every frame, else old pixels show through.
    let holes = frames
        .iter()
        .any(|f| f.as_bytes().chunks_exact(4).any(|p| p[3] == 0));
    let disposal = if holes { 0x08 } else { 0x04 };
    for (i, frame) in frames.iter().enumerate() {
        // Transparent pixels share one entry, which sorts first.
        let keys = || {
            frame.as_bytes().chunks_exact(4).map(|p| match p[3] {
                0 => [0; 4],
                _ => [1, p[0], p[1], p[2]],
            })
        };
        let colors: Vec<[u8; 4]> = keys().collect::<BTreeSet<_>>().into_iter().collect();
        if colors.len() > 256 {
            return Err(bad(&format!(
                "frame {i} has {} colours (max 256)",
                colors.len()
            )));
        }
        let index: HashMap<[u8; 4], u8> =
            colors.iter().zip(0..=255).map(|(c, i)| (*c, i)).collect();
        let bits = colors.len().next_power_of_two().trailing_zeros().max(1) as u8;
        let transparent = u8::from(colors[0][0] == 0);
        out.extend([0x21, 0xf9, 4, disposal | transparent]);
        out.extend(delay.to_le_bytes());
        out.extend([0, 0, 0x2c, 0, 0, 0, 0]);
        out.extend(&size);
        out.push(0x80 | (bits - 1));
        for k in 0..1 << bits {
            out.extend(colors.get(k).map_or([0; 3], |c| [c[1], c[2], c[3]]));
        }
        let min = bits.max(2);
        out.push(min);
        for block in lzw(keys().map(|k| index[&k]), min).chunks(255) {
            out.push(block.len() as u8);
            out.extend(block);
        }
        out.push(0);
    }
    out.push(0x3b);
    Ok(out)
}

/// Variable-width LZW as GIF wants it: codes of `min + 1` to 12 bits, lowest bit first, table cleared when full.
fn lzw(pixels: impl Iterator<Item = u8>, min: u8) -> Vec<u8> {
    let (clear, end) = (1u16 << min, (1u16 << min) + 1);
    let (mut out, mut hold, mut held) = (Vec::new(), 0u32, 0u32);
    let mut put = |code: u16, width: u32| {
        hold |= u32::from(code) << held;
        held += width;
        while held >= 8 {
            out.push(hold as u8);
            hold >>= 8;
            held -= 8;
        }
    };
    let start = u32::from(min) + 1;
    let (mut width, mut next) = (start, end + 1);
    let mut table: HashMap<(u16, u8), u16> = HashMap::new();
    let mut run: Option<u16> = None;
    put(clear, width);
    for p in pixels {
        let Some(code) = run else {
            run = Some(p.into());
            continue;
        };
        if let Some(&longer) = table.get(&(code, p)) {
            run = Some(longer);
            continue;
        }
        put(code, width);
        run = Some(p.into());
        if next == 4096 {
            put(clear, width);
            table.clear();
            (width, next) = (start, end + 1);
        } else {
            table.insert((code, p), next);
            // The decoder is one entry behind, so the width grows one code later than the table.
            if next == 1 << width {
                width += 1;
            }
            next += 1;
        }
    }
    if let Some(code) = run {
        put(code, width);
        // The decoder adds an entry for that last code too.
        if next == 1 << width && width < 12 {
            width += 1;
        }
    }
    put(end, width);
    put(0, 7);
    out
}
