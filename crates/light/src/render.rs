use crate::{normals::derive_normals, shade::shade, snap::snap_to_palette};
use kilnlight_core::{document::Document, pixels::PixelBuffer};

/// One lit strip per layer, in `doc.layers` order (hidden layers too: visibility is the exporter's job).
/// Normals: `layer.normal_pixels` when present, else derived from the layer's silhouette. Then shaded with
/// `doc.lights` and snapped to `doc.palette`. Expects a validated document (`Document::validate`).
///
/// ```
/// use kilnlight_core::{document::Document, ops::{apply, Op}};
/// use kilnlight_light::render::render_lit;
/// let doc = apply(&Document::new(4, 4).unwrap(), &Op::AddLayer { name: "ink".into(), index: None }).unwrap();
/// assert_eq!(render_lit(&doc), vec![doc.layers[0].pixels.clone()]);
/// ```
pub fn render_lit(doc: &Document) -> Vec<PixelBuffer> {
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
            let mut lit = shade(&layer.pixels, normals, &doc.lights, doc.width);
            snap_to_palette(&mut lit, &doc.palette);
            lit
        })
        .collect()
}
