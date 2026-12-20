use crate::root::Root;
use kilnlight_cli::variants::{export_variants, normalize_names};
use kilnlight_cli::{CliError, LightOverrides, apply_operation, import_aseprite, import_png};
use kilnlight_cli::{
    engine_options, export_project_full, inspect_project, light_project_with, lint_png,
    lint_project, normals_clear, normals_set, palette_format, preset_apply, preset_list,
};
use kilnlight_core::document::Document;
use kilnlight_core::ops::Op;
use kilnlight_io::error::Error as IoError;
use kilnlight_io::export::ExportOptions;
use kilnlight_io::paths::safe_relative;
use kilnlight_io::project::MANIFEST;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

fn join_relative(parent: &str, child: &str) -> String {
    if parent.is_empty() {
        child.to_owned()
    } else {
        format!("{}/{}", parent.trim_end_matches('/'), child)
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportAsepriteArgs {
    /// Root-relative `.aseprite` file.
    pub input: String,
    /// Root-relative project folder to create or overwrite.
    pub output: String,
    /// Attach `<name>_normal` layers to layer `<name>` as authored normals.
    #[serde(default)]
    pub auto_normal_layers: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportPngArgs {
    pub input: String,
    /// Optional `.gpl`, `.hex` or `.json` palette file.
    #[serde(default)]
    pub palette: Option<String>,
    pub output: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplyOpArgs {
    pub project: String,
    /// One typed operation; validated by the same parser as the CLI so errors carry `E_BAD_OP`.
    #[schemars(with = "Op")]
    pub op: Value,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LightArgs {
    pub project: String,
    pub output: String,
    /// Render with this document preset or built-in instead of the project's saved lights; the project is not changed.
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub effects: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportArgs {
    pub project: String,
    pub output: String,
    #[serde(default)]
    pub lit: bool,
    /// With `lit`: render with this preset instead of the saved lights. Without `lit` it is an `E_CLI_USAGE` error.
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub effects: Option<String>,
    /// Whole-number upscale, 1 to 16.
    #[serde(default = "one")]
    pub scale: u32,
    /// Sheet columns; 0 means one row.
    #[serde(default)]
    pub columns: u32,
    /// Any of "gpl", "hex", "json".
    #[serde(default)]
    pub palettes: Vec<String>,
    /// Also write `normals.png` and `normals/<layer>.png`: ADR 0005 normal maps (authored, else derived), laid out
    /// like the colour sheets.
    #[serde(default)]
    pub normals: bool,
    /// With `normals`: "up" (default, +y up as stored) or "down" (green inverted for y-down engines).
    #[serde(default)]
    pub normal_y: Option<String>,
    /// Transparent pixels around every frame, 0 to 16, applied before `scale`.
    #[serde(default)]
    pub padding: u32,
    /// Copy each frame's edge pixels one pixel into the padding; needs `padding` of at least 1.
    #[serde(default)]
    pub extrude: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportVariantsArgs {
    pub project: String,
    pub output: String,
    /// Preset names to export besides the unlit set; empty or ["all"] means every document preset and built-in.
    #[serde(default)]
    pub variants: Vec<String>,
    /// Also write `variant-grid.png`, a labelled comparison of frame 0 of every variant.
    #[serde(default)]
    pub grid: bool,
    /// Whole-number upscale, 1 to 16.
    #[serde(default = "one")]
    pub scale: u32,
    /// Sheet columns; with `grid` also the grid columns. 0 means one row (a near-square grid).
    #[serde(default)]
    pub columns: u32,
    /// Any of "gpl", "hex", "json".
    #[serde(default)]
    pub palettes: Vec<String>,
    #[serde(default)]
    pub effects: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LintArgs {
    /// Lint this project folder, or
    #[serde(default)]
    pub project: Option<String>,
    /// lint this PNG strip (exactly one of the two).
    #[serde(default)]
    pub png: Option<String>,
    #[serde(default)]
    pub frame_width: Option<u32>,
    #[serde(default)]
    pub palette: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InspectArgs {
    pub project: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplyPresetArgs {
    pub project: String,
    /// A document preset or one of: hit-flash, moonlight, overcast, sunset, torch, underwater.
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetLayerNormalsArgs {
    pub project: String,
    pub layer: String,
    /// Root-relative PNG strip, exactly the size of the project's layer strips.
    pub file: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClearLayerNormalsArgs {
    pub project: String,
    pub layer: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetLayerCinematicArgs {
    pub project: String,
    pub layer: String,
    #[serde(default)]
    pub depth: Option<u8>,
    #[serde(default)]
    pub casts_shadow: Option<bool>,
    #[serde(default)]
    pub receives_shadow: Option<bool>,
    #[serde(default)]
    pub is_aperture_mask: Option<bool>,
    #[serde(default)]
    pub is_emissive: Option<bool>,
}

fn effects_override(value: Option<&str>) -> Result<Option<bool>, CliError> {
    match value {
        None => Ok(None),
        Some("on") => Ok(Some(true)),
        Some("off") => Ok(Some(false)),
        Some(other) => Err(CliError::usage(format!(
            "effects must be on or off, got {other:?}"
        ))),
    }
}

fn one() -> u32 {
    1
}

/// The MCP server: thirteen tools over the CLI command functions, sandboxed to one root folder.
#[derive(Debug, Clone)]
pub struct Kilnlight {
    root: Root,
}

impl Kilnlight {
    pub fn new(root: Root) -> Kilnlight {
        Kilnlight { root }
    }

    fn at(&self, rel: &str) -> Result<PathBuf, CliError> {
        self.root.resolve(rel)
    }

    fn project(&self, rel: &str) -> Result<PathBuf, CliError> {
        let project = self.at(rel)?;
        let manifest = self.root.resolve(&join_relative(rel, MANIFEST))?;
        let json = fs::read_to_string(&manifest).map_err(|e| {
            CliError::from(IoError::Read {
                path: manifest,
                reason: e.to_string(),
            })
        })?;
        let doc = Document::from_json(&json)?;
        for layer_path in doc
            .layers
            .iter()
            .flat_map(|layer| std::iter::once(&layer.source).chain(layer.normals.iter()))
        {
            let layer = safe_relative(layer_path)?.to_string_lossy();
            self.root.resolve(&join_relative(rel, &layer))?;
        }
        Ok(project)
    }

    fn opt(&self, rel: Option<&str>) -> Result<Option<PathBuf>, CliError> {
        rel.map(|r| self.at(r)).transpose()
    }
}

/// Runs blocking file work off the protocol task and maps the outcome to a tool result. A reported `output` is
/// rewritten to the caller's root-relative path so host paths never leak.
async fn finish(
    output: Option<String>,
    work: impl FnOnce() -> Result<Value, CliError> + Send + 'static,
) -> CallToolResult {
    let outcome = tokio::task::spawn_blocking(work).await.unwrap_or_else(|_| {
        Err(CliError::new(
            "E_INTERNAL",
            "the command panicked",
            "report this with the inputs that caused it",
        ))
    });
    match outcome {
        Ok(mut value) => {
            if let (Some(rel), Some(out)) = (output, value.get_mut("output")) {
                *out = Value::String(rel);
            }
            CallToolResult::structured(value)
        }
        Err(e) => CallToolResult::structured_error(e.to_json()),
    }
}

fn failed(e: CliError) -> CallToolResult {
    CallToolResult::structured_error(e.to_json())
}

#[tool_router]
impl Kilnlight {
    #[tool(description = "Import an .aseprite file as a new Kilnlight project folder.")]
    async fn import_aseprite(
        &self,
        Parameters(a): Parameters<ImportAsepriteArgs>,
    ) -> CallToolResult {
        let (input, output) = match (self.at(&a.input), self.at(&a.output)) {
            (Ok(i), Ok(o)) => (i, o),
            (Err(e), _) | (_, Err(e)) => return failed(e),
        };
        let auto = a.auto_normal_layers;
        finish(Some(a.output), move || {
            import_aseprite(&input, &output, auto)
        })
        .await
    }

    #[tool(
        description = "Import a PNG as a one-frame, one-layer project, with an optional palette file."
    )]
    async fn import_png(&self, Parameters(a): Parameters<ImportPngArgs>) -> CallToolResult {
        let paths = (
            self.at(&a.input),
            self.opt(a.palette.as_deref()),
            self.at(&a.output),
        );
        let (input, palette, output) = match paths {
            (Ok(i), Ok(p), Ok(o)) => (i, p, o),
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return failed(e),
        };
        finish(Some(a.output), move || {
            import_png(&input, palette.as_deref(), &output)
        })
        .await
    }

    #[tool(
        description = "Apply one typed operation to a project and save it; on error the project is unchanged."
    )]
    async fn apply_op(&self, Parameters(a): Parameters<ApplyOpArgs>) -> CallToolResult {
        let project = match self.project(&a.project) {
            Ok(p) => p,
            Err(e) => return failed(e),
        };
        let op = a.op.to_string();
        finish(Some(a.project), move || apply_operation(&project, &op)).await
    }

    #[tool(
        description = "Attach a PNG strip as a layer's authored normal map (128 + component per channel); undoable via ops, project saved."
    )]
    async fn set_layer_normals(
        &self,
        Parameters(a): Parameters<SetLayerNormalsArgs>,
    ) -> CallToolResult {
        let (project, file) = match (self.project(&a.project), self.at(&a.file)) {
            (Ok(p), Ok(f)) => (p, f),
            (Err(e), _) | (_, Err(e)) => return failed(e),
        };
        finish(Some(a.project), move || {
            normals_set(&project, &a.layer, &file)
        })
        .await
    }

    #[tool(
        description = "Set one layer's depth and cinematic flags; omitted fields are unchanged."
    )]
    async fn set_layer_cinematic(
        &self,
        Parameters(a): Parameters<SetLayerCinematicArgs>,
    ) -> CallToolResult {
        let project = match self.project(&a.project) {
            Ok(p) => p,
            Err(e) => return failed(e),
        };
        let op = serde_json::json!({
            "type": "set_layer_cinematic",
            "params": {
                "layer": a.layer,
                "depth": a.depth,
                "casts_shadow": a.casts_shadow,
                "receives_shadow": a.receives_shadow,
                "is_aperture_mask": a.is_aperture_mask,
                "is_emissive": a.is_emissive
            }
        });
        finish(Some(a.project), move || {
            apply_operation(&project, &op.to_string())
        })
        .await
    }

    #[tool(
        description = "Remove a layer's authored normals so they are derived from its silhouette again."
    )]
    async fn clear_layer_normals(
        &self,
        Parameters(a): Parameters<ClearLayerNormalsArgs>,
    ) -> CallToolResult {
        let project = match self.project(&a.project) {
            Ok(p) => p,
            Err(e) => return failed(e),
        };
        finish(Some(a.project), move || normals_clear(&project, &a.layer)).await
    }

    #[tool(
        description = "Render the project's lit frames into an output folder. Never changes the project."
    )]
    async fn light(&self, Parameters(a): Parameters<LightArgs>) -> CallToolResult {
        let (project, output) = match (self.project(&a.project), self.at(&a.output)) {
            (Ok(p), Ok(o)) => (p, o),
            (Err(e), _) | (_, Err(e)) => return failed(e),
        };
        let effects = match effects_override(a.effects.as_deref()) {
            Ok(e) => e,
            Err(e) => return failed(e),
        };
        let ov = LightOverrides {
            preset: a.preset,
            effects,
            ..LightOverrides::default()
        };
        finish(Some(a.output), move || {
            light_project_with(&project, &output, &ov)
        })
        .await
    }

    #[tool(
        description = "Export layer strips, a flattened sheet, a manifest and palettes into an output folder; optionally normal maps, frame padding and edge extrusion."
    )]
    async fn export(&self, Parameters(a): Parameters<ExportArgs>) -> CallToolResult {
        let (project, output) = match (self.project(&a.project), self.at(&a.output)) {
            (Ok(p), Ok(o)) => (p, o),
            (Err(e), _) | (_, Err(e)) => return failed(e),
        };
        let palettes = match a.palettes.iter().map(|n| palette_format(n)).collect() {
            Ok(p) => p,
            Err(e) => return failed(e),
        };
        if a.preset.is_some() && !a.lit {
            return failed(CliError::usage("`preset` needs `lit`"));
        }
        let effects = match effects_override(a.effects.as_deref()) {
            Ok(e) => e,
            Err(e) => return failed(e),
        };
        if effects.is_some() && !a.lit {
            return failed(CliError::usage("`effects` needs `lit`"));
        }
        let normals = match engine_options(a.normals, a.normal_y.as_deref(), a.padding, a.extrude) {
            Ok(n) => n,
            Err(e) => return failed(e),
        };
        let opts = ExportOptions {
            scale: a.scale,
            columns: a.columns,
            palettes,
            padding: a.padding,
            extrude: a.extrude,
        };
        let ov = LightOverrides {
            preset: a.preset,
            effects,
            ..LightOverrides::default()
        };
        finish(Some(a.output), move || {
            export_project_full(&project, &output, a.lit, &opts, &ov, normals)
        })
        .await
    }

    #[tool(
        description = "Export the unlit project and one lit set per preset into <output>/unlit and <output>/<preset>, plus variants.json and, with grid, variant-grid.png. Never changes the project."
    )]
    async fn export_variants(
        &self,
        Parameters(a): Parameters<ExportVariantsArgs>,
    ) -> CallToolResult {
        let (project, output) = match (self.project(&a.project), self.at(&a.output)) {
            (Ok(p), Ok(o)) => (p, o),
            (Err(e), _) | (_, Err(e)) => return failed(e),
        };
        let palettes = match a.palettes.iter().map(|n| palette_format(n)).collect() {
            Ok(p) => p,
            Err(e) => return failed(e),
        };
        let names = match normalize_names(&a.variants) {
            Ok(n) => n,
            Err(e) => return failed(e),
        };
        let opts = ExportOptions {
            scale: a.scale,
            columns: a.columns,
            palettes,
            ..ExportOptions::default()
        };
        let effects = match effects_override(a.effects.as_deref()) {
            Ok(e) => e,
            Err(e) => return failed(e),
        };
        finish(Some(a.output), move || {
            export_variants(
                &project,
                &output,
                &names,
                a.grid,
                &opts,
                effects.unwrap_or(true),
            )
        })
        .await
    }

    #[tool(
        description = "Check a project or PNG strip for palette, alpha, size and frame problems. Never writes."
    )]
    async fn lint(&self, Parameters(a): Parameters<LintArgs>) -> CallToolResult {
        let paths = (
            a.project
                .as_deref()
                .map(|project| self.project(project))
                .transpose(),
            self.opt(a.png.as_deref()),
            self.opt(a.palette.as_deref()),
        );
        let (project, png, palette) = match paths {
            (Ok(p), Ok(i), Ok(l)) => (p, i, l),
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return failed(e),
        };
        finish(None, move || match (project, png) {
            (Some(p), None) => lint_project(&p),
            (None, Some(i)) => lint_png(&i, a.frame_width, palette.as_deref()),
            _ => Err(CliError::usage("give exactly one of `project` or `png`")),
        })
        .await
    }

    #[tool(
        description = "Summarise a project: size, frames, layers, tags, palette and lights. Never writes."
    )]
    async fn inspect(&self, Parameters(a): Parameters<InspectArgs>) -> CallToolResult {
        let project = match self.project(&a.project) {
            Ok(p) => p,
            Err(e) => return failed(e),
        };
        finish(None, move || inspect_project(&project)).await
    }

    #[tool(
        description = "List lighting presets: document presets and the six built-ins. Never writes."
    )]
    async fn list_presets(&self, Parameters(a): Parameters<InspectArgs>) -> CallToolResult {
        let project = match self.project(&a.project) {
            Ok(p) => p,
            Err(e) => return failed(e),
        };
        finish(Some(a.project), move || preset_list(&project)).await
    }

    #[tool(
        description = "Apply a lighting preset (document preset or built-in) to the project's lights and save it."
    )]
    async fn apply_preset(&self, Parameters(a): Parameters<ApplyPresetArgs>) -> CallToolResult {
        let project = match self.project(&a.project) {
            Ok(p) => p,
            Err(e) => return failed(e),
        };
        finish(Some(a.project), move || preset_apply(&project, &a.name)).await
    }
}

#[tool_handler]
impl ServerHandler for Kilnlight {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("kilnlight", env!("CARGO_PKG_VERSION")))
    }
}
