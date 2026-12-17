use kilnlight_core::lights::Lights;

#[test]
fn missing_fields_take_defaults() {
    let l: Lights = serde_json::from_str("{}").unwrap();
    assert_eq!(l, Lights::default());
    assert_eq!(
        (l.ambient, l.bands, l.key, l.points.len()),
        (64, 0, None, 0)
    );
}
