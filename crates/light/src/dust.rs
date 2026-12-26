use crate::{
    passes::{FramePass, Scene},
    shafts::energy,
};
use kilnlight_core::{
    lights::{DustMotes, LightShaft},
    rng::SplitMix64,
};

/// All positions are frame-local. `energy` is row-major `w * h`, optional.
pub fn mote_positions(
    cfg: &DustMotes,
    frame: usize,
    w: u32,
    h: u32,
    energy: Option<&[u8]>,
) -> Vec<(u32, u32)> {
    if w == 0 || h == 0 || cfg.count == 0 {
        return Vec::new();
    }
    let mut rng = SplitMix64::new(cfg.seed ^ frame as u64);
    let mut positions = Vec::with_capacity(usize::from(cfg.count));
    for _ in 0..cfg.count {
        let mut accepted = None;
        for _ in 0..8 {
            let x = rng.below(w);
            let y = rng.below(h);
            if energy.is_none_or(|m| m[(y * w + x) as usize] != 0) {
                accepted = Some((x, y));
                break;
            }
        }
        if let Some(position) = accepted {
            positions.push(position);
        }
    }
    positions
}

fn occupied(
    scene: &Scene<'_>,
    pick: impl Fn(&kilnlight_core::document::Layer) -> bool,
) -> Vec<bool> {
    let mut grid = vec![false; scene.width as usize * scene.height as usize];
    for layer in scene.layers().iter().filter(|layer| pick(layer.meta)) {
        for y in 0..scene.height {
            for x in 0..scene.width {
                if layer.opaque(x, y) {
                    grid[y as usize * scene.width as usize + x as usize] = true;
                }
            }
        }
    }
    grid
}

fn shaft_energy(scene: &Scene<'_>, shafts: &[LightShaft]) -> Option<Vec<u8>> {
    let mut union = vec![0u8; scene.width as usize * scene.height as usize];
    let mut any = false;
    for shaft in shafts.iter().filter(|shaft| shaft.intensity > 0) {
        let open = if scene
            .layers()
            .iter()
            .any(|layer| layer.meta.visible && layer.meta.is_aperture_mask)
        {
            Some(occupied(scene, |layer| {
                layer.visible && layer.is_aperture_mask
            }))
        } else {
            None
        };
        let block = if scene.layers().iter().any(|layer| {
            layer.meta.visible && layer.meta.casts_shadow && layer.meta.depth < shaft.depth_range[0]
        }) {
            Some(occupied(scene, |layer| {
                layer.visible && layer.casts_shadow && layer.depth < shaft.depth_range[0]
            }))
        } else {
            None
        };
        let raw = energy(
            shaft,
            scene.width,
            scene.height,
            open.as_deref(),
            block.as_deref(),
        );
        for (cell, value) in union.iter_mut().zip(raw) {
            *cell = (*cell).max(crate::shafts::weight(value, shaft.intensity));
            any |= *cell != 0;
        }
    }
    any.then_some(union)
}

pub struct Dust {
    cfg: DustMotes,
}

impl Dust {
    pub fn new(cfg: &DustMotes) -> Dust {
        Dust { cfg: cfg.clone() }
    }

    pub fn is_empty(&self) -> bool {
        !self.cfg.enabled || self.cfg.count == 0
    }
}

impl FramePass for Dust {
    fn apply(&self, scene: &mut Scene) {
        if self.is_empty() {
            return;
        }
        let energy = shaft_energy(scene, &scene.doc.lights.shafts);
        let positions = mote_positions(
            &self.cfg,
            scene.frame,
            scene.width,
            scene.height,
            energy.as_deref(),
        );
        for (x, y) in positions {
            for dy in 0..u32::from(self.cfg.size) {
                for dx in 0..u32::from(self.cfg.size) {
                    let (px, py) = (x + dx, y + dy);
                    if px >= scene.width || py >= scene.height {
                        continue;
                    }
                    for index in (0..scene.layers().len()).rev() {
                        let eligible = {
                            let layer = &scene.layers()[index];
                            layer.meta.visible
                                && layer.meta.depth >= self.cfg.depth_range[0]
                                && layer.meta.depth <= self.cfg.depth_range[1]
                                && layer.opaque(px, py)
                        };
                        if eligible {
                            let (color, lift) = (self.cfg.color, scene.doc.lights.air_lift);
                            let layer = &mut scene.layers_mut()[index];
                            if lift && color.a > 0 {
                                layer.mote(px, py, color, color.a);
                            } else {
                                layer.mix(px, py, color, color.a);
                            }
                            break;
                        }
                    }
                }
            }
        }
    }
}
