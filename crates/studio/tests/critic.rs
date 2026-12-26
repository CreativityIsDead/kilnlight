use kilnlight_core::color::Rgba8;
use kilnlight_core::lights::{DustMotes, LightShaft, SnapMode};
use kilnlight_io::png::{decode_png, encode_png};
use kilnlight_io::project::{load_project, save_project};
use kilnlight_lint::lint::lint_document;
use kilnlight_studio::build::build_project;
use kilnlight_studio::critic::diff::diff_snapshots;
use kilnlight_studio::critic::gate::{Entry, State, Verdict, best_iter, decide};
use kilnlight_studio::critic::repair::repair_project;
use kilnlight_studio::critic::report::{CRITIC_SCHEMA, CriticReport, Scores};
use kilnlight_studio::critic::{copy_dir, gate, restore};
use kilnlight_studio::patch::{PatchKind, PatchOp, Whitelist, apply_patch};
use kilnlight_studio::validate::parse_and_validate;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/.studio-test-output")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn blank_bp() -> PathBuf {
    root().join("studio/blueprints/blank.blueprint.json")
}

fn greenhouse_bp() -> PathBuf {
    root().join("studio/blueprints/victorian-greenhouse.blueprint.json")
}

fn entry(iter: u8, digest: u64, errors: u32, score: u8) -> Entry {
    let scores = Scores::all(score);
    Entry {
        iter,
        blueprint_digest: digest,
        project_digest: digest,
        lint_errors: errors,
        lint_warnings: 0,
        stray: 0,
        composite: scores.composite(),
        scores,
    }
}

fn empty_state() -> State {
    State {
        max_iterations: 3,
        min_score: 4,
        patience: 2,
        history: vec![],
        best: None,
        malformed: 0,
    }
}

fn built_blank(dir: &Path) -> (PathBuf, PathBuf) {
    let bp = dir.join("scene-blueprint.json");
    fs::copy(blank_bp(), &bp).unwrap();
    let project = dir.join("project");
    let parsed = parse_and_validate(&fs::read(&bp).unwrap()).unwrap();
    build_project(&parsed, None, &project, false).unwrap();
    (bp, project)
}

fn write_report(path: &Path, iter: u8, score: u8, patches: Vec<PatchOp>) {
    let mut notes = BTreeMap::new();
    for axis in [
        "value_hierarchy",
        "focal_readability",
        "lighting_consistency",
        "pixel_craft",
        "prompt_fidelity",
    ] {
        notes.insert(axis.into(), "raise contrast".into());
    }
    let report = CriticReport {
        schema: CRITIC_SCHEMA,
        iteration: iter,
        scores: Scores::all(score),
        picture: None,
        stranger_faults: vec![],
        notes,
        patches,
    };
    fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
}

#[test]
fn decide_table() {
    let pass = decide(&empty_state(), &entry(1, 1, 0, 5));
    assert_eq!(pass.verdict, Verdict::Pass);

    let mut state = empty_state();
    state.history.push(entry(1, 7, 0, 3));
    let repeat = decide(&state, &entry(2, 7, 0, 3));
    assert_eq!(repeat.verdict, Verdict::StopRepeat);

    let mut state = empty_state();
    state.history.push(entry(1, 1, 0, 3));
    state.history.push(entry(2, 2, 0, 3));
    let max = decide(&state, &entry(3, 3, 0, 3));
    assert_eq!(max.verdict, Verdict::StopMaxIter);

    let mut state = empty_state();
    state.patience = 1;
    state.history.push(entry(1, 1, 0, 4));
    let stall = decide(&state, &entry(2, 2, 0, 3));
    assert_eq!(stall.verdict, Verdict::StopNoProgress);
    assert_eq!(stall.restore, Some(1));

    let lint = decide(&empty_state(), &entry(1, 1, 2, 5));
    assert_eq!(lint.verdict, Verdict::RepairLint);

    let repair = decide(&empty_state(), &entry(1, 1, 0, 3));
    assert_eq!(repair.verdict, Verdict::Repair);

    let tied = [entry(1, 1, 0, 4), entry(2, 2, 0, 4)];
    assert_eq!(best_iter(&tied), Some(1));

    let dirty = [entry(1, 1, 3, 5), entry(2, 2, 1, 2), entry(3, 3, 1, 4)];
    assert_eq!(best_iter(&dirty), Some(3));
}

#[test]
fn stops_after_two_rounds_without_progress() {
    let mut state = empty_state();
    state.max_iterations = 5;
    state.history.push(entry(1, 1, 0, 4));
    let second = decide(&state, &entry(2, 2, 0, 3));
    assert_eq!(second.verdict, Verdict::Repair);
    assert!(second.reasons.iter().any(|r| r.contains("--iter 1")), "{second:?}");

    state.history.push(entry(2, 2, 0, 3));
    let third = decide(&state, &entry(3, 3, 0, 3));
    assert_eq!(third.verdict, Verdict::StopNoProgress);
    assert_eq!(third.restore, Some(1));
}

#[test]
fn raising_a_low_axis_counts_as_progress() {
    let scored = |iter: u8, value_hierarchy: u8, focal_readability: u8| {
        let mut e = entry(iter, u64::from(iter), 0, 3);
        e.scores.value_hierarchy = value_hierarchy;
        e.scores.focal_readability = focal_readability;
        e.composite = e.scores.composite();
        e
    };
    let mut state = empty_state();
    state.max_iterations = 5;
    state.patience = 1;
    state.history.push(scored(1, 2, 5));
    assert_eq!(decide(&state, &scored(2, 3, 3)).verdict, Verdict::Repair);
}

#[test]
fn state_without_patience_loads_as_two() {
    let text = r#"{"max_iterations":3,"min_score":4,"history":[],"best":null}"#;
    let state: State = serde_json::from_str(text).unwrap();
    assert_eq!(state.patience, 2);
}

#[test]
fn never_exceeds_three() {
    for a in 1..=5 {
        for b in 1..=5 {
            for c in 1..=5 {
                for d in 1..=5 {
                    for e in 1..=5 {
                        let scores = Scores {
                            value_hierarchy: a,
                            focal_readability: b,
                            lighting_consistency: c,
                            pixel_craft: d,
                            prompt_fidelity: e,
                        };
                        let mut state = empty_state();
                        let mut last = Verdict::Repair;
                        for iter in 1..=3 {
                            let cur = Entry {
                                iter,
                                blueprint_digest: u64::from(iter),
                                project_digest: u64::from(iter),
                                lint_errors: 0,
                                lint_warnings: 0,
                                stray: 0,
                                composite: scores.composite(),
                                scores: scores.clone(),
                            };
                            last = decide(&state, &cur).verdict;
                            if matches!(
                                last,
                                Verdict::Pass
                                    | Verdict::StopMaxIter
                                    | Verdict::StopRepeat
                                    | Verdict::StopNoProgress
                            ) {
                                break;
                            }
                            state.history.push(cur);
                        }
                        assert!(
                            matches!(
                                last,
                                Verdict::Pass
                                    | Verdict::StopMaxIter
                                    | Verdict::StopRepeat
                                    | Verdict::StopNoProgress
                            ),
                            "loop continued after 3: {scores:?} {last:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn repeat_blueprint_stops() {
    let mut state = empty_state();
    state.history.push(entry(1, 42, 0, 3));
    assert_eq!(
        decide(&state, &entry(2, 42, 0, 3)).verdict,
        Verdict::StopRepeat
    );
}

#[test]
fn regression_restores_best() {
    let dir = scratch("critic-restore");
    let (bp, project) = built_blank(&dir);
    let state = dir.join("state.json");
    let snaps = dir.join("snapshots");
    let report = dir.join("critic-report.json");

    write_report(&report, 1, 3, vec![]);
    let g1 = gate(&project, &bp, &report, &state, &snaps).unwrap();
    assert_eq!(g1["verdict"], "repair");
    let snap1 = fs::read(snaps.join("iter_1/project/layers/sky.png")).unwrap();

    let mut img = decode_png(&fs::read(project.join("layers/sky.png")).unwrap()).unwrap();
    img.set(
        1,
        1,
        Rgba8 {
            r: 0,
            g: 0,
            b: 0,
            a: 0,
        },
    )
    .unwrap();
    fs::write(project.join("layers/sky.png"), encode_png(&img).unwrap()).unwrap();
    let mut next = parse_and_validate(&fs::read(&bp).unwrap()).unwrap();
    next.lighting.ambient = next.lighting.ambient.saturating_sub(1);
    fs::write(&bp, serde_json::to_vec_pretty(&next).unwrap()).unwrap();

    write_report(&report, 2, 3, vec![]);
    let g2 = gate(&project, &bp, &report, &state, &snaps).unwrap();
    assert_eq!(g2["verdict"], "repair");

    next.lighting.ambient = next.lighting.ambient.saturating_sub(1);
    fs::write(&bp, serde_json::to_vec_pretty(&next).unwrap()).unwrap();
    write_report(&report, 3, 3, vec![]);
    let g3 = gate(&project, &bp, &report, &state, &snaps).unwrap();
    assert_eq!(g3["verdict"], "stop_max_iter");
    assert_eq!(g3["restore"], 1);
    restore(&snaps, 1, &project, &bp).unwrap();
    assert_eq!(fs::read(project.join("layers/sky.png")).unwrap(), snap1);
}

#[test]
fn patch_whitelist() {
    let dir = scratch("critic-patch");
    let (bp, project) = built_blank(&dir);
    let state = dir.join("state.json");
    let snaps = dir.join("snapshots");
    let report = dir.join("critic-report.json");

    let bad = |path: &str| {
        write_report(
            &report,
            1,
            3,
            vec![PatchOp {
                op: PatchKind::Replace,
                path: path.into(),
                value: serde_json::json!(1),
            }],
        );
        gate(&project, &bp, &report, &state, &snaps).unwrap_err()
    };
    assert_eq!(bad("/schema").code, "E_BP_PATCH_PATH");
    assert_eq!(bad("/meta/seed").code, "E_BP_PATCH_PATH");
    assert_eq!(bad("/canvas/width").code, "E_BP_PATCH_PATH");
    assert!(!state.exists());

    let nine: Vec<_> = (0..9)
        .map(|_| PatchOp {
            op: PatchKind::Replace,
            path: "/lighting/ambient".into(),
            value: serde_json::json!(40),
        })
        .collect();
    write_report(&report, 1, 3, nine);
    assert_eq!(
        gate(&project, &bp, &report, &state, &snaps)
            .unwrap_err()
            .code,
        "E_BP_PATCH_LIMIT"
    );

    write_report(
        &report,
        1,
        3,
        vec![PatchOp {
            op: PatchKind::Replace,
            path: "/lighting/ambient".into(),
            value: serde_json::json!(9999),
        }],
    );
    assert!(gate(&project, &bp, &report, &state, &snaps).is_err());
    assert!(!state.exists());
}

#[test]
fn malformed_cap() {
    let dir = scratch("critic-malformed");
    let (bp, project) = built_blank(&dir);
    let state = dir.join("state.json");
    let snaps = dir.join("snapshots");
    let report = dir.join("critic-report.json");
    fs::write(&report, b"{").unwrap();
    assert_eq!(
        gate(&project, &bp, &report, &state, &snaps)
            .unwrap_err()
            .code,
        "E_CRITIC_REPORT"
    );
    assert_eq!(
        gate(&project, &bp, &report, &state, &snaps)
            .unwrap_err()
            .code,
        "E_CRITIC_REPORT"
    );
    let third = gate(&project, &bp, &report, &state, &snaps).unwrap();
    assert_eq!(third["verdict"], "stop_no_progress");
}

#[test]
fn repair_idempotent() {
    let dir = scratch("critic-repair");
    let bp = parse_and_validate(
        &fs::read(root().join("studio/blueprints/victorian-greenhouse.blueprint.json")).unwrap(),
    )
    .unwrap();
    let assets = root().join("studio/assets");
    let project = dir.join("project");
    build_project(&bp, Some(&assets), &project, false).unwrap();
    let mut doc = load_project(&project).unwrap();
    let cat = doc.layers.iter_mut().find(|l| l.name == "cat").unwrap();
    let mut n = 0;
    for y in 0..cat.pixels.height() {
        for x in 0..cat.pixels.width() {
            let px = cat.pixels.get(x, y).unwrap();
            if px.a != 0 && n < 5 {
                cat.pixels
                    .set(
                        x,
                        y,
                        Rgba8 {
                            r: 1,
                            g: 2,
                            b: 3,
                            a: 255,
                        },
                    )
                    .unwrap();
                n += 1;
            }
        }
    }
    // Three isolated opaque pixels in empty corners of the cat layer.
    for (x, y) in [(0, 0), (2, 0), (0, 2)] {
        cat.pixels.set(x, y, doc.palette.colors()[0]).unwrap();
    }
    save_project(&doc, &project).unwrap();
    assert!(
        lint_document(&load_project(&project).unwrap())
            .unwrap()
            .summary
            .errors
            > 0
    );
    repair_project(&project).unwrap();
    let after = lint_document(&load_project(&project).unwrap()).unwrap();
    assert_eq!(after.summary.errors, 0);
    let bytes = fs::read(project.join("layers/cat.png")).unwrap();
    let second = repair_project(&project).unwrap();
    assert_eq!(second["changed_px"], 0);
    assert_eq!(fs::read(project.join("layers/cat.png")).unwrap(), bytes);
}

#[test]
fn diff_stable() {
    let dir = scratch("critic-diff");
    let assets = root().join("studio/assets");
    let mut bp = parse_and_validate(&fs::read(greenhouse_bp()).unwrap()).unwrap();
    let a = dir.join("a");
    let b = dir.join("b");
    fs::create_dir_all(&a).unwrap();
    fs::create_dir_all(&b).unwrap();
    fs::write(
        a.join("blueprint.json"),
        serde_json::to_vec_pretty(&bp).unwrap(),
    )
    .unwrap();
    build_project(&bp, Some(&assets), &a.join("project"), false).unwrap();
    bp.lighting.haze.max_strength = bp.lighting.haze.max_strength.saturating_add(20);
    fs::write(
        b.join("blueprint.json"),
        serde_json::to_vec_pretty(&bp).unwrap(),
    )
    .unwrap();
    build_project(&bp, Some(&assets), &b.join("project"), false).unwrap();
    let diff = diff_snapshots(&a, &b).unwrap();
    let paths: Vec<&str> = diff["blueprint"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v["path"].as_str())
        .collect();
    assert!(
        paths.iter().all(|p| p.starts_with("/lighting/haze")),
        "{paths:?}"
    );
    assert_eq!(diff["layers"].as_array().unwrap().len(), 0);
    let same = diff_snapshots(&a, &a).unwrap();
    assert_eq!(same["blueprint"].as_array().unwrap().len(), 0);
    assert_eq!(same["layers"].as_array().unwrap().len(), 0);
}

#[test]
fn schema_is_current() {
    let path = root().join("schemas/critic-report.v1.schema.json");
    let generated =
        serde_json::to_string_pretty(&schemars::schema_for!(CriticReport)).unwrap() + "\n";
    if std::env::var_os("KILN_BLESS").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &generated).unwrap();
    }
    let committed = fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == generated,
        "critic-report.v1.schema.json is stale; rerun with KILN_BLESS=1"
    );
}

#[test]
fn copy_dir_roundtrip() {
    let dir = scratch("critic-copy");
    fs::write(dir.join("a.txt"), b"x").unwrap();
    let dest = scratch("critic-copy-out");
    copy_dir(&dir, &dest).unwrap();
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"x");
}

#[test]
fn high_scores_need_evidence() {
    let dir = scratch("critic-evidence");
    let (bp, project) = built_blank(&dir);
    let state = dir.join("state.json");
    let snaps = dir.join("snapshots");
    let report = dir.join("critic-report.json");
    let raw = CriticReport {
        schema: CRITIC_SCHEMA,
        iteration: 1,
        scores: Scores::all(5),
        picture: None,
        stranger_faults: vec![],
        notes: BTreeMap::new(),
        patches: vec![],
    };
    fs::write(&report, serde_json::to_vec_pretty(&raw).unwrap()).unwrap();
    assert_eq!(
        gate(&project, &bp, &report, &state, &snaps)
            .unwrap_err()
            .code,
        "E_CRITIC_REPORT"
    );
    write_report(&report, 1, 5, vec![]);
    let g = gate(&project, &bp, &report, &state, &snaps).unwrap();
    assert_eq!(g["verdict"], "pass");
}

#[test]
fn stranger_faults_and_a_failed_check_cap_the_scores() {
    let dir = scratch("critic-caps");
    let (bp, project) = built_blank(&dir);
    let (state, snaps, report) = (dir.join("state.json"), dir.join("snapshots"), dir.join("critic-report.json"));
    let faults = |iter: u8, list: serde_json::Value| {
        write_report(&report, iter, 5, vec![]);
        let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        v["stranger_faults"] = list;
        fs::write(&report, v.to_string()).unwrap();
    };
    faults(1, serde_json::json!([{"kind": "subject", "what": ""}]));
    assert_eq!(gate(&project, &bp, &report, &state, &snaps).unwrap_err().code, "E_CRITIC_REPORT");

    faults(1, serde_json::json!([{"kind": "subject", "what": "rabbit"}, {"kind": "time", "what": "dusk"}]));
    let g = gate(&project, &bp, &report, &state, &snaps).unwrap();
    assert_eq!(g["verdict"], "repair", "{g}");
    assert_eq!(g["scores"], serde_json::json!({"value_hierarchy": 5, "focal_readability": 5,
        "lighting_consistency": 2, "pixel_craft": 2, "prompt_fidelity": 2}));
    assert!(g["reasons"].to_string().contains("rabbit") && g["reasons"].to_string().contains("dusk"), "{g}");

    // A failed check of this very blueprint; one of another version does not count.
    fs::remove_file(&state).unwrap();
    write_report(&report, 1, 5, vec![]);
    let parsed = parse_and_validate(&fs::read(&bp).unwrap()).unwrap();
    let digest = format!("{:016x}", kilnlight_studio::run::blueprint_digest(&parsed));
    fs::create_dir_all(dir.join(".studio")).unwrap();
    let note = |blueprint: &str| {
        let v = serde_json::json!({"blueprint": blueprint, "passed": false});
        fs::write(dir.join(".studio/check.json"), v.to_string()).unwrap();
    };
    note(&digest);
    let g = gate(&project, &bp, &report, &state, &snaps).unwrap();
    assert_eq!((g["verdict"].as_str(), g["scores"]["prompt_fidelity"].as_u64()), (Some("repair"), Some(3)), "{g}");
    fs::remove_file(&state).unwrap();
    note("0000000000000000");
    assert_eq!(gate(&project, &bp, &report, &state, &snaps).unwrap()["verdict"], "pass");
}

#[test]
fn critic_repair_ops() {
    let bp = parse_and_validate(&fs::read(greenhouse_bp()).unwrap()).unwrap();
    let added = apply_patch(
        &bp,
        &[PatchOp {
            op: PatchKind::Add,
            path: "/layers/-".into(),
            value: serde_json::json!({
                "id": "front-trim",
                "plane": "foreground_frame",
                "source": { "kind": "foreground_frame", "ramp": "leaf", "corners": 2, "beam": false }
            }),
        }],
        Whitelist::Critic,
    )
    .unwrap();
    assert_eq!(added.layers.len(), bp.layers.len() + 1);
    let last = added.layers.len() - 1;
    let removed = apply_patch(
        &added,
        &[PatchOp {
            op: PatchKind::Remove,
            path: format!("/layers/{last}"),
            value: serde_json::Value::Null,
        }],
        Whitelist::Critic,
    )
    .unwrap();
    assert_eq!(removed.layers.len(), bp.layers.len());
    apply_patch(
        &bp,
        &[PatchOp {
            op: PatchKind::Replace,
            path: "/layers/3/source".into(),
            value: serde_json::json!({
                "kind": "dome_ribs",
                "ramp": "glass",
                "ribs": 8,
                "rect": [40, 18, 400, 150]
            }),
        }],
        Whitelist::Critic,
    )
    .unwrap();
    apply_patch(
        &bp,
        &[PatchOp {
            op: PatchKind::Replace,
            path: "/layers/3/source/rect".into(),
            value: serde_json::json!([40, 18, 400, 150]),
        }],
        Whitelist::Critic,
    )
    .unwrap();
}

fn built_greenhouse(dir: &Path) -> (PathBuf, PathBuf) {
    let bp = dir.join("scene-blueprint.json");
    fs::copy(greenhouse_bp(), &bp).unwrap();
    let project = dir.join("project");
    let parsed = parse_and_validate(&fs::read(&bp).unwrap()).unwrap();
    build_project(
        &parsed,
        Some(&root().join("studio/assets")),
        &project,
        false,
    )
    .unwrap();
    (bp, project)
}

#[test]
fn shaft_gate_rejects_flat_lighting() {
    let dir = scratch("critic-shafts");
    let (bp, project) = built_greenhouse(&dir);
    let mut doc = load_project(&project).unwrap();
    doc.lights.ambient = 255;
    doc.lights.key = None;
    doc.lights.points.clear();
    doc.lights.shafts.clear();
    doc.lights.bloom.enabled = false;
    doc.lights.shadows.enabled = false;
    doc.lights.haze.enabled = false;
    doc.lights.dust.enabled = false;
    doc.lights.bands = 0;
    doc.lights.snap = SnapMode::Rgb;
    doc.lights.rim = 0;
    save_project(&doc, &project).unwrap();
    let state = dir.join("state.json");
    let snaps = dir.join("snapshots");
    let report = dir.join("critic-report.json");
    write_report(&report, 1, 5, vec![]);
    let g = gate(&project, &bp, &report, &state, &snaps).unwrap();
    assert_ne!(g["verdict"], "pass", "{g}");
    let reasons = g["reasons"].as_array().unwrap();
    assert!(
        reasons
            .iter()
            .any(|r| r.as_str().unwrap_or("").contains("shafts")),
        "{reasons:?}"
    );
}

/// Motes gather in the beams, so they move when the gate takes the shafts away; that must not count as a beam.
#[test]
fn moved_dust_does_not_count_as_a_shaft() {
    let dir = scratch("critic-shaft-dust");
    let (bp, project) = built_greenhouse(&dir);
    let mut doc = load_project(&project).unwrap();
    for layer in &mut doc.layers {
        layer.is_aperture_mask = false;
    }
    doc.lights.air_lift = true;
    doc.lights.bloom.enabled = false;
    // Far smaller than one percent of the picture, but not empty.
    doc.lights.shafts = vec![LightShaft {
        origin: [240, 135],
        direction: [0, 1],
        length: 12,
        intensity: 255,
        depth_range: [0, 255],
        ..LightShaft::default()
    }];
    doc.lights.dust = DustMotes {
        enabled: true,
        count: 2048,
        size: 2,
        ..DustMotes::default()
    };
    save_project(&doc, &project).unwrap();
    let report = dir.join("critic-report.json");
    write_report(&report, 1, 5, vec![]);
    let g = gate(&project, &bp, &report, &dir.join("state.json"), &dir.join("snapshots")).unwrap();
    let reasons = g["reasons"].to_string();
    assert!(reasons.contains("shafts requested"), "{reasons}");
}

#[test]
fn emissive_gate_rejects_missing_bloom() {
    let dir = scratch("critic-bloom");
    let (bp, project) = built_greenhouse(&dir);
    let mut doc = load_project(&project).unwrap();
    doc.lights.bloom.enabled = false;
    save_project(&doc, &project).unwrap();
    let state = dir.join("state.json");
    let snaps = dir.join("snapshots");
    let report = dir.join("critic-report.json");
    write_report(&report, 1, 5, vec![]);
    let g = gate(&project, &bp, &report, &state, &snaps).unwrap();
    assert_ne!(g["verdict"], "pass", "{g}");
    let reasons = g["reasons"].as_array().unwrap();
    assert!(
        reasons
            .iter()
            .any(|r| r.as_str().unwrap_or("").contains("bloom")),
        "{reasons:?}"
    );
}

#[test]
fn gate_says_the_next_step_and_restore_brings_the_scene_back() {
    let dir = scratch("critic-next");
    let (bp, project) = built_blank(&dir);
    fs::create_dir_all(dir.join("elements")).unwrap();
    fs::write(dir.join("scene.json"), "one").unwrap();
    fs::write(dir.join("elements/a.json"), "one").unwrap();
    let (state, snaps, report) = (dir.join("state.json"), dir.join("snapshots"), dir.join("critic-report.json"));
    write_report(&report, 1, 3, vec![]);
    let g = gate(&project, &bp, &report, &state, &snaps).unwrap();
    let next = g["next"].as_str().unwrap();
    assert!(next.starts_with("NOT FINISHED: 1 round left") || next.starts_with("NOT FINISHED: 2 rounds left"), "{g}");
    assert!(next.contains("(3)") && next.ends_with("iteration 2."), "{next}");
    assert!(g["reasons"][0].as_str().unwrap().starts_with("scores below the minimum of "), "{g}");

    fs::write(dir.join("scene.json"), "two").unwrap();
    fs::write(dir.join("elements/a.json"), "two").unwrap();
    fs::write(dir.join("elements/b.json"), "added").unwrap();
    let back = restore(&snaps, 1, &project, &bp).unwrap();
    let read = |p: PathBuf| fs::read_to_string(p).unwrap();
    assert_eq!(read(dir.join("scene.json")), "one");
    assert_eq!(read(dir.join("elements/a.json")), "one");
    assert!(!dir.join("elements/b.json").exists());
    let kept = PathBuf::from(back["replaced"].as_str().unwrap());
    assert!(kept.starts_with(&snaps));
    assert_eq!(read(kept.join("scene/scene.json")), "two");
    assert_eq!(read(kept.join("scene/elements/b.json")), "added");
    assert!(kept.join("blueprint.json").is_file() && kept.join("project").is_dir());

    write_report(&report, 2, 5, vec![]);
    let g = gate(&project, &bp, &report, &state, &snaps).unwrap();
    assert!(g["next"].as_str().unwrap().starts_with("Finish:"), "{g}");
}

#[test]
fn the_gate_prints_a_complete_restore_command_and_keeps_each_report() {
    let dir = scratch("critic-restore-line");
    let (bp, project) = built_blank(&dir);
    let (state, snaps, report) = (dir.join("state.json"), dir.join("snapshots"), dir.join("critic-report.json"));
    write_report(&report, 1, 3, vec![]);
    gate(&project, &bp, &report, &state, &snaps).unwrap();
    write_report(&report, 2, 2, vec![]);
    let g = gate(&project, &bp, &report, &state, &snaps).unwrap();
    let next = g["next"].as_str().unwrap();
    for want in ["critic restore --snapshots ", " --iter 1 ", " --project ", " --blueprint "] {
        assert!(next.contains(want), "{want}: {next}");
    }
    assert!(snaps.join("iter_1/critic-report.json").is_file());
}

/// A glowing lamp with its own point light on it: the pool already lifts what the glow would.
#[test]
fn a_lamp_lit_by_its_own_point_light_passes_the_bloom_check() {
    let dir = scratch("critic-lamp");
    let spec = serde_json::json!({"schema": 1, "title": "t", "brief": "lamp", "beat": "b",
        "look": {"canvas": [320, 180], "light": "#ffc070", "shade": "#141838",
            "materials": {"wall": {"colors": ["#506088"]}, "lamp": {"colors": ["#f09030", "#ffc45c", "#fff0b0"], "glow": true}},
            "lighting": {"ambient": 165, "bands": 6,
                "points": [{"x": 160, "y": 90, "height": 60, "radius": 250, "color": "#ffaa48", "intensity": 210}],
                "bloom": {"enabled": true, "radius": 6, "intensity": 180, "bands": 3, "threshold": 80}}},
        "items": [
            {"id": "sky", "subject": "wall", "role": "backdrop", "plane": "sky_backdrop",
             "source": {"kind": "ground", "ramp": "wall", "rect": [0, 0, 320, 180]}},
            {"id": "lamp", "subject": "lamp", "role": "prop", "plane": "mid_props", "flags": {"is_emissive": true, "casts_shadow": false},
             "real_cm": 10, "on": "air", "traits": [{"name": "glass", "parts": ["glass"]}],
             "research": {"view": "front", "plan": "none", "aspect": 100,
                "proportions": [{"name": "glass", "parts": ["glass"], "h": 100, "w": 100}],
                "facts": [{"fact": "a", "source": "own knowledge"}]},
             "source": {"kind": "drawing", "x": 160, "y": 100, "h": 20, "grid": 20,
                "parts": [{"id": "glass", "ramp": "lamp", "tone": 2, "shape": {"ellipse": [0, 10, 8, 8]}}]}}
        ]});
    let spec = kilnlight_studio::scene::parse_scene(spec.to_string().as_bytes()).unwrap();
    let base = kilnlight_studio::scene::base_from_look(&spec).unwrap();
    let parsed = kilnlight_studio::scene::plan_scene(&spec, &base, None).unwrap_or_else(|e| panic!("{e:?}"));
    let (bp, project) = (dir.join("scene-blueprint.json"), dir.join("project"));
    fs::write(&bp, serde_json::to_vec(&parsed).unwrap()).unwrap();
    build_project(&parsed, None, &project, false).unwrap();
    let report = dir.join("critic-report.json");
    write_report(&report, 1, 5, vec![]);
    let g = gate(&project, &bp, &report, &dir.join("state.json"), &dir.join("snapshots")).unwrap();
    assert_eq!(g["verdict"], "pass", "{g}");
}

/// The gate counts the beams alone: other lighting must not hide a shaft that lands nowhere.
#[test]
fn a_shaft_that_shows_nothing_fails_the_gate() {
    let run = |name: &str, direction: [i32; 2]| {
        let dir = scratch(name);
        let spec = serde_json::json!({"schema": 1, "title": "t", "brief": "window", "beat": "b",
            "look": {"canvas": [320, 180], "light": "#ffd49a", "shade": "#2a2440",
                "materials": {"wall": {"colors": ["#506088"]}, "glass": {"colors": ["#9ab8d0", "#c8e0f0", "#f4f8ff"], "glow": true}},
                "lighting": {"recipe": "indoor_day",
                    "shafts": [{"origin": [250, 6], "direction": direction, "length": 260, "intensity": 235, "spread": 16, "bands": 3}]}},
            "items": [
                {"id": "room", "subject": "wall", "role": "backdrop", "plane": "sky_backdrop",
                 "source": {"kind": "ground", "ramp": "wall", "rect": [0, 0, 320, 180]}},
                {"id": "window", "subject": "window", "role": "prop", "plane": "mid_architecture",
                 "flags": {"is_aperture_mask": true, "casts_shadow": false},
                 "real_cm": 100, "on": "air", "traits": [{"name": "glass", "parts": ["glass"]}],
                 "research": {"view": "front", "plan": "none", "aspect": 100,
                    "proportions": [{"name": "glass", "parts": ["glass"], "h": 100, "w": 100}],
                    "facts": [{"fact": "a", "source": "own knowledge"}]},
                 "source": {"kind": "drawing", "x": 244, "y": 70, "h": 60, "grid": 20,
                    "parts": [{"id": "glass", "ramp": "glass", "tone": 2, "shape": {"poly": [[-10, 0], [10, 0], [10, 20], [-10, 20]]}}]}}
            ]});
        let spec = kilnlight_studio::scene::parse_scene(spec.to_string().as_bytes()).unwrap();
        let base = kilnlight_studio::scene::base_from_look(&spec).unwrap();
        let parsed = kilnlight_studio::scene::plan_scene(&spec, &base, None).unwrap_or_else(|e| panic!("{e:?}"));
        assert!(parsed.lighting.air_lift);
        let (bp, project) = (dir.join("scene-blueprint.json"), dir.join("project"));
        fs::write(&bp, serde_json::to_vec(&parsed).unwrap()).unwrap();
        build_project(&parsed, None, &project, false).unwrap();
        let report = dir.join("critic-report.json");
        write_report(&report, 1, 5, vec![]);
        gate(&project, &bp, &report, &dir.join("state.json"), &dir.join("snapshots")).unwrap()["reasons"].to_string()
    };
    let down = run("critic-shaft-down", [-1, 2]);
    assert!(!down.contains("shafts requested"), "{down}");
    let up = run("critic-shaft-up", [1, -2]);
    assert!(up.contains("shafts requested") && up.contains("by 0 pixels"), "{up}");
}
