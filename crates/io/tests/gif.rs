use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::gif::encode_gif;

/// A small GIF reader for this encoder's output: the RGBA pixels of every frame.
fn decode(gif: &[u8]) -> Vec<Vec<u8>> {
    let word = |at: usize| usize::from(u16::from_le_bytes([gif[at], gif[at + 1]]));
    let size = word(6) * word(8);
    let (mut at, mut frames) = (13 + 19, Vec::new());
    while gif[at] != 0x3b {
        assert_eq!(gif[at..at + 3], [0x21, 0xf9, 4]);
        let holes = gif[at + 3] & 1 == 1;
        at += 8;
        assert_eq!(gif[at], 0x2c);
        let bits = (gif[at + 9] & 7) + 1;
        at += 10;
        let table = &gif[at..at + 3 * (1 << bits)];
        at += table.len();
        let min = u32::from(gif[at]);
        at += 1;
        let mut data: Vec<u8> = Vec::new();
        while gif[at] != 0 {
            let len = usize::from(gif[at]);
            data.extend(&gif[at + 1..=at + len]);
            at += len + 1;
        }
        at += 1;
        let (clear, mut pos, mut width) = (1usize << min, 0, min + 1);
        let mut words: Vec<Vec<u8>> = Vec::new();
        let (mut last, mut out): (Option<Vec<u8>>, Vec<u8>) = (None, Vec::new());
        loop {
            let code = (0..width as usize)
                .map(|b| usize::from(data[(pos + b) / 8] >> ((pos + b) % 8) & 1) << b)
                .sum::<usize>();
            pos += width as usize;
            if code == clear {
                words = (0..clear + 2).map(|c| vec![c as u8]).collect();
                (width, last) = (min + 1, None);
                continue;
            }
            if code == clear + 1 {
                break;
            }
            let word = match (&last, words.get(code)) {
                (_, Some(w)) => w.clone(),
                (Some(l), None) if code == words.len() => [&l[..], &l[..1]].concat(),
                _ => panic!("code {code} is not in the table"),
            };
            if let Some(l) = last.filter(|_| words.len() < 4096) {
                words.push([&l[..], &word[..1]].concat());
                if words.len() == 1 << width && width < 12 {
                    width += 1;
                }
            }
            out.extend(&word);
            last = Some(word);
        }
        assert_eq!(out.len(), size);
        frames.push(
            out.iter()
                .flat_map(|&i| match i {
                    0 if holes => [0; 4],
                    _ => [
                        table[usize::from(i) * 3],
                        table[usize::from(i) * 3 + 1],
                        table[usize::from(i) * 3 + 2],
                        255,
                    ],
                })
                .collect(),
        );
    }
    frames
}

/// `colors` colours in no order a table could guess, with a hole wherever `hole` says.
fn noise(side: u32, colors: u32, hole: impl Fn(u32) -> bool) -> PixelBuffer {
    let mut seed = 7u32;
    let data = (0..side * side).flat_map(|i| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let c = (seed >> 16) % colors;
        if hole(i) {
            [0; 4]
        } else {
            [c as u8, 200, (c / 7) as u8, 255]
        }
    });
    PixelBuffer::from_raw(side, side, data.collect()).unwrap()
}

#[test]
fn every_frame_comes_back_exactly() {
    // 1 to 256 colours, a table that fills up and is cleared, and frames that end at every code width.
    for (side, colors) in [(1, 1), (9, 2), (40, 3), (64, 17), (200, 256)] {
        let frames = [
            noise(side, colors, |_| false),
            noise(side, colors, |i| colors < 256 && i % 5 == 0),
        ];
        let gif = encode_gif(&frames, 80).unwrap();
        assert_eq!(
            decode(&gif),
            frames
                .iter()
                .map(|f| f.as_bytes().to_vec())
                .collect::<Vec<_>>()
        );
    }
    for side in 1..80 {
        let frame = noise(side, 4, |_| false);
        assert_eq!(
            decode(&encode_gif(std::slice::from_ref(&frame), 80).unwrap())[0],
            frame.as_bytes()
        );
    }
}

#[test]
fn a_hole_in_any_frame_clears_after_every_frame() {
    let flags = |frames: &[PixelBuffer]| -> Vec<u8> {
        let gif = encode_gif(frames, 80).unwrap();
        gif.windows(4)
            .filter(|w| w[..3] == [0x21, 0xf9, 4])
            .map(|w| w[3])
            .collect()
    };
    let solid = noise(4, 2, |_| false);
    let holed = noise(4, 2, |i| i == 0);
    assert_eq!(flags(&[solid.clone(), holed]), [0x08, 0x09]);
    assert_eq!(flags(&[solid.clone(), solid]), [0x04, 0x04]);
}

#[test]
fn what_a_gif_cannot_hold_is_refused() {
    let many = (0..300u32)
        .flat_map(|i| [i as u8, (i >> 8) as u8, 0, 255])
        .collect();
    let many = PixelBuffer::from_raw(300, 1, many).unwrap();
    let one = PixelBuffer::new(1, 1).unwrap();
    for frames in [vec![], vec![many.clone()], vec![many, one]] {
        assert_eq!(encode_gif(&frames, 80).unwrap_err().code(), "E_GIF");
    }
}
