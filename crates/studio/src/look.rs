//! Scene-wide colour recipe: one light and one shade colour turn every material into a matching ramp.
//! Integer-only, so the palette is identical on every platform.

use crate::blueprint::{BpPalette, MAX_COLORS, MAX_RAMPS};
use crate::error::StudioError;
use kilnlight_core::color::Rgba8;
use kilnlight_core::lights::{BloomConfig, DepthHaze, Dither, DustMotes, KeyLight, LightShaft, Lights, PointLight, ShadowConfig, SnapMode};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How the whole scene is coloured and lit. With a `look`, the palette comes from here and no base is needed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub canvas: [u32; 2],
    #[serde(default)]
    pub seed: u64,
    /// Colour of the main light. Lit tones of every material lean towards it.
    pub light: Rgba8,
    /// Colour of the shadows. Dark tones of every material lean towards it.
    pub shade: Rgba8,
    /// How strongly the light tints every material, 0..=60 percent.
    #[serde(default = "default_unity")]
    pub unity: u8,
    /// Ramp name to material. Every `ramp` and `accent` in the items names one of these.
    pub materials: BTreeMap<String, Material>,
    /// A named `recipe`, engine lighting fields, or both. When absent, a soft key in the `light` colour from the upper left.
    #[serde(default)]
    pub lighting: Option<Lighting>,
    /// The planner adds a soft shadow under each thing that stands on a backdrop.
    #[serde(default = "default_true")]
    pub ground_shadows: bool,
}

/// Ready-made light. It is written out in full when the scene is planned, so a blueprint never names one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Recipe {
    /// Clear day, high sun.
    Noon,
    /// Even grey daylight: rain, snow, fog.
    Overcast,
    /// Low warm sun, still bright.
    Golden,
    /// After sunset or before sunrise.
    Dusk,
    /// Dark, lit by lamps or a fire: add `points`.
    NightLamp,
    /// Moonlight only.
    NightMoon,
    /// A room by day.
    IndoorDay,
    /// A room lit by fire or lamps: add `points`.
    IndoorFire,
}

impl Recipe {
    pub const ALL: [Recipe; 8] = [
        Recipe::Noon,
        Recipe::Overcast,
        Recipe::Golden,
        Recipe::Dusk,
        Recipe::NightLamp,
        Recipe::NightMoon,
        Recipe::IndoorDay,
        Recipe::IndoorFire,
    ];

    /// The recipe with a sun or lamp of colour `light`. Moonlight keeps its own colour.
    fn lights(self, light: Rgba8) -> Lights {
        let rgb = |r, g, b| Rgba8 { r, g, b, a: 255 };
        let moon = rgb(0xa8, 0xb8, 0xff);
        // direction, key colour, key intensity, ambient, haze colour and strength (0: none), bloom
        let (direction, color, intensity, ambient, haze, bloom) = match self {
            Recipe::Noon => ([-1, 3, 1], light, 130, 185, (rgb(0xc4, 0xd8, 0xe8), 90), false),
            Recipe::Overcast => ([-1, 3, 2], light, 90, 195, (rgb(0xb4, 0xbc, 0xc4), 130), false),
            Recipe::Golden => ([-3, 2, 2], light, 150, 165, (rgb(0xe8, 0xb8, 0x88), 100), false),
            Recipe::Dusk => ([-3, 1, 1], light, 140, 165, (rgb(0x90, 0x78, 0xa0), 120), true),
            Recipe::NightLamp => ([-1, 2, 1], moon, 140, 165, (rgb(0x30, 0x40, 0x70), 110), true),
            Recipe::NightMoon => ([-1, 2, 1], moon, 140, 160, (rgb(0x40, 0x54, 0x88), 120), true),
            Recipe::IndoorDay => ([-2, 2, 1], light, 130, 175, (rgb(0, 0, 0), 0), false),
            Recipe::IndoorFire => ([-1, 2, 2], light, 130, 165, (rgb(0, 0, 0), 0), true),
        };
        Lights {
            ambient,
            key: Some(KeyLight { direction, color, intensity }),
            bands: 3,
            shadows: ShadowConfig { enabled: true, ..ShadowConfig::default() },
            haze: DepthHaze { enabled: haze.1 > 0, color: haze.0, near: 100, far: 240, max_strength: haze.1, bands: 0 },
            bloom: BloomConfig { enabled: bloom, radius: 4, intensity: 110, bands: 3, threshold: 150, emissive_indices: Vec::new() },
            ..Lights::default()
        }
    }
}

/// The engine's lighting fields, all optional. What is given replaces that field of the `recipe`; without a
/// recipe, what is missing takes the engine's default.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Lighting {
    pub recipe: Option<Recipe>,
    /// 0..=255, added to every lit pixel.
    pub ambient: Option<u8>,
    pub key: Option<KeyLight>,
    pub points: Vec<PointLight>,
    pub bands: Option<u8>,
    pub shafts: Vec<LightShaft>,
    pub bloom: Option<BloomConfig>,
    pub shadows: Option<ShadowConfig>,
    pub haze: Option<DepthHaze>,
    pub dust: Option<DustMotes>,
    /// Silhouette rim mix, 0..=255.
    pub rim: Option<u8>,
    pub dither: Option<Dither>,
    /// Always `ramp` in a scene with a `look`.
    pub snap: Option<SnapMode>,
    /// Set by the planner.
    pub soft_pools: Option<bool>,
    /// Set by the planner.
    pub shade_floor: Option<bool>,
}

impl Lighting {
    fn expand(&self, light: Rgba8, glow: &[u8]) -> Lights {
        let mut l = self.recipe.map_or_else(Lights::default, |r| r.lights(light));
        // Nothing in the scene glows: there is nothing to bloom.
        l.bloom.enabled &= !glow.is_empty();
        l.ambient = self.ambient.unwrap_or(l.ambient);
        l.key = self.key.clone().or(l.key);
        l.points = self.points.clone();
        l.bands = self.bands.unwrap_or(l.bands);
        l.shafts = self.shafts.clone();
        l.bloom = self.bloom.clone().unwrap_or(l.bloom);
        l.shadows = self.shadows.clone().unwrap_or(l.shadows);
        l.haze = self.haze.clone().unwrap_or(l.haze);
        l.dust = self.dust.clone().unwrap_or(l.dust);
        l.rim = self.rim.unwrap_or(l.rim);
        l.dither = self.dither.unwrap_or(l.dither);
        l
    }
}

fn default_true() -> bool {
    true
}

fn default_unity() -> u8 {
    20
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Material {
    /// One local colour (the ramp is derived), or 2..=8 colours used as the ramp, darkest first.
    pub colors: Vec<Rgba8>,
    /// Gives off light: the ramp stays saturated and runs to near white, and its bright tones bloom when bloom is on.
    #[serde(default)]
    pub glow: bool,
    /// Why this colour: the researched fact behind it.
    #[serde(default)]
    pub note: Option<String>,
}

fn luma(c: Rgba8) -> i32 {
    (i32::from(c.r) * 54 + i32::from(c.g) * 183 + i32::from(c.b) * 19) / 256
}

/// `a` moved `pct` percent of the way to `b`.
fn mix(a: Rgba8, b: Rgba8, pct: i32) -> Rgba8 {
    let f = |a: u8, b: u8| ((i32::from(a) * (100 - pct) + i32::from(b) * pct + 50) / 100) as u8;
    Rgba8 { r: f(a.r, b.r), g: f(a.g, b.g), b: f(a.b, b.b), a: 255 }
}

fn scale(c: Rgba8, pct: i32) -> Rgba8 {
    mix(Rgba8 { r: 0, g: 0, b: 0, a: 255 }, c, pct)
}

/// A little darker; always moves until black, so loops over it end.
fn darker(c: Rgba8) -> Rgba8 {
    let f = |v: u8| (u32::from(v) * 92 / 100) as u8;
    Rgba8 { r: f(c.r), g: f(c.g), b: f(c.b), a: 255 }
}

/// A little lighter; always moves until white.
fn lighter(c: Rgba8) -> Rgba8 {
    let f = |v: u8| 255 - (u32::from(255 - v) * 92 / 100) as u8;
    Rgba8 { r: f(c.r), g: f(c.g), b: f(c.b), a: 255 }
}

const WHITE: Rgba8 = Rgba8 { r: 255, g: 255, b: 255, a: 255 };

/// Five tones around one local colour, darkest first, each at least 9 luma levels above the last.
///
/// ```
/// use kilnlight_core::color::Rgba8;
/// use kilnlight_studio::look::ramp_of;
/// let c = |s| Rgba8::parse_hex(s).unwrap();
/// let ramp = ramp_of(c("#b5562c"), c("#ffd9a0"), c("#1c1a3c"), 20, false);
/// assert_eq!(ramp.len(), 5);
/// ```
pub fn ramp_of(color: Rgba8, light: Rgba8, shade: Rgba8, unity: u8, glow: bool) -> Vec<Rgba8> {
    let mut r = if glow {
        vec![scale(color, 45), scale(color, 72), color, mix(color, WHITE, 45), mix(color, WHITE, 80)]
    } else {
        // Multiply by the light, as a filter would, then keep `unity` percent of that.
        let f = |c: u8, l: u8| (i32::from(c) * i32::from(l) / 255) as u8;
        let lit = Rgba8 { r: f(color.r, light.r), g: f(color.g, light.g), b: f(color.b, light.b), a: 255 };
        let c = mix(color, lit, i32::from(unity));
        vec![mix(scale(c, 40), shade, 55), mix(scale(c, 70), shade, 30), c, mix(c, light, 32), mix(c, light, 65)]
    };
    // A dark or near-white local colour can break the order. The mid tone moves only if it leaves no room.
    let room = 2 * STEP;
    while luma(r[2]) < room {
        r[2] = lighter(r[2]);
    }
    while luma(r[2]) > 255 - room - 2 {
        r[2] = darker(r[2]);
    }
    // Near black there is nothing left below the second tone, so take it from the mid tone.
    if luma(r[1]) < STEP {
        r[1] = scale(r[2], 50);
    }
    // The same at the top: leave a step between the fourth tone and white.
    if luma(r[3]) > 255 - STEP {
        r[3] = mix(r[2], WHITE, 50);
    }
    for i in [1, 0] {
        while luma(r[i]) > luma(r[i + 1]) - STEP && luma(r[i]) > 0 {
            r[i] = darker(r[i]);
        }
    }
    for i in [3, 4] {
        while luma(r[i]) < luma(r[i - 1]) + STEP && r[i] != WHITE {
            r[i] = lighter(r[i]);
        }
    }
    r
}

const STEP: i32 = 9;
/// Luma range under which a subject's hand-given ramp cannot show form.
const NARROW: i32 = 64;

/// Gives each named ramp that is short (2..=4 colours), darkest first and narrow up to two shadow tones below
/// it, made the way derived shadow tones are. A ramp is left alone when the palette is full.
pub(crate) fn deepen(palette: &mut BpPalette, names: &std::collections::BTreeSet<String>, shade: Rgba8) {
    for name in names {
        let Some(mut idx) = palette.ramps.get(name).cloned() else { continue };
        let tones: Vec<Rgba8> = idx.iter().filter_map(|&i| palette.colors.get(usize::from(i)).copied()).collect();
        let ordered = tones.windows(2).all(|w| luma(w[0]) < luma(w[1]));
        let (Some(&first), Some(&last)) = (tones.first(), tones.last()) else { continue };
        if !(2..=4).contains(&tones.len()) || !ordered || luma(last) - luma(first) >= NARROW {
            continue;
        }
        let under = [mix(scale(first, 70), shade, 30), mix(scale(first, 40), shade, 55)];
        for c in under.into_iter().take(5 - tones.len()) {
            if palette.colors.len() >= MAX_COLORS || luma(c) + STEP > luma(palette.colors[usize::from(idx[0])]) {
                break;
            }
            idx.insert(0, palette.colors.len() as u8);
            palette.colors.push(c);
        }
        palette.ramps.insert(name.clone(), idx);
    }
}

impl Look {
    /// Palette and ramps for every material, plus the indices of the glowing tones.
    pub fn palette(&self, name: &str) -> Result<(BpPalette, Vec<u8>), Vec<StudioError>> {
        let mut errors = Vec::new();
        let mut bad = |path: String, message: String, hint: &'static str| {
            errors.push(StudioError::new("E_SCENE_LOOK", path, message, hint));
        };
        if self.unity > 60 {
            bad("/look/unity".into(), format!("unity must be 0..=60, got {}", self.unity), "lower it; 15 to 35 suits most scenes");
        }
        if !(1..=MAX_RAMPS).contains(&self.materials.len()) {
            bad("/look/materials".into(), format!("materials must be 1..={MAX_RAMPS}, got {}", self.materials.len()), "share a material between items");
        }
        let mut colors: Vec<Rgba8> = Vec::new();
        let mut ramps = BTreeMap::new();
        let mut glow = Vec::new();
        for (key, m) in &self.materials {
            let ramp = match m.colors.len() {
                1 => ramp_of(m.colors[0], self.light, self.shade, self.unity, m.glow),
                2..=8 => m.colors.clone(),
                n => {
                    bad(format!("/look/materials/{key}/colors"), format!("colors must hold 1..=8 entries, got {n}"), "give one local colour, or a ramp darkest first");
                    continue;
                }
            };
            let mut idx = Vec::new();
            for c in ramp {
                let i = colors.iter().position(|x| *x == c).unwrap_or_else(|| {
                    colors.push(c);
                    colors.len() - 1
                });
                idx.push(i.min(255) as u8);
            }
            if m.glow {
                glow.extend(idx.iter().skip(idx.len() / 2));
            }
            ramps.insert(key.clone(), idx);
        }
        if colors.len() > MAX_COLORS {
            bad("/look/materials".into(), format!("the materials need {} colours; the limit is {MAX_COLORS}", colors.len()), "share materials between items; one derived material costs 5 colours");
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        glow.sort_unstable();
        glow.dedup();
        let palette = BpPalette { name: name.into(), colors, ramps, snap: SnapMode::Ramp, dither: Dither::None };
        Ok((palette, glow))
    }

    /// The given lighting, or a soft key in the `light` colour. `snap` is always `ramp`. Glowing tones feed the bloom list if it is empty.
    pub fn lights(&self, glow: &[u8]) -> Lights {
        let mut l = self.lighting.as_ref().map(|l| l.expand(self.light, glow)).unwrap_or_else(|| Lights {
            ambient: 120,
            key: Some(KeyLight { direction: [-1, 1, 1], color: self.light, intensity: 150 }),
            bands: 2,
            snap: SnapMode::Ramp,
            ..Lights::default()
        });
        // Each lit pixel stays in its own material's ramp. Nearest-colour snapping turns skin orange beside brass.
        l.snap = SnapMode::Ramp;
        l.soft_pools = !l.points.is_empty();
        l.shade_floor = true;
        l.air_lift = !l.shafts.is_empty() || l.dust.enabled;
        if l.bloom.enabled && l.bloom.emissive_indices.is_empty() {
            l.bloom.emissive_indices = glow.to_vec();
        }
        l
    }
}
