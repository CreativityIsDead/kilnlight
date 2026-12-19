use kilnlight_core::{document::Document, pixels::PixelBuffer};
use kilnlight_io::png::encode_png;
use kilnlight_io::project::{
    MANIFEST, load_project, load_project_with, project_files, save_project,
};
use std::fs;
use std::path::{Path, PathBuf};

/// 4 x 2 frames, 2 frames, 2 layers (one with a normal strip), unknown fields at both levels.
const MANIFEST_JSON: &str = r##"{
  "schema": 1,
  "width": 4,
  "height": 2,
  "palette": ["#000000", "#ff8000"],
  "frames": [{ "duration_ms": 100 }, { "duration_ms": 50 }],
  "layers": [
    { "name": "body", "source": "layers/body.png", "normals": "layers/body.normals.png", "blend": "multiply" },
    { "name": "shine", "source": "shine.png", "visible": false }
  ],
  "made_with": "test"
}"##;

struct Scratch(PathBuf);

impl Scratch {
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A separate output folder under this crate, removed when the test ends.
fn scratch(name: &str) -> Scratch {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/.io-test-output")
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn strip(seed: u8) -> PixelBuffer {
    let bytes = (0..8 * 2 * 4)
        .map(|i| seed.wrapping_add((i * 7) as u8))
        .collect();
    PixelBuffer::from_raw(8, 2, bytes).unwrap()
}

fn sample() -> Document {
    let mut doc = Document::from_json(MANIFEST_JSON).unwrap();
    doc.layers[0].pixels = strip(1);
    doc.layers[0].normal_pixels = Some(strip(128));
    doc.layers[1].pixels = strip(200);
    doc
}

fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files(&path));
        } else {
            out.push((path.clone(), fs::read(&path).unwrap()));
        }
    }
    out.sort();
    out
}

fn code(r: kilnlight_io::error::Result<impl std::fmt::Debug>) -> &'static str {
    r.unwrap_err().code()
}

#[test]
fn save_then_load_returns_the_same_document() {
    let dir = scratch("round-trip");
    let doc = sample();
    save_project(&doc, dir.path()).unwrap();
    let back = load_project(dir.path()).unwrap();
    assert_eq!(back, doc);
    assert_eq!(back.extra["made_with"], "test");
    assert_eq!(back.layers[0].extra["blend"], "multiply");
}

#[test]
fn saving_twice_writes_identical_bytes_and_no_temp_files() {
    let (a, b) = (scratch("twice-a"), scratch("twice-b"));
    save_project(&sample(), a.path()).unwrap();
    save_project(&load_project(a.path()).unwrap(), b.path()).unwrap();
    let (fa, fb) = (files(a.path()), files(b.path()));
    assert_eq!(fa.len(), 4, "{fa:?}");
    for ((pa, ba), (pb, bb)) in fa.iter().zip(&fb) {
        assert_eq!(
            pa.strip_prefix(a.path()).unwrap(),
            pb.strip_prefix(b.path()).unwrap()
        );
        assert_eq!(ba, bb, "{pa:?}");
    }
    assert!(fa.iter().all(|(p, _)| p.extension().unwrap() != "tmp"));
}

#[test]
fn unsafe_sources_are_rejected_on_load_and_before_any_save_write() {
    for bad in ["../x.png", "/abs.png", "a\\b.png", ""] {
        let dir = scratch("unsafe");
        let json = MANIFEST_JSON.replace("shine.png", &bad.replace('\\', "\\\\"));
        fs::write(dir.path().join(MANIFEST), &json).unwrap();
        assert_eq!(code(load_project(dir.path())), "E_UNSAFE_PATH", "{bad:?}");

        let empty = scratch("unsafe-save");
        let mut doc = sample();
        doc.layers[1].source = bad.to_string();
        assert_eq!(
            code(save_project(&doc, empty.path())),
            "E_UNSAFE_PATH",
            "{bad:?}"
        );
        assert!(files(empty.path()).is_empty(), "{bad:?} wrote files");
    }
}

#[test]
fn save_rejects_shared_targets_and_half_set_normals() {
    let dir = scratch("targets");
    let mut doc = sample();
    doc.layers[1].source = "layers/body.png".into();
    assert_eq!(code(save_project(&doc, dir.path())), "E_INVALID_DOCUMENT");
    doc.layers[1].source = MANIFEST.into();
    assert_eq!(code(save_project(&doc, dir.path())), "E_INVALID_DOCUMENT");
    let mut doc = sample();
    doc.layers[0].normal_pixels = None;
    assert_eq!(code(save_project(&doc, dir.path())), "E_INVALID_DOCUMENT");
    assert!(files(dir.path()).is_empty());
}

#[test]
fn wrong_strip_size_is_rejected() {
    let dir = scratch("size");
    save_project(&sample(), dir.path()).unwrap();
    let narrow = PixelBuffer::new(7, 2).unwrap();
    fs::write(dir.path().join("shine.png"), encode_png(&narrow).unwrap()).unwrap();
    assert_eq!(code(load_project(dir.path())), "E_SIZE_MISMATCH");
}

#[test]
fn missing_or_broken_files_name_the_problem() {
    let dir = scratch("missing");
    let e = load_project(dir.path()).unwrap_err();
    assert_eq!(e.code(), "E_READ");
    assert!(e.to_string().contains(MANIFEST), "{e}");

    save_project(&sample(), dir.path()).unwrap();
    fs::remove_file(dir.path().join("layers/body.normals.png")).unwrap();
    let e = load_project(dir.path()).unwrap_err();
    assert_eq!(e.code(), "E_READ");
    assert!(e.to_string().contains("body.normals.png"), "{e}");

    fs::write(dir.path().join("layers/body.normals.png"), b"junk").unwrap();
    assert_eq!(code(load_project(dir.path())), "E_PNG_DECODE");
    fs::write(dir.path().join(MANIFEST), "{").unwrap();
    assert_eq!(code(load_project(dir.path())), "E_INVALID_DOCUMENT");
}

#[test]
fn unwritable_target_reports_the_path() {
    let dir = scratch("unwritable");
    fs::write(dir.path().join("layers"), b"a file where a folder must go").unwrap();
    let e = save_project(&sample(), dir.path()).unwrap_err();
    assert_eq!(e.code(), "E_WRITE");
    assert!(e.to_string().contains("body.png"), "{e}");
}

#[test]
fn existing_temporary_file_is_not_overwritten() {
    let dir = scratch("stale-temp");
    let tmp = dir.path().join("layers/body.png.tmp");
    fs::create_dir_all(tmp.parent().unwrap()).unwrap();
    fs::write(&tmp, b"preserve this file").unwrap();

    let e = save_project(&sample(), dir.path()).unwrap_err();
    assert_eq!(e.code(), "E_WRITE");
    assert!(e.to_string().contains("remove"), "{e}");
    assert_eq!(fs::read(tmp).unwrap(), b"preserve this file");
}

#[test]
fn invalid_documents_are_not_saved() {
    let dir = scratch("invalid");
    let mut doc = sample();
    doc.layers[1].pixels = PixelBuffer::new(1, 1).unwrap();
    assert_eq!(code(save_project(&doc, dir.path())), "E_SIZE_MISMATCH");
    assert!(files(dir.path()).is_empty());
}

#[test]
fn load_with_reader_matches_load_from_disk() {
    let dir = scratch("reader");
    save_project(&sample(), dir.path()).unwrap();
    let manifest = fs::read_to_string(dir.path().join(MANIFEST)).unwrap();
    let mut asked = Vec::new();
    let doc = load_project_with(&manifest, |rel| {
        asked.push(rel.to_string());
        Ok(fs::read(dir.path().join(rel)).unwrap())
    })
    .unwrap();
    assert_eq!(doc, load_project(dir.path()).unwrap());
    assert_eq!(
        asked,
        ["layers/body.png", "layers/body.normals.png", "shine.png"]
    );
}

#[test]
fn project_files_match_saved_bytes_with_manifest_last() {
    let dir = scratch("file-list");
    save_project(&sample(), dir.path()).unwrap();
    let listed = project_files(&sample()).unwrap();
    assert_eq!(listed.last().unwrap().0, MANIFEST);
    let mut listed: Vec<(PathBuf, Vec<u8>)> = listed
        .into_iter()
        .map(|(rel, bytes)| (dir.path().join(rel), bytes))
        .collect();
    listed.sort();
    assert_eq!(listed, files(dir.path()));
}
