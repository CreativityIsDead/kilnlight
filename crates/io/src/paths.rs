use crate::error::{Error, Result};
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
