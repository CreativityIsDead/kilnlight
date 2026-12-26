use crate::color::Rgba8;
use crate::document::is_slug;
use crate::error::{Error, Result};
use crate::palette::Palette;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// At most this many shafts per scene.
pub const MAX_SHAFTS: usize = 8;
/// Shaft origin/direction components are limited so later passes can use i64 stepping without overflow checks.
pub const SHAFT_COORD_LIMIT: i32 = 1_000_000;

// shortcut: unknown fields inside `lights` are dropped, not preserved; add a flattened `extra` map if tools start writing them.
/// Scene lighting for a document. Integers only, so results are identical on every machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Lights {
    /// 0–255, added to every lit pixel. Default 64.
    #[serde(default = "default_ambient")]
    pub ambient: u8,
    #[serde(default)]
    pub key: Option<KeyLight>,
    #[serde(default)]
    pub points: Vec<PointLight>,
    /// Point lights skip `bands` and spread over the ramp with ordered dither along their whole radius, and the
    /// heart of each pool lifts ramp colours one step (scenes with a `look`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub soft_pools: bool,
    /// On shadow-casting layers, ramp snapping never takes a colour that would collapse below half its ramp position, so a lit subject
    /// keeps several tones in dim light, and the key intensity against ambient sets how far apart its lit and
    /// shaded ramp positions are (scenes with a `look`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub shade_floor: bool,
    /// Ramps in the colour of a lamp. With `soft_pools`, a ramp colour near a point light of that colour is taken
    /// from here instead, at the same position; without an entry it stays in its own ramp (scenes with a `look`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tints: Vec<RampTint>,
    /// 0 = smooth; n > 0 = quantise the light factor to n steps (pixel-art banding).
    #[serde(default)]
    pub bands: u8,
    /// How lit colours are matched to the palette. Default `rgb` (v1.0 behaviour).
    #[serde(default, skip_serializing_if = "is_default")]
    pub snap: SnapMode,
    /// Ordered dithering of the banded light factor; has no effect while `bands` is 0. Default `none`.
    #[serde(default, skip_serializing_if = "is_default")]
    pub dither: Dither,
    /// Light shafts. Empty = off.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shafts: Vec<LightShaft>,
    /// Under `ramp` snapping, shafts and dust lift ramp colours one or two steps, without `bands`; otherwise they
    /// only undo the shading below them (scenes with a `look`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub air_lift: bool,
    /// Emissive bloom.
    #[serde(default, skip_serializing_if = "is_default")]
    pub bloom: BloomConfig,
    /// Occluder shadows.
    #[serde(default, skip_serializing_if = "is_default")]
    pub shadows: ShadowConfig,
    /// Depth haze.
    #[serde(default, skip_serializing_if = "is_default")]
    pub haze: DepthHaze,
    /// Dust motes.
    #[serde(default, skip_serializing_if = "is_default")]
    pub dust: DustMotes,
    /// Silhouette rim mix, 0..=255. 0 = off.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub rim: u8,
}

/// Colour-matching rule used after shading.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SnapMode {
    /// Nearest palette entry by squared RGB distance (v1.0).
    #[default]
    Rgb,
    /// Nearest palette entry by squared OKLab distance.
    Oklab,
    /// Step along a document ramp by the pixel's light level; falls back to `oklab` for colours in no ramp.
    Ramp,
}

/// Ordered dither matrix applied to the light factor before banding.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Dither {
    #[default]
    None,
    Bayer2,
    Bayer4,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

/// What one ramp looks like in the light of one lamp colour. Palette indices, as many as the ramp has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RampTint {
    /// Ramp name.
    pub ramp: String,
    /// `color` of the point lights it is for.
    pub light: Rgba8,
    /// Near the lamp.
    pub near: Vec<u8>,
    /// Between `near` and the plain ramp; may be empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub far: Vec<u8>,
}

/// A directional light.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KeyLight {
    /// Towards the light; x right, y up, z towards the viewer. Need not be unit length; must not be all zero.
    pub direction: [i16; 3],
    pub color: Rgba8,
    pub intensity: u8,
}

/// A light at a position above the sprite plane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PointLight {
    /// Frame pixel coordinates (y down); may lie outside the frame.
    pub x: i32,
    pub y: i32,
    /// Pixels above the sprite plane.
    pub height: u16,
    /// Pixels; 0 = no effect.
    pub radius: u16,
    pub color: Rgba8,
    pub intensity: u8,
}

impl Default for Lights {
    fn default() -> Lights {
        Lights {
            ambient: default_ambient(),
            key: None,
            points: Vec::new(),
            soft_pools: false,
            shade_floor: false,
            tints: Vec::new(),
            bands: 0,
            snap: SnapMode::default(),
            dither: Dither::default(),
            shafts: Vec::new(),
            air_lift: false,
            bloom: BloomConfig::default(),
            shadows: ShadowConfig::default(),
            haze: DepthHaze::default(),
            dust: DustMotes::default(),
            rim: 0,
        }
    }
}

/// Occluder shadows: layers with `casts_shadow` shadow layers behind them (larger `depth`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ShadowConfig {
    pub enabled: bool,
    /// Longest ray in pixels, 0..=512.
    pub max_distance: u16,
    /// Darkening of a fully shadowed pixel's key/point light, 0..=255.
    pub strength: u8,
}

impl Default for ShadowConfig {
    fn default() -> Self {
        ShadowConfig {
            enabled: false,
            max_distance: 64,
            strength: 160,
        }
    }
}

/// Distant layers fade toward `color`. `near`/`far` are layer depths; `bands` 0 = smooth.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct DepthHaze {
    pub enabled: bool,
    pub color: Rgba8,
    pub near: u8,
    pub far: u8,
    pub max_strength: u8,
    pub bands: u8,
}

impl Default for DepthHaze {
    fn default() -> Self {
        DepthHaze {
            enabled: false,
            color: Rgba8 {
                r: 0x80,
                g: 0x90,
                b: 0xa8,
                a: 255,
            },
            near: 64,
            far: 224,
            max_strength: 160,
            bands: 0,
        }
    }
}

/// One light shaft. Frame-pixel coordinates (y down); `origin` may lie outside the frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LightShaft {
    pub origin: [i32; 2],
    /// Not [0, 0].
    pub direction: [i32; 2],
    /// Half-angle in degrees, 0..=90.
    pub spread: u8,
    /// Pixels, at least 1.
    pub length: u16,
    pub color: Rgba8,
    pub intensity: u8,
    pub bands: u8,
    /// Inclusive layer-depth range the shaft is visible on.
    pub depth_range: [u8; 2],
}

impl Default for LightShaft {
    fn default() -> Self {
        LightShaft {
            origin: [0, 0],
            direction: [1, 1],
            spread: 12,
            length: 128,
            color: Rgba8 {
                r: 0xff,
                g: 0xf0,
                b: 0xc8,
                a: 255,
            },
            intensity: 128,
            bands: 0,
            depth_range: [0, 255],
        }
    }
}

/// Glow around emissive pixels: opaque pixels of `is_emissive` layers, or whose base colour is one of `emissive_indices`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct BloomConfig {
    pub enabled: bool,
    /// Pixels, 0..=16.
    pub radius: u8,
    pub intensity: u8,
    pub bands: u8,
    /// Minimum source brightness (0..=255) for a pixel to glow.
    pub threshold: u8,
    pub emissive_indices: Vec<u8>,
}

impl Default for BloomConfig {
    fn default() -> Self {
        BloomConfig {
            enabled: false,
            radius: 3,
            intensity: 160,
            bands: 3,
            threshold: 0,
            emissive_indices: Vec::new(),
        }
    }
}

/// Seeded motes. Same seed and document give the same motes on every machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct DustMotes {
    pub enabled: bool,
    /// 0..=2048 per frame.
    pub count: u16,
    pub seed: u64,
    pub color: Rgba8,
    /// Mote edge in pixels.
    pub size: u8,
    pub depth_range: [u8; 2],
}

impl Default for DustMotes {
    fn default() -> Self {
        DustMotes {
            enabled: false,
            count: 48,
            seed: 1,
            color: Rgba8 {
                r: 0xff,
                g: 0xf4,
                b: 0xd6,
                a: 255,
            },
            size: 1,
            depth_range: [0, 255],
        }
    }
}

fn default_ambient() -> u8 {
    64
}

impl Lights {
    /// Rules every `Lights` value must satisfy (shared by documents and presets).
    ///
    /// ```
    /// use kilnlight_core::lights::{KeyLight, Lights};
    /// use kilnlight_core::color::Rgba8;
    /// let mut l = Lights::default();
    /// assert!(l.validate().is_ok());
    /// l.key = Some(KeyLight { direction: [0, 0, 0], color: Rgba8 { r: 255, g: 255, b: 255, a: 255 }, intensity: 255 });
    /// assert_eq!(l.validate().unwrap_err().code(), "E_INVALID_DOCUMENT");
    /// ```
    pub fn validate(&self) -> Result<()> {
        if self.key.as_ref().is_some_and(|k| k.direction == [0, 0, 0]) {
            return Err(Error::InvalidDocument(
                "key light direction must not be [0, 0, 0]".into(),
            ));
        }
        self.validate_cinematic()
    }

    fn validate_cinematic(&self) -> Result<()> {
        if self.shafts.len() > MAX_SHAFTS {
            return bad(format!(
                "lights.shafts has {} entries (max {MAX_SHAFTS})",
                self.shafts.len()
            ));
        }
        for (i, s) in self.shafts.iter().enumerate() {
            let at = format!("lights.shafts[{i}]");
            if s.spread > 90 {
                return bad(format!("{at}.spread must be 0..=90, is {}", s.spread));
            }
            if s.direction == [0, 0] {
                return bad(format!("{at}.direction must not be [0, 0]"));
            }
            if s.length == 0 {
                return bad(format!("{at}.length must be at least 1"));
            }
            if s.origin
                .iter()
                .chain(&s.direction)
                .any(|c| c.abs() > SHAFT_COORD_LIMIT)
            {
                return bad(format!(
                    "{at}.origin and .direction must stay within ±{SHAFT_COORD_LIMIT}"
                ));
            }
            check_range(&format!("{at}.depth_range"), s.depth_range)?;
        }
        if self.haze.near > self.haze.far {
            return bad(format!(
                "lights.haze.near ({}) must not exceed far ({})",
                self.haze.near, self.haze.far
            ));
        }
        if self.bloom.radius > 16 {
            return bad(format!(
                "lights.bloom.radius must be 0..=16, is {}",
                self.bloom.radius
            ));
        }
        if self.bloom.emissive_indices.len() > 256 {
            return bad("lights.bloom.emissive_indices has more than 256 entries".into());
        }
        if self.dust.count > 2048 {
            return bad(format!(
                "lights.dust.count must be 0..=2048, is {}",
                self.dust.count
            ));
        }
        if !(self.dust.size == 1 || self.dust.size == 2) {
            return bad(format!(
                "lights.dust.size must be 1 or 2, is {}",
                self.dust.size
            ));
        }
        check_range("lights.dust.depth_range", self.dust.depth_range)?;
        if self.shadows.max_distance > 512 {
            return bad(format!(
                "lights.shadows.max_distance must be 0..=512, is {}",
                self.shadows.max_distance
            ));
        }
        Ok(())
    }
}

fn bad(message: String) -> Result<()> {
    Err(Error::InvalidDocument(message))
}

fn check_range(field: &str, r: [u8; 2]) -> Result<()> {
    if r[0] > r[1] {
        return bad(format!("{field} must have first <= second, is {r:?}"));
    }
    Ok(())
}

/// A named lighting setup. `palette` and `ramps`, when present, replace the document's on apply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LightingPreset {
    pub lights: Lights,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<Palette>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramps: Option<BTreeMap<String, Vec<u8>>>,
}

/// `[a-z0-9][a-z0-9_-]{0,31}`: preset names become folder names in step 05.
///
/// ```
/// use kilnlight_core::lights::valid_preset_name;
/// assert!(valid_preset_name("hit-flash") && !valid_preset_name("Hit Flash") && !valid_preset_name(""));
/// ```
pub fn valid_preset_name(name: &str) -> bool {
    is_slug(name)
}
