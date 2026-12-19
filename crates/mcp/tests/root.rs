use kilnlight_mcp::root::Root;
use std::fs;
use std::path::{Path, PathBuf};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Scratch {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/.mcp-test-output")
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

#[test]
fn resolves_relative_path_inside_root() {
    let s = scratch("inside");
    let root = Root::new(&s.0).unwrap();
    let real = s.0.canonicalize().unwrap();
    assert_eq!(root.resolve("proj/out").unwrap(), real.join("proj/out"));
}

#[test]
fn rejects_parent_and_absolute_paths() {
    let s = scratch("escape");
    let root = Root::new(&s.0).unwrap();
    for bad in ["../x", "/etc", "a/../../x", "C:x", ""] {
        assert_eq!(
            root.resolve(bad).unwrap_err().code,
            "E_UNSAFE_PATH",
            "{bad}"
        );
    }
}

#[cfg(unix)]
#[test]
fn rejects_symlink_that_leaves_root() {
    let s = scratch("symlink");
    let outside = scratch("symlink-target");
    std::os::unix::fs::symlink(&outside.0, s.0.join("link")).unwrap();
    std::os::unix::fs::symlink(s.0.join("gone"), s.0.join("dangling")).unwrap();
    let root = Root::new(&s.0).unwrap();
    for bad in ["link", "link/proj", "dangling/proj"] {
        assert_eq!(
            root.resolve(bad).unwrap_err().code,
            "E_UNSAFE_PATH",
            "{bad}"
        );
    }
}

#[test]
fn rejects_missing_root() {
    let s = scratch("missing");
    assert_eq!(Root::new(&s.0.join("nope")).unwrap_err().code, "E_READ");
}
