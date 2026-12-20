use crate::error::StudioError;
use kilnlight_core::color::Rgba8;
use kilnlight_core::document::Document;
use kilnlight_io::project::{load_project, save_project};
use kilnlight_light::color_oklab::nearest_oklab;
use serde_json::{Value, json};
use std::path::Path;

/// Snap off-palette pixels and drop isolated strays. Idempotent.
///
/// ```
/// use kilnlight_studio::critic::repair::repair_document;
/// use kilnlight_core::document::{Document, Layer};
/// use kilnlight_core::palette::Palette;
/// use kilnlight_core::pixels::PixelBuffer;
/// use kilnlight_core::color::Rgba8;
/// let mut doc = Document::new(2, 2).unwrap();
/// doc.palette = Palette::new(vec![Rgba8 { r: 0, g: 0, b: 0, a: 255 }]).unwrap();
/// let mut px = PixelBuffer::new(2, 2).unwrap();
/// px.set(0, 0, Rgba8 { r: 1, g: 2, b: 3, a: 255 }).unwrap();
/// doc.layers.push(Layer::new("ink".into(), "layers/ink.png".into(), px));
/// let n = repair_document(&mut doc);
/// assert!(n > 0);
/// assert_eq!(repair_document(&mut doc), 0);
/// ```
pub fn repair_project(project: &Path) -> Result<Value, StudioError> {
    let mut doc = load_project(project).map_err(|e| {
        StudioError::new(
            "E_BUILD_IO",
            "",
            e.to_string(),
            "open a built .kiln project",
        )
    })?;
    let changed = repair_document(&mut doc);
    if changed > 0 {
        save_project(&doc, project).map_err(|e| {
            StudioError::new(
                "E_BUILD_IO",
                "",
                e.to_string(),
                "could not save the repaired project",
            )
        })?;
    }
    Ok(json!({
        "ok": true,
        "command": "critic repair",
        "changed_px": changed,
    }))
}

pub fn repair_document(doc: &mut Document) -> u32 {
    let palette = doc.palette.clone();
    let mut changed = 0u32;
    for layer in &mut doc.layers {
        let w = layer.pixels.width();
        let h = layer.pixels.height();
        if !palette.colors().is_empty() {
            for y in 0..h {
                for x in 0..w {
                    let px = layer.pixels.get(x, y).unwrap();
                    if px.a == 0 {
                        continue;
                    }
                    if palette
                        .colors()
                        .iter()
                        .any(|c| c.r == px.r && c.g == px.g && c.b == px.b)
                    {
                        continue;
                    }
                    if let Some(i) = nearest_oklab(&palette, px) {
                        let mut snapped = palette.colors()[i as usize];
                        snapped.a = px.a;
                        let _ = layer.pixels.set(x, y, snapped);
                        changed += 1;
                    }
                }
            }
        }
        if layer.is_emissive {
            continue;
        }
        let snapshot = layer.pixels.clone();
        for y in 0..h {
            for x in 0..w {
                let px = snapshot.get(x, y).unwrap();
                if px.a == 0 {
                    continue;
                }
                if isolated(&snapshot, x, y) {
                    let _ = layer.pixels.set(x, y, Rgba8::TRANSPARENT);
                    changed += 1;
                }
            }
        }
    }
    changed
}

fn isolated(buf: &kilnlight_core::pixels::PixelBuffer, x: u32, y: u32) -> bool {
    let w = buf.width();
    let h = buf.height();
    for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
        for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
            if (nx, ny) == (x, y) {
                continue;
            }
            if buf.get(nx, ny).is_some_and(|p| p.a != 0) {
                return false;
            }
        }
    }
    true
}
