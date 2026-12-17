use crate::error::{Error, Result};
use crate::lights::Lights;
use crate::palette::Palette;
use crate::pixels::PixelBuffer;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

pub const SCHEMA_VERSION: u32 = 1;

/// A project manifest plus in-memory layer pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Document {
    pub schema: u32,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    #[serde(default)]
    pub palette: Palette,
    pub frames: Vec<Frame>,
    /// Bottom to top.
    #[serde(default)]
    pub layers: Vec<Layer>,
    /// Named frame ranges (animation tags).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<Tag>,
    #[serde(default)]
    pub lights: Lights,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Frame {
    pub duration_ms: u32,
}

/// A named frame range, inclusive on both ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Tag {
    pub name: String,
    pub from: usize,
    pub to: usize,
    #[serde(default)]
    pub direction: Direction,
    /// 0 = loop forever.
    #[serde(default)]
    pub repeat: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Forward,
    Reverse,
    PingPong,
    PingPongReverse,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Layer {
    pub name: String,
    /// Path of the layer's PNG strip, relative to the project directory.
    pub source: String,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default = "opaque")]
    pub opacity: u8,
    /// Path of the layer's normal-map strip, relative to the project directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normals: Option<String>,
    /// Not serialised; filled by the loader from `source`.
    #[serde(skip)]
    #[schemars(skip)]
    pub pixels: PixelBuffer,
    /// Not serialised; filled by the loader from `normals`.
    #[serde(skip)]
    #[schemars(skip)]
    pub normal_pixels: Option<PixelBuffer>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn yes() -> bool {
    true
}

fn opaque() -> u8 {
    255
}

impl Document {
    /// One 100 ms frame, no layers, empty palette, default lights.
    ///
    /// Each layer's pixels are one horizontal strip: frame `i` occupies
    /// x in `i * width .. (i + 1) * width`. Unknown JSON fields are kept in `extra`.
    ///
    /// ```
    /// use kilnlight_core::document::Document;
    /// let doc = Document::new(16, 16).unwrap();
    /// let back = Document::from_json(&doc.to_json()).unwrap();
    /// assert_eq!(back.width, 16);
    /// ```
    pub fn new(width: u32, height: u32) -> Result<Document> {
        let doc = Document {
            schema: SCHEMA_VERSION,
            width,
            height,
            palette: Palette::default(),
            frames: vec![Frame { duration_ms: 100 }],
            layers: Vec::new(),
            tags: Vec::new(),
            lights: Lights::default(),
            extra: Map::new(),
        };
        doc.check_structure()?;
        Ok(doc)
    }

    /// Width of every layer's pixel strip.
    pub fn strip_width(&self) -> u32 {
        self.width * self.frames.len() as u32
    }

    pub fn layer_index(&self, name: &str) -> Result<usize> {
        self.layers
            .iter()
            .position(|l| l.name == name)
            .ok_or_else(|| Error::LayerNotFound(name.to_string()))
    }

    /// Parses and structurally checks a manifest. Layer pixels are left empty;
    /// the loader fills them and then calls [`Document::validate`].
    pub fn from_json(json: &str) -> Result<Document> {
        let doc: Document =
            serde_json::from_str(json).map_err(|e| Error::InvalidDocument(e.to_string()))?;
        if doc.schema != SCHEMA_VERSION {
            return Err(Error::UnsupportedSchema(doc.schema));
        }
        doc.check_structure()?;
        Ok(doc)
    }

    /// Stable, pretty JSON with a trailing newline (same document, same bytes).
    pub fn to_json(&self) -> String {
        let mut s = serde_json::to_string_pretty(self).expect("document is always serialisable");
        s.push('\n');
        s
    }

    /// Full check, including that every layer's pixel and normal strips match the strip size.
    pub fn validate(&self) -> Result<()> {
        self.check_structure()?;
        let expected = self.strip_width() as usize * self.height as usize * 4;
        for l in &self.layers {
            let strips = std::iter::once(&l.pixels).chain(l.normal_pixels.as_ref());
            for actual in strips.map(|p| p.as_bytes().len()) {
                if actual != expected {
                    return Err(Error::SizeMismatch { expected, actual });
                }
            }
        }
        Ok(())
    }

    fn check_structure(&self) -> Result<()> {
        if self.width == 0 || self.height == 0 {
            return Err(Error::ZeroSize);
        }
        if self.frames.is_empty() {
            return Err(Error::InvalidDocument("frames must not be empty".into()));
        }
        let strip = (self.width as u64) * (self.frames.len() as u64);
        if strip > u32::MAX as u64 {
            return Err(Error::InvalidDocument("width * frames is too large".into()));
        }
        let mut seen = BTreeSet::new();
        for l in &self.layers {
            if l.name.is_empty() {
                return Err(Error::InvalidDocument(
                    "layer name must not be empty".into(),
                ));
            }
            if !seen.insert(l.name.as_str()) {
                return Err(Error::DuplicateLayer(l.name.clone()));
            }
        }
        for t in &self.tags {
            if t.from > t.to || t.to >= self.frames.len() {
                return Err(Error::InvalidDocument(format!(
                    "tag {:?} is outside the frames",
                    t.name
                )));
            }
        }
        if self
            .lights
            .key
            .as_ref()
            .is_some_and(|k| k.direction == [0, 0, 0])
        {
            return Err(Error::InvalidDocument(
                "key light direction must not be [0, 0, 0]".into(),
            ));
        }
        Ok(())
    }
}
