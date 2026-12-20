use crate::color::Rgba8;
use crate::document::{Document, Layer};
use crate::error::{Error, Result};
use crate::lights::{LightingPreset, Lights};
use crate::palette::Palette;
use crate::pixels::PixelBuffer;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Every document mutation. JSON shape: `{"type": "add_layer", "params": {...}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "type",
    content = "params",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Op {
    /// Adds a transparent layer; `index` defaults to the top.
    AddLayer {
        name: String,
        #[serde(default)]
        index: Option<usize>,
    },
    RemoveLayer {
        name: String,
    },
    RenameLayer {
        name: String,
        to: String,
    },
    SetLayerVisible {
        name: String,
        visible: bool,
    },
    SetLayerOpacity {
        name: String,
        opacity: u8,
    },
    /// Sets cinematic flags on one layer. A field left out is unchanged; at least one must be given.
    /// Effect settings themselves (`lights.shadows`, `haze`, `shafts`, `bloom`, `dust`) are edited with `set_lights`.
    SetLayerCinematic {
        layer: String,
        #[serde(default)]
        depth: Option<u8>,
        #[serde(default)]
        casts_shadow: Option<bool>,
        #[serde(default)]
        receives_shadow: Option<bool>,
        #[serde(default)]
        is_aperture_mask: Option<bool>,
        #[serde(default)]
        is_emissive: Option<bool>,
    },
    SetPalette {
        colors: Palette,
    },
    /// Coordinates are inside one frame.
    SetPixels {
        layer: String,
        frame: usize,
        pixels: Vec<PixelEdit>,
    },
    /// Replaces all scene lights.
    SetLights {
        lights: Lights,
    },
    /// Replaces the layer's whole normal-map strip (ADR 0005 encoding). Pixels not listed carry no normal and
    /// face the viewer. `normals` must not be empty.
    SetLayerNormals {
        layer: String,
        normals: Vec<NormalEdit>,
    },
    /// Removes the layer's authored normals so they are derived from its silhouette again. Does nothing if the
    /// layer has none.
    ClearLayerNormals {
        layer: String,
    },
    /// Adds or replaces a palette ramp (palette indices, darkest first; 2 to 32 entries, all opaque).
    SetRamp {
        name: String,
        indices: Vec<u8>,
    },
    /// Removes a ramp. Fails with `E_INVALID_DOCUMENT` if no ramp has that name.
    DeleteRamp {
        name: String,
    },
    /// Adds or replaces a document lighting preset. `name` must match `[a-z0-9][a-z0-9_-]{0,31}`.
    SetPreset {
        name: String,
        preset: LightingPreset,
    },
    /// Removes a document preset. Fails with `E_PRESET_NOT_FOUND` if absent (built-ins are not in the document).
    DeletePreset {
        name: String,
    },
    /// Copies a document preset into the scene: `lights` always; `palette` and `ramps` only when the preset has them.
    ApplyPreset {
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PixelEdit {
    pub x: u32,
    pub y: u32,
    pub color: Rgba8,
}

/// One normal-map pixel of a [`Op::SetLayerNormals`]; `x` and `y` are inside frame `frame`. Alpha 0 means "no
/// normal"; otherwise every colour channel must be 1..=255 (component = channel − 128, so −127..=127).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NormalEdit {
    pub frame: usize,
    pub x: u32,
    pub y: u32,
    pub color: Rgba8,
}

/// Returns the edited copy; `doc` is never changed.
///
/// ```
/// use kilnlight_core::{document::Document, ops::{apply, Op}};
/// let doc = Document::new(4, 4).unwrap();
/// let next = apply(&doc, &Op::AddLayer { name: "body".into(), index: None }).unwrap();
/// assert_eq!(next.layers.len(), 1);
/// assert!(doc.layers.is_empty());
/// ```
pub fn apply(doc: &Document, op: &Op) -> Result<Document> {
    let mut next = doc.clone();
    match op {
        Op::AddLayer { name, index } => {
            let len = next.layers.len();
            let at = index.unwrap_or(len);
            if at > len {
                return Err(Error::IndexOutOfRange { index: at, len });
            }
            let layer = Layer::new(
                name.clone(),
                format!("layers/{name}.png"),
                PixelBuffer::new(next.strip_width(), next.height)?,
            );
            next.layers.insert(at, layer);
        }
        Op::RemoveLayer { name } => {
            let i = next.layer_index(name)?;
            next.layers.remove(i);
        }
        Op::RenameLayer { name, to } => {
            let i = next.layer_index(name)?;
            next.layers[i].name = to.clone();
        }
        Op::SetLayerVisible { name, visible } => {
            let i = next.layer_index(name)?;
            next.layers[i].visible = *visible;
        }
        Op::SetLayerOpacity { name, opacity } => {
            let i = next.layer_index(name)?;
            next.layers[i].opacity = *opacity;
        }
        Op::SetLayerCinematic {
            layer,
            depth,
            casts_shadow,
            receives_shadow,
            is_aperture_mask,
            is_emissive,
        } => {
            let i = next.layer_index(layer)?;
            if depth.is_none()
                && casts_shadow.is_none()
                && receives_shadow.is_none()
                && is_aperture_mask.is_none()
                && is_emissive.is_none()
            {
                return Err(Error::InvalidDocument(
                    "set_layer_cinematic needs at least one of depth, casts_shadow, receives_shadow, is_aperture_mask, is_emissive".into(),
                ));
            }
            let l = &mut next.layers[i];
            if let Some(v) = depth {
                l.depth = *v;
            }
            if let Some(v) = casts_shadow {
                l.casts_shadow = *v;
            }
            if let Some(v) = receives_shadow {
                l.receives_shadow = *v;
            }
            if let Some(v) = is_aperture_mask {
                l.is_aperture_mask = *v;
            }
            if let Some(v) = is_emissive {
                l.is_emissive = *v;
            }
        }
        Op::SetPalette { colors } => next.palette = colors.clone(),
        Op::SetPixels {
            layer,
            frame,
            pixels,
        } => {
            let len = next.frames.len();
            if *frame >= len {
                return Err(Error::IndexOutOfRange { index: *frame, len });
            }
            let (w, h) = (next.width, next.height);
            let i = next.layer_index(layer)?;
            let buf = &mut next.layers[i].pixels;
            for p in pixels {
                if p.x >= w || p.y >= h {
                    return Err(Error::OutOfBounds { x: p.x, y: p.y });
                }
                buf.set(*frame as u32 * w + p.x, p.y, p.color)?;
            }
        }
        Op::SetLights { lights } => next.lights = lights.clone(),
        Op::SetLayerNormals { layer, normals } => {
            if normals.is_empty() {
                return Err(Error::InvalidDocument(
                    "normals must not be empty; use clear_layer_normals to remove them".into(),
                ));
            }
            let (w, h, frames) = (next.width, next.height, next.frames.len());
            let i = next.layer_index(layer)?;
            let mut strip = PixelBuffer::new(next.strip_width(), h)?;
            for e in normals {
                if e.frame >= frames {
                    return Err(Error::IndexOutOfRange {
                        index: e.frame,
                        len: frames,
                    });
                }
                if e.x >= w || e.y >= h {
                    return Err(Error::OutOfBounds { x: e.x, y: e.y });
                }
                let c = e.color;
                if c.a != 0 && (c.r == 0 || c.g == 0 || c.b == 0) {
                    return Err(Error::InvalidNormal { x: e.x, y: e.y });
                }
                strip.set(e.frame as u32 * w + e.x, e.y, c)?;
            }
            let path = match &next.layers[i].normals {
                Some(path) => path.clone(),
                None => {
                    let path = format!("layers/{layer}_normal.png");
                    let taken =
                        |l: &Layer| l.source == path || l.normals.as_deref() == Some(path.as_str());
                    if next.layers.iter().any(taken) {
                        return Err(Error::InvalidDocument(format!(
                            "{path:?} is already used by another layer; rename that layer first"
                        )));
                    }
                    path
                }
            };
            next.layers[i].normals = Some(path);
            next.layers[i].normal_pixels = Some(strip);
        }
        Op::ClearLayerNormals { layer } => {
            let i = next.layer_index(layer)?;
            next.layers[i].normals = None;
            next.layers[i].normal_pixels = None;
        }
        Op::SetRamp { name, indices } => {
            next.ramps.insert(name.clone(), indices.clone());
        }
        Op::DeleteRamp { name } => {
            if next.ramps.remove(name).is_none() {
                return Err(Error::InvalidDocument(format!(
                    "no ramp named {name:?}; check the name against document.ramps"
                )));
            }
        }
        Op::SetPreset { name, preset } => {
            next.presets.insert(name.clone(), preset.clone());
        }
        Op::DeletePreset { name } => {
            if next.presets.remove(name).is_none() {
                return Err(Error::PresetNotFound(name.clone()));
            }
        }
        Op::ApplyPreset { name } => {
            let p = next
                .presets
                .get(name)
                .ok_or_else(|| Error::PresetNotFound(name.clone()))?
                .clone();
            next.lights = p.lights;
            if let Some(palette) = p.palette {
                next.palette = palette;
            }
            if let Some(ramps) = p.ramps {
                next.ramps = ramps;
            }
        }
    }
    next.validate()?;
    Ok(next)
}

/// Current document plus undo/redo snapshots. Undo restores the exact prior value.
///
/// ```
/// use kilnlight_core::{document::Document, ops::{History, Op}};
/// let mut h = History::new(Document::new(4, 4).unwrap());
/// h.apply(&Op::AddLayer { name: "a".into(), index: None }).unwrap();
/// assert!(h.undo());
/// assert!(h.current().layers.is_empty());
/// ```
#[derive(Debug, Clone)]
pub struct History {
    current: Document,
    undo: Vec<Document>,
    redo: Vec<Document>,
}

impl History {
    pub fn new(doc: Document) -> History {
        History {
            current: doc,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn current(&self) -> &Document {
        &self.current
    }

    /// On error nothing changes.
    pub fn apply(&mut self, op: &Op) -> Result<()> {
        let next = apply(&self.current, op)?;
        self.undo.push(std::mem::replace(&mut self.current, next));
        self.redo.clear();
        Ok(())
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.current, prev));
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.current, next));
        true
    }
}
