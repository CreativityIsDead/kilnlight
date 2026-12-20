use kilnlight_core::compose::{
    MAX_SCALE, flatten, frame_origin, frame_origin_padded, layout, layout_padded, scale,
};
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

#[test]
fn crop_frame_takes_one_frame_and_checks_the_index() {
    use kilnlight_core::compose::crop_frame;
    use kilnlight_core::error::Error;
    let strip = PixelBuffer::from_raw(4, 1, (0..16).collect()).unwrap();
    assert_eq!(
        crop_frame(&strip, 2, 1).unwrap().as_bytes(),
        &[8, 9, 10, 11, 12, 13, 14, 15]
    );
    assert!(matches!(
        crop_frame(&strip, 2, 2),
        Err(Error::IndexOutOfRange { index: 2, len: 2 })
    ));
}

fn tile(w: u32, h: u32, c: [u8; 4]) -> PixelBuffer {
    PixelBuffer::from_raw(w, h, c.repeat((w * h) as usize)).unwrap()
}

#[test]
fn label_grid_geometry_labels_and_backdrops() {
    use kilnlight_core::compose::{GRID_BG, LABEL_FG, TILE_BG, label_grid};
    let t = PixelBuffer::new(4, 4).unwrap();
    let tiles = vec![
        ("a".to_string(), t.clone()),
        ("b".into(), t.clone()),
        ("c".into(), t),
    ];
    let grid = label_grid(&tiles, 2).unwrap();
    assert_eq!((grid.width(), grid.height()), (14, 28));
    assert_eq!(grid.get(2, 2), Some(TILE_BG));
    // Glyph `a` row 0 is 010: the middle column, one pixel under the tile.
    assert_eq!(grid.get(3, 7), Some(LABEL_FG));
    assert_eq!(grid.get(8, 15), Some(GRID_BG));
}

#[test]
fn label_grid_blends_half_alpha_pixels_over_the_backdrop() {
    use kilnlight_core::compose::{TILE_BG, label_grid};
    let opaque = tile(1, 1, [200, 100, 50, 255]);
    let half = tile(1, 1, [255, 255, 255, 128]);
    // The label "a" is 3 px wide, so the 1 px tile sits at x = 2 + (3 - 1) / 2 = 3.
    let g = label_grid(&[("a".into(), opaque)], 1).unwrap();
    assert_eq!(g.get(3, 2).unwrap().r, 200);
    let g = label_grid(&[("a".into(), half)], 1).unwrap();
    let bg = u32::from(TILE_BG.r);
    let want = ((255 * 128 + bg * 127 + 127) / 255) as u8;
    assert_eq!(g.get(3, 2).unwrap().r, want);
    assert_eq!(g.get(3, 2).unwrap().a, 255);
}

#[test]
fn label_grid_widens_every_cell_for_a_wide_label() {
    use kilnlight_core::compose::label_grid;
    let g = label_grid(&[("moonlight".into(), tile(2, 2, [0; 4]))], 1).unwrap();
    // cell width = text_width("moonlight") = 35; 2 + (35 + 2)
    assert_eq!(g.width(), 39);
}

#[test]
fn label_grid_rejects_bad_tiles() {
    use kilnlight_core::compose::label_grid;
    use kilnlight_core::error::Error;
    let mismatch = vec![
        ("a".into(), tile(2, 2, [0; 4])),
        ("b".into(), tile(3, 2, [0; 4])),
    ];
    assert!(matches!(
        label_grid(&mismatch, 0),
        Err(Error::SizeMismatch { .. })
    ));
    assert!(matches!(label_grid(&[], 0), Err(Error::InvalidDocument(_))));
}

#[test]
fn with_swatch_bar_adds_rows_and_places_swatches() {
    use kilnlight_core::color::Rgba8;
    use kilnlight_core::compose::{GRID_BG, with_swatch_bar};
    use kilnlight_core::palette::Palette;
    let buf = PixelBuffer::new(14, 6).unwrap();
    let c = |r: u8| Rgba8 {
        r,
        g: 0,
        b: 0,
        a: 255,
    };
    let pal = Palette::new(vec![c(1), c(2), c(3), c(4)]).unwrap();
    let bar = with_swatch_bar(&buf, &pal).unwrap();
    assert_eq!(bar.height(), 6 + 2 + 2 * 4);
    assert_eq!(bar.get(0, 6 + 2 + 4), Some(c(4)));
    assert_eq!(bar.get(13, 6 + 2), Some(GRID_BG));
    let empty = with_swatch_bar(&buf, &Palette::new(vec![]).unwrap()).unwrap();
    assert_eq!(empty, buf);
    let clear = Rgba8 {
        r: 9,
        g: 9,
        b: 9,
        a: 0,
    };
    let shown = with_swatch_bar(&buf, &Palette::new(vec![clear]).unwrap()).unwrap();
    assert_eq!(shown.get(0, 6 + 2), Some(GRID_BG));
}

fn strip3() -> PixelBuffer {
    PixelBuffer::from_raw(3, 1, vec![1, 1, 1, 255, 2, 2, 2, 255, 3, 3, 3, 255]).unwrap()
}

#[test]
fn zero_padding_is_plain_layout() {
    for columns in [0, 2] {
        assert_eq!(
            layout_padded(&strip3(), 1, 3, columns, 0, false).unwrap(),
            layout(&strip3(), 1, 3, columns).unwrap()
        );
        assert_eq!(
            frame_origin_padded(2, 1, 1, 3, columns, 0),
            frame_origin(2, 1, 1, 3, columns)
        );
    }
}

#[test]
fn padding_one_makes_three_pixel_cells_with_content_in_the_middle() {
    let sheet = layout_padded(&strip3(), 1, 3, 2, 1, false).unwrap();
    assert_eq!((sheet.width(), sheet.height()), (6, 6));
    assert_eq!(frame_origin_padded(0, 1, 1, 3, 2, 1), (1, 1));
    assert_eq!(frame_origin_padded(1, 1, 1, 3, 2, 1), (4, 1));
    assert_eq!(frame_origin_padded(2, 1, 1, 3, 2, 1), (1, 4));
    assert_eq!(sheet.get(4, 1).unwrap().r, 2);
    assert_eq!(sheet.get(3, 1).unwrap().a, 0); // padding stays transparent
    assert_eq!(sheet.get(0, 0).unwrap().a, 0);
}

#[test]
fn extrusion_fills_the_first_ring_including_corners() {
    let sheet = layout_padded(&strip3(), 1, 3, 2, 1, true).unwrap();
    for (x, y) in (0..3).flat_map(|y| (0..3).map(move |x| (x, y))) {
        assert_eq!(sheet.get(x, y).unwrap().r, 1, "cell 0 at {x},{y}");
    }
    assert_eq!(
        sheet.get(3, 3).unwrap().a,
        0,
        "the unused 4th cell stays empty"
    );
    let wide = layout_padded(&strip3(), 1, 3, 0, 2, true).unwrap();
    assert_eq!(wide.get(1, 2).unwrap().r, 1); // ring 1 of frame 0 (content at 2,2)
    assert_eq!(wide.get(0, 2).unwrap().a, 0); // ring 2 untouched
}

#[test]
fn bad_padding_options_are_rejected() {
    assert_eq!(
        layout_padded(&strip3(), 1, 3, 0, 0, true)
            .unwrap_err()
            .code(),
        "E_INVALID_DOCUMENT"
    );
    assert_eq!(
        layout_padded(&strip3(), 1, 3, 0, 17, false)
            .unwrap_err()
            .code(),
        "E_INDEX_OUT_OF_RANGE"
    );
}
