//! Plumbing for the cinematic passes (plan 0014). Steps 02-06 each register one.
//!
//! Order, fixed by [`Pipeline::from_lights`]: shadows (before shading, inside the light factor) → haze → shafts →
//! bloom → rim → dust (after shading, before palette snap). Dither stays inside shading (see plan 0014 step 01).

use crate::{normals::div_round, shade::FULL};
use kilnlight_core::{
    color::Rgba8,
    document::{Document, Layer},
    lights::Lights,
};

/// Computed once per render, before shading. Returns one entry per `doc.layers` layer, in order: `None` = no mask
/// (same as all 255), `Some(m)` = `strip_width * height` bytes, 255 lit, 0 shadowed, strip-wide like the layer pixels.
pub trait ShadowStage {
    fn masks(&self, doc: &Document) -> Vec<Option<Vec<u8>>>;
}

/// Runs once per frame on the lit, not yet snapped layers of that frame. Frames are processed in order 0, 1, …;
/// a pass must depend only on the scene it is given (no clock, no global state).
pub trait FramePass {
    fn apply(&self, scene: &mut Scene);
}

/// The registered effects for one render.
pub struct Pipeline {
    pub shadows: Option<Box<dyn ShadowStage>>,
    pub passes: Vec<Box<dyn FramePass>>,
}

impl Pipeline {
    /// Builds the pipeline for `lights`. **The only place that knows the pass order.** Each step adds exactly one
    /// block below (and one `pub mod` line in `lib.rs`).
    ///
    /// ```
    /// use kilnlight_core::lights::Lights;
    /// use kilnlight_light::passes::Pipeline;
    /// assert!(Pipeline::from_lights(&Lights::default()).is_empty());
    /// ```
    pub fn from_lights(lights: &Lights) -> Pipeline {
        Pipeline::from_lights_with_effects(lights, true)
    }

    pub fn from_lights_with_effects(lights: &Lights, effects: bool) -> Pipeline {
        let mut p = Pipeline {
            shadows: None,
            passes: Vec::new(),
        };
        if !effects {
            return p;
        }
        if lights.shadows.enabled && (lights.key.is_some() || !lights.points.is_empty()) {
            p.shadows = Some(Box::new(crate::shadow::Shadows::new(lights)));
        }
        if lights.haze.enabled && lights.haze.max_strength > 0 {
            p.passes
                .push(Box::new(crate::haze::Haze::new(&lights.haze)));
        }
        let shafts = crate::shafts::Shafts::new(&lights.shafts);
        if !shafts.is_empty() {
            p.passes.push(Box::new(shafts));
        }
        if crate::bloom::Bloom::is_active(&lights.bloom) {
            p.passes
                .push(Box::new(crate::bloom::Bloom::new(&lights.bloom)));
        }
        if lights.rim > 0 && (lights.key.is_some() || !lights.points.is_empty()) {
            p.passes.push(Box::new(crate::rim::Rim::new(lights)));
        }
        if lights.dust.enabled && lights.dust.count > 0 {
            p.passes
                .push(Box::new(crate::dust::Dust::new(&lights.dust)));
        }
        p
    }

    pub fn is_empty(&self) -> bool {
        self.shadows.is_none() && self.passes.is_empty()
    }
}

/// One layer of one frame (frame-local coordinates). Bytes are private: passes read them and change RGB only
/// through [`FrameLayer::mix`], so alpha can never change.
pub struct FrameLayer<'a> {
    pub meta: &'a Layer,
    width: usize,
    base: Vec<u8>,
    lit: Vec<u8>,
    factors: Vec<u32>,
    lift: Vec<u8>,
}

/// Bloom weight from which a pixel of a `shade_floor` scene goes one ramp step up.
const GLOW_LIFT: u8 = 64;

impl FrameLayer<'_> {
    fn idx(&self, x: u32, y: u32) -> Option<usize> {
        let (x, y) = (x as usize, y as usize);
        (x < self.width && y < self.lit.len() / 4 / self.width).then(|| y * self.width + x)
    }

    /// Unlit source pixel; `None` outside the frame.
    pub fn base_at(&self, x: u32, y: u32) -> Option<Rgba8> {
        self.idx(x, y).map(|i| rgba(&self.base, i))
    }

    /// Current lit pixel (not yet snapped); `None` outside the frame.
    pub fn lit_at(&self, x: u32, y: u32) -> Option<Rgba8> {
        self.idx(x, y).map(|i| rgba(&self.lit, i))
    }

    /// Mean light factor (0..=`FULL`) kept by shading and by `mix`; `None` outside the frame.
    pub fn factor_at(&self, x: u32, y: u32) -> Option<u32> {
        self.idx(x, y).map(|i| self.factors[i])
    }

    /// True when the layer has a non-transparent source pixel here.
    pub fn opaque(&self, x: u32, y: u32) -> bool {
        self.idx(x, y).is_some_and(|i| self.base[i * 4 + 3] != 0)
    }

    /// [`FrameLayer::mix`] for a glow in a `shade_floor` scene, where ramp snapping only follows the light factor:
    /// the factor never drops, and a strong enough glow marks the pixel to go one ramp step up.
    pub(crate) fn glow(&mut self, x: u32, y: u32, color: Rgba8, t: u8) {
        let Some(i) = self.idx(x, y) else { return };
        let before = self.factors[i];
        self.mix(x, y, color, t);
        self.factors[i] = self.factors[i].max(before);
        if t >= GLOW_LIFT && self.lit[i * 4 + 3] != 0 {
            self.lift[i] = self.lift[i].max(1);
        }
    }

    /// [`FrameLayer::mix`] for lit air (`air_lift`: shafts, dust) that also moves the pixel `steps` ramp steps up. The light factor never
    /// drops, so it cannot darken what it falls on.
    pub(crate) fn beam(&mut self, x: u32, y: u32, color: Rgba8, t: u8, steps: u8) {
        let Some(i) = self.idx(x, y) else { return };
        let before = self.factors[i];
        self.mix(x, y, color, t);
        self.factors[i] = self.factors[i].max(before);
        self.lift[i] = self.lift[i].max(steps);
    }

    /// [`FrameLayer::beam`] for a mote: one ramp step on top of what a beam or glow already lifted, so it shows inside them.
    pub(crate) fn mote(&mut self, x: u32, y: u32, color: Rgba8, t: u8) {
        let Some(i) = self.idx(x, y) else { return };
        self.beam(x, y, color, t, self.lift[i].saturating_add(1));
    }

    /// Blends `color` into the lit pixel: `out = round((lit·(255−t) + color·t) / 255)` per channel; `t` 0 = no change,
    /// 255 = replace. Alpha of `color` is ignored. The factor moves the same way toward the colour's mean channel,
    /// so ramp snapping still tracks the effect. Does nothing outside the frame or on a transparent pixel.
    pub fn mix(&mut self, x: u32, y: u32, color: Rgba8, t: u8) {
        let Some(i) = self.idx(x, y) else { return };
        if t == 0 || self.lit[i * 4 + 3] == 0 {
            return;
        }
        let t = i64::from(t);
        let c = [color.r, color.g, color.b].map(i64::from);
        for (k, &v) in c.iter().enumerate() {
            let old = i64::from(self.lit[i * 4 + k]);
            self.lit[i * 4 + k] = div_round(old * (255 - t) + v * t, 255) as u8;
        }
        let mean = div_round(c.iter().sum::<i64>(), 3);
        let f = i64::from(self.factors[i]);
        self.factors[i] = div_round(f * (255 - t) + mean * 255 * t, 255).clamp(0, FULL) as u32;
    }
}

fn rgba(buf: &[u8], i: usize) -> Rgba8 {
    Rgba8 {
        r: buf[i * 4],
        g: buf[i * 4 + 1],
        b: buf[i * 4 + 2],
        a: buf[i * 4 + 3],
    }
}

/// Everything a [`FramePass`] sees for one frame. `layers` follows `doc.layers` (bottom to top), hidden layers included.
pub struct Scene<'a> {
    pub doc: &'a Document,
    pub frame: usize,
    pub width: u32,
    pub height: u32,
    layers: Vec<FrameLayer<'a>>,
}

impl<'a> Scene<'a> {
    pub fn layers(&self) -> &[FrameLayer<'a>] {
        &self.layers
    }
    pub fn layers_mut(&mut self) -> &mut [FrameLayer<'a>] {
        &mut self.layers
    }
}

/// Quantises an 8-bit effect strength to `bands` steps (0 = unchanged), using the shading rounding rule:
/// `round(round(v·b/255)·255/b)`. Shared by haze, shafts and bloom.
///
/// ```
/// use kilnlight_light::passes::band;
/// assert_eq!(band(100, 0), 100);
/// assert_eq!(band(100, 2), 128);
/// assert_eq!(band(255, 4), 255);
/// ```
pub fn band(v: u8, bands: u8) -> u8 {
    if bands == 0 {
        return v;
    }
    let b = i64::from(bands);
    div_round(div_round(i64::from(v) * b, 255) * 255, b).clamp(0, 255) as u8
}

/// Shaded output of one layer, kept as bytes so passes can edit it between shading and snapping.
pub(crate) struct Shaded {
    pub bytes: Vec<u8>,
    pub factors: Vec<u32>,
    /// Ramp steps a glow or a shaft moved each pixel up.
    pub lift: Vec<u8>,
}

fn cut<T: Copy>(src: &[T], per_px: usize, strip: usize, x0: usize, w: usize, h: usize) -> Vec<T> {
    let mut out = Vec::with_capacity(w * h * per_px);
    for y in 0..h {
        let s = (y * strip + x0) * per_px;
        out.extend_from_slice(&src[s..s + w * per_px]);
    }
    out
}

fn paste<T: Copy>(
    dst: &mut [T],
    src: &[T],
    per_px: usize,
    strip: usize,
    x0: usize,
    w: usize,
    h: usize,
) {
    for y in 0..h {
        let s = (y * strip + x0) * per_px;
        dst[s..s + w * per_px].copy_from_slice(&src[y * w * per_px..(y + 1) * w * per_px]);
    }
}

/// Cuts every frame out of every layer, runs `passes` on it in order, and writes the frame back.
pub(crate) fn run(doc: &Document, passes: &[Box<dyn FramePass>], shaded: &mut [Shaded]) {
    let (w, h) = (doc.width as usize, doc.height as usize);
    let strip = doc.strip_width() as usize;
    for frame in 0..doc.frames.len() {
        let x0 = frame * w;
        let layers = doc
            .layers
            .iter()
            .zip(shaded.iter())
            .map(|(meta, s)| FrameLayer {
                meta,
                width: w,
                base: cut(meta.pixels.as_bytes(), 4, strip, x0, w, h),
                lit: cut(&s.bytes, 4, strip, x0, w, h),
                factors: cut(&s.factors, 1, strip, x0, w, h),
                lift: cut(&s.lift, 1, strip, x0, w, h),
            })
            .collect();
        let mut scene = Scene {
            doc,
            frame,
            width: doc.width,
            height: doc.height,
            layers,
        };
        for pass in passes {
            pass.apply(&mut scene);
        }
        for (layer, s) in scene.layers.iter().zip(shaded.iter_mut()) {
            paste(&mut s.bytes, &layer.lit, 4, strip, x0, w, h);
            paste(&mut s.factors, &layer.factors, 1, strip, x0, w, h);
            paste(&mut s.lift, &layer.lift, 1, strip, x0, w, h);
        }
    }
}
