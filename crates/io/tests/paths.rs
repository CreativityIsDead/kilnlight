use kilnlight_io::paths::{file_stems, safe_relative};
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

#[test]
fn file_stems_are_unique_ignoring_case() {
    assert_eq!(file_stems(&["A", "a"]), ["A", "a-2"]);
}

#[test]
fn file_stems_sanitize_unsafe_characters() {
    assert_eq!(file_stems(&["a b"]), ["a_b"]);
}

#[test]
fn file_stems_escape_windows_device_names() {
    let names = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stems = file_stems(&names);
    assert_eq!(
        stems,
        names.map(|name| format!("{name}_")),
        "reserved names are escaped without changing their case"
    );
    assert_eq!(
        file_stems(&["con", "com1", "lpt9"]),
        ["con_", "com1_", "lpt9_"]
    );
    assert_eq!(file_stems(&["", "COM0", "LPT0"]), ["layer", "COM0", "LPT0"]);
}
