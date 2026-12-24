//! Silhouette rim (plan 0018): mix sprite edges toward the key or nearest point colour. Integer only.

use crate::passes::{FramePass, Scene};
use kilnlight_core::{color::Rgba8, lights::Lights};

/// The rim pass registered by [`crate::passes::Pipeline::from_lights`] when `lights.rim > 0`.
pub struct Rim {
    strength: u8,
    key: Option<Rgba8>,
    points: Vec<(i32, i32, Rgba8)>,
}

impl Rim {
    pub fn new(lights: &Lights) -> Rim {
        Rim {
            strength: lights.rim,
            key: lights.key.as_ref().map(|k| k.color),
            points: lights
                .points
                .iter()
                .map(|p| (p.x, p.y, p.color))
                .collect(),
        }
    }

    fn colour_at(&self, x: u32, y: u32) -> Rgba8 {
        if let Some(c) = self.key {
            return c;
        }
        self.points
            .iter()
            .min_by_key(|(px, py, _)| {
                let dx = i64::from(*px) - i64::from(x);
                let dy = i64::from(*py) - i64::from(y);
                dx * dx + dy * dy
            })
            .map(|(_, _, c)| *c)
            .unwrap_or(Rgba8 {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            })
    }
}

fn edge(layer: &crate::passes::FrameLayer<'_>, x: u32, y: u32, w: u32, h: u32) -> bool {
    if !layer.opaque(x, y) {
        return false;
    }
    let xi = x as i32;
    let yi = y as i32;
    [(xi - 1, yi), (xi + 1, yi), (xi, yi - 1), (xi, yi + 1)]
        .iter()
        .any(|&(nx, ny)| {
            nx >= 0
                && ny >= 0
                && nx < w as i32
                && ny < h as i32
                && !layer.opaque(nx as u32, ny as u32)
        })
}

impl FramePass for Rim {
    fn apply(&self, scene: &mut Scene) {
        if self.strength == 0 {
            return;
        }
        let (w, h) = (scene.width, scene.height);
        for layer in scene.layers_mut() {
            if !layer.meta.visible || layer.meta.is_aperture_mask || layer.meta.no_point_light {
                continue;
            }
            for y in 0..h {
                for x in 0..w {
                    if edge(layer, x, y, w, h) {
                        layer.mix(x, y, self.colour_at(x, y), self.strength);
                    }
                }
            }
        }
    }
}
