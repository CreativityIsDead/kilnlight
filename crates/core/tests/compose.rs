use kilnlight_core::compose::{MAX_SCALE, flatten, frame_origin, layout, scale};
use kilnlight_core::pixels::PixelBuffer;

fn px(c: [u8; 4]) -> PixelBuffer {
    PixelBuffer::from_raw(1, 1, c.to_vec()).unwrap()
}

#[test]
fn opaque_top_layer_wins() {
    let out = flatten(
        1,
        1,
        &[(&px([0, 0, 255, 255]), 255), (&px([9, 8, 7, 255]), 255)],
    )
    .unwrap();
    assert_eq!(out, px([9, 8, 7, 255]));
}

#[test]
fn half_alpha_over_opaque_rounds_as_documented() {
    // sa = 128, out_a = 128 + (255·127 + 127) / 255 = 255; colours from the documented formula.
    let out = flatten(
        1,
        1,
        &[(&px([0, 0, 255, 255]), 255), (&px([255, 0, 0, 128]), 255)],
    )
    .unwrap();
    let oa = 255u32;
    let r = (255 * 128 * 255 + oa * 255 / 2) / (oa * 255);
    let b = (255 * 255 * 127 + oa * 255 / 2) / (oa * 255);
    assert_eq!(out, px([r as u8, 0, b as u8, 255]));
    assert_eq!(out, px([128, 0, 127, 255]));
}

#[test]
fn half_alpha_over_transparent_keeps_colour() {
    let out = flatten(1, 1, &[(&px([255, 0, 0, 128]), 255)]).unwrap();
    assert_eq!(out, px([255, 0, 0, 128]));
}

#[test]
fn layer_opacity_scales_alpha() {
    let bottom = px([1, 2, 3, 255]);
    let top = px([200, 200, 200, 255]);
    assert_eq!(flatten(1, 1, &[(&bottom, 255), (&top, 0)]).unwrap(), bottom);
    assert_eq!(
        flatten(1, 1, &[(&top, 128)]).unwrap(),
        px([200, 200, 200, 128])
    );
}

#[test]
fn transparent_over_transparent_is_zero() {
    let clear = px([50, 60, 70, 0]);
    assert_eq!(
        flatten(1, 1, &[(&clear, 255), (&clear, 255)]).unwrap(),
        px([0, 0, 0, 0])
    );
    assert_eq!(flatten(1, 1, &[]).unwrap(), px([0, 0, 0, 0]));
}

#[test]
fn rejects_mismatched_sizes() {
    let wide = PixelBuffer::new(2, 1).unwrap();
    assert_eq!(
        flatten(1, 1, &[(&wide, 255)]).unwrap_err().code(),
        "E_SIZE_MISMATCH"
    );
    assert_eq!(
        layout(&wide, 1, 3, 2).unwrap_err().code(),
        "E_SIZE_MISMATCH"
    );
}

#[test]
fn scale_repeats_each_pixel() {
    let img = PixelBuffer::from_raw(2, 1, vec![1, 1, 1, 1, 2, 2, 2, 2]).unwrap();
    let big = scale(&img, 3).unwrap();
    assert_eq!((big.width(), big.height()), (6, 3));
    let row: Vec<u8> = [[1u8; 4].repeat(3), [2u8; 4].repeat(3)].concat();
    assert_eq!(big.as_bytes(), row.repeat(3));
    assert_eq!(scale(&img, 1).unwrap(), img);
    for bad in [0, MAX_SCALE + 1] {
        assert_eq!(scale(&img, bad).unwrap_err().code(), "E_INDEX_OUT_OF_RANGE");
    }
}

#[test]
fn layout_and_frame_origin_agree() {
    // 5 frames of 2 x 1, each filled with its index + 1.
    let bytes = (0..5u8).flat_map(|i| [i + 1; 8]).collect();
    let strip = PixelBuffer::from_raw(10, 1, bytes).unwrap();
    let sheet = layout(&strip, 2, 5, 2).unwrap();
    assert_eq!((sheet.width(), sheet.height()), (4, 3));
    for i in 0..5 {
        let (x, y) = frame_origin(i, 2, 1, 5, 2);
        assert_eq!(sheet.get(x, y).unwrap().r, i as u8 + 1);
    }
    assert_eq!(frame_origin(4, 2, 1, 5, 2), (0, 2));
    assert_eq!(sheet.get(2, 2).unwrap().a, 0, "unused cell is transparent");
    for columns in [0, 5, 9] {
        assert_eq!(layout(&strip, 2, 5, columns).unwrap(), strip);
        assert_eq!(frame_origin(3, 2, 1, 5, columns), (6, 0));
    }
}
