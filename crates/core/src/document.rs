use crate::error::{Error, Result};
use crate::lights::{LightingPreset, Lights, valid_preset_name};
use crate::palette::Palette;
use crate::pixels::PixelBuffer;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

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
    /// Named palette ramps: palette indices, darkest first. Used by `lights.snap = ramp`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ramps: BTreeMap<String, Vec<u8>>,
    #[serde(default)]
    pub lights: Lights,
    /// Named lighting presets (`ops::Op::ApplyPreset` copies one into `lights`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub presets: BTreeMap<String, LightingPreset>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `[a-z0-9][a-z0-9_-]{0,31}`: names that are safe as folder names (ramps and presets).
pub(crate) fn is_slug(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=32).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-')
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
    /// Distance plane for cinematic effects: 0 = nearest the viewer, 255 = farthest. Default 128.
    #[serde(default = "default_depth", skip_serializing_if = "is_default_depth")]
    pub depth: u8,
    /// Opaque pixels of this layer shadow layers behind them (needs `lights.shadows.enabled`). Default false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub casts_shadow: bool,
    /// Default true; false exempts the layer from occluder shadows.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub receives_shadow: bool,
    /// Opaque pixels are the opening light shafts pass through. Default false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_aperture_mask: bool,
    /// Opaque pixels are glow sources for bloom. Default false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_emissive: bool,
    /// Point lights and glows pass this layer by: scenery that is physically elsewhere. Default false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_point_light: bool,
    /// The pixels already show the form in the key light: `normals` serve the point lights only. Default false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub painted_form: bool,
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

/// Default `Layer.depth`: mid-scene. 0 is nearest to the viewer, 255 farthest.
pub const DEFAULT_DEPTH: u8 = 128;

fn default_depth() -> u8 {
    DEFAULT_DEPTH
}

fn is_default_depth(d: &u8) -> bool {
    *d == DEFAULT_DEPTH
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_true(b: &bool) -> bool {
    *b
}

fn yes() -> bool {
    true
}

fn opaque() -> u8 {
    255
}

impl Layer {
    /// A visible, fully opaque layer with default cinematic flags and no authored normals.
    ///
    /// ```
    /// use kilnlight_core::{document::Layer, pixels::PixelBuffer};
    /// let l = Layer::new("a".into(), "layers/a.png".into(), PixelBuffer::new(2, 2).unwrap());
    /// assert_eq!((l.depth, l.casts_shadow, l.receives_shadow), (128, false, true));
    /// ```
    pub fn new(name: String, source: String, pixels: PixelBuffer) -> Layer {
        Layer {
            name,
            source,
            visible: true,
            opacity: 255,
            normals: None,
            depth: DEFAULT_DEPTH,
            casts_shadow: false,
            receives_shadow: true,
            is_aperture_mask: false,
            is_emissive: false,
            no_point_light: false,
            painted_form: false,
            pixels,
            normal_pixels: None,
            extra: Map::new(),
        }
    }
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
            ramps: BTreeMap::new(),
            lights: Lights::default(),
            presets: BTreeMap::new(),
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
        self.lights.validate()?;
        check_emissive(&self.lights, &self.palette, "")?;
        check_tints(&self.lights, &self.palette, "")?;
        check_ramps(&self.ramps, &self.palette, "")?;
        for (name, p) in &self.presets {
            if !valid_preset_name(name) {
                return Err(Error::InvalidDocument(format!(
                    "preset name {name:?} must match [a-z0-9][a-z0-9_-]{{0,31}}"
                )));
            }
            p.lights
                .validate()
                .map_err(|e| Error::InvalidDocument(format!("preset {name:?}: {e}")))?;
            let palette = p.palette.as_ref().unwrap_or(&self.palette);
            check_emissive(&p.lights, palette, &format!("preset {name:?}: "))?;
            check_tints(&p.lights, palette, &format!("preset {name:?}: "))?;
            if let Some(ramps) = &p.ramps {
                check_ramps(ramps, palette, &format!("preset {name:?}: "))?;
            }
        }
        Ok(())
    }
}

/// `bloom.emissive_indices` must address real, opaque palette entries; `ctx` prefixes the message.
fn check_emissive(lights: &Lights, palette: &Palette, ctx: &str) -> Result<()> {
    let colors = palette.colors();
    for &i in &lights.bloom.emissive_indices {
        match colors.get(usize::from(i)) {
            None => {
                return Err(Error::InvalidDocument(format!(
                    "{ctx}lights.bloom.emissive_indices uses palette index {i} but the palette has {} colours; fix the list or the palette",
                    colors.len()
                )));
            }
            Some(c) if c.a == 0 => {
                return Err(Error::InvalidDocument(format!(
                    "{ctx}lights.bloom.emissive_indices uses palette index {i}, which is transparent"
                )));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

/// `lights.tints` must address real, opaque palette entries; `ctx` prefixes the message.
fn check_tints(lights: &Lights, palette: &Palette, ctx: &str) -> Result<()> {
    for t in &lights.tints {
        let known = |i: &u8| {
            palette
                .colors()
                .get(usize::from(*i))
                .is_some_and(|c| c.a != 0)
        };
        if let Some(i) = t.near.iter().chain(&t.far).find(|i| !known(i)) {
            return Err(Error::InvalidDocument(format!(
                "{ctx}lights.tints for ramp {:?} uses palette index {i}, which is not an opaque colour; remove that tint",
                t.ramp
            )));
        }
    }
    Ok(())
}

/// Ramp rules shared by `Document.ramps` and `LightingPreset.ramps`; `ctx` prefixes every message.
fn check_ramps(ramps: &BTreeMap<String, Vec<u8>>, palette: &Palette, ctx: &str) -> Result<()> {
    for (name, indices) in ramps {
        if !is_slug(name) {
            return Err(Error::InvalidDocument(format!(
                "{ctx}ramp name {name:?} must match [a-z0-9][a-z0-9_-]{{0,31}}"
            )));
        }
        if !(2..=32).contains(&indices.len()) {
            return Err(Error::InvalidDocument(format!(
                "{ctx}ramp {name:?} needs 2 to 32 palette indices, has {}",
                indices.len()
            )));
        }
        let colors = palette.colors();
        for &i in indices {
            match colors.get(usize::from(i)) {
                None => {
                    return Err(Error::InvalidDocument(format!(
                        "{ctx}ramp {name:?} uses palette index {i} but the palette has {} colours; fix the ramp or the palette",
                        colors.len()
                    )));
                }
                Some(c) if c.a == 0 => {
                    return Err(Error::InvalidDocument(format!(
                        "{ctx}ramp {name:?} uses palette index {i}, which is transparent"
                    )));
                }
                Some(_) => {}
            }
        }
    }
    Ok(())
}
