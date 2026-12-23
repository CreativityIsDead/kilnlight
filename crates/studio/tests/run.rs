use kilnlight_core::color::Rgba8;
use kilnlight_io::png::{decode_png, encode_png};
use kilnlight_io::project::load_project;
use kilnlight_studio::run::{RunOptions, Stage, run};
use kilnlight_studio::validate::parse_and_validate;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn greenhouse() -> PathBuf {
    root().join("studio/blueprints/victorian-greenhouse.blueprint.json")
}

fn assets() -> PathBuf {
    root().join("studio/assets")
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/.studio-test-output")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn run_stage(bp: &Path, out: &Path, stage: Stage) -> serde_json::Value {
    run(&RunOptions {
        blueprint: bp,
        out,
        assets: Some(&assets()),
        stage,
    })
    .unwrap()
}

fn collect_bytes(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                let rel = p
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, fs::read(&p).unwrap()));
            }
        }
    }
    walk(dir, dir, &mut out);
    out
}

#[test]
fn run_all_is_replayable() {
    let a = scratch("run-a");
    let b = scratch("run-b");
    run_stage(&greenhouse(), &a, Stage::All);
    run_stage(&greenhouse(), &b, Stage::All);
    assert_eq!(
        fs::read(a.join("run-log.json")).unwrap(),
        fs::read(b.join("run-log.json")).unwrap()
    );
    assert_eq!(
        collect_bytes(&a.join("export")),
        collect_bytes(&b.join("export"))
    );
    assert_eq!(
        collect_bytes(&a.join("preview")),
        collect_bytes(&b.join("preview"))
    );
}

#[test]
fn export_requires_matching_preview() {
    let out = scratch("run-stale");
    let bp_path = scratch("run-stale-bp").join("scene-blueprint.json");
    fs::create_dir_all(bp_path.parent().unwrap()).unwrap();
    fs::copy(greenhouse(), &bp_path).unwrap();
    run_stage(&bp_path, &out, Stage::Preview);
    let mut bp = parse_and_validate(&fs::read(&bp_path).unwrap()).unwrap();
    bp.meta.title = "changed after preview".into();
    fs::write(&bp_path, serde_json::to_vec_pretty(&bp).unwrap()).unwrap();
    let err = run(&RunOptions {
        blueprint: &bp_path,
        out: &out,
        assets: Some(&assets()),
        stage: Stage::Export,
    })
    .unwrap_err();
    assert_eq!(err.code, "E_RUN_STALE");
}

#[test]
fn variants_and_grid_exist() {
    let out = scratch("run-variants");
    let result = run_stage(&greenhouse(), &out, Stage::All);
    let outputs: Vec<String> = result["outputs"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    assert!(
        outputs.iter().any(|p| p.ends_with("variant-grid.png")),
        "{outputs:?}"
    );
    let variants = out.join("export/variants");
    assert!(variants.join("variant-grid.png").is_file());
    assert!(variants.join("unlit/flat.png").is_file());
    assert!(variants.join("twilight/flat.png").is_file());
    assert!(variants.join("lantern-night/flat.png").is_file());
    assert!(!variants.join("underwater").exists());
    assert!(!variants.join("hit-flash").exists());
}

#[test]
fn lint_gate_exit() {
    let out = scratch("run-lint");
    run_stage(&greenhouse(), &out, Stage::Preview);
    // Sky is covered at the origin; paint an opaque cat pixel that stays visible.
    let layer = out.join("project/layers/cat.png");
    let mut img = decode_png(&fs::read(&layer).unwrap()).unwrap();
    let mut painted = false;
    'find: for y in 0..img.height() {
        for x in 0..img.width() {
            if img.get(x, y).is_some_and(|p| p.a != 0) {
                img.set(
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
                painted = true;
                break 'find;
            }
        }
    }
    assert!(painted);
    fs::write(&layer, encode_png(&img).unwrap()).unwrap();
    let result = run(&RunOptions {
        blueprint: &greenhouse(),
        out: &out,
        assets: Some(&assets()),
        stage: Stage::Export,
    })
    .unwrap();
    assert_eq!(result["passed"], false);
    assert!(result["lint"]["errors"].as_u64().unwrap() > 0);

    let bin = env!("CARGO_BIN_EXE_kilnlight-studio");
    let status = Command::new(bin)
        .args([
            "--json",
            "run",
            "--blueprint",
            greenhouse().to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--assets",
            assets().to_str().unwrap(),
            "--stage",
            "export",
        ])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(3));
    let _ = load_project(&out.join("project")).unwrap();
}
