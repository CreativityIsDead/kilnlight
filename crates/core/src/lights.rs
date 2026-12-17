use crate::color::Rgba8;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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
    /// 0 = smooth; n > 0 = quantise the light factor to n steps (pixel-art banding).
    #[serde(default)]
    pub bands: u8,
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
            bands: 0,
        }
    }
}

fn default_ambient() -> u8 {
    64
}
