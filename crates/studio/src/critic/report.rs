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

/// What part of the brief the stranger did not see, or took for something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FaultKind {
    Subject,
    Action,
    Weather,
    Light,
    Time,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StrangerFault {
    pub kind: FaultKind,
    /// The words of the brief that were missed.
    pub what: String,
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
    /// Lowers the scores in the gate, see [`CriticReport::capped`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stranger_faults: Vec<StrangerFault>,
    #[serde(default)]
    pub patches: Vec<PatchOp>,
}

impl CriticReport {
    /// The scores that count, with a reason per cap: a fault the stranger found, or a failed `scene check`, limits
    /// what the critic may give.
    ///
    /// ```
    /// use kilnlight_studio::critic::report::CriticReport;
    /// let r: CriticReport = serde_json::from_str(r#"{"schema": 1, "iteration": 1, "scores": {"value_hierarchy": 4,
    ///     "focal_readability": 4, "lighting_consistency": 4, "pixel_craft": 4, "prompt_fidelity": 4},
    ///     "stranger_faults": [{"kind": "action", "what": "hauling"}]}"#).unwrap();
    /// assert_eq!(r.capped(false).0.prompt_fidelity, 2);
    /// ```
    pub fn capped(&self, check_failed: bool) -> (Scores, Vec<String>) {
        let mut s = self.scores.clone();
        let mut reasons = Vec::new();
        for f in &self.stranger_faults {
            let axes = match f.kind {
                FaultKind::Subject => {
                    s.pixel_craft = s.pixel_craft.min(2);
                    s.prompt_fidelity = s.prompt_fidelity.min(2);
                    "prompt_fidelity and pixel_craft"
                }
                FaultKind::Action | FaultKind::Weather => {
                    s.prompt_fidelity = s.prompt_fidelity.min(2);
                    "prompt_fidelity"
                }
                FaultKind::Light | FaultKind::Time => {
                    s.lighting_consistency = s.lighting_consistency.min(2);
                    "lighting_consistency"
                }
            };
            reasons.push(format!("the stranger missed {:?}: {axes} at most 2", f.what));
        }
        if check_failed {
            s.prompt_fidelity = s.prompt_fidelity.min(3);
            reasons.push("scene check did not pass: prompt_fidelity at most 3".into());
        }
        (s, reasons)
    }
}
