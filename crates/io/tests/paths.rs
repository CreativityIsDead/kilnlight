use kilnlight_io::paths::safe_relative;
use std::path::Path;

#[test]
fn accepts_plain_relative_paths() {
    for ok in ["a.png", "layers/body.png", "deep/er/x.png"] {
        assert_eq!(safe_relative(ok).unwrap(), Path::new(ok));
    }
}

#[test]
fn rejects_paths_that_could_leave_the_project() {
    for bad in [
        "",
        "../x.png",
        "a/../../x.png",
        "/abs.png",
        "./a.png",
        "a\\b.png",
        "C:/x.png",
        "c:x.png",
    ] {
        assert_eq!(
            safe_relative(bad).unwrap_err().code(),
            "E_UNSAFE_PATH",
            "{bad:?}"
        );
    }
}

#[test]
fn rejects_noncanonical_path_spellings() {
    for bad in ["layers//body.png", "layers/body.png/", "layers/./body.png"] {
        assert_eq!(
            safe_relative(bad).unwrap_err().code(),
            "E_UNSAFE_PATH",
            "{bad:?}"
        );
    }
}
