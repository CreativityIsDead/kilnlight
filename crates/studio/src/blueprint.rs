use kilnlight_core::color::Rgba8;
use kilnlight_core::document::DEFAULT_DEPTH;
use kilnlight_core::lights::{Dither, LightingPreset, Lights, SnapMode};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const BLUEPRINT_SCHEMA: u32 = 1;
pub const MAX_BYTES: usize = 32 * 1024;
pub const MAX_LAYERS: usize = 24;
pub const MAX_COLORS: usize = 64;
pub const MAX_RAMPS: usize = 8;
pub const MAX_VARIANTS: usize = 4;
pub const HARD_MAX_ITERATIONS: u8 = 3;
pub const MAX_SEED: u64 = (1 << 53) - 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Blueprint {
    pub schema: u32,
    pub meta: Meta,
    pub canvas: Canvas,
    pub palette: BpPalette,
    /// Back to front: depth must not increase down the list (deepest first).
    pub layers: Vec<BpLayer>,
    /// The engine's own lighting type; applied verbatim to the document.
    #[serde(default)]
    pub lighting: Lights,
    /// Named mood presets, at most 4, applied with `ApplyPreset`/`export --variants`.
    #[serde(default)]
    pub variants: BTreeMap<String, LightingPreset>,
    #[serde(default)]
    pub quality: Quality,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    pub title: String,
    pub prompt: String,
    pub mode: Mode,
    pub seed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Detail,
    Autopilot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    #[serde(default = "four")]
    pub export_scale: u32,
}
fn four() -> u32 {
    4
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BpPalette {
    pub name: String,
    pub colors: Vec<Rgba8>,
    #[serde(default)]
    pub ramps: BTreeMap<String, Vec<u8>>,
    #[serde(default)]
    pub snap: SnapMode,
    #[serde(default)]
    pub dither: Dither,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BpLayer {
    pub id: String,
    pub plane: Plane,
    #[serde(default)]
    pub depth: Option<u8>,
    #[serde(default)]
    pub flags: Flags,
    pub source: Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Plane {
    SkyBackdrop,
    FarSilhouette,
    MidArchitecture,
    MidProps,
    LightingFx,
    ForegroundFrame,
}

impl Plane {
    pub fn default_depth(self) -> u8 {
        match self {
            Plane::SkyBackdrop => 240,
            Plane::FarSilhouette => 200,
            Plane::MidArchitecture => 140,
            Plane::MidProps => 90,
            Plane::LightingFx => 60,
            Plane::ForegroundFrame => 10,
        }
    }
}

/// `None` = use the kind's default. Mirrors `Op::SetLayerCinematic`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Flags {
    #[serde(default)]
    pub casts_shadow: Option<bool>,
    #[serde(default)]
    pub receives_shadow: Option<bool>,
    #[serde(default)]
    pub is_aperture_mask: Option<bool>,
    #[serde(default)]
    pub is_emissive: Option<bool>,
}

/// Window outline. Missing `style` falls back to `round_top`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WindowStyle {
    Round,
    Rect,
    Gothic,
    Rose,
}

impl WindowStyle {
    pub fn resolve(style: Option<Self>, round_top: bool) -> Self {
        style.unwrap_or(if round_top { Self::Round } else { Self::Rect })
    }
}

/// Foliage silhouette. Default is a potted plant.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FoliageForm {
    #[default]
    Pot,
    Canopy,
    Vine,
}

fn rain_density() -> u8 {
    10
}

/// Generator kinds. Every `ramp` names a key of `palette.ramps`. Coordinates are canvas pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Source {
    Empty,
    /// Plain bands by default. Any of `accent`, `horizon`, `sun`, `clouds` or `stars` turns on the painted sky.
    Sky {
        ramp: String,
        bands: u8,
        /// Ramp for the sun or moon, its glow and cloud lit edges.
        #[serde(default)]
        accent: Option<String>,
        /// Row where sky meets land or sea. The gradient ends here, brightest at the horizon.
        #[serde(default)]
        horizon: Option<u32>,
        /// Sun or moon disc `[cx, cy, r]`.
        #[serde(default)]
        sun: Option<[u32; 3]>,
        /// Number of cloud banks, 0..=8.
        #[serde(default)]
        clouds: u8,
        /// Number of stars, 0..=80.
        #[serde(default)]
        stars: u8,
    },
    Skyline {
        ramp: String,
        min_h: u16,
        max_h: u16,
        #[serde(default)]
        style: SkylineStyle,
    },
    /// Open water with perspective wave dashes. `glint` is the column of the sun's reflection.
    Water {
        ramp: String,
        rect: [u32; 4],
        #[serde(default)]
        glint: Option<u32>,
        /// Ramp of the reflection. Falls back to `ramp`.
        #[serde(default)]
        accent: Option<String>,
    },
    /// Grass, sand, snow or earth with tufts, lightest at the far edge.
    Ground {
        ramp: String,
        rect: [u32; 4],
    },
    /// Timber pier: a plank deck on posts. `y` is the far edge of the deck, `deck` its depth in rows,
    /// `base` the last row of the posts. Put feet at rows `y + 2 ..= y + deck`.
    Pier {
        ramp: String,
        x0: u32,
        x1: u32,
        y: u32,
        deck: u16,
        base: u32,
    },
    BrickWall {
        ramp: String,
        course_h: u8,
        brick_w: u8,
        rect: [u32; 4],
    },
    /// Opening interiors only; opaque pixels are the aperture.
    ArchWindows {
        ramp: String,
        cols: u8,
        rows: u8,
        rect: [u32; 4],
        round_top: bool,
        #[serde(default)]
        style: Option<WindowStyle>,
    },
    /// Frame and mullion around the same openings as `ArchWindows`.
    WindowFrame {
        ramp: String,
        cols: u8,
        rows: u8,
        rect: [u32; 4],
        round_top: bool,
        #[serde(default)]
        style: Option<WindowStyle>,
    },
    DomeRibs {
        ramp: String,
        ribs: u8,
        rect: [u32; 4],
    },
    FloorTiles {
        ramp: String,
        tile: u8,
        rect: [u32; 4],
    },
    Lantern {
        ramp: String,
        x: u32,
        y: u32,
        count: u8,
        spacing: u16,
    },
    ClockFace {
        ramp: String,
        cx: u32,
        cy: u32,
        r: u16,
    },
    Gear {
        ramp: String,
        cx: u32,
        cy: u32,
        r: u16,
        teeth: u8,
    },
    Railing {
        ramp: String,
        y: u32,
        x0: u32,
        x1: u32,
        post_gap: u8,
    },
    ForegroundFrame {
        ramp: String,
        corners: u8,
        beam: bool,
    },
    Raster {
        file: String,
        bbox: [u32; 4],
        outline: bool,
    },
    /// Standing, walking or seated figure. `x, y` is the ground contact pixel, `h` the pixel height.
    Figure {
        /// Main material: clothes.
        ramp: String,
        /// Second ramp: skin, face and hands.
        accent: String,
        x: u32,
        y: u32,
        h: u16,
        #[serde(default)]
        pose: Pose,
        #[serde(default)]
        headwear: Headwear,
        #[serde(default)]
        held: Held,
        /// Third ramp: vest, cuffs, belt buckle, hat trim, apron. Falls back to `accent`.
        #[serde(default)]
        trim: Option<String>,
        #[serde(default)]
        outfit: Outfit,
        #[serde(default)]
        beard: bool,
        #[serde(default)]
        flip: bool,
    },
    /// Wolf, cat or perched bird. `ramp` = fur or plumage, `accent` = eyes, beak, paws.
    Creature {
        ramp: String,
        accent: String,
        x: u32,
        y: u32,
        h: u16,
        form: CreatureForm,
        #[serde(default)]
        flip: bool,
    },
    /// Barrel, crate, tent, pine, boat, campfire or sign. `ramp` = main material, `accent` = second ramp.
    Prop {
        ramp: String,
        accent: String,
        x: u32,
        y: u32,
        h: u16,
        form: PropForm,
        #[serde(default)]
        flip: bool,
    },
    Foliage {
        ramp: String,
        rect: [u32; 4],
        #[serde(default)]
        form: FoliageForm,
    },
    Tree {
        ramp: String,
        x: u32,
        y: u32,
        h: u16,
    },
    Stairs {
        ramp: String,
        rect: [u32; 4],
        #[serde(default)]
        spiral: bool,
    },
    Bookshelf {
        ramp: String,
        rect: [u32; 4],
    },
    Hearth {
        ramp: String,
        rect: [u32; 4],
    },
    Rain {
        ramp: String,
        #[serde(default = "rain_density")]
        density: u8,
    },
    AlleyWalls {
        ramp: String,
        rect: [u32; 4],
    },
    Torii {
        ramp: String,
        rect: [u32; 4],
    },
}

impl Source {
    pub fn ramp(&self) -> Option<&str> {
        match self {
            Source::Empty | Source::Raster { .. } => None,
            Source::Sky { ramp, .. }
            | Source::Skyline { ramp, .. }
            | Source::Water { ramp, .. }
            | Source::Ground { ramp, .. }
            | Source::Pier { ramp, .. }
            | Source::BrickWall { ramp, .. }
            | Source::ArchWindows { ramp, .. }
            | Source::WindowFrame { ramp, .. }
            | Source::DomeRibs { ramp, .. }
            | Source::FloorTiles { ramp, .. }
            | Source::Lantern { ramp, .. }
            | Source::ClockFace { ramp, .. }
            | Source::Gear { ramp, .. }
            | Source::Railing { ramp, .. }
            | Source::ForegroundFrame { ramp, .. }
            | Source::Figure { ramp, .. }
            | Source::Creature { ramp, .. }
            | Source::Foliage { ramp, .. }
            | Source::Tree { ramp, .. }
            | Source::Stairs { ramp, .. }
            | Source::Bookshelf { ramp, .. }
            | Source::Hearth { ramp, .. }
            | Source::Rain { ramp, .. }
            | Source::AlleyWalls { ramp, .. }
            | Source::Torii { ramp, .. }
            | Source::Prop { ramp, .. } => Some(ramp),
        }
    }

    /// Every palette ramp this source names, as `(field, ramp)`, so validation can point at `/source/<field>`.
    ///
    /// ```
    /// use kilnlight_studio::blueprint::{Headwear, Held, Outfit, Pose, Source};
    /// let s = Source::Figure { ramp: "coat".into(), accent: "skin".into(), x: 8, y: 40, h: 32,
    ///     pose: Pose::Stand, headwear: Headwear::None, held: Held::None, trim: None, outfit: Outfit::Plain, beard: false, flip: false };
    /// assert_eq!(s.ramps(), vec![("ramp", "coat"), ("accent", "skin")]);
    /// ```
    pub fn ramps(&self) -> Vec<(&'static str, &str)> {
        match self {
            Source::Sky { ramp, accent, .. } | Source::Water { ramp, accent, .. } => {
                let mut v = vec![("ramp", ramp.as_str())];
                v.extend(accent.as_deref().map(|a| ("accent", a)));
                v
            }
            Source::Figure {
                ramp, accent, trim, ..
            } => {
                let mut v = vec![("ramp", ramp.as_str()), ("accent", accent.as_str())];
                v.extend(trim.as_deref().map(|t| ("trim", t)));
                v
            }
            Source::Creature { ramp, accent, .. } | Source::Prop { ramp, accent, .. } => {
                vec![("ramp", ramp.as_str()), ("accent", accent.as_str())]
            }
            _ => self.ramp().map(|r| vec![("ramp", r)]).unwrap_or_default(),
        }
    }

    /// `(casts_shadow, receives_shadow, is_aperture_mask, is_emissive)`.
    pub fn default_flags(&self) -> (bool, bool, bool, bool) {
        match self {
            Source::Empty
            | Source::Sky { .. }
            | Source::Skyline { .. }
            | Source::Water { .. }
            | Source::Ground { .. }
            | Source::Pier { .. } => (false, true, false, false),
            Source::BrickWall { .. }
            | Source::WindowFrame { .. }
            | Source::FloorTiles { .. }
            | Source::Railing { .. }
            | Source::Raster { .. }
            | Source::Foliage { .. }
            | Source::Stairs { .. }
            | Source::Bookshelf { .. }
            | Source::Torii { .. } => (false, true, false, false),
            Source::ArchWindows { .. } => (false, false, true, false),
            Source::DomeRibs { .. } => (true, true, true, false),
            Source::Lantern { .. } => (false, false, false, true),
            Source::Hearth { .. } => (false, true, false, true),
            Source::ClockFace { .. }
            | Source::Gear { .. }
            | Source::Tree { .. }
            | Source::AlleyWalls { .. } => (true, true, false, false),
            Source::ForegroundFrame { .. } => (true, false, false, false),
            Source::Figure { .. } | Source::Creature { .. } => (true, true, false, false),
            Source::Prop {
                form: PropForm::Campfire,
                ..
            } => (false, false, false, true),
            Source::Prop { .. } => (true, true, false, false),
            Source::Rain { .. } => (false, false, false, false),
        }
    }
}

/// Skyline shape. The default is `city`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkylineStyle {
    #[default]
    City,
    Hills,
}

/// Figure clothing cut. The default is `plain` (shirt and trousers).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outfit {
    #[default]
    Plain,
    /// Long open coat over a vest, with belt, cuffs and boots.
    Coat,
    /// Apron over a shirt.
    Apron,
    /// Full-length cloak.
    Cloak,
}

/// Figure pose. The default is `stand`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Pose {
    #[default]
    Stand,
    Walk,
    Sit,
}

/// Figure headwear. The default is `none`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Headwear {
    #[default]
    None,
    Hood,
    Tricorn,
    CookCap,
}

/// Item a figure holds in its hand. The default is `none`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Held {
    #[default]
    None,
    Umbrella,
    Lantern,
    Ladle,
    Cutlass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CreatureForm {
    Wolf,
    Cat,
    Bird,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PropForm {
    Barrel,
    Crate,
    Tent,
    Pine,
    Boat,
    Campfire,
    Sign,
    Ship,
    Lighthouse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Quality {
    pub max_repair_iterations: u8,
    pub min_critic_score: u8,
}
impl Default for Quality {
    fn default() -> Self {
        Quality {
            max_repair_iterations: HARD_MAX_ITERATIONS,
            min_critic_score: 4,
        }
    }
}

impl BpLayer {
    pub fn effective_depth(&self) -> u8 {
        self.depth.unwrap_or_else(|| self.plane.default_depth())
    }

    pub fn effective_flags(&self) -> (bool, bool, bool, bool) {
        let (c, r, a, e) = self.source.default_flags();
        (
            self.flags.casts_shadow.unwrap_or(c),
            self.flags.receives_shadow.unwrap_or(r),
            self.flags.is_aperture_mask.unwrap_or(a),
            self.flags.is_emissive.unwrap_or(e),
        )
    }
}

const _: u8 = DEFAULT_DEPTH;

/// `[a-z0-9][a-z0-9_-]{0,31}`
pub fn is_slug(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=32).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-')
}
