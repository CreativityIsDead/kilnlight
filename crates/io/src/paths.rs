use crate::error::{Error, Result};
use std::collections::BTreeSet;
use std::path::{Component, Path};

/// Accepts only canonical, non-empty relative paths made of normal components: no empty, `..` or `.` components, root or drive prefix.
/// `\` and `:` are rejected on every OS so a manifest behaves the same everywhere.
///
/// ```
/// use kilnlight_io::paths::safe_relative;
/// assert!(safe_relative("layers/body.png").is_ok());
/// assert_eq!(safe_relative("../x.png").unwrap_err().code(), "E_UNSAFE_PATH");
/// ```
pub fn safe_relative(source: &str) -> Result<&Path> {
    let path = Path::new(source);
    let safe = !source.is_empty()
        && !source.contains(['\\', ':'])
        && source
            .split('/')
            .all(|segment| !segment.is_empty() && segment != ".")
        && path.components().all(|c| matches!(c, Component::Normal(_)));
    // shortcut: lexical check only; a symlink inside the project can still point outside. Resolve with
    // canonicalize if projects from untrusted sources are opened unattended.
    if safe {
        Ok(path)
    } else {
        Err(Error::UnsafePath(source.to_string()))
    }
}

/// File stems for `names`, in order: characters outside `[A-Za-z0-9_-]` become `_`, an empty name becomes `layer`,
/// Windows device names get a trailing `_`, and repeats ignoring case get `-2`, `-3`, … .
///
/// ```
/// use kilnlight_io::paths::file_stems;
/// assert_eq!(file_stems(&["a b", "a_b", ""]), ["a_b", "a_b-2", "layer"]);
/// assert_eq!(file_stems(&["CON", "con"]), ["CON_", "con_-2"]);
/// ```
pub fn file_stems(names: &[&str]) -> Vec<String> {
    let mut taken = BTreeSet::new();
    names
        .iter()
        .map(|name| {
            let safe: String = name
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let base = if safe.is_empty() { "layer" } else { &safe };
            let base = if is_windows_device_name(base) {
                format!("{base}_")
            } else {
                base.to_string()
            };
            let mut stem = base.clone();
            let mut suffix = 2;
            while !taken.insert(stem.to_ascii_lowercase()) {
                stem = format!("{base}-{suffix}");
                suffix += 1;
            }
            stem
        })
        .collect()
}

fn is_windows_device_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && matches!(upper.as_bytes()[3], b'1'..=b'9'))
}

/// `base`, or `base-2`, `base-3`, … if already taken; records the result in `taken`.
pub(crate) fn unique(base: &str, taken: &mut BTreeSet<String>) -> String {
    let name = (1..)
        .map(|n| {
            if n == 1 {
                base.to_string()
            } else {
                format!("{base}-{n}")
            }
        })
        .find(|n| !taken.contains(n))
        .expect("an unused suffix exists");
    taken.insert(name.clone());
    name
}
