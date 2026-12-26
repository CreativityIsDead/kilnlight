use kilnlight_studio::plan_check::{
    Element, LayoutPlan, Part, ScaleTable, TimeOfDay, check_files, plan_check,
};
use kilnlight_studio::scene::SCENE_MAX_BYTES;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(layout: &str, scale: &str) -> (LayoutPlan, ScaleTable) {
    let read = |p: &str| fs::read(root().join(p)).unwrap();
    (
        serde_json::from_slice(&read(layout)).unwrap(),
        serde_json::from_slice(&read(scale)).unwrap(),
    )
}

fn tailor() -> (LayoutPlan, ScaleTable) {
    load(
        "crates/studio/tests/fixtures/tailor/layout-plan.json",
        "crates/studio/tests/fixtures/tailor/scale-table.json",
    )
}

/// `(check, item)` of every problem, sorted.
fn faults(report: &Value) -> Vec<(String, String)> {
    let text = |v: &Value| v.as_str().unwrap().to_string();
    let mut out: Vec<_> = report["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (text(&p["check"]), text(&p["item"])))
        .collect();
    out.sort();
    out
}

/// The items that one check names.
fn named(plan: &LayoutPlan, table: &ScaleTable, check: &str) -> Vec<String> {
    faults(&plan_check(plan, table))
        .into_iter()
        .filter(|f| f.0 == check)
        .map(|f| f.1)
        .collect()
}

fn element<'a>(plan: &'a mut LayoutPlan, id: &str) -> &'a mut Element {
    plan.elements.iter_mut().find(|e| e.id == id).unwrap()
}

const FIVE: [(&str, &str); 5] = [
    ("backdrop_edges", "scene"),
    ("blank_area", "scene"),
    ("brief_words", "scene"),
    ("hidden_part", "tailor"),
    ("scale", "rabbit"),
];

fn five() -> Vec<(String, String)> {
    FIVE.iter()
        .map(|(c, i)| (c.to_string(), i.to_string()))
        .collect()
}

#[test]
fn the_reconstructed_tailor_plan_has_five_faults() {
    let (plan, table) = tailor();
    let report = plan_check(&plan, &table);
    assert_eq!(faults(&report), five(), "{report}");
    assert_eq!(report["errors"], 5);
    assert_eq!(report["passed"], false);
    let of = |check: &str| {
        report["problems"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["check"] == check)
            .unwrap()
    };
    assert_eq!(of("blank_area")["got"], 40);
    assert!(
        of("brief_words")["message"]
            .as_str()
            .unwrap()
            .contains("brief: out;"),
        "{report}"
    );
    assert_eq!(report["allowed_heights"]["rabbit"], json!([25, 30]));
}

/// One fix for each of `FIVE`, in the same order.
fn fix(n: usize, plan: &mut LayoutPlan, table: &mut ScaleTable) {
    match n {
        0 => element(plan, "room").bbox = [0, 0, 320, 180],
        1 => plan.elements.push(Element {
            id: "shelf".into(),
            role: Part::Detail,
            bbox: [10, 30, 120, 80],
            depth: 200,
            supported_by: None,
            covers_words: vec![],
            full_bleed: false,
        }),
        2 => {
            plan.expressed_words
                .insert("out".into(), "both arms reach forward".into());
        }
        3 => plan.hides[0].must_stay_visible[0].bbox = [150, 80, 175, 105],
        _ => {
            element(plan, "rabbit").bbox = [270, 131, 300, 156];
            table
                .entries
                .iter_mut()
                .find(|e| e.id == "rabbit")
                .unwrap()
                .target_h_px = 25;
        }
    }
}

#[test]
fn each_fix_removes_only_its_fault() {
    for n in 0..FIVE.len() {
        let (mut plan, mut table) = tailor();
        fix(n, &mut plan, &mut table);
        let mut want = five();
        want.remove(n);
        assert_eq!(faults(&plan_check(&plan, &table)), want, "fix {n}");
    }
    let (mut plan, mut table) = tailor();
    for n in 0..FIVE.len() {
        fix(n, &mut plan, &mut table);
    }
    let report = plan_check(&plan, &table);
    assert_eq!(report["problems"], json!([]));
    assert_eq!(report["passed"], true);
}

#[test]
fn a_table_that_disagrees_with_a_box_is_a_mismatch() {
    let (plan, mut table) = tailor();
    table.entries[0].foot_y += 3;
    assert_eq!(named(&plan, &table, "mismatch"), ["tailor"]);
}

#[test]
fn a_touch_point_outside_a_box_is_reported() {
    let (mut plan, table) = tailor();
    plan.touches[0].point = [240, 112];
    assert_eq!(named(&plan, &table, "touch_outside"), ["tailor"]);
}

#[test]
fn only_a_deeper_element_spoils_the_calm_zone() {
    let (mut plan, table) = tailor();
    // The nearer bench now reaches into the zone too.
    plan.calm_zone.y1 = 120;
    let mut lamp = element(&mut plan, "basket").clone();
    lamp.id = "lamp".into();
    lamp.depth = 150;
    lamp.bbox = [150, 40, 170, 70];
    plan.elements.push(lamp);
    assert_eq!(named(&plan, &table, "calm_zone"), ["lamp"]);
}

#[test]
fn an_id_that_names_no_element_is_reported() {
    let (mut plan, table) = tailor();
    plan.groups[0].items.push("ghost".into());
    assert_eq!(named(&plan, &table, "unknown_id"), ["ghost"]);
}

#[test]
fn a_hiding_item_must_be_nearer() {
    let (mut plan, table) = tailor();
    element(&mut plan, "workbench").depth = 100;
    assert_eq!(named(&plan, &table, "order"), ["workbench"]);
}

#[test]
fn a_large_empty_sky_outdoors_is_not_blank() {
    let (mut plan, table) = load(
        "studio/skills/scene-blueprint/layout-plan.example.json",
        "studio/skills/scene-blueprint/scale-table.example.json",
    );
    plan.calm_zone.x1 = plan.calm_zone.x0 + 1;
    assert_eq!(named(&plan, &table, "blank_area"), Vec::<String>::new());
    // Indoors the same empty upper part counts.
    plan.time_of_day = Some(TimeOfDay::IndoorDay);
    assert_eq!(named(&plan, &table, "blank_area"), ["scene"]);
}

#[test]
fn oversized_files_and_a_huge_below_y_are_rejected() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("plan-check-limits");
    fs::create_dir_all(&dir).unwrap();
    let (mut plan, table) = tailor();
    plan.hides[0].below_y = i32::MAX;
    let (layout, scale) = (dir.join("layout.json"), dir.join("scale.json"));
    fs::write(&layout, serde_json::to_vec(&plan).unwrap()).unwrap();
    fs::write(&scale, serde_json::to_vec(&table).unwrap()).unwrap();
    let message = || check_files(&layout, &scale).unwrap_err()[0].message.clone();
    assert!(message().contains("below_y"));
    fs::write(&scale, " ".repeat(SCENE_MAX_BYTES + 1)).unwrap();
    assert!(message().contains("is over"));
    fs::write(&layout, " ".repeat(SCENE_MAX_BYTES + 1)).unwrap();
    assert!(message().contains("layout.json is over"));
}

#[test]
fn the_example_plan_passes() {
    let (plan, table) = load(
        "studio/skills/scene-blueprint/layout-plan.example.json",
        "studio/skills/scene-blueprint/scale-table.example.json",
    );
    let report = plan_check(&plan, &table);
    assert_eq!(report["problems"], json!([]));
    assert_eq!(report["passed"], true);
}

#[test]
fn schemas_are_current() {
    let schemas = [
        (
            "layout-plan.v1.schema.json",
            serde_json::to_string_pretty(&schemars::schema_for!(LayoutPlan)).unwrap(),
        ),
        (
            "scale-table.v1.schema.json",
            serde_json::to_string_pretty(&schemars::schema_for!(ScaleTable)).unwrap(),
        ),
    ];
    for (name, schema) in schemas {
        let path = root().join("schemas").join(name);
        let generated = schema + "\n";
        if std::env::var_os("KILN_BLESS").is_some() {
            fs::write(&path, &generated).unwrap();
        }
        let committed = fs::read_to_string(&path).unwrap_or_default();
        assert!(
            committed == generated,
            "{name} is stale; rerun with KILN_BLESS=1"
        );
    }
}
