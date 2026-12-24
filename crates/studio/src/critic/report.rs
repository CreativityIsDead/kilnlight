use crate::patch::PatchOp;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const CRITIC_SCHEMA: u32 = 1;
pub const MAX_NOTE: usize = 200;
pub const AXES: [&str; 5] = [
    "value_hierarchy",
    "focal_readability",
    "lighting_consistency",
    "pixel_craft",
    "prompt_fidelity",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scores {
    pub value_hierarchy: u8,
    pub focal_readability: u8,
    pub lighting_consistency: u8,
    pub pixel_craft: u8,
    pub prompt_fidelity: u8,
}

impl Scores {
    pub fn all(n: u8) -> Self {
        Scores {
            value_hierarchy: n,
            focal_readability: n,
            lighting_consistency: n,
            pixel_craft: n,
            prompt_fidelity: n,
        }
    }

    pub fn composite(&self) -> u16 {
        u16::from(self.value_hierarchy)
            + u16::from(self.focal_readability)
            + u16::from(self.lighting_consistency)
            + u16::from(self.pixel_craft)
            + u16::from(self.prompt_fidelity)
    }

    pub fn each(&self) -> [(&'static str, u8); 5] {
        [
            ("value_hierarchy", self.value_hierarchy),
            ("focal_readability", self.focal_readability),
            ("lighting_consistency", self.lighting_consistency),
            ("pixel_craft", self.pixel_craft),
            ("prompt_fidelity", self.prompt_fidelity),
        ]
    }

    pub fn all_at_least(&self, min: u8) -> bool {
        self.each().iter().all(|(_, s)| *s >= min)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CriticReport {
    pub schema: u32,
    pub iteration: u8,
    pub scores: Scores,
    /// Hash of the picture that was scored, as `kilnlight-studio next` prints it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    #[serde(default)]
    pub notes: BTreeMap<String, String>,
    #[serde(default)]
    pub patches: Vec<PatchOp>,
}
