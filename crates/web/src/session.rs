use kilnlight_core::compose::{NormalY, flatten, scale};
use kilnlight_core::document::{Direction, Document};
use kilnlight_core::error::Error as CoreError;
use kilnlight_core::lights::{
    BloomConfig, DepthHaze, DustMotes, KeyLight, LightShaft, Lights, ShadowConfig,
};
use kilnlight_core::ops::{History, Op, apply};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::aseprite::{AseOptions, read_aseprite_with};
use kilnlight_io::error::Error as IoError;
use kilnlight_io::export::{ExportOptions, NormalSheets, export_files};
use kilnlight_io::normals::normal_edits_for;
use kilnlight_io::palette_formats::{PaletteFormat, parse_palette};
use kilnlight_io::png::{encode_png, png_document};
use kilnlight_io::project::{load_project_with, project_files};
use kilnlight_light::normals::derive_normals;
use kilnlight_light::presets::{all_names, op_to_apply};
use kilnlight_light::render::{normal_strips, render_lit_with_effects};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

/// Built-in preset applied (as one undoable op) when an imported `.aseprite` or `.png` still has default lights.
pub const STARTER_PRESET: &str = "overcast";

/// Files kept from an in-memory export for the browser download (per-layer sheets are left to the CLI).
const SHEET_FILES: [&str; 3] = ["flat.png", "normals.png", "export.json"];

/// An error for the page, with the same fields as the CLI error object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewError {
    pub code: String,
    pub message: String,
    pub hint: String,
}

impl ViewError {
    pub fn new(code: &str, message: impl Into<String>, hint: &str) -> ViewError {
        ViewError {
            code: code.into(),
            message: message.into(),
            hint: hint.into(),
        }
    }

    /// Describes a missing entry in a prepared save-file list.
    pub fn index_out_of_range(index: usize, len: usize) -> ViewError {
        ViewError::new(
            "E_INDEX_OUT_OF_RANGE",
            format!("save file index {index} is out of range for {len} prepared files"),
            "call prepare_save first and use an index below its returned count",
        )
    }

    pub fn to_json(&self) -> String {
        json!({ "code": self.code, "message": self.message, "hint": self.hint }).to_string()
    }
}

impl From<CoreError> for ViewError {
    fn from(e: CoreError) -> ViewError {
        ViewError::new(e.code(), e.to_string(), e.hint())
    }
}

impl From<IoError> for ViewError {
    fn from(e: IoError) -> ViewError {
        ViewError::new(e.code(), e.to_string(), e.hint())
    }
}

fn crop_frame(doc: &Document, strip: &PixelBuffer, index: usize) -> Result<PixelBuffer, ViewError> {
    if index >= doc.frames.len() {
        return Err(CoreError::IndexOutOfRange {
            index,
            len: doc.frames.len(),
        }
        .into());
    }
    let (w, h) = (doc.width as usize, doc.height as usize);
    let row = doc.strip_width() as usize * 4;
    let bytes = (0..h)
        .flat_map(|y| {
            let start = y * row + index * w * 4;
            &strip.as_bytes()[start..start + w * 4]
        })
        .copied()
        .collect();
    Ok(PixelBuffer::from_raw(w as u32, h as u32, bytes)?)
}

/// The visible layers of `doc`, lit (with or without cinematic passes) or not, flattened with their opacity.
fn render_flat(doc: &Document, lit: bool, effects: bool) -> Result<PixelBuffer, ViewError> {
    let strips: Vec<PixelBuffer> = if lit {
        render_lit_with_effects(doc, effects)
    } else {
        doc.layers.iter().map(|l| l.pixels.clone()).collect()
    };
    let visible: Vec<_> = doc
        .layers
        .iter()
        .zip(&strips)
        .filter(|(l, _)| l.visible)
        .map(|(l, s)| (s, l.opacity))
        .collect();
    Ok(flatten(doc.strip_width(), doc.height, &visible)?)
}

fn check_frame(doc: &Document, index: usize) -> Result<(), ViewError> {
    if index >= doc.frames.len() {
        return Err(CoreError::IndexOutOfRange {
            index,
            len: doc.frames.len(),
        }
        .into());
    }
    Ok(())
}

/// Parses palette file text, choosing the format from `file_name`'s extension (`.gpl`, `.hex`, `.json`). A file
/// with no colours is `E_PALETTE_PARSE`.
pub fn palette_from_file(
    file_name: &str,
    text: &str,
) -> Result<kilnlight_core::palette::Palette, ViewError> {
    let palette = parse_palette(text, PaletteFormat::from_path(Path::new(file_name))?)?;
    if palette.colors().is_empty() {
        return Err(ViewError::new(
            "E_PALETTE_PARSE",
            format!("{file_name} contains no colours"),
            "use a palette file with at least one colour",
        ));
    }
    Ok(palette)
}

/// Default values of every effect block plus a key light, as one JSON object the page merges under a document's
/// lights (`Document::to_json` omits blocks still at their defaults). Keeps the defaults in Rust only.
///
/// ```
/// let d: serde_json::Value = serde_json::from_str(&kilnlight_web::session::effect_defaults()).unwrap();
/// assert_eq!(d["shadows"]["enabled"], false);
/// ```
pub fn effect_defaults() -> String {
    let key = KeyLight {
        direction: [-1, 1, 1],
        color: kilnlight_core::color::Rgba8 {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
        intensity: 255,
    };
    json!({
        "key": key,
        "shadows": ShadowConfig::default(),
        "bloom": BloomConfig::default(),
        "haze": DepthHaze::default(),
        "dust": DustMotes::default(),
        "shaft": LightShaft::default(),
    })
    .to_string()
}

/// One open project: undo history, the log of applied ops, and flattened strips cached until the next change.
#[derive(Debug, Clone)]
pub struct Session {
    history: History,
    applied: Vec<Op>,
    redone: Vec<Op>,
    /// Flattened visible strip, `[unlit, lit]`; `None` until first drawn after a change.
    flat: [Option<PixelBuffer>; 2],
    /// Flattened lit strip with a preset applied in memory: `(preset name, strip)`. Never touches the history.
    preview: Option<(String, PixelBuffer)>,
    effects: bool,
}

impl Session {
    /// Opens a project from its manifest and a map of project-relative paths to bytes. A missing file is
    /// `E_READ` naming its path.
    ///
    /// ```
    /// use kilnlight_core::{document::Document, ops::{apply, Op}};
    /// use kilnlight_io::project::{project_files, MANIFEST};
    /// use kilnlight_web::session::Session;
    /// let doc = apply(&Document::new(2, 2).unwrap(), &Op::AddLayer { name: "ink".into(), index: None }).unwrap();
    /// let files: std::collections::BTreeMap<_, _> = project_files(&doc).unwrap().into_iter().collect();
    /// let manifest = String::from_utf8(files[MANIFEST].clone()).unwrap();
    /// assert_eq!(Session::open(&manifest, &files).unwrap().document(), &doc);
    /// ```
    pub fn open(
        manifest_json: &str,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Session, ViewError> {
        let doc = load_project_with(manifest_json, |rel| {
            files.get(rel).cloned().ok_or_else(|| IoError::Read {
                path: rel.into(),
                reason: "not in the opened folder".into(),
            })
        })?;
        Ok(Session::from_document(doc))
    }

    fn from_document(doc: Document) -> Session {
        Session {
            history: History::new(doc),
            applied: Vec::new(),
            redone: Vec::new(),
            flat: [None, None],
            preview: None,
            effects: true,
        }
    }

    /// An imported document with [`STARTER_PRESET`] applied as the first undo step when its lights are still the
    /// defaults (so new art is not shown at ambient 64 with no light). Core defaults are unchanged.
    fn imported(doc: Document) -> Result<Session, ViewError> {
        let mut session = Session::from_document(doc);
        if session.document().lights == Lights::default() {
            session.apply_preset(STARTER_PRESET)?;
        }
        Ok(session)
    }

    /// Opens `.aseprite`/`.ase` bytes as a new project, attaching `<name>_normal` layers as authored normals (as
    /// `kilnlight import-aseprite --auto-normal-layers`), then applies the starter lights.
    ///
    /// ```
    /// use kilnlight_web::session::Session;
    /// assert_eq!(Session::import_aseprite(b"nope").unwrap_err().code, "E_ASE_FORMAT");
    /// ```
    pub fn import_aseprite(bytes: &[u8]) -> Result<Session, ViewError> {
        let opts = AseOptions {
            auto_normal_layers: true,
        };
        Session::imported(read_aseprite_with(bytes, &opts)?)
    }

    /// Opens a PNG as a one-layer project (as `kilnlight import-png`), with `palette` as its palette when given,
    /// then applies the starter lights.
    pub fn import_png(
        bytes: &[u8],
        palette: Option<kilnlight_core::palette::Palette>,
    ) -> Result<Session, ViewError> {
        let mut doc = png_document(bytes)?;
        if let Some(p) = palette {
            doc.palette = p;
        }
        Session::imported(doc)
    }

    pub fn can_undo(&self) -> bool {
        !self.applied.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redone.is_empty()
    }

    pub fn document(&self) -> &Document {
        self.history.current()
    }

    fn invalidate(&mut self) {
        self.flat = [None, None];
        self.preview = None;
    }

    pub fn set_effects(&mut self, enabled: bool) {
        if self.effects != enabled {
            self.effects = enabled;
            self.invalidate();
        }
    }

    pub fn effects_enabled(&self) -> bool {
        self.effects
    }

    /// Frame `index` lit with preset `name` applied in memory (document preset, else built-in), flattened like
    /// [`Session::frame`]. The document, undo history and ops log are not changed; `E_PRESET_NOT_FOUND` if unknown.
    /// Cached until the next edit or a different preset.
    pub fn preview_frame(&mut self, index: usize, name: &str) -> Result<PixelBuffer, ViewError> {
        let doc = self.history.current();
        check_frame(doc, index)?;
        if self.preview.as_ref().is_none_or(|(n, _)| n != name) {
            let lit_doc = apply(doc, &op_to_apply(doc, name)?)?;
            let flat = render_flat(&lit_doc, true, self.effects)?;
            self.preview = Some((name.to_string(), flat));
        }
        let (_, strip) = self.preview.as_ref().expect("filled above");
        crop_frame(self.history.current(), strip, index)
    }

    /// Frame `index` of the visible layers flattened with their opacity, lit with `render_lit` or not; the same
    /// pixels `kilnlight export` writes for that frame at scale 1.
    pub fn frame(&mut self, index: usize, lit: bool) -> Result<PixelBuffer, ViewError> {
        let doc = self.history.current();
        check_frame(doc, index)?;
        if self.flat[lit as usize].is_none() {
            self.flat[lit as usize] = Some(render_flat(doc, lit, self.effects)?);
        }
        let strip = self.flat[lit as usize].as_ref().expect("filled above");
        crop_frame(doc, strip, index)
    }

    /// Frame `index` lit with `lights_json` (a `Lights` object) instead of the document's lights, for live
    /// previews while a control is dragged. Nothing is applied, cached or added to undo; invalid lights are
    /// `E_BAD_OP` or `E_INVALID_DOCUMENT`.
    pub fn preview_lights(
        &self,
        index: usize,
        lights_json: &str,
    ) -> Result<PixelBuffer, ViewError> {
        let doc = self.history.current();
        check_frame(doc, index)?;
        let lights: Lights = serde_json::from_str(lights_json).map_err(|e| {
            ViewError::new(
                "E_BAD_OP",
                format!("invalid lights JSON: {e}"),
                "match Lights in schemas/op.v1.schema.json",
            )
        })?;
        let lit_doc = apply(doc, &Op::SetLights { lights })?;
        crop_frame(doc, &render_flat(&lit_doc, true, self.effects)?, index)
    }

    /// Frame `index` as shown (lit or not, effects as toggled), upscaled by `factor` (1..=16) and encoded as PNG.
    pub fn frame_png(
        &mut self,
        index: usize,
        lit: bool,
        factor: u32,
    ) -> Result<Vec<u8>, ViewError> {
        let frame = self.frame(index, lit)?;
        Ok(encode_png(&scale(&frame, factor)?)?)
    }

    /// The lit sprite sheet of all frames in one row at `factor`, as `kilnlight export` lays it out, with
    /// effects as toggled: `flat.png`, `normals.png` when `normals`, then `export.json`. The manifest also lists
    /// the per-layer sheets, which only the CLI writes.
    pub fn export_sheet(
        &self,
        factor: u32,
        normals: bool,
    ) -> Result<Vec<(String, Vec<u8>)>, ViewError> {
        let doc = self.history.current();
        let strips = render_lit_with_effects(doc, self.effects);
        let normal_set = normals.then(|| normal_strips(doc, NormalY::Up));
        let sheets = normal_set.as_deref().map(|strips| NormalSheets {
            strips,
            y: NormalY::Up,
        });
        let opts = ExportOptions {
            scale: factor,
            ..ExportOptions::default()
        };
        let (files, _) = export_files(doc, &strips, &opts, sheets)?;
        Ok(files
            .into_iter()
            .filter(|(name, _)| SHEET_FILES.contains(&name.as_str()))
            .collect())
    }

    /// Replaces the palette with a palette file's colours (see [`palette_from_file`]) as one undo step; returns
    /// the colour count. On error nothing changes.
    pub fn load_palette(&mut self, file_name: &str, text: &str) -> Result<usize, ViewError> {
        let colors = palette_from_file(file_name, text)?;
        let count = colors.colors().len();
        self.apply_parsed(Op::SetPalette { colors })?;
        Ok(count)
    }

    /// Parses one op (unknown fields rejected, `E_BAD_OP`) and applies it. On error nothing changes.
    pub fn apply(&mut self, op_json: &str) -> Result<(), ViewError> {
        let op: Op = serde_json::from_str(op_json).map_err(|e| {
            ViewError::new(
                "E_BAD_OP",
                format!("invalid operation JSON: {e}"),
                "match schemas/op.v1.schema.json",
            )
        })?;
        self.apply_parsed(op)
    }

    /// Names of document presets plus built-ins, sorted.
    pub fn preset_names(&self) -> Vec<String> {
        all_names(self.history.current())
    }

    /// Applies preset `name` as one undo step (`E_PRESET_NOT_FOUND` if unknown). On error nothing changes.
    pub fn apply_preset(&mut self, name: &str) -> Result<(), ViewError> {
        let op = op_to_apply(self.history.current(), name)?;
        self.apply_parsed(op)
    }

    fn apply_parsed(&mut self, op: Op) -> Result<(), ViewError> {
        self.history.apply(&op)?;
        self.applied.push(op);
        self.redone.clear();
        self.invalidate();
        Ok(())
    }

    /// Decodes a PNG strip with `normal_edits_for` (size mismatch is `E_SIZE_MISMATCH`) and applies
    /// `SetLayerNormals` as one undo step. On error nothing changes.
    pub fn set_layer_normals_png(&mut self, layer: &str, png: &[u8]) -> Result<(), ViewError> {
        let doc = self.history.current();
        doc.layer_index(layer)?;
        let normals = normal_edits_for(doc, png)?;
        self.apply_parsed(Op::SetLayerNormals {
            layer: layer.into(),
            normals,
        })
    }

    pub fn clear_layer_normals(&mut self, layer: &str) -> Result<(), ViewError> {
        self.apply_parsed(Op::ClearLayerNormals {
            layer: layer.into(),
        })
    }

    pub fn has_authored_normals(&self, layer: &str) -> Result<bool, ViewError> {
        let doc = self.history.current();
        Ok(doc.layers[doc.layer_index(layer)?].normal_pixels.is_some())
    }

    /// Frame `index` of `layer`'s authored normals, else the normals derived from its silhouette (what
    /// `render_lit` uses), as RGBA for the "View normals" mode.
    pub fn normals_frame(&self, layer: &str, index: usize) -> Result<PixelBuffer, ViewError> {
        let doc = self.history.current();
        let l = &doc.layers[doc.layer_index(layer)?];
        let derived;
        let strip = match &l.normal_pixels {
            Some(authored) => authored,
            None => {
                derived = derive_normals(&l.pixels, doc.width);
                &derived
            }
        };
        crop_frame(doc, strip, index)
    }

    pub fn undo(&mut self) -> bool {
        let done = self.history.undo();
        if done {
            self.redone.extend(self.applied.pop());
            self.invalidate();
        }
        done
    }

    pub fn redo(&mut self) -> bool {
        let done = self.history.redo();
        if done {
            self.applied.extend(self.redone.pop());
            self.invalidate();
        }
        done
    }

    /// The ops applied since `open`, as a JSON array for `kilnlight op --ops-file`.
    pub fn ops_json(&self) -> String {
        serde_json::to_string(&self.applied).expect("ops always serialise")
    }

    /// Every project file of the current document, manifest last, for saving back to the folder.
    pub fn files(&self) -> Result<Vec<(String, Vec<u8>)>, ViewError> {
        Ok(project_files(self.history.current())?)
    }

    /// `(frame index, duration_ms)` for one pass of `tag` in its direction, or all frames forward for `None`.
    /// Ping-pong does not repeat the end frames: a 4-frame tag plays `0 1 2 3 2 1`.
    pub fn playback(&self, tag: Option<&str>) -> Result<Vec<(usize, u32)>, ViewError> {
        let doc = self.history.current();
        let last = doc.frames.len() - 1;
        let (from, to, direction) = match tag {
            None => (0, last, Direction::Forward),
            Some(name) => {
                let t = doc.tags.iter().find(|t| t.name == name).ok_or_else(|| {
                    ViewError::new(
                        "E_TAG_NOT_FOUND",
                        format!("no tag named {name:?}"),
                        "pick a tag listed in the document",
                    )
                })?;
                (t.from, t.to, t.direction)
            }
        };
        let forward: Vec<usize> = (from..=to).collect();
        let back: Vec<usize> = forward.iter().rev().copied().collect();
        let inner = |v: &[usize]| v.get(1..v.len().saturating_sub(1)).unwrap_or(&[]).to_vec();
        let order = match direction {
            Direction::Forward => forward,
            Direction::Reverse => back,
            Direction::PingPong => [forward.clone(), inner(&back)].concat(),
            Direction::PingPongReverse => [back.clone(), inner(&forward)].concat(),
        };
        Ok(order
            .into_iter()
            .map(|i| (i, doc.frames[i].duration_ms))
            .collect())
    }
}
