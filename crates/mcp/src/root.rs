use kilnlight_cli::CliError;
use kilnlight_io::error::Error as IoError;
use kilnlight_io::paths::safe_relative;
use std::fs;
use std::path::{Path, PathBuf};

/// The only directory tools may read or write. Holds the canonical path.
#[derive(Debug, Clone)]
pub struct Root(PathBuf);

impl Root {
    /// Canonicalises `dir`; fails with `E_READ` if it is missing or not a directory.
    ///
    /// ```
    /// let root = kilnlight_mcp::root::Root::new(std::path::Path::new(".")).unwrap();
    /// assert!(root.path().is_absolute());
    /// ```
    pub fn new(dir: &Path) -> Result<Root, CliError> {
        let read = |reason: String| IoError::Read {
            path: dir.to_path_buf(),
            reason,
        };
        let path = dir.canonicalize().map_err(|e| read(e.to_string()))?;
        if !path.is_dir() {
            return Err(read("not a directory".into()).into());
        }
        Ok(Root(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Joins a root-relative path. `rel` must pass `safe_relative`, and the deepest existing entry on the joined
    /// path must canonicalise inside the root, so neither `..` nor a symlink can leave it (`E_UNSAFE_PATH`).
    /// Creates nothing.
    pub fn resolve(&self, rel: &str) -> Result<PathBuf, CliError> {
        let unsafe_path = || CliError::from(IoError::UnsafePath(rel.into()));
        let joined = self.0.join(safe_relative(rel)?);
        for entry in joined.ancestors() {
            if fs::symlink_metadata(entry).is_ok() {
                // A dangling symlink fails to canonicalise and is rejected too.
                let real = entry.canonicalize().map_err(|_| unsafe_path())?;
                return if real.starts_with(&self.0) {
                    Ok(joined)
                } else {
                    Err(unsafe_path())
                };
            }
        }
        Err(unsafe_path())
    }
}
