//! How far a model judge's scores can stand in for the owner's, on the six criteria of the generic benchmark.

use crate::error::StudioError;
use crate::validate_scene::read_capped;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;

pub const CALIBRATION_SCHEMA: u32 = 1;
const MAX_BYTES: u64 = 1024 * 1024;
const MIN_SAMPLES: i64 = 12;

/// Owner and judge scores of the same pictures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Calibration {
    pub schema: u32,
    /// Model and effort of the judge.
    pub judge_model: String,
    pub samples: Vec<Sample>,
}

/// Six scores of 0 to 2 each: subject, anatomy / form, construction / contact, depth & focus, light & style,
/// action & mood.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    /// Names one picture, such as `m06/tailor`.
    pub id: String,
    /// Copied from the owner's scores, never filled in by an agent.
    pub owner: [u8; 6],
    pub judge: [u8; 6],
}

fn input_err(message: String) -> StudioError {
    StudioError::new(
        "E_EVAL_INPUT",
        "",
        message,
        "fix the calibration file; it needs six scores of 0 to 2 from the owner and from the judge per picture",
    )
}

/// Reads a calibration file and measures the judge.
///
/// ```
/// use kilnlight_studio::eval_calibrate::calibrate_file;
/// use std::path::Path;
/// assert_eq!(calibrate_file(Path::new("no-such-file.json")).unwrap_err().code, "E_EVAL_INPUT");
/// ```
pub fn calibrate_file(path: &Path) -> Result<Value, StudioError> {
    let bytes = read_capped(path, MAX_BYTES).map_err(|e| input_err(format!("{}: {e}", path.display())))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(input_err(format!("{} is larger than 1 MiB", path.display())));
    }
    let input: Calibration = serde_json::from_slice(&bytes).map_err(|e| input_err(e.to_string()))?;
    calibrate(&input)
}

/// Mean absolute error and bias of the totals, quadratic weighted kappa over all single scores, and how often the
/// judge ranks two pictures as the owner does. `passed` needs every limit met on at least 12 pictures.
///
/// ```
/// use kilnlight_studio::eval_calibrate::{Calibration, Sample, calibrate};
/// let sample = |id: &str, n| Sample { id: id.into(), owner: [n; 6], judge: [n; 6] };
/// let input = Calibration { schema: 1, judge_model: "m".into(), samples: vec![sample("a", 1), sample("b", 2)] };
/// let v = calibrate(&input).unwrap();
/// assert_eq!((v["mae"].as_f64(), v["passed"].as_bool()), (Some(0.0), Some(false)));
/// ```
pub fn calibrate(input: &Calibration) -> Result<Value, StudioError> {
    if input.schema != CALIBRATION_SCHEMA {
        return Err(input_err(format!("schema must be {CALIBRATION_SCHEMA}, got {}", input.schema)));
    }
    if input.samples.is_empty() {
        return Err(input_err("no samples".into()));
    }
    let mut ids = BTreeSet::new();
    for s in &input.samples {
        if s.id.trim().is_empty() || !ids.insert(&s.id) {
            return Err(input_err(format!("sample id {:?} is empty or used twice", s.id)));
        }
        if s.owner.iter().chain(&s.judge).any(|n| *n > 2) {
            return Err(input_err(format!("{}: a score is above 2", s.id)));
        }
    }

    let n = input.samples.len() as i64;
    let total = |v: &[u8; 6]| v.iter().map(|x| i64::from(*x)).sum::<i64>();
    let totals: Vec<(i64, i64)> = input.samples.iter().map(|s| (total(&s.owner), total(&s.judge))).collect();
    let bias: i64 = totals.iter().map(|(o, j)| j - o).sum();
    let error: i64 = totals.iter().map(|(o, j)| (j - o).abs()).sum();

    // kappa = 1 - ratings * observed / expected, with squared distances as weights.
    let (mut owner, mut judge, mut observed) = ([0i64; 3], [0i64; 3], 0i64);
    for (o, j) in input.samples.iter().flat_map(|s| s.owner.iter().zip(&s.judge)) {
        owner[usize::from(*o)] += 1;
        judge[usize::from(*j)] += 1;
        observed += (i64::from(*o) - i64::from(*j)).pow(2);
    }
    let expected: i64 =
        (0..3).flat_map(|i| (0..3).map(move |j| (i, j))).map(|(i, j)| owner[i] * judge[j] * (i as i64 - j as i64).pow(2)).sum();
    let disagreement = 6 * n * observed;

    // Pairs the owner scored the same have no order to agree with. A tie of the judge is a miss.
    let (mut pairs, mut agree) = (0i64, 0i64);
    for (i, a) in totals.iter().enumerate() {
        for b in &totals[i + 1..] {
            if a.0 != b.0 {
                pairs += 1;
                agree += i64::from((a.0 - b.0).signum() == (a.1 - b.1).signum());
            }
        }
    }

    // Limits are compared in whole numbers, so rounding cannot move a judge over one.
    let limits = [
        (n >= MIN_SAMPLES, "needs at least 12 pictures"),
        (error <= n, "mean absolute error is above 1.0"),
        (4 * bias.abs() <= 3 * n, "mean bias is outside -0.75 to 0.75"),
        (expected > 0 && 100 * disagreement <= 35 * expected, "weighted kappa is below 0.65 or undefined"),
        (pairs > 0 && 100 * agree >= 85 * pairs, "pairwise agreement is below 85 % or undefined"),
    ];
    let reasons: Vec<&str> = limits.iter().filter(|(ok, _)| !ok).map(|(_, why)| *why).collect();
    let ratio = |a: i64, b: i64| (a as f64 / b as f64 * 1000.0).round() / 1000.0;
    Ok(json!({
        "ok": true,
        "command": "eval calibrate",
        "judge_model": input.judge_model,
        "samples": n,
        "mae": ratio(error, n),
        "bias": ratio(bias, n),
        "weighted_kappa": (expected > 0).then(|| ratio(expected - disagreement, expected)),
        "pairs": pairs,
        "pairwise_agreement_percent": (pairs > 0).then(|| ratio(100 * agree, pairs)),
        "passed": reasons.is_empty(),
        "reasons": reasons,
    }))
}
