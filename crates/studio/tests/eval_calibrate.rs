use kilnlight_studio::eval_calibrate::{Calibration, Sample, calibrate};
use std::fs;
use std::path::PathBuf;

fn input(rows: &[([u8; 6], [u8; 6])]) -> Calibration {
    let samples = rows.iter().enumerate().map(|(i, (owner, judge))| Sample { id: format!("p{i}"), owner: *owner, judge: *judge });
    Calibration { schema: 1, judge_model: "test".into(), samples: samples.collect() }
}

/// Worked by hand. Totals: owner 12, 6, 0 and judge 11, 7, 2.
/// Error (1 + 1 + 2) / 3, bias (-1 + 1 + 2) / 3.
/// Kappa: 4 single scores differ by 1, so observed = 4. The owner gave 0, 1, 2 six times each; the judge gave them
/// 4, 8 and 6 times. Expected = 6 * (8 + 4 * 6) + 6 * (4 + 6) + 6 * (4 * 4 + 8) = 396. 1 - 18 * 4 / 396 = 0.818.
/// All three pairs are ranked the same way.
#[test]
fn measures_match_a_hand_worked_vector() {
    let v = calibrate(&input(&[
        ([2; 6], [2, 2, 2, 2, 2, 1]),
        ([1; 6], [1, 1, 1, 1, 1, 2]),
        ([0; 6], [1, 1, 0, 0, 0, 0]),
    ]))
    .unwrap();
    assert_eq!(v["mae"], 1.333);
    assert_eq!(v["bias"], 0.667);
    assert_eq!(v["weighted_kappa"], 0.818);
    assert_eq!((v["pairs"].as_i64(), v["pairwise_agreement_percent"].as_f64()), (Some(3), Some(100.0)));
    assert_eq!(v["passed"], false);
    assert_eq!(v["reasons"].as_array().unwrap().len(), 2, "{v}");
}

#[test]
fn an_agreeing_judge_passes_and_a_generous_one_does_not() {
    let owner = |i: usize| std::array::from_fn(|k| u8::from(k < i % 6));
    let same: Vec<_> = (0..12).map(|i| (owner(i), owner(i))).collect();
    assert_eq!(calibrate(&input(&same)).unwrap()["passed"], true);
    assert_eq!(calibrate(&input(&same[..11])).unwrap()["passed"], false);
    let generous: Vec<_> = same.iter().map(|(o, _)| (*o, o.map(|n| n + 1))).collect();
    let v = calibrate(&input(&generous)).unwrap();
    assert_eq!((v["passed"].as_bool(), v["bias"].as_f64()), (Some(false), Some(6.0)));
}

#[test]
fn a_judge_tie_is_a_miss_and_equal_scores_have_no_kappa() {
    let v = calibrate(&input(&[([2; 6], [1; 6]), ([1; 6], [1; 6])])).unwrap();
    assert_eq!(v["pairwise_agreement_percent"], 0.0);
    let v = calibrate(&input(&[([1; 6], [1; 6]), ([1; 6], [1; 6])])).unwrap();
    assert!(v["weighted_kappa"].is_null() && v["pairwise_agreement_percent"].is_null() && v["passed"] == false, "{v}");
}

#[test]
fn rejects_scores_above_two_and_repeated_ids() {
    let mut bad = input(&[([3, 0, 0, 0, 0, 0], [0; 6])]);
    assert_eq!(calibrate(&bad).unwrap_err().code, "E_EVAL_INPUT");
    bad = input(&[([1; 6], [1; 6]), ([2; 6], [2; 6])]);
    bad.samples[1].id = "p0".into();
    assert_eq!(calibrate(&bad).unwrap_err().code, "E_EVAL_INPUT");
}

#[test]
fn schema_is_current() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/judge-calibration.v1.schema.json");
    let generated = serde_json::to_string_pretty(&schemars::schema_for!(Calibration)).unwrap() + "\n";
    if std::env::var_os("KILN_BLESS").is_some() {
        fs::write(&path, &generated).unwrap();
    }
    let committed = fs::read_to_string(&path).unwrap_or_default();
    assert!(committed == generated, "judge-calibration.v1.schema.json is stale; rerun with KILN_BLESS=1");
}
