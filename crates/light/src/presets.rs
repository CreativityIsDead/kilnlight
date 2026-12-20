//! Built-in lighting presets and preset lookup. Built-ins are code, sized to the frame, and carry no palette or
//! ramps, so applying one is exactly a `SetLights` (ADR 0009 §4).

use kilnlight_core::color::Rgba8;
use kilnlight_core::document::Document;
use kilnlight_core::error::{Error, Result};
use kilnlight_core::lights::{Dither, KeyLight, LightingPreset, Lights, PointLight, SnapMode};
use kilnlight_core::ops::Op;

const NAMES: [&str; 6] = [
    "hit-flash",
    "moonlight",
    "overcast",
    "sunset",
    "torch",
    "underwater",
];

/// The six built-in names, sorted.
pub fn builtin_names() -> &'static [&'static str] {
    &NAMES
}

fn rgb(r: u8, g: u8, b: u8) -> Rgba8 {
    Rgba8 { r, g, b, a: 255 }
}

fn key(direction: [i16; 3], color: Rgba8, intensity: u8) -> Option<KeyLight> {
    Some(KeyLight {
        direction,
        color,
        intensity,
    })
}

/// Built-in preset tuned for a `w`×`h` frame (the torch position scales with the frame). `None` if unknown.
///
/// ```
/// use kilnlight_light::presets::builtin;
/// assert!(builtin("torch", 32, 32).is_some());
/// assert!(builtin("nope", 32, 32).is_none());
/// ```
pub fn builtin(name: &str, w: u32, h: u32) -> Option<LightingPreset> {
    let side = w.max(h).clamp(1, 4096);
    let lights = match name {
        // Warm low point light near the lower middle of the frame, hard four-step bands.
        "torch" => Lights {
            ambient: 40,
            points: vec![PointLight {
                x: (w / 2) as i32,
                y: (h * 2 / 3) as i32,
                height: (side / 4).max(2) as u16,
                radius: side as u16,
                color: rgb(255, 160, 60),
                intensity: 255,
            }],
            bands: 4,
            ..Lights::default()
        },
        // Dim cool key from above and slightly left.
        "moonlight" => Lights {
            ambient: 36,
            key: key([-1, 2, 2], rgb(140, 180, 255), 150),
            bands: 4,
            ..Lights::default()
        },
        // Warm low-angle key from the right, warm fill.
        "sunset" => Lights {
            ambient: 70,
            key: key([3, 1, 1], rgb(255, 140, 80), 230),
            bands: 4,
            ..Lights::default()
        },
        // Strong ambient, weak soft key, smooth.
        "overcast" => Lights {
            ambient: 150,
            key: key([0, 1, 3], rgb(220, 220, 220), 60),
            ..Lights::default()
        },
        // ADR 0005 never brightens above the base colour, so this is a hard red key with no ambient.
        "hit-flash" => Lights {
            ambient: 0,
            key: key([-1, 1, 2], rgb(255, 48, 48), 255),
            bands: 2,
            ..Lights::default()
        },
        // Cool ambient, weak key, six bands with Bayer 4x4 dithering.
        "underwater" => Lights {
            ambient: 90,
            key: key([0, 3, 1], rgb(80, 180, 200), 70),
            bands: 6,
            snap: SnapMode::Rgb,
            dither: Dither::Bayer4,
            ..Lights::default()
        },
        _ => return None,
    };
    Some(LightingPreset {
        lights,
        palette: None,
        ramps: None,
    })
}

/// The document's preset if it has one with this name, else the built-in. `Err(PresetNotFound)` otherwise.
pub fn resolve(doc: &Document, name: &str) -> Result<LightingPreset> {
    doc.presets
        .get(name)
        .cloned()
        .or_else(|| builtin(name, doc.width, doc.height))
        .ok_or_else(|| Error::PresetNotFound(name.to_string()))
}

/// Sorted, de-duplicated names: document presets plus built-ins (a document preset shadows its built-in).
pub fn all_names(doc: &Document) -> Vec<String> {
    let mut names: Vec<String> = doc.presets.keys().cloned().collect();
    names.extend(
        NAMES
            .iter()
            .filter(|n| !doc.presets.contains_key(**n))
            .map(|n| n.to_string()),
    );
    names.sort();
    names
}

/// The single op that applies preset `name`: `ApplyPreset` for a document preset, `SetLights` for a built-in.
///
/// ```
/// use kilnlight_core::{document::Document, ops::apply};
/// use kilnlight_light::presets::op_to_apply;
/// let doc = Document::new(16, 16).unwrap();
/// let lit = apply(&doc, &op_to_apply(&doc, "torch").unwrap()).unwrap();
/// assert_eq!(lit.lights.bands, 4);
/// ```
pub fn op_to_apply(doc: &Document, name: &str) -> Result<Op> {
    if doc.presets.contains_key(name) {
        return Ok(Op::ApplyPreset {
            name: name.to_string(),
        });
    }
    let p = builtin(name, doc.width, doc.height)
        .ok_or_else(|| Error::PresetNotFound(name.to_string()))?;
    Ok(Op::SetLights { lights: p.lights })
}
