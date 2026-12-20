pub mod arch;
pub mod prims;
pub mod props;
pub mod sky;

use crate::blueprint::{Blueprint, BpLayer, Source};
use crate::error::StudioError;
use crate::hash::fnv1a64;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_core::rng::SplitMix64;
use prims::ramp_colors;
use std::path::Path;

pub struct GenOut {
    pub pixels: PixelBuffer,
    pub normals: Option<PixelBuffer>,
}

/// Raster returns `E_BP_RASTER` until pass B.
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
    _assets: Option<&Path>,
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
    Ok(match &layer.source {
        Source::Empty => GenOut {
            pixels: PixelBuffer::new(w, h).expect("canvas"),
            normals: None,
        },
        Source::Sky { ramp: name, bands } => GenOut {
            pixels: sky::sky(w, h, &ramp(name)?, *bands, bp.palette.dither),
            normals: None,
        },
        Source::Skyline {
            ramp: name,
            min_h,
            max_h,
        } => GenOut {
            pixels: sky::skyline(w, h, &ramp(name)?, *min_h, *max_h, &mut rng),
            normals: None,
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
        Source::Raster { .. } => {
            return Err(StudioError::new(
                "E_BP_RASTER",
                format!("/layers/{}/source", layer.id),
                "raster layers need pass B / --assets",
                "replace the raster source with a generator, or wait for quantize",
            ));
        }
    })
}
