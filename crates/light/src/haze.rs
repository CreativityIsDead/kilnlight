//! Depth haze (plan 0014 step 03): distant layers fade toward a haze colour. Integer only.

use crate::{
    normals::div_round,
    passes::{FramePass, Scene, band},
};
use kilnlight_core::{color::Rgba8, lights::DepthHaze};

/// Blend weight 0..=`max_strength` for a layer at `depth`: 0 at or below `near`, `max_strength` at or above `far`,
/// linear (rounded) between, then quantised to `bands` steps (`bands` 0 = smooth, see [`band`]) and clamped to
/// `max_strength`, so banding never exceeds the configured strength. Never panics, even for `near > far` (such a
/// document fails validation; here every depth above `near` just gets `max_strength`).
///
/// ```
/// use kilnlight_core::lights::DepthHaze;
/// use kilnlight_light::haze::weight;
/// let cfg = DepthHaze::default(); // near 64, far 224, max_strength 160
/// assert_eq!((weight(&cfg, 64), weight(&cfg, 144), weight(&cfg, 224)), (0, 80, 160));
/// ```
pub fn weight(cfg: &DepthHaze, depth: u8) -> u8 {
    let raw = if depth <= cfg.near {
        0
    } else if depth >= cfg.far {
        cfg.max_strength
    } else {
        div_round(
            i64::from(cfg.max_strength) * i64::from(depth - cfg.near),
            i64::from(cfg.far - cfg.near),
        ) as u8
    };
    band(raw, cfg.bands).min(cfg.max_strength)
}

/// The haze pass registered by [`crate::passes::Pipeline::from_lights`] when `lights.haze.enabled`.
///
/// ```
/// use kilnlight_core::lights::DepthHaze;
/// use kilnlight_light::haze::Haze;
/// let haze = Haze::new(&DepthHaze::default());
/// assert_eq!((haze.weight_at(10), haze.weight_at(144), haze.weight_at(255)), (0, 80, 160));
/// ```
pub struct Haze {
    color: Rgba8,
    lut: [u8; 256],
}

impl Haze {
    /// Precomputes the weight of every depth once, so `apply` does no maths per layer.
    pub fn new(cfg: &DepthHaze) -> Haze {
        let mut lut = [0u8; 256];
        for depth in 0..=255u8 {
            lut[usize::from(depth)] = weight(cfg, depth);
        }
        Haze {
            color: cfg.color,
            lut,
        }
    }

    /// The weight a layer at `depth` receives.
    pub fn weight_at(&self, depth: u8) -> u8 {
        self.lut[usize::from(depth)]
    }
}

impl FramePass for Haze {
    fn apply(&self, scene: &mut Scene) {
        let (w, h) = (scene.width, scene.height);
        for layer in scene.layers_mut() {
            let t = self.weight_at(layer.meta.depth);
            if t == 0 {
                continue;
            }
            for y in 0..h {
                for x in 0..w {
                    layer.mix(x, y, self.color, t);
                }
            }
        }
    }
}
