use kilnlight_core::color::Rgba8;
use kilnlight_core::palette::Palette;
use kilnlight_light::color_oklab::{LabPalette, Oklab, nearest_oklab, srgb_to_oklab};

fn rgb(r: u8, g: u8, b: u8) -> Rgba8 {
    Rgba8 { r, g, b, a: 255 }
}

fn palette(hex: &[&str]) -> Palette {
    Palette::new(hex.iter().map(|h| Rgba8::parse_hex(h).unwrap()).collect()).unwrap()
}

/// Test-local f64 OKLab (standard published matrices), used only as a reference.
fn reference(c: Rgba8) -> [f64; 3] {
    let lin = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(c.r), lin(c.g), lin(c.b));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

#[test]
fn white_and_black_hit_the_documented_values() {
    let white = srgb_to_oklab(rgb(255, 255, 255));
    assert_eq!((white.l, white.a, white.b), (65535, 0, 1));
    let black = srgb_to_oklab(rgb(0, 0, 0));
    assert_eq!((black.l, black.a, black.b), (0, 0, 0));
}

#[test]
fn grey_lightness_is_monotone_and_has_256_distinct_values() {
    let ls: Vec<i32> = (0..=255u8).map(|v| srgb_to_oklab(rgb(v, v, v)).l).collect();
    assert!(ls.windows(2).all(|w| w[0] <= w[1]));
    let mut distinct = ls.clone();
    distinct.dedup();
    assert_eq!(distinct.len(), 256);
}

#[test]
fn error_against_f64_reference_is_small_on_a_16_cube_grid() {
    let steps = [
        0u8, 17, 34, 51, 68, 85, 102, 119, 136, 153, 170, 187, 204, 221, 238, 255,
    ];
    for &r in &steps {
        for &g in &steps {
            for &b in &steps {
                let q = srgb_to_oklab(rgb(r, g, b));
                let want = reference(rgb(r, g, b));
                for (got, want) in [q.l, q.a, q.b].iter().zip(want) {
                    let err = (f64::from(*got) / 65536.0 - want).abs();
                    assert!(err <= 0.005, "({r},{g},{b}) error {err}");
                }
            }
        }
    }
}

#[test]
fn oklab_distance_uses_lightness_not_only_hue() {
    let grey = Oklab { l: 0, a: 0, b: 0 };
    let white = Oklab {
        l: 65535,
        a: 0,
        b: 0,
    };
    assert!(kilnlight_light::color_oklab::distance_sq(grey, white) > 0);
}

#[test]
fn ties_go_to_the_lowest_index() {
    let p = palette(&["#102030", "#102030"]);
    assert_eq!(nearest_oklab(&p, rgb(0x10, 0x20, 0x31)), Some(0));
}

#[test]
fn transparent_entries_are_skipped_and_empty_palette_gives_none() {
    let p = Palette::new(vec![
        Rgba8 {
            r: 0,
            g: 0,
            b: 0,
            a: 0,
        },
        rgb(255, 255, 255),
    ])
    .unwrap();
    assert_eq!(nearest_oklab(&p, rgb(0, 0, 0)), Some(1));
    let empty = Palette::new(Vec::new()).unwrap();
    assert_eq!(LabPalette::new(&empty).nearest(rgb(0, 0, 0)), None);
}

#[test]
fn oklab_can_pick_a_different_colour_than_rgb() {
    let p = palette(&["#808080", "#c8c800", "#1e1e1e"]);
    let c = Rgba8::parse_hex("#0000e6").unwrap();
    assert_eq!(p.nearest(c), Some(2));
    assert_eq!(nearest_oklab(&p, c), Some(0));
}
