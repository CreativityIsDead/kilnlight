pub mod arch;
pub mod creature;
mod calm;
pub(crate) mod cloth;
pub mod drawing;
mod figure_shade;
pub mod figure;
pub mod prims;
pub mod props;
pub mod props_scene;
pub mod scene;
pub mod sky;
pub mod water;

use crate::blueprint::{Blueprint, BpLayer, Drawing, SkylineStyle, Source};
use crate::error::StudioError;
use crate::hash::fnv1a64;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_core::rng::SplitMix64;
use prims::{Anchor, ramp_colors};
use std::path::Path;

pub struct GenOut {
    pub pixels: PixelBuffer,
    pub normals: Option<PixelBuffer>,
    pub warnings: Vec<String>,
}

/// Raster layers read `assets/<file>`, quantize onto `bbox`, and paste at the bbox origin.
///
/// ```
/// use kilnlight_studio::generators::generate;
/// use kilnlight_studio::validate::parse_and_validate;
/// let bp = parse_and_validate(include_bytes!("../../../../studio/blueprints/victorian-greenhouse.blueprint.json")).unwrap();
/// let out = generate(&bp.layers[0], &bp, None).unwrap();
/// assert_eq!(out.pixels.width(), bp.canvas.width);
/// ```
pub fn generate(
    layer: &BpLayer,
    bp: &Blueprint,
    assets: Option<&Path>,
) -> Result<GenOut, StudioError> {
    let (w, h) = (bp.canvas.width, bp.canvas.height);
    let seed = fnv1a64(&[&bp.meta.seed.to_le_bytes(), layer.id.as_bytes()]);
    let mut rng = SplitMix64::new(seed);
    let ramp = |name: &str| -> Result<Vec<kilnlight_core::color::Rgba8>, StudioError> {
        let idx = bp.palette.ramps.get(name).ok_or_else(|| {
            StudioError::new(
                "E_BP_RAMP",
                "/layers/source/ramp",
                format!("missing ramp {name:?}"),
                "add the ramp",
            )
        })?;
        Ok(ramp_colors(&bp.palette.colors, idx))
    };
    let mut out = match &layer.source {
        Source::Empty => GenOut {
            pixels: PixelBuffer::new(w, h).expect("canvas"),
            normals: None,
            warnings: Vec::new(),
        },
        Source::Sky {
            ramp: name,
            bands,
            accent,
            horizon,
            sun,
            clouds,
            stars,
        } => GenOut {
            pixels: if accent.is_none()
                && horizon.is_none()
                && sun.is_none()
                && *clouds == 0
                && *stars == 0
            {
                sky::sky(w, h, &ramp(name)?, *bands, bp.palette.dither)
            } else {
                let main = ramp(name)?;
                let glow = match accent {
                    Some(a) => ramp(a)?,
                    None => main.clone(),
                };
                sky::painted(
                    w,
                    h,
                    &main,
                    &glow,
                    &sky::Painted {
                        horizon: horizon.unwrap_or(h),
                        sun: *sun,
                        clouds: *clouds,
                        stars: *stars,
                    },
                    &mut rng,
                )
            },
            normals: None,
            warnings: Vec::new(),
        },
        Source::Skyline {
            ramp: name,
            min_h,
            max_h,
            style,
        } => GenOut {
            pixels: match style {
                SkylineStyle::City => sky::skyline(w, h, &ramp(name)?, *min_h, *max_h, &mut rng),
                SkylineStyle::Hills => sky::hills(w, h, &ramp(name)?, *min_h, *max_h, &mut rng),
            },
            normals: None,
            warnings: Vec::new(),
        },
        Source::Water {
            ramp: name,
            rect,
            glint,
            accent,
        } => {
            let main = ramp(name)?;
            let shine = match accent {
                Some(a) => ramp(a)?,
                None => main.clone(),
            };
            GenOut {
                pixels: water::water(w, h, &main, &shine, *rect, *glint, &mut rng),
                normals: None,
                warnings: Vec::new(),
            }
        }
        Source::Ground { ramp: name, rect, style } => GenOut {
            pixels: water::ground(w, h, &ramp(name)?, *rect, *style, &mut rng),
            normals: None,
            warnings: Vec::new(),
        },
        Source::Pier {
            ramp: name,
            x0,
            x1,
            y,
            deck,
            base,
        } => GenOut {
            pixels: water::pier(w, h, &ramp(name)?, [*x0, *x1], *y, *deck, *base, &mut rng),
            normals: None,
            warnings: Vec::new(),
        },
        Source::BrickWall {
            ramp: name,
            course_h,
            brick_w,
            rect,
        } => arch::brick_wall(w, h, &ramp(name)?, *course_h, *brick_w, *rect, &mut rng),
        Source::ArchWindows {
            ramp: name,
            cols,
            rows,
            rect,
            round_top,
            style,
        } => arch::arch_windows(w, h, &ramp(name)?, *cols, *rows, *rect, *round_top, *style),
        Source::WindowFrame {
            ramp: name,
            cols,
            rows,
            rect,
            round_top,
            style,
        } => arch::window_frame(w, h, &ramp(name)?, *cols, *rows, *rect, *round_top, *style),
        Source::DomeRibs {
            ramp: name,
            ribs,
            rect,
        } => arch::dome_ribs(w, h, &ramp(name)?, *ribs, *rect),
        Source::FloorTiles {
            ramp: name,
            tile,
            rect,
        } => arch::floor_tiles(w, h, &ramp(name)?, *tile, *rect, &mut rng),
        Source::Lantern {
            ramp: name,
            x,
            y,
            count,
            spacing,
        } => props::lantern(w, h, &ramp(name)?, *x, *y, *count, *spacing),
        Source::ClockFace {
            ramp: name,
            cx,
            cy,
            r,
        } => props::clock_face(w, h, &ramp(name)?, *cx, *cy, *r),
        Source::Gear {
            ramp: name,
            cx,
            cy,
            r,
            teeth,
        } => props::gear(w, h, &ramp(name)?, *cx, *cy, *r, *teeth),
        Source::Railing {
            ramp: name,
            y,
            x0,
            x1,
            post_gap,
        } => props::railing(w, h, &ramp(name)?, *y, *x0, *x1, *post_gap),
        Source::ForegroundFrame {
            ramp: name,
            corners,
            beam,
        } => props::foreground_frame(w, h, &ramp(name)?, *corners, *beam, &mut rng),
        Source::Figure {
            ramp: name,
            accent,
            x,
            y,
            h: sprite_h,
            pose,
            headwear,
            held,
            trim,
            outfit,
            beard,
            flip,
        } => GenOut {
            pixels: figure::draw(
                w,
                h,
                &ramp(name)?,
                &ramp(accent)?,
                &ramp(trim.as_deref().unwrap_or(accent))?,
                &Anchor {
                    x: *x,
                    y: *y,
                    h: *sprite_h,
                    flip: *flip,
                },
                &figure::Look {
                    pose: *pose,
                    headwear: *headwear,
                    held: *held,
                    outfit: *outfit,
                    beard: *beard,
                },
            ),
            normals: None,
            warnings: Vec::new(),
        },
        Source::Creature {
            ramp: name,
            accent,
            x,
            y,
            h: sprite_h,
            form,
            flip,
        } => GenOut {
            pixels: creature::draw(
                w,
                h,
                &ramp(name)?,
                &ramp(accent)?,
                &Anchor {
                    x: *x,
                    y: *y,
                    h: *sprite_h,
                    flip: *flip,
                },
                *form,
            ),
            normals: None,
            warnings: Vec::new(),
        },
        Source::Prop {
            ramp: name,
            accent,
            x,
            y,
            h: sprite_h,
            form,
            flip,
        } => GenOut {
            pixels: props_scene::draw(
                w,
                h,
                &ramp(name)?,
                &ramp(accent)?,
                &Anchor {
                    x: *x,
                    y: *y,
                    h: *sprite_h,
                    flip: *flip,
                },
                *form,
            ),
            normals: None,
            warnings: Vec::new(),
        },
        Source::GroundShadow { ramp: name, spots } => GenOut {
            pixels: ground_shadow(w, h, ramp(name)?[0], spots),
            normals: None,
            warnings: Vec::new(),
        },
        Source::Drawing(d) => {
            let mut ramps = std::collections::BTreeMap::new();
            for p in &d.parts {
                if !ramps.contains_key(p.ramp.as_str()) {
                    ramps.insert(p.ramp.as_str(), ramp(&p.ramp)?);
                }
            }
            GenOut {
                pixels: drawing::draw(w, h, d, light_side(bp), &ramps),
                normals: None,
                warnings: Vec::new(),
            }
        }
        Source::Raster {
            file,
            bbox,
            outline,
        } => raster(layer, bp, assets, file, *bbox, *outline)?,
        Source::Foliage {
            ramp: name,
            rect,
            form,
        } => scene::foliage(w, h, &ramp(name)?, *rect, *form),
        Source::Tree {
            ramp: name,
            x,
            y,
            h: th,
        } => scene::tree(w, h, &ramp(name)?, *x, *y, *th),
        Source::Stairs {
            ramp: name,
            rect,
            spiral,
        } => scene::stairs(w, h, &ramp(name)?, *rect, *spiral),
        Source::Bookshelf { ramp: name, rect } => {
            scene::bookshelf(w, h, &ramp(name)?, *rect, &mut rng)
        }
        Source::Hearth { ramp: name, rect } => scene::hearth(w, h, &ramp(name)?, *rect),
        Source::Rain {
            ramp: name,
            density,
        } => scene::rain(w, h, &ramp(name)?, *density, &mut rng),
        Source::AlleyWalls { ramp: name, rect } => {
            scene::alley_walls(w, h, &ramp(name)?, *rect, &mut rng)
        }
        Source::Torii { ramp: name, rect } => scene::torii(w, h, &ramp(name)?, *rect),
    };
    if out.pixels.width() != w || out.pixels.height() != h {
        return Err(StudioError::new(
            "E_BP_RASTER",
            format!("/layers/{}/source", layer.id),
            "generator output size does not match the canvas",
            "rebuild the layer",
        ));
    }
    if out.normals.is_none() && paints_own_form(&layer.source) {
        out.normals = Some(prims::flat_normals(&out.pixels));
    }
    Ok(out)
}

/// For a drawing with `cover` parts: what its solid parts alone paint, and how strongly each pixel of the whole
/// drawing tints what is behind it (percent, 0 for solid and empty pixels).
pub(crate) fn veil(d: &Drawing, bp: &Blueprint) -> Option<(PixelBuffer, Vec<u8>)> {
    let soft = |id: &String| d.parts.iter().any(|p| &p.id == id && p.cover.is_some());
    if !d.parts.iter().any(|p| p.cover.is_some()) {
        return None;
    }
    let mut solid = d.clone();
    solid.parts.retain(|p| p.cover.is_none() && !p.clip.as_ref().is_some_and(soft));
    let (w, h, side) = (bp.canvas.width, bp.canvas.height, light_side(bp));
    let ramps = bp.palette.ramps.iter().map(|(name, idx)| (name.as_str(), ramp_colors(&bp.palette.colors, idx))).collect();
    let shares = drawing::cells(w, h, d, side).iter().map(|c| c.map_or(0, |c| c.veil)).collect();
    Some((drawing::draw(w, h, &solid, side, &ramps), shares))
}

/// Painted in the shadow colour here; `build` then swaps each pixel for a darkened colour of what is beneath.
/// Each spot is solid inside about three quarters of its radius and checkered outside that. Spots merge: a
/// pixel is never darkened twice.
fn ground_shadow(
    w: u32,
    h: u32,
    color: kilnlight_core::color::Rgba8,
    spots: &[[i32; 4]],
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h).expect("canvas");
    for y in 0..h {
        for x in 0..w {
            let paint = spots.iter().any(|&[cx, cy, rx, ry]| {
                let (rx, ry) = (i128::from(rx.max(1)), i128::from(ry.max(1)));
                let dx = i128::from(i64::from(x) - i64::from(cx));
                let dy = i128::from(i64::from(y) - i64::from(cy));
                // Squared distance in radii, times (rx*ry)^2; the half pixel rounds the outline.
                let d = (dx * ry).pow(2) + (dy * rx).pow(2);
                let full = (rx * ry).pow(2) + rx * ry * rx.min(ry);
                d * 16 <= full * 9 || d <= full && (x + y) % 2 == 0
            });
            if paint {
                let _ = buf.set(x, y, color);
            }
        }
    }
    buf
}

/// Screen direction (x right, y down) towards the key light, so painted shading agrees with the engine's light.
/// Upper left when there is no key or it points straight at the scene.
pub fn light_side(bp: &Blueprint) -> (i64, i64) {
    let d = bp.lighting.key.as_ref().map_or([-1, 1, 1], |k| k.direction);
    match (i64::from(d[0].signum()), -i64::from(d[1].signum())) {
        (0, 0) => (-1, -1),
        side => side,
    }
}

/// Kinds that paint their own light and shade, or fill the canvas edge to edge. They get viewer-facing normals.
/// Without them the engine derives normals from the silhouette, which bevels the canvas edges and adds a
/// second, stair-stepped shading on every slanted outline.
fn paints_own_form(source: &Source) -> bool {
    matches!(
        source,
        Source::Sky { .. }
            | Source::Skyline { .. }
            | Source::Water { .. }
            | Source::Ground { .. }
            | Source::Pier { .. }
            | Source::FloorTiles { .. }
            | Source::Figure { .. }
            | Source::Creature { .. }
            | Source::Prop { .. }
            | Source::Drawing(_)
            | Source::GroundShadow { .. }
    )
}

fn raster(
    layer: &BpLayer,
    bp: &Blueprint,
    assets: Option<&Path>,
    file: &str,
    bbox: [u32; 4],
    outline: bool,
) -> Result<GenOut, StudioError> {
    use crate::quantize::{Confidence, Options, quantize};
    use kilnlight_core::lights::SnapMode;
    use kilnlight_core::palette::Palette;
    use kilnlight_io::paths::safe_relative;
    use kilnlight_io::png::decode_png;
    use std::fs;

    let path_ptr = format!("/layers/{}/source/file", layer.id);
    let assets = assets.ok_or_else(|| {
        StudioError::new(
            "E_BP_RASTER",
            &path_ptr,
            "raster layers need --assets",
            "pass --assets <dir> with the source PNG",
        )
    })?;
    let rel = safe_relative(file).map_err(|e| {
        StudioError::new(
            "E_BP_RASTER",
            &path_ptr,
            e.to_string(),
            "use a relative path inside --assets",
        )
    })?;
    let bytes = fs::read(assets.join(rel)).map_err(|e| {
        StudioError::new(
            "E_BP_RASTER",
            &path_ptr,
            e.to_string(),
            "check the raster file exists under --assets",
        )
    })?;
    let input = decode_png(&bytes).map_err(|e| {
        StudioError::new(
            "E_BP_RASTER",
            &path_ptr,
            e.to_string(),
            "raster sources must be PNG",
        )
    })?;
    let palette = Palette::new(bp.palette.colors.clone()).map_err(|e| {
        StudioError::new("E_BP_LIMIT", "", e.to_string(), "fix the blueprint palette")
    })?;
    let (sprite, report) = quantize(
        &input,
        &palette,
        None,
        &Options {
            target: [bbox[2], bbox[3]],
            grid: None,
            outline,
            clean: true,
            min_island: 4,
            snap: SnapMode::Oklab,
        },
    )?;
    let mut canvas = PixelBuffer::new(bp.canvas.width, bp.canvas.height)
        .map_err(|e| StudioError::new("E_BP_LIMIT", "", e.to_string(), "fix the canvas size"))?;
    for y in 0..sprite.height() {
        for x in 0..sprite.width() {
            let px = sprite.get(x, y).unwrap();
            if px.a == 0 {
                continue;
            }
            let _ = canvas.set(bbox[0] + x, bbox[1] + y, px);
        }
    }
    let mut warnings = Vec::new();
    if let Confidence::Low(reasons) = &report.confidence {
        warnings.push(format!(
            "layer {}: quantize confidence low ({})",
            layer.id,
            reasons.join(", ")
        ));
    }
    Ok(GenOut {
        pixels: canvas,
        normals: None,
        warnings,
    })
}
