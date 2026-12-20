use crate::{
    normals::{FLAT, derive_normals},
    passes::{self, Pipeline, Shaded},
    shade::shade_factors_masked,
    snap::{snap_to_oklab, snap_to_palette, snap_to_ramps},
};
use kilnlight_core::{compose::NormalY, document::Document, lights::SnapMode, pixels::PixelBuffer};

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
                shade_factors_masked(&layer.pixels, normals, &doc.lights, doc.width, mask);
            Shaded {
                bytes: lit.into_bytes(),
                factors,
            }
        })
        .collect();
    if !pipeline.passes.is_empty() {
        passes::run(doc, &pipeline.passes, &mut shaded);
    }
    doc.layers
        .iter()
        .zip(shaded)
        .map(|(layer, s)| {
            let mut lit =
                PixelBuffer::from_raw(layer.pixels.width(), layer.pixels.height(), s.bytes)
                    .expect("same size as the layer strip");
            match doc.lights.snap {
                SnapMode::Rgb => snap_to_palette(&mut lit, &doc.palette),
                SnapMode::Oklab => snap_to_oklab(&mut lit, &doc.palette),
                SnapMode::Ramp if doc.ramps.is_empty() => snap_to_oklab(&mut lit, &doc.palette),
                SnapMode::Ramp => snap_to_ramps(
                    &mut lit,
                    &layer.pixels,
                    &s.factors,
                    &doc.palette,
                    &doc.ramps,
                ),
            }
            lit
        })
        .collect()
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
