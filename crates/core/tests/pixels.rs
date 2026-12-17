use kilnlight_core::color::Rgba8;
use kilnlight_core::pixels::PixelBuffer;

#[test]
fn rejects_zero_size() {
    assert_eq!(PixelBuffer::new(0, 4).unwrap_err().code(), "E_ZERO_SIZE");
}

#[test]
fn huge_sizes_fail_without_allocating() {
    let err = PixelBuffer::new(u32::MAX, u32::MAX).unwrap_err();
    assert_eq!(err.code(), "E_SIZE_MISMATCH");
}

#[test]
fn from_raw_rejects_wrong_byte_count() {
    let err = PixelBuffer::from_raw(2, 2, vec![0; 15]).unwrap_err();
    assert_eq!(err.code(), "E_SIZE_MISMATCH");
}

#[test]
fn from_raw_keeps_bytes_and_into_bytes_returns_them() {
    let bytes = vec![1, 2, 3, 4, 5, 6, 7, 8];
    let img = PixelBuffer::from_raw(1, 2, bytes.clone()).unwrap();
    assert_eq!((img.width(), img.height()), (1, 2));
    assert_eq!(
        img.get(0, 1),
        Some(Rgba8 {
            r: 5,
            g: 6,
            b: 7,
            a: 8
        })
    );
    assert_eq!(img.into_bytes(), bytes);
}

#[test]
fn set_then_get_round_trips_and_bounds_are_checked() {
    let mut img = PixelBuffer::new(3, 2).unwrap();
    let c = Rgba8 {
        r: 1,
        g: 2,
        b: 3,
        a: 4,
    };
    img.set(2, 1, c).unwrap();
    assert_eq!(img.get(2, 1), Some(c));
    assert_eq!(&img.as_bytes()[20..24], &[1, 2, 3, 4]);
    assert_eq!(img.get(3, 0), None);
    assert_eq!(img.set(0, 2, c).unwrap_err().code(), "E_OUT_OF_BOUNDS");
}
