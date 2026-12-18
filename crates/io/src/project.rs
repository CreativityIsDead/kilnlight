use crate::error::{Error, Result};
use crate::paths::safe_relative;
use crate::png::{decode_png, encode_png};
use kilnlight_core::{document::Document, error::Error as CoreError, pixels::PixelBuffer};
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

/// File name of the manifest inside a project directory.
pub const MANIFEST: &str = "project.kiln.json";

/// Reads `dir/project.kiln.json` and every layer (and normal-map) PNG strip; returns a validated document.
pub fn load_project(dir: &Path) -> Result<Document> {
    let manifest = dir.join(MANIFEST);
    let json = fs::read_to_string(&manifest).map_err(|e| Error::Read {
        path: manifest.clone(),
        reason: e.to_string(),
    })?;
    let mut doc = Document::from_json(&json)?;
    for path in layer_paths(&doc) {
        safe_relative(path)?;
    }
    for layer in &mut doc.layers {
        layer.pixels = read_png(&dir.join(&layer.source))?;
        layer.normal_pixels = layer
            .normals
            .as_ref()
            .map(|n| read_png(&dir.join(n)))
            .transpose()?;
    }
    doc.validate()?;
    Ok(doc)
}

/// Validates, writes each layer PNG, then the manifest last, so a crash never leaves a manifest that points
/// at half-written strips. Creates folders as needed and never deletes files it did not write.
///
/// ```
/// use kilnlight_core::{document::Document, ops::{apply, Op}};
/// use kilnlight_io::project::{load_project, save_project};
/// let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/.doctest-output");
/// let _ = std::fs::remove_dir_all(&dir);
/// let doc = apply(&Document::new(4, 4).unwrap(), &Op::AddLayer { name: "ink".into(), index: None }).unwrap();
/// save_project(&doc, &dir).unwrap();
/// assert_eq!(load_project(&dir).unwrap(), doc);
/// std::fs::remove_dir_all(&dir).unwrap();
/// ```
pub fn save_project(doc: &Document, dir: &Path) -> Result<()> {
    doc.validate()?;
    // Check every target before writing anything, so a bad manifest leaves the folder untouched.
    let mut targets = BTreeSet::from([MANIFEST]);
    for layer in &doc.layers {
        if layer.normals.is_some() != layer.normal_pixels.is_some() {
            return Err(CoreError::InvalidDocument(format!(
                "layer {:?} must have both a normals path and normal pixels, or neither",
                layer.name
            ))
            .into());
        }
    }
    for path in layer_paths(doc) {
        safe_relative(path)?;
        if !targets.insert(path) {
            return Err(CoreError::InvalidDocument(format!("{path:?} is used twice")).into());
        }
    }
    for layer in &doc.layers {
        write_atomic(&dir.join(&layer.source), &encode_png(&layer.pixels)?)?;
        if let (Some(path), Some(pixels)) = (&layer.normals, &layer.normal_pixels) {
            write_atomic(&dir.join(path), &encode_png(pixels)?)?;
        }
    }
    write_atomic(&dir.join(MANIFEST), doc.to_json().as_bytes())
}

/// Every layer and normal-map path in the manifest, in layer order.
fn layer_paths(doc: &Document) -> impl Iterator<Item = &String> {
    doc.layers
        .iter()
        .flat_map(|l| std::iter::once(&l.source).chain(&l.normals))
}

fn read_png(path: &Path) -> Result<PixelBuffer> {
    let bytes = fs::read(path).map_err(|e| Error::Read {
        path: path.to_path_buf(),
        reason: e.to_string(),
    })?;
    decode_png(&bytes)
}

/// Write to `<path>.tmp`, then rename, so the final name never holds a half-written file.
// shortcut: no fsync and no multi-file transaction; add both if partial saves are seen after power loss.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let err = |e: std::io::Error| Error::Write {
        path: path.to_path_buf(),
        reason: e.to_string(),
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(err)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp_path = Path::new(&tmp);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tmp_path)
        .map_err(|e| Error::Write {
            path: path.to_path_buf(),
            reason: format!(
                "{e}; remove {} if it is a stale temporary file, then retry",
                tmp_path.display()
            ),
        })?;
    file.write_all(bytes)
        .and_then(|()| fs::rename(&tmp, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })
        .map_err(err)
}
