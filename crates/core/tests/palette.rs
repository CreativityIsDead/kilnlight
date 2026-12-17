use kilnlight_core::color::Rgba8;
use kilnlight_core::palette::Palette;

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Rgba8 {
    Rgba8 { r, g, b, a }
}

#[test]
fn rejects_palettes_over_256_colours() {
    assert_eq!(
        Palette::new(vec![Rgba8::TRANSPARENT; 256])
            .unwrap()
            .colors()
            .len(),
        256
    );
    let err = Palette::new(vec![Rgba8::TRANSPARENT; 257]).unwrap_err();
    assert_eq!(err.code(), "E_PALETTE_TOO_LARGE");
}

#[test]
fn palette_json_is_a_list_of_hex_strings() {
    let p = Palette::new(vec![rgba(255, 0, 0, 255)]).unwrap();
    assert_eq!(serde_json::to_string(&p).unwrap(), r##"["#ff0000ff"]"##);
    let too_big = format!("[{}]", vec![r##""#000000""##; 257].join(","));
    assert!(serde_json::from_str::<Palette>(&too_big).is_err());
}

#[test]
fn nearest_prefers_lowest_index_on_ties() {
    let p = Palette::new(vec![rgba(10, 0, 0, 255), rgba(0, 10, 0, 255)]).unwrap();
    assert_eq!(p.nearest(rgba(5, 5, 0, 255)), Some(0), "equal distance");
    assert_eq!(p.nearest(rgba(0, 9, 0, 255)), Some(1));
}

#[test]
fn nearest_skips_transparent_entries() {
    let p = Palette::new(vec![Rgba8::TRANSPARENT, rgba(200, 200, 200, 255)]).unwrap();
    assert_eq!(p.nearest(rgba(0, 0, 0, 255)), Some(1));
}

#[test]
fn nearest_on_empty_or_all_transparent_palette_is_none() {
    assert_eq!(Palette::default().nearest(rgba(1, 2, 3, 255)), None);
    let clear = Palette::new(vec![Rgba8::TRANSPARENT]).unwrap();
    assert_eq!(clear.nearest(rgba(0, 0, 0, 255)), None);
}
