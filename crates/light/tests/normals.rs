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
fn edges_tilt_outward() {
    let n = derive_normals(&shape(20, 20, |_, _| true), 20);
    let left = n.get(0, 10).unwrap();
    let top = n.get(10, 0).unwrap();
    let right = n.get(19, 10).unwrap();
    let bottom = n.get(10, 19).unwrap();
    assert!(left.r < 128 && left.g == 128, "{left:?}");
    assert!(right.r > 128 && right.g == 128, "{right:?}");
    assert!(top.g > 128 && top.r == 128, "{top:?}");
    assert!(bottom.g < 128 && bottom.r == 128, "{bottom:?}");
}

#[test]
fn frames_do_not_bleed() {
    // Two 6 x 6 frames; frame 0 fully opaque, frame 1 empty.
    let n = derive_normals(&shape(12, 6, |x, _| x < 6), 6);
    assert!((6..12).all(|x| (0..6).all(|y| n.get(x, y).unwrap().a == 0)));
    assert!(n.get(5, 3).unwrap().r > 128);
    // Both frames opaque: the right edge of frame 0 still tilts right.
    let both = derive_normals(&shape(12, 6, |_, _| true), 6);
    assert!(both.get(5, 3).unwrap().r > 128);
    assert!(both.get(6, 3).unwrap().r < 128);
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
