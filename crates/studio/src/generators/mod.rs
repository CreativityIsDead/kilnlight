pub mod arch;
pub mod creature;
pub mod figure;
pub mod prims;
pub mod props;
pub mod props_scene;
pub mod sky;

use crate::blueprint::{Blueprint, BpLayer, Source};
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
    let out = match &layer.source {
        Source::Empty => GenOut {
            pixels: PixelBuffer::new(w, h).expect("canvas"),
            normals: None,
            warnings: Vec::new(),
        },
        Source::Sky { ramp: name, bands } => GenOut {
            pixels: sky::sky(w, h, &ramp(name)?, *bands, bp.palette.dither),
            normals: None,
            warnings: Vec::new(),
        },
        Source::Skyline {
            ramp: name,
            min_h,
            max_h,
        } => GenOut {
            pixels: sky::skyline(w, h, &ramp(name)?, *min_h, *max_h, &mut rng),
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
        } => arch::arch_windows(w, h, &ramp(name)?, *cols, *rows, *rect, *round_top),
        Source::WindowFrame {
            ramp: name,
            cols,
            rows,
            rect,
            round_top,
        } => arch::window_frame(w, h, &ramp(name)?, *cols, *rows, *rect, *round_top),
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
            flip,
        } => GenOut {
            pixels: figure::draw(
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
                *pose,
                *headwear,
                *held,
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
        Source::Raster {
            file,
            bbox,
            outline,
        } => raster(layer, bp, assets, file, *bbox, *outline)?,
    };
    if out.pixels.width() != w || out.pixels.height() != h {
        return Err(StudioError::new(
            "E_BP_RASTER",
            format!("/layers/{}/source", layer.id),
            "generator output size does not match the canvas",
            "rebuild the layer",
        ));
    }
    Ok(out)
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
