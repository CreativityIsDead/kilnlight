use kilnlight_core::color::Rgba8;

#[test]
fn parses_opaque_and_alpha_hex() {
    assert_eq!(
        Rgba8::parse_hex("102030").unwrap(),
        Rgba8 {
            r: 16,
            g: 32,
            b: 48,
            a: 255
        }
    );
    assert_eq!(Rgba8::parse_hex("#10203040").unwrap().a, 64);
}

#[test]
fn rejects_bad_hex_with_stable_code() {
    for s in ["#12345", "#gg0000", "#ffé00", ""] {
        assert_eq!(
            Rgba8::parse_hex(s).unwrap_err().code(),
            "E_BAD_COLOR",
            "{s:?}"
        );
    }
}

#[test]
fn json_form_is_lowercase_hex() {
    let c = Rgba8::parse_hex("#AABBCC").unwrap();
    assert_eq!(serde_json::to_string(&c).unwrap(), r##""#aabbccff""##);
    assert_eq!(
        serde_json::from_str::<Rgba8>(r##""#aabbccff""##).unwrap(),
        c
    );
    assert!(serde_json::from_str::<Rgba8>(r#""red""#).is_err());
}
