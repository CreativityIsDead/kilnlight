use crate::blueprint::{Blueprint, Source};
use crate::error::StudioError;
use crate::generators::{drawing, generate, veil};
use crate::hash::fnv1a64;
use crate::tint;
use crate::validate::validate;
use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Document, Layer};
use kilnlight_core::palette::{MAX_COLORS, Palette};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::project::{MANIFEST, project_files, save_project};
use kilnlight_light::normals::derive_normals;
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
        let mut out = generate(layer, bp, assets)?;
        warnings.extend(out.warnings);
        if let Source::GroundShadow { .. } = layer.source {
            let shares = vec![50; (bp.canvas.width * bp.canvas.height) as usize];
            tint_beneath(&mut doc, &mut out.pixels, None, &shares)?;
        }
        if let Source::Drawing(d) = &layer.source {
            if let Some((solid, shares)) = veil(d, bp) {
                tint_beneath(&mut doc, &mut out.pixels, Some(&solid), &shares)?;
            }
        }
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
        built.no_point_light = layer.flags.no_point_light.unwrap_or(false);
        // Lamps model a subject by its form; the key light is already painted into it.
        if bp.lighting.soft_pools && casts {
            match &layer.source {
                Source::Drawing(d) => {
                    out.normals = Some(drawing::forms(bp.canvas.width, bp.canvas.height, d))
                }
                Source::Figure { .. } | Source::Creature { .. } | Source::Prop { .. } => {
                    out.normals = Some(derive_normals(&built.pixels, bp.canvas.width));
                }
                _ => {}
            }
            built.painted_form = matches!(
                layer.source,
                Source::Drawing(_)
                    | Source::Figure { .. }
                    | Source::Creature { .. }
                    | Source::Prop { .. }
            );
        }
        if let Some(normals) = out.normals {
            built.normals = Some(format!("normals/{}.png", layer.id));
            built.normal_pixels = Some(normals);
        }
        doc.layers.push(built);
    }
    doc.lights = bp.lighting.clone();
    doc.presets = bp.variants.clone();
    tint::add_tints(&mut doc)?;
    doc.validate().map_err(core_err)?;
    Ok((doc, warnings))
}

/// Mixes every painted pixel with a share above 0 with the surface under it: `share` percent ink. `own` holds the
/// solid parts of the same drawing, which lie under its see-through ones. Each ramp of a tinted surface gets a
/// matching tinted ramp, so the light moves surface and tint by the same steps. Over nothing a see-through part
/// (`own` given) stays plain ink and a shadow vanishes.
fn tint_beneath(
    doc: &mut Document,
    ink: &mut PixelBuffer,
    own: Option<&PixelBuffer>,
    shares: &[u8],
) -> Result<(), StudioError> {
    let mut colors = doc.palette.colors().to_vec();
    let mut ramps = doc.ramps.clone();
    let key = |c: Rgba8| [c.r, c.g, c.b, c.a];
    let mut tinted: BTreeMap<([u8; 4], [u8; 4], u8), Rgba8> = BTreeMap::new();
    for y in 0..ink.height() {
        for x in 0..ink.width() {
            let share = shares[(y * ink.width() + x) as usize];
            let Some(over) = ink.get(x, y).filter(|p| p.a != 0 && share != 0) else {
                continue;
            };
            let shows = |b: &PixelBuffer| b.get(x, y).filter(|p| p.a != 0);
            let under = own
                .and_then(shows)
                .or_else(|| doc.layers.iter().rev().find_map(|l| shows(&l.pixels)));
            let Some(under) = under else {
                if own.is_none() {
                    let _ = ink.set(x, y, Rgba8 { a: 0, ..over });
                }
                continue;
            };
            let look = |c: Rgba8| (key(c), key(over), share);
            if !tinted.contains_key(&look(under)) {
                let mix = |tone: Rgba8| {
                    let part = |a: u8, b: u8| {
                        ((u16::from(a) * u16::from(100 - share) + u16::from(b) * u16::from(share))
                            / 100) as u8
                    };
                    Rgba8 {
                        r: part(tone.r, over.r),
                        g: part(tone.g, over.g),
                        b: part(tone.b, over.b),
                        a: 255,
                    }
                };
                // The ramp `under` belongs to, as ramp snapping picks it, else the colour alone.
                let home = ramps.values().find(|r| {
                    r.iter()
                        .any(|&i| colors.get(usize::from(i)) == Some(&under))
                });
                let tones: Vec<Rgba8> = match home {
                    Some(r) => r
                        .iter()
                        .filter_map(|&i| colors.get(usize::from(i)).copied())
                        .collect(),
                    None => vec![under, under],
                };
                if colors.len() + tones.len() > MAX_COLORS {
                    // The palette is full: the nearest colour there is.
                    let want = mix(under);
                    let off = |c: &Rgba8| {
                        [(c.r, want.r), (c.g, want.g), (c.b, want.b)]
                            .iter()
                            .map(|&(a, b)| u32::from(a.abs_diff(b)).pow(2))
                            .sum::<u32>()
                    };
                    let near = colors
                        .iter()
                        .copied()
                        .filter(|c| c.a != 0)
                        .min_by_key(off)
                        .unwrap_or(over);
                    tinted.insert(look(under), near);
                } else {
                    let mut idx = Vec::new();
                    for &tone in &tones {
                        let d = match tinted.get(&look(tone)) {
                            Some(&d) => d,
                            None => {
                                let mut d = mix(tone);
                                // A colour of its own, so snapping never takes it for a material's.
                                while colors.contains(&d) {
                                    d.b ^= 1;
                                    d.g = d.g.wrapping_add(u8::from(d.b & 1 == 0));
                                }
                                colors.push(d);
                                tinted.insert(look(tone), d);
                                d
                            }
                        };
                        idx.push(colors.iter().position(|&c| c == d).unwrap_or(0).min(255) as u8);
                    }
                    let kind = if own.is_some() { "veil" } else { "shadow" };
                    ramps.insert(format!("{kind}-on-{}", ramps.len()), idx);
                }
            }
            let _ = ink.set(x, y, tinted[&look(under)]);
        }
    }
    doc.palette = Palette::new(colors).map_err(core_err)?;
    doc.ramps = ramps;
    Ok(())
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

pub(crate) fn core_err(e: kilnlight_core::error::Error) -> StudioError {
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
