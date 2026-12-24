//! Ordered (Bayer) dither thresholds. Integer only.

use kilnlight_core::lights::Dither;

const BAYER2: [[u8; 2]; 2] = [[0, 2], [3, 1]];
const BAYER4: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Rank 0..64 of pixel `(x, y)` in the 8 by 8 matrix, for gradients that should show no steps.
///
/// ```
/// use kilnlight_light::dither::rank8;
/// let mut ranks: Vec<u8> = (0..64).map(|i| rank8(i % 8, i / 8)).collect();
/// ranks.sort_unstable();
/// assert_eq!(ranks, (0..64).collect::<Vec<u8>>());
/// ```
pub fn rank8(x: u32, y: u32) -> u8 {
    (0..3).fold(0, |rank, bit| {
        let (a, b) = ((x >> bit & 1) as u8, (y >> bit & 1) as u8);
        rank * 4 + ((a ^ b) * 2 + b)
    })
}

/// Threshold in -127..=127 for pixel `(x, y)`, centred on 0 (the thresholds of one matrix sum to 0);
/// 0 for `Dither::None`. `x` and `y` are frame-local, so a frame's pattern does not depend on its place in the strip.
///
/// ```
/// use kilnlight_core::lights::Dither;
/// use kilnlight_light::dither::threshold;
/// assert_eq!(threshold(Dither::None, 3, 5), 0);
/// assert_eq!(threshold(Dither::Bayer2, 0, 0), -95);
/// ```
pub fn threshold(mode: Dither, x: u32, y: u32) -> i32 {
    let (rank, cells) = match mode {
        Dither::None => return 0,
        Dither::Bayer2 => (i32::from(BAYER2[(y % 2) as usize][(x % 2) as usize]), 4),
        Dither::Bayer4 => (i32::from(BAYER4[(y % 4) as usize][(x % 4) as usize]), 16),
    };
    // `/` truncates toward zero, so the value set is symmetric about 0.
    (2 * rank + 1 - cells) * 127 / cells
}
