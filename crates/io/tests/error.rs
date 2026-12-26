use kilnlight_io::error::Error;
use std::collections::BTreeSet;
use std::path::PathBuf;

fn every_variant() -> Vec<Error> {
    vec![
        Error::Read {
            path: PathBuf::from("a.png"),
            reason: "gone".into(),
        },
        Error::Write {
            path: PathBuf::from("a.png"),
            reason: "full".into(),
        },
        Error::PngDecode("bad".into()),
        Error::PngEncode("bad".into()),
        Error::Gif("bad".into()),
        Error::ImageTooLarge {
            width: 16_385,
            height: 1,
        },
        Error::PaletteParse {
            line: 4,
            reason: "bad".into(),
        },
        Error::UnsafePath("../x".into()),
        Error::UnknownFormat("a.txt".into()),
        Error::AseFormat {
            offset: 4,
            reason: "bad".into(),
        },
        Error::AseUnsupported("tilemap layer".into()),
    ]
}

#[test]
fn codes_are_unique_prefixed_and_distinct_from_core() {
    let errs = every_variant();
    let codes: BTreeSet<&str> = errs.iter().map(Error::code).collect();
    assert_eq!(codes.len(), errs.len(), "duplicate code in {codes:?}");
    assert!(codes.iter().all(|c| c.starts_with("E_")), "{codes:?}");
    assert!(!codes.contains("E_INVALID_DOCUMENT"));
}

#[test]
fn every_error_has_a_hint_and_a_message() {
    for e in every_variant() {
        assert!(!e.hint().is_empty(), "{e:?}");
        assert!(!e.to_string().is_empty(), "{e:?}");
    }
    assert_eq!(
        Error::PaletteParse {
            line: 4,
            reason: "bad".into()
        }
        .to_string(),
        "palette line 4: bad"
    );
}

#[test]
fn core_errors_pass_through_unchanged() {
    let core = kilnlight_core::error::Error::ZeroSize;
    let e = Error::from(core.clone());
    assert_eq!(
        (e.code(), e.hint(), e.to_string()),
        (core.code(), core.hint(), core.to_string())
    );
}
