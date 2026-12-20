//! Integer-only OKLab (Q16). Deterministic on every platform; no floats anywhere.

use kilnlight_core::{color::Rgba8, palette::Palette};

/// Q16 OKLab: `l` is 0..=65535 for black..white, `a` and `b` are signed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Oklab {
    pub l: i32,
    pub a: i32,
    pub b: i32,
}

/// Linear-light to LMS, Q16.
const M1: [[i64; 3]; 3] = [
    [27015, 35149, 3372],
    [13887, 44610, 7038],
    [5787, 18463, 41286],
];
/// Cube-rooted LMS to Lab, Q16.
const M2: [[i64; 3]; 3] = [
    [13792, 52011, -267],
    [129630, -159160, 29530],
    [1698, 51300, -52997],
];

/// Converts an sRGB colour (alpha ignored) to Q16 OKLab.
///
/// ```
/// use kilnlight_core::color::Rgba8;
/// use kilnlight_light::color_oklab::srgb_to_oklab;
/// let white = srgb_to_oklab(Rgba8 { r: 255, g: 255, b: 255, a: 255 });
/// assert_eq!((white.l, white.a, white.b), (65535, 0, 1));
/// ```
pub fn srgb_to_oklab(c: Rgba8) -> Oklab {
    let lin = [c.r, c.g, c.b].map(|v| i64::from(LINEAR_Q16[usize::from(v)]));
    let mix = |m: &[i64; 3], v: &[i64; 3]| (m[0] * v[0] + m[1] * v[1] + m[2] * v[2] + 32768) >> 16;
    let lms = M1.map(|row| mix(&row, &lin));
    // Cube root in Q16: cbrt(v / 2^16) * 2^16 = cbrt(v << 32).
    let root = lms.map(|v| i64::from(icbrt((v.max(0) as u64) << 32)));
    let [l, a, b] = M2.map(|row| mix(&row, &root) as i32);
    Oklab { l, a, b }
}

/// Squared distance in Q16 OKLab space.
pub fn distance_sq(p: Oklab, q: Oklab) -> u64 {
    let d = |a: i32, b: i32| {
        let x = i64::from(a) - i64::from(b);
        (x * x) as u64
    };
    d(p.l, q.l) + d(p.a, q.a) + d(p.b, q.b)
}

/// A palette converted to OKLab once, so a render converts each palette colour a single time.
pub struct LabPalette {
    entries: Vec<(u8, Oklab)>,
}

impl LabPalette {
    /// Fully transparent entries are left out.
    pub fn new(palette: &Palette) -> LabPalette {
        let entries = palette
            .colors()
            .iter()
            .enumerate()
            .filter(|(_, c)| c.a != 0)
            // At most 256 entries, so the index fits in u8.
            .map(|(i, c)| (i as u8, srgb_to_oklab(*c)))
            .collect();
        LabPalette { entries }
    }

    /// Index of the nearest entry; ties go to the lowest index; `None` if no opaque entry exists.
    pub fn nearest(&self, c: Rgba8) -> Option<u8> {
        let t = srgb_to_oklab(c);
        self.entries
            .iter()
            .min_by_key(|(i, lab)| (distance_sq(*lab, t), *i))
            .map(|(i, _)| *i)
    }
}

/// One-shot form of [`LabPalette::nearest`].
///
/// ```
/// use kilnlight_core::{color::Rgba8, palette::Palette};
/// use kilnlight_light::color_oklab::nearest_oklab;
/// let p = Palette::new(vec![Rgba8::parse_hex("#000000").unwrap(), Rgba8::parse_hex("#ffffff").unwrap()]).unwrap();
/// assert_eq!(nearest_oklab(&p, Rgba8::parse_hex("#eeeeee").unwrap()), Some(1));
/// ```
pub fn nearest_oklab(palette: &Palette, c: Rgba8) -> Option<u8> {
    LabPalette::new(palette).nearest(c)
}

/// Floor cube root of `v` for `v < 2^51`.
fn icbrt(v: u64) -> u32 {
    let (mut lo, mut hi) = (0u64, 1u64 << 17);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if mid * mid * mid <= v {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo as u32
}

/// `round(linear(i / 255) * 65535)` for the sRGB transfer function; generated once offline.
const LINEAR_Q16: [u16; 256] = [
    0, 20, 40, 60, 80, 99, 119, 139, 159, 179, 199, 219, 241, 264, 288, 313, 340, 367, 396, 427,
    458, 491, 526, 562, 599, 637, 677, 718, 761, 805, 851, 898, 947, 997, 1048, 1101, 1156, 1212,
    1270, 1330, 1391, 1453, 1517, 1583, 1651, 1720, 1790, 1863, 1937, 2013, 2090, 2170, 2250, 2333,
    2418, 2504, 2592, 2681, 2773, 2866, 2961, 3058, 3157, 3258, 3360, 3464, 3570, 3678, 3788, 3900,
    4014, 4129, 4247, 4366, 4488, 4611, 4736, 4864, 4993, 5124, 5257, 5392, 5530, 5669, 5810, 5953,
    6099, 6246, 6395, 6547, 6700, 6856, 7014, 7174, 7335, 7500, 7666, 7834, 8004, 8177, 8352, 8528,
    8708, 8889, 9072, 9258, 9445, 9635, 9828, 10022, 10219, 10417, 10619, 10822, 11028, 11235,
    11446, 11658, 11873, 12090, 12309, 12530, 12754, 12980, 13209, 13440, 13673, 13909, 14146,
    14387, 14629, 14874, 15122, 15371, 15623, 15878, 16135, 16394, 16656, 16920, 17187, 17456,
    17727, 18001, 18277, 18556, 18837, 19121, 19407, 19696, 19987, 20281, 20577, 20876, 21177,
    21481, 21787, 22096, 22407, 22721, 23038, 23357, 23678, 24002, 24329, 24658, 24990, 25325,
    25662, 26001, 26344, 26688, 27036, 27386, 27739, 28094, 28452, 28813, 29176, 29542, 29911,
    30282, 30656, 31033, 31412, 31794, 32179, 32567, 32957, 33350, 33745, 34143, 34544, 34948,
    35355, 35764, 36176, 36591, 37008, 37429, 37852, 38278, 38706, 39138, 39572, 40009, 40449,
    40891, 41337, 41785, 42236, 42690, 43147, 43606, 44069, 44534, 45002, 45473, 45947, 46423,
    46903, 47385, 47871, 48359, 48850, 49344, 49841, 50341, 50844, 51349, 51858, 52369, 52884,
    53401, 53921, 54445, 54971, 55500, 56032, 56567, 57105, 57646, 58190, 58737, 59287, 59840,
    60396, 60955, 61517, 62082, 62650, 63221, 63795, 64372, 64952, 65535,
];
