use kilnlight_studio::blueprint::Blueprint;
use kilnlight_studio::patch::{PatchKind, PatchOp, Whitelist, apply_patch};
use kilnlight_studio::validate::parse_and_validate;
use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn greenhouse() -> Vec<u8> {
    fs::read(root().join("studio/blueprints/victorian-greenhouse.blueprint.json")).unwrap()
}

fn check_schema() {
    let path = root().join("schemas/scene-blueprint.v1.schema.json");
    let generated = serde_json::to_string_pretty(&schemars::schema_for!(Blueprint)).unwrap() + "\n";
    if std::env::var_os("KILN_BLESS").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &generated).unwrap();
    }
    let committed = fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == generated,
        "scene-blueprint.v1.schema.json is stale; rerun with KILN_BLESS=1"
    );
}

#[test]
fn schema_is_current() {
    check_schema();
}

#[test]
fn fixtures_validate() {
    let dir = root().join("studio/blueprints");
    let mut n = 0;
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let bytes = fs::read(&path).unwrap();
        parse_and_validate(&bytes).unwrap_or_else(|e| panic!("{}: {e:?}", path.display()));
        n += 1;
    }
    assert!(n >= 5, "expected the five scene fixtures");
}

fn mutate(f: impl FnOnce(&mut serde_json::Value)) -> Vec<kilnlight_studio::error::StudioError> {
    let mut v: serde_json::Value = serde_json::from_slice(&greenhouse()).unwrap();
    f(&mut v);
    parse_and_validate(&serde_json::to_vec(&v).unwrap()).unwrap_err()
}

#[test]
fn rejects_unknown_key() {
    let e = mutate(|v| {
        v["mood"] = "x".into();
    });
    assert_eq!(e[0].code, "E_BP_PARSE");
}

#[test]
fn rejects_ramp_index() {
    let e = mutate(|v| {
        v["palette"]["ramps"]["warm"][0] = 200.into();
    });
    assert_eq!(e[0].code, "E_BP_RAMP");
    assert!(e[0].path.starts_with("/palette/ramps/warm"));
}

#[test]
fn rejects_missing_ramp() {
    let e = mutate(|v| {
        v["layers"][0]["source"]["ramp"] = "nope".into();
    });
    assert!(
        e.iter()
            .any(|err| err.code == "E_BP_RAMP" && err.path.contains("/source/ramp"))
    );
}

#[test]
fn rejects_depth_order() {
    let e = mutate(|v| {
        let last = v["layers"].as_array().unwrap().len() - 1;
        v["layers"][last]["depth"] = 200.into();
    });
    assert!(e.iter().any(|err| err.code == "E_BP_DEPTH_ORDER"));
}

#[test]
fn rejects_bbox() {
    let e = mutate(|v| {
        v["layers"].as_array_mut().unwrap().push(serde_json::json!({
            "id": "hero",
            "plane": "mid_props",
            "source": {"kind": "raster", "file": "cat.png", "bbox": [400, 10, 120, 40], "outline": true}
        }));
    });
    assert!(e.iter().any(|err| err.code == "E_BP_BBOX"));
}

#[test]
fn rejects_shafts_without_aperture() {
    let e = mutate(|v| {
        v["layers"]
            .as_array_mut()
            .unwrap()
            .retain(|l| l["id"] != "glass-dome");
    });
    assert!(
        e.iter()
            .any(|err| err.code == "E_BP_APERTURE" && err.path == "/lighting/shafts")
    );
}

#[test]
fn rejects_duplicate_layer_id() {
    let e = mutate(|v| {
        v["layers"][1]["id"] = "sky".into();
    });
    assert!(e.iter().any(|err| err.code == "E_BP_LAYER_ID"));
}

#[test]
fn rejects_oversize() {
    let mut bytes = greenhouse();
    bytes.resize(kilnlight_studio::blueprint::MAX_BYTES + 1, b' ');
    let e = parse_and_validate(&bytes).unwrap_err();
    assert_eq!(e[0].code, "E_BP_SIZE");
}

#[test]
fn critic_patch_allows_palette() {
    let bp = parse_and_validate(&greenhouse()).unwrap();
    let ops = [PatchOp {
        op: PatchKind::Replace,
        path: "/palette/colors/0".into(),
        value: "#000000".into(),
    }];
    apply_patch(&bp, &ops, Whitelist::Critic).unwrap();
}

#[test]
fn critic_patch_rejects_schema() {
    let bp = parse_and_validate(&greenhouse()).unwrap();
    let ops = [PatchOp {
        op: PatchKind::Replace,
        path: "/schema".into(),
        value: 1.into(),
    }];
    let e = apply_patch(&bp, &ops, Whitelist::Critic).unwrap_err();
    assert_eq!(e[0].code, "E_BP_PATCH_PATH");
}

#[test]
fn windows_without_style_still_validate() {
    let mut v: serde_json::Value = serde_json::from_slice(
        &fs::read(root().join("studio/blueprints/clocktower-interior.blueprint.json")).unwrap(),
    )
    .unwrap();
    for layer in v["layers"].as_array_mut().unwrap() {
        if let Some(src) = layer.get_mut("source") {
            if src["kind"] == "arch_windows" || src["kind"] == "window_frame" {
                src.as_object_mut().unwrap().remove("style");
            }
        }
    }
    parse_and_validate(&serde_json::to_vec(&v).unwrap()).unwrap();
}

#[test]
fn new_is_valid_for_every_template() {
    for name in [
        "victorian-greenhouse",
        "clocktower-interior",
        "tavern",
        "shrine",
        "rainy-alley",
        "blank",
    ] {
        let path = root().join(format!("studio/blueprints/{name}.blueprint.json"));
        parse_and_validate(&fs::read(path).unwrap()).unwrap();
    }
}

#[test]
fn patch_is_atomic() {
    let bp = parse_and_validate(&greenhouse()).unwrap();
    let before = bp.clone();
    let ops = [
        PatchOp {
            op: PatchKind::Replace,
            path: "/meta/title".into(),
            value: "Changed".into(),
        },
        PatchOp {
            op: PatchKind::Replace,
            path: "/meta/seed".into(),
            value: 2.into(),
        },
    ];
    let e = apply_patch(&bp, &ops, Whitelist::Author).unwrap_err();
    assert_eq!(e[0].code, "E_BP_PATCH_PATH");
    assert_eq!(bp, before);
}

#[test]
fn author_can_patch_meta_mode() {
    let bp = parse_and_validate(&greenhouse()).unwrap();
    assert_eq!(bp.meta.mode, kilnlight_studio::blueprint::Mode::Detail);
    let ops = [PatchOp {
        op: PatchKind::Replace,
        path: "/meta/mode".into(),
        value: "autopilot".into(),
    }];
    let next = apply_patch(&bp, &ops, Whitelist::Author).unwrap();
    assert_eq!(next.meta.mode, kilnlight_studio::blueprint::Mode::Autopilot);
}

#[test]
fn critic_cannot_patch_meta_mode() {
    let bp = parse_and_validate(&greenhouse()).unwrap();
    let ops = [PatchOp {
        op: PatchKind::Replace,
        path: "/meta/mode".into(),
        value: "autopilot".into(),
    }];
    let e = apply_patch(&bp, &ops, Whitelist::Critic).unwrap_err();
    assert_eq!(e[0].code, "E_BP_PATCH_PATH");
}

#[test]
fn author_cannot_replace_meta() {
    let bp = parse_and_validate(&greenhouse()).unwrap();
    let ops = [PatchOp {
        op: PatchKind::Replace,
        path: "/meta".into(),
        value: serde_json::json!({
            "title": "Victorian greenhouse",
            "prompt": "sunlit Victorian greenhouse with iron ribs and warm lanterns",
            "mode": "autopilot",
            "seed": 1701
        }),
    }];
    let e = apply_patch(&bp, &ops, Whitelist::Author).unwrap_err();
    assert_eq!(e[0].code, "E_BP_PATCH_PATH");
}
