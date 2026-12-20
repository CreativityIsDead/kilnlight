//! `wasm-bindgen` wrapper over [`Session`]: type conversion only. Errors cross as the JSON of [`ViewError`].

use crate::session::{Session, ViewError, effect_defaults, palette_from_file};
use std::collections::BTreeMap;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
#[derive(Default)]
pub struct Viewer {
    staged: BTreeMap<String, Vec<u8>>,
    session: Option<Session>,
    save: Vec<(String, Vec<u8>)>,
}

fn js(e: ViewError) -> JsValue {
    JsValue::from_str(&e.to_json())
}

fn not_open() -> JsValue {
    js(ViewError::new(
        "E_NOT_OPEN",
        "no project is open",
        "open a project folder first",
    ))
}

impl Viewer {
    fn session(&mut self) -> Result<&mut Session, JsValue> {
        self.session.as_mut().ok_or_else(not_open)
    }

    fn save_file(&self, i: usize) -> Result<&(String, Vec<u8>), JsValue> {
        self.save
            .get(i)
            .ok_or_else(|| js(ViewError::index_out_of_range(i, self.save.len())))
    }
}

#[wasm_bindgen]
impl Viewer {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Viewer {
        Viewer::default()
    }

    /// Stages one project file (path relative to the project folder) before `open`.
    pub fn add_file(&mut self, path: &str, bytes: &[u8]) {
        self.staged.insert(path.to_string(), bytes.to_vec());
    }

    /// Opens the staged files; the staging area is cleared either way.
    pub fn open(&mut self, manifest_json: &str) -> Result<(), JsValue> {
        let files = std::mem::take(&mut self.staged);
        self.session = Some(Session::open(manifest_json, &files).map_err(js)?);
        Ok(())
    }

    /// Opens `.aseprite`/`.ase` bytes as a new project (starter lights applied as the first undo step).
    pub fn open_aseprite(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        self.session = Some(Session::import_aseprite(bytes).map_err(js)?);
        Ok(())
    }

    /// Opens a PNG as a one-layer project; `palette_name`/`palette_text` (both or neither) give its palette.
    pub fn open_png(
        &mut self,
        bytes: &[u8],
        palette_name: Option<String>,
        palette_text: Option<String>,
    ) -> Result<(), JsValue> {
        let palette = match (palette_name, palette_text) {
            (Some(name), Some(text)) => Some(palette_from_file(&name, &text).map_err(js)?),
            _ => None,
        };
        self.session = Some(Session::import_png(bytes, palette).map_err(js)?);
        Ok(())
    }

    /// Replaces the palette from palette file text (one undo step); returns the colour count.
    pub fn load_palette(&mut self, file_name: &str, text: &str) -> Result<usize, JsValue> {
        self.session()?.load_palette(file_name, text).map_err(js)
    }

    /// Default effect blocks and key light as JSON (works without an open project).
    pub fn effect_defaults(&self) -> String {
        effect_defaults()
    }

    /// RGBA bytes of one frame lit with `lights_json` instead of the document's lights (nothing is applied).
    pub fn preview_lights(&mut self, index: usize, lights_json: &str) -> Result<Vec<u8>, JsValue> {
        Ok(self
            .session()?
            .preview_lights(index, lights_json)
            .map_err(js)?
            .into_bytes())
    }

    /// PNG bytes of one frame (lit or not) upscaled by `scale`.
    pub fn frame_png(&mut self, index: usize, lit: bool, scale: u32) -> Result<Vec<u8>, JsValue> {
        self.session()?.frame_png(index, lit, scale).map_err(js)
    }

    /// Encodes the lit sprite sheet; read the result with `save_path(i)` / `save_bytes(i)`, `export.json` last.
    pub fn prepare_export(&mut self, scale: u32, normals: bool) -> Result<usize, JsValue> {
        self.save = self.session()?.export_sheet(scale, normals).map_err(js)?;
        Ok(self.save.len())
    }

    pub fn can_undo(&mut self) -> Result<bool, JsValue> {
        Ok(self.session()?.can_undo())
    }

    pub fn can_redo(&mut self) -> Result<bool, JsValue> {
        Ok(self.session()?.can_redo())
    }

    /// The current document as manifest JSON (layers, frames, tags, palette, lights; no pixels).
    pub fn info(&mut self) -> Result<String, JsValue> {
        Ok(self.session()?.document().to_json())
    }

    /// RGBA bytes of one frame, `width * height * 4`.
    pub fn frame(&mut self, index: usize, lit: bool) -> Result<Vec<u8>, JsValue> {
        Ok(self.session()?.frame(index, lit).map_err(js)?.into_bytes())
    }

    pub fn apply(&mut self, op_json: &str) -> Result<(), JsValue> {
        self.session()?.apply(op_json).map_err(js)
    }

    pub fn set_effects(&mut self, enabled: bool) -> Result<(), JsValue> {
        self.session()?.set_effects(enabled);
        Ok(())
    }

    pub fn effects_enabled(&mut self) -> Result<bool, JsValue> {
        Ok(self.session()?.effects_enabled())
    }

    /// JSON array of preset names (document presets and built-ins).
    pub fn preset_names(&mut self) -> Result<String, JsValue> {
        Ok(serde_json::to_string(&self.session()?.preset_names())
            .expect("strings always serialise"))
    }

    /// Applies a preset as one undo step.
    pub fn apply_preset(&mut self, name: &str) -> Result<(), JsValue> {
        self.session()?.apply_preset(name).map_err(js)
    }

    /// RGBA bytes of one frame lit with preset `name` (preview only; nothing is applied or added to undo).
    pub fn preview_frame(&mut self, index: usize, name: &str) -> Result<Vec<u8>, JsValue> {
        Ok(self
            .session()?
            .preview_frame(index, name)
            .map_err(js)?
            .into_bytes())
    }

    /// Attaches a PNG strip as `layer`'s authored normals (one undo step).
    pub fn set_layer_normals_png(&mut self, layer: &str, png: &[u8]) -> Result<(), JsValue> {
        self.session()?
            .set_layer_normals_png(layer, png)
            .map_err(js)
    }

    pub fn clear_layer_normals(&mut self, layer: &str) -> Result<(), JsValue> {
        self.session()?.clear_layer_normals(layer).map_err(js)
    }

    /// RGBA bytes of one frame of the layer's normals (authored, else derived), `width * height * 4`.
    pub fn normals_frame_rgba(&mut self, layer: &str, index: usize) -> Result<Vec<u8>, JsValue> {
        Ok(self
            .session()?
            .normals_frame(layer, index)
            .map_err(js)?
            .into_bytes())
    }

    pub fn has_authored_normals(&mut self, layer: &str) -> Result<bool, JsValue> {
        self.session()?.has_authored_normals(layer).map_err(js)
    }

    pub fn undo(&mut self) -> Result<bool, JsValue> {
        Ok(self.session()?.undo())
    }

    pub fn redo(&mut self) -> Result<bool, JsValue> {
        Ok(self.session()?.redo())
    }

    pub fn ops_json(&mut self) -> Result<String, JsValue> {
        Ok(self.session()?.ops_json())
    }

    /// JSON `[[frame, duration_ms], ...]` for one pass of `tag`, or all frames when absent.
    pub fn playback(&mut self, tag: Option<String>) -> Result<String, JsValue> {
        let order = self.session()?.playback(tag.as_deref()).map_err(js)?;
        Ok(serde_json::to_string(&order).expect("numbers always serialise"))
    }

    /// Encodes the project for saving; read the result with `save_path(i)` / `save_bytes(i)`, manifest last.
    pub fn prepare_save(&mut self) -> Result<usize, JsValue> {
        self.save = self.session()?.files().map_err(js)?;
        Ok(self.save.len())
    }

    pub fn save_path(&self, i: usize) -> Result<String, JsValue> {
        Ok(self.save_file(i)?.0.clone())
    }

    pub fn save_bytes(&self, i: usize) -> Result<Vec<u8>, JsValue> {
        Ok(self.save_file(i)?.1.clone())
    }
}
