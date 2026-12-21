use kilnlight_core::{color::Rgba8, pixels::PixelBuffer};
use kilnlight_light::normals::{FLAT, decode, derive_normals};

/// `w` x `h` strip, opaque where `inside(x, y)`.
fn shape(w: u32, h: u32, inside: impl Fn(u32, u32) -> bool) -> PixelBuffer {
    let mut img = PixelBuffer::new(w, h).unwrap();
    for y in 0..h {
        for x in 0..w {
            if inside(x, y) {
                img.set(
                    x,
                    y,
                    Rgba8 {
                        r: 90,
                        g: 60,
                        b: 30,
                        a: 255,
                    },
                )
                .unwrap();
            }
        }
    }
    img
}

#[test]
fn interior_of_a_large_square_faces_the_viewer() {
    let n = derive_normals(&shape(20, 20, |_, _| true), 20);
    assert_eq!(n.get(10, 10), Some(FLAT));
}

#[test]
fn solid_canvas_stays_flat() {
    let n = derive_normals(&shape(20, 20, |_, _| true), 20);
    for y in 0..20 {
        for x in 0..20 {
            assert_eq!(n.get(x, y), Some(FLAT), "({x},{y})");
        }
    }
}

#[test]
fn props_with_transparent_surround_still_bevel() {
    let n = derive_normals(&shape(8, 8, |x, y| (2..=5).contains(&x) && (2..=5).contains(&y)), 8);
    let left = n.get(2, 3).unwrap();
    let right = n.get(5, 3).unwrap();
    assert!(left.r < 128 && left.g == 128, "{left:?}");
    assert!(right.r > 128 && right.g == 128, "{right:?}");
}

#[test]
fn frames_do_not_bleed() {
    // Two 6 x 6 frames; frame 0 fully opaque, frame 1 empty. Opaque frame 0 stays flat.
    let n = derive_normals(&shape(12, 6, |x, _| x < 6), 6);
    assert!((6..12).all(|x| (0..6).all(|y| n.get(x, y).unwrap().a == 0)));
    assert_eq!(n.get(5, 3), Some(FLAT));
    // Both frames opaque: frame edges stay flat, and neither frame seeds the other.
    let both = derive_normals(&shape(12, 6, |_, _| true), 6);
    assert_eq!(both.get(5, 3), Some(FLAT));
    assert_eq!(both.get(6, 3), Some(FLAT));
    // Transparent frame edges: a sprite inset in frame 0 still bevels, and frame 1 stays empty.
    let inset = derive_normals(
        &shape(12, 6, |x, y| (1..=4).contains(&x) && (1..=4).contains(&y)),
        6,
    );
    assert!(inset.get(1, 2).unwrap().r < 128);
    assert!((6..12).all(|x| (0..6).all(|y| inset.get(x, y).unwrap().a == 0)));
}

#[test]
fn transparent_pixels_get_a_transparent_flat_normal() {
    let n = derive_normals(&shape(3, 3, |x, y| (x, y) == (1, 1)), 3);
    assert_eq!(n.get(0, 0), Some(Rgba8 { a: 0, ..FLAT }));
    assert_eq!(n.get(1, 1), Some(FLAT));
}

#[test]
fn decode_inverts_the_encoding() {
    assert_eq!(
        decode(Rgba8 {
            r: 255,
            g: 128,
            b: 128,
            a: 255
        }),
        Some([127, 0, 0])
    );
    assert_eq!(
        decode(Rgba8 {
            r: 1,
            g: 128,
            b: 128,
            a: 9
        }),
        Some([-127, 0, 0])
    );
    assert_eq!(decode(Rgba8 { a: 0, ..FLAT }), None);
}
