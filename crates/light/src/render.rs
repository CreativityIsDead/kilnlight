use crate::{
    normals::{FLAT, derive_normals},
    passes::{self, Pipeline, Shaded},
    shade::{pool_jitter, shade_factors_masked},
    snap::{Tweaks, snap_to_oklab, snap_to_palette, snap_to_ramps_tweaked},
};
use kilnlight_core::{
    compose::NormalY,
    document::{Document, Layer},
    lights::{Lights, SnapMode},
    pixels::PixelBuffer,
};

/// One lit strip per layer, in `doc.layers` order (hidden layers too: visibility is the exporter's job).
/// Normals: `layer.normal_pixels` when present, else derived from the layer's silhouette. Then shaded with
/// `doc.lights` and snapped to `doc.palette` per `doc.lights.snap`. Expects a validated document (`Document::validate`).
/// Cinematic effects run between shading and snapping (see [`render_lit_with`]).
///
/// ```
/// use kilnlight_core::{document::Document, ops::{apply, Op}};
/// use kilnlight_light::render::render_lit;
/// let doc = apply(&Document::new(4, 4).unwrap(), &Op::AddLayer { name: "ink".into(), index: None }).unwrap();
/// assert_eq!(render_lit(&doc), vec![doc.layers[0].pixels.clone()]);
/// ```
pub fn render_lit(doc: &Document) -> Vec<PixelBuffer> {
    render_lit_with_effects(doc, true)
}

pub fn render_lit_with_effects(doc: &Document, effects: bool) -> Vec<PixelBuffer> {
    let pipeline = Pipeline::from_lights_with_effects(&doc.lights, effects);
    render_lit_with(doc, &pipeline)
}

/// As [`render_lit`] with an explicit pipeline (tests and tools inject passes here). Order: shadow masks → shade every
/// layer (with its mask) → frame passes → snap every layer. Pass-free pipelines give exactly the v1.1 bytes.
///
/// ```
/// use kilnlight_core::{document::Document, ops::{apply, Op}};
/// use kilnlight_light::{passes::Pipeline, render::{render_lit, render_lit_with}};
/// let doc = apply(&Document::new(4, 4).unwrap(), &Op::AddLayer { name: "ink".into(), index: None }).unwrap();
/// let none = Pipeline { shadows: None, passes: Vec::new() };
/// assert_eq!(render_lit_with(&doc, &none), render_lit(&doc));
/// ```
/// Panics if a shadow stage returns a mask list of the wrong length or a mask of the wrong size.
pub fn render_lit_with(doc: &Document, pipeline: &Pipeline) -> Vec<PixelBuffer> {
    let masks = pipeline.shadows.as_ref().map(|s| s.masks(doc));
    if let Some(m) = &masks {
        assert_eq!(
            m.len(),
            doc.layers.len(),
            "shadow stage must return one entry per layer"
        );
    }
    // Layers out of reach of the lamps are shaded as if there were none.
    let unlamped = Lights { points: Vec::new(), ..doc.lights.clone() };
    let lights_of = |layer: &Layer| if layer.no_point_light { &unlamped } else { &doc.lights };
    let mut shaded: Vec<Shaded> = doc
        .layers
        .iter()
        .enumerate()
        .map(|(i, layer)| {
            let derived;
            let normals = match &layer.normal_pixels {
                Some(n) => n,
                None => {
                    derived = derive_normals(&layer.pixels, doc.width);
                    &derived
                }
            };
            let mask = masks.as_ref().and_then(|m| m[i].as_deref());
            let (lit, factors) =
                shade_factors_masked(&layer.pixels, normals, lights_of(layer), doc.width, mask);
            Shaded {
                bytes: lit.into_bytes(),
                lift: vec![false; factors.len()],
                factors,
            }
        })
        .collect();
    if !pipeline.passes.is_empty() {
        passes::run(doc, &pipeline.passes, &mut shaded);
    }
    let cores = if doc.lights.soft_pools {
        pool_cores(&doc.lights, doc.width, doc.strip_width(), doc.height)
    } else {
        Vec::new()
    };
    doc.layers
        .iter()
        .zip(shaded)
        .map(|(layer, s)| {
            let mut lit =
                PixelBuffer::from_raw(layer.pixels.width(), layer.pixels.height(), s.bytes)
                    .expect("same size as the layer strip");
            // One step at most, from a pool or a glow.
            let mut lift = s.lift;
            if !layer.no_point_light {
                for (l, &core) in lift.iter_mut().zip(&cores) {
                    *l |= core;
                }
            }
            match doc.lights.snap {
                SnapMode::Rgb => snap_to_palette(&mut lit, &doc.palette),
                SnapMode::Oklab => snap_to_oklab(&mut lit, &doc.palette),
                SnapMode::Ramp if doc.ramps.is_empty() => snap_to_oklab(&mut lit, &doc.palette),
                SnapMode::Ramp => snap_to_ramps_tweaked(
                    &mut lit,
                    &layer.pixels,
                    &s.factors,
                    &doc.palette,
                    &doc.ramps,
                    Tweaks {
                        floor: doc.lights.shade_floor && layer.casts_shadow,
                        contrast: if doc.lights.shade_floor && layer.casts_shadow {
                            key_contrast(&doc.lights)
                        } else {
                            100
                        },
                        lift: if layer.is_emissive { &[] } else { &lift },
                    },
                ),
            }
            lit
        })
        .collect()
}

/// Strength (percent of a full light at its centre) from which a soft pool lifts a colour one ramp step.
const POOL_CORE: i64 = 60;

/// Pixels in the heart of a point light's pool, where ramp snapping goes one step above the usual result. Ramps
/// lean to the light colour at the top, so the step both brightens and warms. The edge is dithered.
fn pool_cores(lights: &Lights, frame_width: u32, width: u32, height: u32) -> Vec<bool> {
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x % frame_width, y)))
        .map(|(x, y)| {
            lights.points.iter().any(|p| {
                let reach = i64::from(p.radius) * 2;
                let dx = i64::from(p.x) * 2 - (i64::from(x) * 2 + 1);
                let dy = i64::from(p.y) * 2 - (i64::from(y) * 2 + 1);
                let d = (dx * dx + dy * dy).isqrt();
                let d = (d + pool_jitter(x, y, reach)).max(0);
                d < reach && (reach - d) * i64::from(p.intensity) * 100 >= reach * 255 * POOL_CORE
            })
        })
        .collect()
}

/// How strongly painted light and shade separate on a subject: a strong key over little ambient light spreads
/// the ramp positions, a weak key flattens them. Without a key they stay as painted.
fn key_contrast(lights: &Lights) -> i64 {
    lights.key.as_ref().map_or(100, |k| {
        let (key, ambient) = (i64::from(k.intensity), i64::from(lights.ambient));
        (200 * key / (key + ambient).max(1)).clamp(40, 140)
    })
}

/// One normal-map strip per layer, in `doc.layers` order (hidden layers too), for engine export. Pixel rules:
/// base alpha 0 gives `00000000`; otherwise the layer's authored normal (`layer.normal_pixels`) or, without one, the
/// normal derived from its silhouette, or [`FLAT`] where that pixel carries no normal; alpha is always the base
/// alpha. `NormalY::Down` maps green `g` to `clamp(256 - g, 1, 255)` (so `128` stays `128`, and in-range values
/// flip back by applying it twice). Independent of lights, snapping and presets. Expects a validated document.
///
/// ```
/// use kilnlight_core::{compose::NormalY, document::Document, ops::{apply, Op}};
/// use kilnlight_light::render::normal_strips;
/// let doc = apply(&Document::new(2, 2).unwrap(), &Op::AddLayer { name: "ink".into(), index: None }).unwrap();
/// assert_eq!(normal_strips(&doc, NormalY::Up).len(), 1);
/// ```
pub fn normal_strips(doc: &Document, y: NormalY) -> Vec<PixelBuffer> {
    doc.layers
        .iter()
        .map(|layer| {
            let derived;
            let normals = match &layer.normal_pixels {
                Some(n) => n,
                None => {
                    derived = derive_normals(&layer.pixels, doc.width);
                    &derived
                }
            };
            let mut data = Vec::with_capacity(layer.pixels.as_bytes().len());
            for (base, n) in layer
                .pixels
                .as_bytes()
                .chunks_exact(4)
                .zip(normals.as_bytes().chunks_exact(4))
            {
                if base[3] == 0 {
                    data.extend_from_slice(&[0, 0, 0, 0]);
                    continue;
                }
                let [r, g, b] = if n[3] == 0 {
                    [FLAT.r, FLAT.g, FLAT.b]
                } else {
                    [n[0], n[1], n[2]]
                };
                let g = match y {
                    NormalY::Up => g,
                    NormalY::Down => (256 - u16::from(g)).clamp(1, 255) as u8,
                };
                data.extend_from_slice(&[r, g, b, base[3]]);
            }
            PixelBuffer::from_raw(layer.pixels.width(), layer.pixels.height(), data)
                .expect("same size as the layer strip")
        })
        .collect()
}
