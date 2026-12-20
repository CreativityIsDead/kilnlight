use crate::error::{Error, Result};
use crate::paths::safe_relative;
use crate::png::{decode_png, encode_png};
use kilnlight_core::{document::Document, error::Error as CoreError};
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
    load_project_with(&json, |rel| {
        let path = dir.join(rel);
        fs::read(&path).map_err(|e| Error::Read {
            path,
            reason: e.to_string(),
        })
    })
}

/// Parses a manifest and reads each layer (and normal-map) PNG through `read`, which only ever receives paths
/// that passed `safe_relative`. Returns a validated document. Lets callers without a filesystem (the browser)
/// load a project from bytes.
///
/// ```
/// use kilnlight_core::{document::Document, ops::{apply, Op}};
/// use kilnlight_io::project::{load_project_with, project_files, MANIFEST};
/// let doc = apply(&Document::new(4, 4).unwrap(), &Op::AddLayer { name: "ink".into(), index: None }).unwrap();
/// let files: std::collections::BTreeMap<_, _> = project_files(&doc).unwrap().into_iter().collect();
/// let manifest = String::from_utf8(files[MANIFEST].clone()).unwrap();
/// let loaded = load_project_with(&manifest, |rel| Ok(files[rel].clone())).unwrap();
/// assert_eq!(loaded, doc);
/// ```
pub fn load_project_with(
    manifest_json: &str,
    mut read: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<Document> {
    let mut doc = Document::from_json(manifest_json)?;
    for path in layer_paths(&doc) {
        safe_relative(path)?;
    }
    for layer in &mut doc.layers {
        layer.pixels = decode_png(&read(&layer.source)?)?;
        layer.normal_pixels = layer
            .normals
            .as_ref()
            .map(|n| decode_png(&read(n)?))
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
    for (rel, bytes) in project_files(doc)? {
        write_atomic(&dir.join(rel), &bytes)?;
    }
    Ok(())
}

/// Every file `save_project` writes, as `(relative path, bytes)` in write order: layer and normal PNGs, then
/// the manifest last. Validates and encodes everything first; touches no filesystem.
pub fn project_files(doc: &Document) -> Result<Vec<(String, Vec<u8>)>> {
    doc.validate()?;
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
    let mut files = Vec::new();
    for layer in &doc.layers {
        files.push((layer.source.clone(), encode_png(&layer.pixels)?));
        if let (Some(path), Some(pixels)) = (&layer.normals, &layer.normal_pixels) {
            files.push((path.clone(), encode_png(pixels)?));
        }
    }
    files.push((MANIFEST.to_string(), doc.to_json().into_bytes()));
    Ok(files)
}

/// Every layer and normal-map path in the manifest, in layer order.
fn layer_paths(doc: &Document) -> impl Iterator<Item = &String> {
    doc.layers
        .iter()
        .flat_map(|l| std::iter::once(&l.source).chain(&l.normals))
}

/// Write to `<path>.tmp`, then rename, so the final name never holds a half-written file. Creates parent folders.
/// Also used by the CLI for `variants.json` and the grid image.
// shortcut: no fsync and no multi-file transaction; add both if partial saves are seen after power loss.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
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
