use crate::error::StudioError;
use crate::hash::fnv1a64;
use kilnlight_core::compose::flatten;
use kilnlight_io::project::load_project;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

/// Stable JSON diff of two critic snapshots (`blueprint.json` + `project/`).
///
/// ```
/// use kilnlight_studio::critic::diff::diff_values;
/// let a = serde_json::json!({"lighting": {"haze": {"max_strength": 90}}});
/// let b = serde_json::json!({"lighting": {"haze": {"max_strength": 140}}});
/// assert_eq!(diff_values(&a, &b)[0]["path"], "/lighting/haze/max_strength");
/// ```
pub fn diff_snapshots(a: &Path, b: &Path) -> Result<Value, StudioError> {
    let bp_a = read_json(&a.join("blueprint.json"))?;
    let bp_b = read_json(&b.join("blueprint.json"))?;
    let blueprint = diff_values(&bp_a, &bp_b);
    let doc_a = load_project(&a.join("project")).map_err(load_err)?;
    let doc_b = load_project(&b.join("project")).map_err(load_err)?;
    let mut layers = Vec::new();
    for layer in &doc_a.layers {
        let other = doc_b.layers.iter().find(|l| l.name == layer.name);
        let (changed, hash_b) = match other {
            Some(o) => (
                changed_px(layer.pixels.as_bytes(), o.pixels.as_bytes()),
                hex(fnv1a64(&[o.pixels.as_bytes()])),
            ),
            None => (layer.pixels.as_bytes().len() as u32 / 4, String::new()),
        };
        if changed > 0 || other.is_none() {
            layers.push(json!({
                "id": layer.name,
                "changed_px": changed,
                "hash_a": hex(fnv1a64(&[layer.pixels.as_bytes()])),
                "hash_b": hash_b,
            }));
        }
    }
    Ok(json!({
        "blueprint": blueprint,
        "layers": layers,
        "lights_changed": doc_a.lights != doc_b.lights,
        "flat_png_changed": flatten_unlit(&doc_a)? != flatten_unlit(&doc_b)?,
    }))
}

pub fn diff_values(a: &Value, b: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    walk("", a, b, &mut out);
    out
}

fn walk(path: &str, a: &Value, b: &Value, out: &mut Vec<Value>) {
    match (a, b) {
        (Value::Object(ma), Value::Object(mb)) => {
            let mut keys: Vec<&String> = ma.keys().chain(mb.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                let child = format!("{path}/{k}");
                match (ma.get(k), mb.get(k)) {
                    (Some(va), Some(vb)) => walk(&child, va, vb, out),
                    (Some(va), None) => out.push(json!({"path": child, "a": va, "b": null})),
                    (None, Some(vb)) => out.push(json!({"path": child, "a": null, "b": vb})),
                    (None, None) => {}
                }
            }
        }
        (Value::Array(aa), Value::Array(bb)) if aa.len() == bb.len() => {
            for (i, (va, vb)) in aa.iter().zip(bb).enumerate() {
                walk(&format!("{path}/{i}"), va, vb, out);
            }
        }
        _ if a != b => {
            out.push(json!({"path": if path.is_empty() { "/" } else { path }, "a": a, "b": b}))
        }
        _ => {}
    }
}

fn changed_px(a: &[u8], b: &[u8]) -> u32 {
    if a.len() != b.len() {
        return (a.len().max(b.len()) / 4) as u32;
    }
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(x, y)| x != y)
        .count() as u32
}

fn flatten_unlit(doc: &kilnlight_core::document::Document) -> Result<Vec<u8>, StudioError> {
    let refs: Vec<_> = doc
        .layers
        .iter()
        .filter(|l| l.visible)
        .map(|l| (&l.pixels, l.opacity))
        .collect();
    flatten(doc.width, doc.height, &refs)
        .map(|p| p.as_bytes().to_vec())
        .map_err(|e| {
            StudioError::new(
                "E_BUILD_IO",
                "",
                e.to_string(),
                "rebuild the snapshot project",
            )
        })
}

fn read_json(path: &Path) -> Result<Value, StudioError> {
    let bytes = fs::read(path).map_err(io_err)?;
    serde_json::from_slice(&bytes).map_err(|e| {
        StudioError::new(
            "E_CRITIC_REPORT",
            "",
            e.to_string(),
            "snapshot needs blueprint.json",
        )
    })
}

fn hex(v: u64) -> String {
    format!("{v:016x}")
}

fn load_err(e: kilnlight_io::error::Error) -> StudioError {
    StudioError::new(
        "E_BUILD_IO",
        "",
        e.to_string(),
        "snapshot needs a project/ folder",
    )
}

fn io_err(e: std::io::Error) -> StudioError {
    StudioError::new("E_BUILD_IO", "", e.to_string(), "check the snapshot path")
}
