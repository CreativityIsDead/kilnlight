use kilnlight_core::error::Error;
use std::collections::BTreeSet;

fn every_variant() -> Vec<Error> {
    vec![
        Error::ZeroSize,
        Error::SizeMismatch {
            expected: 4,
            actual: 3,
        },
        Error::OutOfBounds { x: 1, y: 2 },
        Error::IndexOutOfRange { index: 5, len: 2 },
        Error::BadColor("#zz".into()),
        Error::PaletteTooLarge(300),
        Error::LayerNotFound("a".into()),
        Error::DuplicateLayer("a".into()),
        Error::UnsupportedSchema(9),
        Error::InvalidDocument("x".into()),
        Error::InvalidNormal { x: 1, y: 2 },
        Error::PresetNotFound("torch".into()),
    ]
}

#[test]
fn codes_are_unique_and_prefixed() {
    let errs = every_variant();
    let codes: BTreeSet<&str> = errs.iter().map(Error::code).collect();
    assert_eq!(codes.len(), errs.len(), "duplicate code in {codes:?}");
    assert!(codes.iter().all(|c| c.starts_with("E_")), "{codes:?}");
}

#[test]
fn every_error_has_a_hint_and_a_message() {
    for e in every_variant() {
        assert!(!e.hint().is_empty(), "{e:?}");
        assert!(!e.to_string().is_empty(), "{e:?}");
    }
    assert_eq!(
        Error::PaletteTooLarge(300).to_string(),
        "palette has 300 colours (max 256)"
    );
}
