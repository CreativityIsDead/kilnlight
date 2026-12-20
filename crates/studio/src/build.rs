use crate::blueprint::Blueprint;
use crate::error::StudioError;
use crate::generators::generate;
use crate::hash::fnv1a64;
use crate::validate::validate;
use kilnlight_core::document::{Document, Layer};
use kilnlight_core::palette::Palette;
use kilnlight_io::project::{MANIFEST, project_files, save_project};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Blueprint → Document: layers in order, depth/flags applied, normals attached, palette + ramps + lights + variants copied.
///
/// ```
/// use kilnlight_studio::build::build_document;
/// use kilnlight_studio::validate::parse_and_validate;
/// let bp = parse_and_validate(include_bytes!("../../../studio/blueprints/victorian-greenhouse.blueprint.json")).unwrap();
/// let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../studio/assets"));
/// let doc = build_document(&bp, Some(assets)).unwrap();
/// assert_eq!(doc.layers.len(), bp.layers.len());
/// ```
pub fn build_document(bp: &Blueprint, assets: Option<&Path>) -> Result<Document, StudioError> {
    build_document_warnings(bp, assets).map(|(doc, _)| doc)
}

/// Same as [`build_document`], plus quantizer confidence warnings.
pub fn build_document_warnings(
    bp: &Blueprint,
    assets: Option<&Path>,
) -> Result<(Document, Vec<String>), StudioError> {
    let errors = validate(bp);
    if !errors.is_empty() {
        return Err(errors.into_iter().next().unwrap());
    }
    let mut doc = Document::new(bp.canvas.width, bp.canvas.height).map_err(core_err)?;
    doc.palette = Palette::new(bp.palette.colors.clone()).map_err(core_err)?;
    doc.ramps = bp.palette.ramps.clone();
    let mut warnings = Vec::new();
    for layer in &bp.layers {
        let out = generate(layer, bp, assets)?;
        warnings.extend(out.warnings);
        let mut built = Layer::new(
            layer.id.clone(),
            format!("layers/{}.png", layer.id),
            out.pixels,
        );
        built.depth = layer.effective_depth();
        let (casts, receives, aperture, emissive) = layer.effective_flags();
        built.casts_shadow = casts;
        built.receives_shadow = receives;
        built.is_aperture_mask = aperture;
        built.is_emissive = emissive;
        if let Some(normals) = out.normals {
            built.normals = Some(format!("normals/{}.png", layer.id));
            built.normal_pixels = Some(normals);
        }
        doc.layers.push(built);
    }
    doc.lights = bp.lighting.clone();
    doc.presets = bp.variants.clone();
    doc.validate().map_err(core_err)?;
    Ok((doc, warnings))
}

/// Writes the project folder via io; returns the file digest map.
pub fn build_project(
    bp: &Blueprint,
    assets: Option<&Path>,
    out: &Path,
    force: bool,
) -> Result<BTreeMap<String, u64>, StudioError> {
    build_project_warnings(bp, assets, out, force).map(|(d, _)| d)
}

/// Same as [`build_project`], plus quantizer confidence warnings.
pub fn build_project_warnings(
    bp: &Blueprint,
    assets: Option<&Path>,
    out: &Path,
    force: bool,
) -> Result<(BTreeMap<String, u64>, Vec<String>), StudioError> {
    refuse_out(out, force)?;
    let (doc, warnings) = build_document_warnings(bp, assets)?;
    if force && out.exists() {
        fs::remove_dir_all(out).map_err(io_err)?;
    }
    save_project(&doc, out).map_err(|e| {
        StudioError::new(
            "E_BUILD_IO",
            "",
            e.to_string(),
            "check the output path is writable",
        )
    })?;
    let files = project_files(&doc)
        .map_err(|e| StudioError::new("E_BUILD_IO", "", e.to_string(), "rebuild the document"))?;
    let mut digest = BTreeMap::new();
    for (rel, bytes) in files {
        digest.insert(rel, fnv1a64(&[&bytes]));
    }
    Ok((digest, warnings))
}

pub fn digest_hex(map: &BTreeMap<String, u64>) -> String {
    let mut parts: Vec<u8> = Vec::new();
    for (k, v) in map {
        parts.extend(k.as_bytes());
        parts.extend(v.to_le_bytes());
    }
    format!("{:016x}", fnv1a64(&[&parts]))
}

fn refuse_out(out: &Path, force: bool) -> Result<(), StudioError> {
    if !out.exists() {
        return Ok(());
    }
    let nonempty = fs::read_dir(out)
        .map(|mut d| d.next().is_some())
        .unwrap_or(true);
    if !nonempty {
        return Ok(());
    }
    if force && out.join(MANIFEST).is_file() {
        return Ok(());
    }
    Err(StudioError::new(
        "E_BUILD_OUT_EXISTS",
        "",
        format!("{} already exists", out.display()),
        "pass --force to replace a folder that already contains project.kiln.json",
    ))
}

fn core_err(e: kilnlight_core::error::Error) -> StudioError {
    StudioError::new(
        "E_BP_LIMIT",
        "",
        e.to_string(),
        "fix the blueprint so the engine accepts it",
    )
}

fn io_err(e: std::io::Error) -> StudioError {
    StudioError::new("E_BUILD_IO", "", e.to_string(), "check the output path")
}
