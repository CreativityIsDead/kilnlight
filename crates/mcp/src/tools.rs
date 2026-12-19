use crate::root::Root;
use kilnlight_cli::{CliError, apply_operation, export_project, import_aseprite, import_png};
use kilnlight_cli::{inspect_project, light_project, lint_png, lint_project, palette_format};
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
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportArgs {
    pub project: String,
    pub output: String,
    #[serde(default)]
    pub lit: bool,
    /// Whole-number upscale, 1 to 16.
    #[serde(default = "one")]
    pub scale: u32,
    /// Sheet columns; 0 means one row.
    #[serde(default)]
    pub columns: u32,
    /// Any of "gpl", "hex", "json".
    #[serde(default)]
    pub palettes: Vec<String>,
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

fn one() -> u32 {
    1
}

/// The MCP server: seven tools over the CLI command functions, sandboxed to one root folder.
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
        finish(Some(a.output), move || import_aseprite(&input, &output)).await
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
        description = "Render the project's lit frames into an output folder. Never changes the project."
    )]
    async fn light(&self, Parameters(a): Parameters<LightArgs>) -> CallToolResult {
        let (project, output) = match (self.project(&a.project), self.at(&a.output)) {
            (Ok(p), Ok(o)) => (p, o),
            (Err(e), _) | (_, Err(e)) => return failed(e),
        };
        finish(Some(a.output), move || light_project(&project, &output)).await
    }

    #[tool(
        description = "Export layer strips, a flattened sheet, a manifest and palettes into an output folder."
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
        let opts = ExportOptions {
            scale: a.scale,
            columns: a.columns,
            palettes,
        };
        finish(Some(a.output), move || {
            export_project(&project, &output, a.lit, &opts)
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
}

#[tool_handler]
impl ServerHandler for Kilnlight {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("kilnlight", env!("CARGO_PKG_VERSION")))
    }
}
