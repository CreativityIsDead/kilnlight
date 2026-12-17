use crate::color::Rgba8;
use crate::document::{Document, Layer};
use crate::error::{Error, Result};
use crate::lights::Lights;
use crate::palette::Palette;
use crate::pixels::PixelBuffer;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Map;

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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PixelEdit {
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
            let layer = Layer {
                name: name.clone(),
                source: format!("layers/{name}.png"),
                visible: true,
                opacity: 255,
                normals: None,
                pixels: PixelBuffer::new(next.strip_width(), next.height)?,
                normal_pixels: None,
                extra: Map::new(),
            };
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
