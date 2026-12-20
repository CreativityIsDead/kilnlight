use kilnlight_cli::{CliError, run};
use kilnlight_core::color::Rgba8;
use kilnlight_core::lights::{
    BloomConfig, DepthHaze, DustMotes, KeyLight, LightShaft, Lights, ShadowConfig,
};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::aseprite::read_aseprite;
use kilnlight_io::png::encode_png;
use kilnlight_io::project::{load_project, save_project};
use kilnlight_light::render::render_lit_with_effects;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIXTURE: &str = "../io/tests/fixtures/aseprite/generated-rgba.aseprite";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Scratch {
    fn at(&self, rel: &str) -> String {
        self.0.join(rel).display().to_string()
    }
}

/// An empty folder under this crate, removed when the test ends.
fn scratch(name: &str) -> Scratch {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/.cli-test-output")
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn fixture() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURE)
        .display()
        .to_string()
}

fn cli(args: &[&str]) -> Result<Value, CliError> {
    run(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
}

/// Imports the generated RGBA fixture (layers shell, shine, shadow; 2 frames) into `<s>/proj`.
fn imported(s: &Scratch) -> String {
    let proj = s.at("proj");
    cli(&["import-aseprite", "--in", &fixture(), "--out", &proj]).unwrap();
    proj
}

/// Every file under `dir` with its bytes.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files(&path));
        } else {
            out.insert(path.clone(), fs::read(&path).unwrap());
        }
    }
    out
}

#[test]
fn imports_generated_aseprite_fixture_as_project() {
    let s = scratch("import-ase");
    let proj = s.at("proj");
    let v = cli(&["import-aseprite", "--in", &fixture(), "--out", &proj]).unwrap();
    assert_eq!(
        (v["frame_count"].as_u64(), v["layer_count"].as_u64()),
        (Some(2), Some(3))
    );
    let expected = read_aseprite(&fs::read(fixture()).unwrap()).unwrap();
    assert_eq!(load_project(Path::new(&proj)).unwrap(), expected);
}

#[test]
fn imports_png_with_palette_as_one_layer_project() {
    let s = scratch("import-png");
    let mut img = PixelBuffer::new(3, 2).unwrap();
    img.set(
        1,
        1,
        kilnlight_core::color::Rgba8::parse_hex("#ff0000").unwrap(),
    )
    .unwrap();
    fs::write(s.0.join("in.png"), encode_png(&img).unwrap()).unwrap();
    fs::write(s.0.join("pal.hex"), "ff0000\n00ff00\n").unwrap();
    let proj = s.at("proj");
    cli(&[
        "import-png",
        "--in",
        &s.at("in.png"),
        "--palette",
        &s.at("pal.hex"),
        "--out",
        &proj,
    ])
    .unwrap();
    let doc = load_project(Path::new(&proj)).unwrap();
    assert_eq!((doc.width, doc.height, doc.frames.len()), (3, 2, 1));
    assert_eq!(doc.layers[0].name, "image");
    assert_eq!(doc.layers[0].pixels, img);
    assert_eq!(doc.palette.colors().len(), 2);
}

#[test]
fn applies_operation_and_saves_project() {
    let s = scratch("op");
    let proj = imported(&s);
    let op = r#"{"type":"set_layer_visible","params":{"name":"shell","visible":false}}"#;
    let v = cli(&["op", "--project", &proj, "--json-op", op]).unwrap();
    assert_eq!(v["type"], "set_layer_visible");
    assert!(!load_project(Path::new(&proj)).unwrap().layers[0].visible);
}

#[test]
fn bad_operations_leave_the_project_unchanged() {
    let s = scratch("bad-op");
    let proj = imported(&s);
    let before = files(Path::new(&proj));
    let unknown_field =
        r#"{"type":"set_layer_visible","params":{"name":"shell","visible":false,"x":1}}"#;
    let err = cli(&["op", "--project", &proj, "--json-op", unknown_field]).unwrap_err();
    assert_eq!((err.code.as_str(), err.exit_code()), ("E_BAD_OP", 2));
    let missing_layer = r#"{"type":"remove_layer","params":{"name":"nope"}}"#;
    let err = cli(&["op", "--project", &proj, "--json-op", missing_layer]).unwrap_err();
    assert_eq!(
        (err.code.as_str(), err.exit_code()),
        ("E_LAYER_NOT_FOUND", 1)
    );
    assert_eq!(files(Path::new(&proj)), before);
}

#[test]
fn exports_unlit_project_with_manifest_and_palettes() {
    let s = scratch("export");
    let proj = imported(&s);
    let out = s.at("out");
    let args = [
        "export",
        "--project",
        &proj,
        "--out",
        &out,
        "--scale",
        "2",
        "--columns",
        "1",
    ];
    cli(&[&args[..], &["--palette", "gpl", "--palette", "json"]].concat()).unwrap();
    let manifest: Value =
        serde_json::from_slice(&fs::read(s.0.join("out/export.json")).unwrap()).unwrap();
    assert_eq!(
        (manifest["scale"].as_u64(), manifest["columns"].as_u64()),
        (Some(2), Some(1))
    );
    assert_eq!(
        manifest["palettes"],
        serde_json::json!(["palette.gpl", "palette.json"])
    );
    assert!(s.0.join("out/flat.png").is_file());
}

#[test]
fn lit_export_and_light_never_touch_the_source() {
    let s = scratch("lit");
    let proj = imported(&s);
    let before = files(Path::new(&proj));
    cli(&["export", "--project", &proj, "--out", &s.at("unlit")]).unwrap();
    cli(&["export", "--project", &proj, "--out", &s.at("lit"), "--lit"]).unwrap();
    cli(&["light", "--project", &proj, "--out", &s.at("light")]).unwrap();
    let flat = |dir: &str| fs::read(s.0.join(dir).join("flat.png")).unwrap();
    assert_ne!(flat("lit"), flat("unlit"));
    assert_eq!(flat("light"), flat("lit"));
    assert_eq!(files(Path::new(&proj)), before);
}

#[test]
fn light_effects_off_matches_unlit_cinematic_passes() {
    let s = scratch("effects-off");
    let proj = imported(&s);
    let mut doc = load_project(Path::new(&proj)).unwrap();
    doc.palette = kilnlight_core::palette::Palette::new(
        ["#20354a", "#ffffff"]
            .map(|c| Rgba8::parse_hex(c).unwrap())
            .to_vec(),
    )
    .unwrap();
    let strip_width = doc.strip_width();
    let height = doc.height;
    for (i, layer) in doc.layers.iter_mut().enumerate() {
        layer.pixels = if i == 0 {
            PixelBuffer::from_raw(
                strip_width,
                height,
                [32, 53, 74, 255].repeat((strip_width * height) as usize),
            )
            .unwrap()
        } else {
            PixelBuffer::new(strip_width, height).unwrap()
        };
        layer.visible = true;
        layer.depth = [200, 100, 10][i];
        layer.casts_shadow = i == 1;
        layer.receives_shadow = i == 0;
        layer.is_emissive = i == 1;
    }
    doc.lights = Lights {
        ambient: 255,
        key: Some(KeyLight {
            direction: [1, 0, 1],
            color: Rgba8 {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
            intensity: 255,
        }),
        shadows: ShadowConfig {
            enabled: true,
            ..ShadowConfig::default()
        },
        haze: DepthHaze {
            enabled: true,
            near: 0,
            far: 255,
            max_strength: 255,
            ..DepthHaze::default()
        },
        shafts: vec![LightShaft {
            origin: [0, 1],
            direction: [1, 0],
            spread: 30,
            length: 6,
            intensity: 255,
            depth_range: [0, 255],
            ..LightShaft::default()
        }],
        bloom: BloomConfig {
            enabled: true,
            radius: 2,
            intensity: 255,
            ..BloomConfig::default()
        },
        dust: DustMotes {
            enabled: true,
            count: 1,
            seed: 0,
            color: Rgba8 {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
            ..DustMotes::default()
        },
        ..Lights::default()
    };
    doc.validate().unwrap();
    save_project(&doc, Path::new(&proj)).unwrap();

    let mut without_effects = doc.clone();
    without_effects.lights.shadows.enabled = false;
    without_effects.lights.haze.enabled = false;
    without_effects.lights.shafts.clear();
    without_effects.lights.bloom.enabled = false;
    without_effects.lights.dust.enabled = false;
    let expected = render_lit_with_effects(&doc, false);
    assert_eq!(expected, render_lit_with_effects(&without_effects, true));
    assert_ne!(render_lit_with_effects(&doc, true), expected);

    let before = files(Path::new(&proj));
    let out = s.at("off");
    cli(&[
        "light",
        "--project",
        &proj,
        "--out",
        &out,
        "--effects",
        "off",
    ])
    .unwrap();
    for (layer, strip) in doc.layers.iter().zip(&expected) {
        assert_eq!(
            fs::read(
                Path::new(&out)
                    .join("layers")
                    .join(format!("{}.png", layer.name))
            )
            .unwrap(),
            encode_png(strip).unwrap()
        );
    }
    assert_eq!(files(Path::new(&proj)), before);
}

#[test]
fn effects_override_is_invalid_for_unlit_export() {
    let s = scratch("effects-unlit");
    let proj = imported(&s);
    let out = s.at("out");
    let err = cli(&[
        "export",
        "--project",
        &proj,
        "--out",
        &out,
        "--effects",
        "off",
    ])
    .unwrap_err();
    assert_eq!(err.code, "E_CLI_USAGE");
    assert!(!Path::new(&out).exists());
}

#[test]
fn effects_value_is_rejected() {
    let s = scratch("effects-value");
    let proj = imported(&s);
    let out = s.at("out");
    let err = cli(&[
        "light",
        "--project",
        &proj,
        "--out",
        &out,
        "--effects",
        "sometimes",
    ])
    .unwrap_err();
    assert_eq!(err.code, "E_CLI_USAGE");
    assert!(!Path::new(&out).exists());
}

#[test]
fn refuses_to_export_into_a_project_folder() {
    let s = scratch("into-project");
    let proj = imported(&s);
    let before = files(Path::new(&proj));
    let err = cli(&["export", "--project", &proj, "--out", &proj]).unwrap_err();
    assert_eq!(err.code, "E_OUTPUT_IS_PROJECT");
    assert_eq!(files(Path::new(&proj)), before);
}

#[test]
fn refuses_to_export_inside_a_project_folder() {
    let s = scratch("nested-output");
    let proj = imported(&s);
    let before = files(Path::new(&proj));
    let out = Path::new(&proj).join("derived").display().to_string();
    for command in ["export", "light"] {
        let err = cli(&[command, "--project", &proj, "--out", &out]).unwrap_err();
        assert_eq!(err.code, "E_OUTPUT_IS_PROJECT");
    }
    assert!(!Path::new(&out).exists());
    assert_eq!(files(Path::new(&proj)), before);
}

#[test]
fn rejects_bad_export_arguments_before_writing() {
    let s = scratch("bad-export");
    let proj = imported(&s);
    let out = s.at("out");
    let code = |extra: &[&str]| {
        let base = ["export", "--project", proj.as_str(), "--out", out.as_str()];
        cli(&[&base[..], extra].concat()).unwrap_err().code
    };
    assert_eq!(code(&["--scale", "0"]), "E_INDEX_OUT_OF_RANGE");
    assert_eq!(code(&["--scale", "17"]), "E_INDEX_OUT_OF_RANGE");
    assert_eq!(code(&["--scale", "two"]), "E_CLI_USAGE");
    assert_eq!(code(&["--columns", "-1"]), "E_CLI_USAGE");
    assert_eq!(code(&["--palette", "bmp"]), "E_UNKNOWN_FORMAT");
    assert!(!s.0.join("out").exists());
}

#[test]
fn usage_errors_have_a_stable_code() {
    for args in [
        &[][..],
        &["paint"],
        &["light", "--project"],
        &["light", "--project", "a", "--out", "b", "--lit"],
        &["light", "--out", "b"],
        &["light", "--project", "a", "--project", "b", "--out", "c"],
    ] {
        let err = cli(args).unwrap_err();
        assert_eq!(
            (err.code.as_str(), err.exit_code()),
            ("E_CLI_USAGE", 2),
            "{args:?}"
        );
    }
    let help = cli(&["--help"]).unwrap();
    for command in [
        "import-aseprite",
        "import-png",
        "op",
        "light",
        "export",
        "palette import",
    ] {
        assert!(help["usage"].as_str().unwrap().contains(command));
    }
}

#[test]
fn binary_prints_one_json_object_and_exit_codes() {
    let s = scratch("binary");
    let bin = env!("CARGO_BIN_EXE_kilnlight");
    let ok = Command::new(bin)
        .args([
            "--json",
            "import-aseprite",
            "--in",
            &fixture(),
            "--out",
            &s.at("proj"),
        ])
        .output()
        .unwrap();
    assert_eq!(ok.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&ok.stdout).unwrap();
    assert_eq!(
        (v["ok"].as_bool(), v["command"].as_str()),
        (Some(true), Some("import-aseprite"))
    );

    let usage = Command::new(bin)
        .args(["--json", "export"])
        .output()
        .unwrap();
    assert_eq!(usage.status.code(), Some(2));
    let v: Value = serde_json::from_slice(&usage.stdout).unwrap();
    assert_eq!(v["error"]["code"], "E_CLI_USAGE");

    let missing = Command::new(bin)
        .args([
            "import-aseprite",
            "--in",
            &s.at("none.aseprite"),
            "--out",
            &s.at("x"),
        ])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
    assert!(missing.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing.stderr).starts_with("error E_READ"));
}

#[cfg(unix)]
#[test]
fn non_utf8_arguments_report_json_usage_when_requested() {
    use std::os::unix::ffi::OsStringExt;

    let bin = env!("CARGO_BIN_EXE_kilnlight");
    let result = Command::new(bin)
        .arg("--json")
        .arg(std::ffi::OsString::from_vec(vec![0xff]))
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stderr.is_empty());
    let value: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(value["error"]["code"], "E_CLI_USAGE");
}

#[test]
fn lints_project_and_reports_pass() {
    let s = scratch("lint-project");
    let indexed = fixture().replace("generated-rgba", "generated-indexed");
    cli(&["import-aseprite", "--in", &indexed, "--out", &s.at("proj")]).unwrap();
    let v = cli(&["lint", "--project", &s.at("proj")]).unwrap();
    assert_eq!(
        (v["ok"].as_bool(), v["passed"].as_bool()),
        (Some(true), Some(true))
    );
    assert_eq!(v["report"]["checks"].as_array().unwrap().len(), 5);
}

#[test]
fn lint_png_flags_off_palette_pixels_with_exit_3() {
    let s = scratch("lint-png");
    let img = PixelBuffer::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
    fs::write(s.0.join("in.png"), encode_png(&img).unwrap()).unwrap();
    fs::write(s.0.join("pal.hex"), "ff0000\n").unwrap();
    let (png, pal) = (s.at("in.png"), s.at("pal.hex"));
    let v = cli(&["lint", "--png", &png, "--palette", &pal]).unwrap();
    assert_eq!(v["passed"], false);
    assert_eq!(v["report"]["checks"][0]["id"], "palette_fit");
    assert_eq!(v["report"]["checks"][0]["status"], "fail");
    let bin = Command::new(env!("CARGO_BIN_EXE_kilnlight"))
        .args(["--json", "lint", "--png", &png, "--palette", &pal])
        .output()
        .unwrap();
    assert_eq!(bin.status.code(), Some(3));
}

#[test]
fn lint_rejects_frame_width_that_does_not_divide_png() {
    let s = scratch("lint-width");
    fs::write(
        s.0.join("in.png"),
        encode_png(&PixelBuffer::new(4, 1).unwrap()).unwrap(),
    )
    .unwrap();
    let err = cli(&["lint", "--png", &s.at("in.png"), "--frame-width", "3"]).unwrap_err();
    assert_eq!(err.code, "E_INVALID_DOCUMENT");
}

#[test]
fn lint_requires_exactly_one_input() {
    for args in [
        &["lint"][..],
        &["lint", "--project", "a", "--png", "b.png"],
        &["lint", "--project", "a", "--frame-width", "2"],
    ] {
        assert_eq!(cli(args).unwrap_err().code, "E_CLI_USAGE", "{args:?}");
    }
}

#[test]
fn inspect_reports_layers_frames_and_tags() {
    let s = scratch("inspect");
    let proj = imported(&s);
    let v = cli(&["inspect", "--project", &proj]).unwrap();
    let doc = load_project(Path::new(&proj)).unwrap();
    let names: Vec<&str> = v["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["shell", "shine", "shadow"]);
    assert_eq!(v["layers"][2]["visible"], false);
    assert_eq!(v["frames"], serde_json::to_value(&doc.frames).unwrap());
    assert_eq!(v["tags"][0]["direction"], "ping_pong");
    assert_eq!(v["palette"], serde_json::to_value(&doc.palette).unwrap());
    assert!(v["layers"][0].get("source").is_none());
}

#[test]
fn inspect_does_not_write() {
    let s = scratch("inspect-ro");
    let proj = imported(&s);
    let before = files(Path::new(&proj));
    cli(&["inspect", "--project", &proj]).unwrap();
    assert_eq!(files(Path::new(&proj)), before);
}

#[test]
fn ops_file_applies_all_ops_in_order() {
    let s = scratch("ops-file");
    let proj = imported(&s);
    let ops = r#"[{"type":"add_layer","params":{"name":"ink"}},
                  {"type":"set_layer_opacity","params":{"name":"ink","opacity":7}}]"#;
    fs::write(s.at("ops.json"), ops).unwrap();
    let v = cli(&["op", "--project", &proj, "--ops-file", &s.at("ops.json")]).unwrap();
    assert_eq!(
        (v["applied"].as_u64(), v["layer_count"].as_u64()),
        (Some(2), Some(4))
    );
    let doc = load_project(Path::new(&proj)).unwrap();
    assert_eq!(
        (doc.layers[3].name.as_str(), doc.layers[3].opacity),
        ("ink", 7)
    );
}

#[test]
fn ops_file_failure_leaves_project_unchanged() {
    let s = scratch("ops-file-fail");
    let proj = imported(&s);
    let before = files(Path::new(&proj));
    let ops = r#"[{"type":"add_layer","params":{"name":"ink"}},
                  {"type":"set_layer_visible","params":{"name":"nope","visible":false}}]"#;
    fs::write(s.at("ops.json"), ops).unwrap();
    let err = cli(&["op", "--project", &proj, "--ops-file", &s.at("ops.json")]).unwrap_err();
    assert_eq!(err.code, "E_LAYER_NOT_FOUND");
    assert!(err.message.starts_with("op 1: "), "{}", err.message);
    fs::write(s.at("ops.json"), r#"{"type":"add_layer"}"#).unwrap();
    let err = cli(&["op", "--project", &proj, "--ops-file", &s.at("ops.json")]).unwrap_err();
    assert_eq!(err.code, "E_BAD_OP");
    assert_eq!(files(Path::new(&proj)), before);
}

#[test]
fn ops_file_and_json_op_are_exclusive() {
    let s = scratch("ops-file-usage");
    let proj = imported(&s);
    let op = r#"{"type":"add_layer","params":{"name":"ink"}}"#;
    fs::write(s.at("ops.json"), format!("[{op}]")).unwrap();
    let both = [
        "op",
        "--project",
        &proj,
        "--json-op",
        op,
        "--ops-file",
        &s.at("ops.json"),
    ];
    assert_eq!(cli(&both).unwrap_err().code, "E_CLI_USAGE");
    assert_eq!(
        cli(&["op", "--project", &proj]).unwrap_err().code,
        "E_CLI_USAGE"
    );
}

/// Export bytes must match the committed tree on every OS.
/// Regenerate with `KILN_BLESS=1 cargo test -p kilnlight-cli --test cli export_matches_golden`, then inspect the PNGs.
/// Compares every file under `out` with `tests/golden/<mode>` (rewrites the golden first when `KILN_BLESS` is set).
fn check_golden(mode: &str, out: &Path) {
    let golden = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(mode);
    let rel = |dir: &Path| -> BTreeMap<PathBuf, Vec<u8>> {
        files(dir)
            .into_iter()
            .map(|(p, b)| (p.strip_prefix(dir).unwrap().to_path_buf(), b))
            .collect()
    };
    let got = rel(out);
    if std::env::var_os("KILN_BLESS").is_some() {
        let _ = fs::remove_dir_all(&golden);
        for (path, bytes) in &got {
            fs::create_dir_all(golden.join(path).parent().unwrap()).unwrap();
            fs::write(golden.join(path), bytes).unwrap();
        }
    }
    let want = if golden.is_dir() {
        rel(&golden)
    } else {
        BTreeMap::new()
    };
    assert_eq!(
        got.keys().collect::<Vec<_>>(),
        want.keys().collect::<Vec<_>>(),
        "{mode}: exported file set differs from tests/golden/{mode}"
    );
    for (path, bytes) in &got {
        assert!(
            want[path] == *bytes,
            "{mode}/{}: bytes differ from golden",
            path.display()
        );
    }
}

#[test]
fn export_matches_golden_bytes() {
    let s = scratch("golden");
    let proj = imported(&s);
    for (mode, lit) in [("unlit", false), ("lit", true)] {
        let out = s.0.join(mode);
        let out_arg = out.display().to_string();
        let mut args = vec![
            "export",
            "--project",
            &proj,
            "--out",
            &out_arg,
            "--palette",
            "gpl",
        ];
        if lit {
            args.push("--lit");
        }
        cli(&args).unwrap();
        check_golden(mode, &out);
    }
}

/// Regenerate with `KILN_BLESS=1 cargo test -p kilnlight-cli --test cli export_engine_matches_golden_bytes`.
#[test]
fn export_engine_matches_golden_bytes() {
    let s = scratch("golden-engine");
    let proj = imported(&s);
    let out = s.0.join("engine");
    cli(&[
        "export",
        "--project",
        &proj,
        "--out",
        &out.display().to_string(),
        "--lit",
        "--palette",
        "gpl",
        "--scale",
        "2",
        "--columns",
        "2",
        "--padding",
        "2",
        "--extrude",
        "--normals",
        "--normal-y",
        "down",
    ])
    .unwrap();
    check_golden("engine", &out);
}

#[test]
fn engine_flag_conflicts_are_usage_errors_and_write_nothing() {
    let s = scratch("engine-flags");
    let proj = imported(&s);
    let out = s.at("out");
    let code = |extra: &[&str]| {
        let base = ["export", "--project", proj.as_str(), "--out", out.as_str()];
        cli(&[&base[..], extra].concat()).unwrap_err().code
    };
    assert_eq!(code(&["--normal-y", "down"]), "E_CLI_USAGE");
    assert_eq!(code(&["--normals", "--normal-y", "left"]), "E_CLI_USAGE");
    assert_eq!(code(&["--extrude"]), "E_CLI_USAGE");
    assert_eq!(code(&["--extrude", "--padding", "0"]), "E_CLI_USAGE");
    assert_eq!(code(&["--padding", "17"]), "E_INDEX_OUT_OF_RANGE");
    assert_eq!(code(&["--padding", "x"]), "E_CLI_USAGE");
    for flag in [["--normals"], ["--extrude"], ["--padding"]] {
        let mut a = vec!["--variants", "all"];
        a.extend(flag);
        if flag[0] == "--padding" {
            a.push("1");
        }
        assert_eq!(code(&a), "E_CLI_USAGE", "{flag:?}");
    }
    assert!(!s.0.join("out").exists());
}

#[test]
fn normals_with_padding_write_both_sheets_and_the_manifest_names_them() {
    let s = scratch("engine-files");
    let proj = imported(&s);
    let out = s.at("out");
    let r = cli(&[
        "export",
        "--project",
        &proj,
        "--out",
        &out,
        "--normals",
        "--padding",
        "1",
        "--extrude",
    ])
    .unwrap();
    assert_eq!(r["normals"], "normals.png");
    let m: Value = serde_json::from_slice(&fs::read(s.0.join("out/export.json")).unwrap()).unwrap();
    assert_eq!(
        (
            m["normals"].as_str(),
            m["normal_y"].as_str(),
            m["padding"].as_u64()
        ),
        (Some("normals.png"), Some("up"), Some(1))
    );
    assert!(s.0.join("out/normals.png").is_file());
    for l in m["layers"].as_array().unwrap() {
        assert!(
            s.0.join("out")
                .join(l["normal_file"].as_str().unwrap())
                .is_file()
        );
    }
}

const LIGHTS: &str = r##"{"type":"set_lights","params":{"lights":{"ambient":40,"bands":0,"points":[],"key":{"direction":[-1,-1,1],"color":"#ffffffff","intensity":255}}}}"##;

fn strip_png(path: &Path, w: u32, h: u32, px: [u8; 4]) -> String {
    let img = PixelBuffer::from_raw(w, h, px.repeat((w * h) as usize)).unwrap();
    fs::write(path, encode_png(&img).unwrap()).unwrap();
    path.display().to_string()
}

/// Bytes of every file under `dir`, in path order (ignores the folder's own name).
fn contents(dir: &Path) -> Vec<Vec<u8>> {
    files(dir).into_values().collect()
}

#[test]
fn normals_set_changes_light_and_clear_restores_it() {
    let s = scratch("normals");
    let proj = imported(&s);
    cli(&["op", "--project", &proj, "--json-op", LIGHTS]).unwrap();
    let doc = load_project(Path::new(&proj)).unwrap();
    let png = strip_png(
        &s.0.join("dome.png"),
        doc.strip_width(),
        doc.height,
        [128, 128, 255, 255],
    );
    cli(&["light", "--project", &proj, "--out", &s.at("lit0")]).unwrap();

    let set = cli(&[
        "normals",
        "set",
        "--project",
        &proj,
        "--layer",
        "shell",
        "--file",
        &png,
    ])
    .unwrap();
    assert_eq!(set["action"], "set");
    assert_eq!(set["layer"], "shell");
    cli(&["light", "--project", &proj, "--out", &s.at("lit1")]).unwrap();
    assert_ne!(contents(&s.0.join("lit0")), contents(&s.0.join("lit1")));
    let saved = load_project(Path::new(&proj)).unwrap();
    let shell = saved.layers.iter().find(|l| l.name == "shell").unwrap();
    assert_eq!(shell.normals.as_deref(), Some("layers/shell_normal.png"));

    let clear = cli(&["normals", "clear", "--project", &proj, "--layer", "shell"]).unwrap();
    assert_eq!(clear["action"], "clear");
    cli(&["light", "--project", &proj, "--out", &s.at("lit2")]).unwrap();
    assert_eq!(contents(&s.0.join("lit0")), contents(&s.0.join("lit2")));
}

#[test]
fn normals_errors_leave_the_project_unchanged() {
    let s = scratch("normals-errors");
    let proj = imported(&s);
    let doc = load_project(Path::new(&proj)).unwrap();
    let before = files(Path::new(&proj));
    let wrong = strip_png(&s.0.join("wrong.png"), 1, 1, [128, 128, 255, 255]);
    let good = strip_png(
        &s.0.join("good.png"),
        doc.strip_width(),
        doc.height,
        [128, 128, 255, 255],
    );

    let size = cli(&[
        "normals",
        "set",
        "--project",
        &proj,
        "--layer",
        "shell",
        "--file",
        &wrong,
    ]);
    assert_eq!(size.unwrap_err().code, "E_SIZE_MISMATCH");
    let layer = cli(&[
        "normals",
        "set",
        "--project",
        &proj,
        "--layer",
        "nope",
        "--file",
        &good,
    ]);
    assert_eq!(layer.unwrap_err().code, "E_LAYER_NOT_FOUND");
    assert_eq!(cli(&["normals"]).unwrap_err().code, "E_CLI_USAGE");
    assert_eq!(
        cli(&["normals", "bogus", "--project", &proj])
            .unwrap_err()
            .code,
        "E_CLI_USAGE"
    );
    assert_eq!(files(Path::new(&proj)), before);
}

#[test]
fn preset_set_list_apply_delete_round_trip() {
    let s = scratch("preset-round");
    let proj = imported(&s);
    cli(&[
        "preset",
        "set",
        "--project",
        &proj,
        "--name",
        "mine",
        "--from-current",
    ])
    .unwrap();
    let listed = cli(&["preset", "list", "--project", &proj]).unwrap();
    let presets = listed["presets"].as_array().unwrap();
    assert_eq!(presets.len(), 7);
    let mine = presets.iter().find(|p| p["name"] == "mine").unwrap();
    assert_eq!(mine["source"], "document");
    let torch = presets.iter().find(|p| p["name"] == "torch").unwrap();
    assert_eq!(torch["source"], "builtin");
    cli(&["preset", "apply", "--project", &proj, "--name", "torch"]).unwrap();
    cli(&["preset", "delete", "--project", &proj, "--name", "mine"]).unwrap();
    let err = cli(&["preset", "delete", "--project", &proj, "--name", "mine"]).unwrap_err();
    assert_eq!(err.code, "E_PRESET_NOT_FOUND");
}

#[test]
fn light_preset_changes_bytes_without_changing_project_json() {
    let s = scratch("preset-light");
    let proj = imported(&s);
    let before = fs::read(Path::new(&proj).join("project.kiln.json")).unwrap();
    cli(&["light", "--project", &proj, "--out", &s.at("plain")]).unwrap();
    cli(&[
        "light",
        "--project",
        &proj,
        "--out",
        &s.at("torch"),
        "--preset",
        "torch",
    ])
    .unwrap();
    assert_eq!(
        fs::read(Path::new(&proj).join("project.kiln.json")).unwrap(),
        before
    );
    let flat = |dir: &str| fs::read(s.0.join(dir).join("flat.png")).unwrap();
    assert_ne!(flat("torch"), flat("plain"));
}

#[test]
fn preset_errors_have_stable_codes() {
    let s = scratch("preset-errors");
    let proj = imported(&s);
    let err = cli(&[
        "light",
        "--project",
        &proj,
        "--out",
        &s.at("x"),
        "--preset",
        "nope",
    ])
    .unwrap_err();
    assert_eq!(err.code, "E_PRESET_NOT_FOUND");
    let err = cli(&[
        "light",
        "--project",
        &proj,
        "--out",
        &s.at("x"),
        "--snap",
        "hsv",
    ])
    .unwrap_err();
    assert_eq!(err.code, "E_CLI_USAGE");
    let err = cli(&[
        "light",
        "--project",
        &proj,
        "--out",
        &s.at("x"),
        "--dither",
        "bayer8",
    ])
    .unwrap_err();
    assert_eq!(err.code, "E_CLI_USAGE");
    let err = cli(&[
        "export",
        "--project",
        &proj,
        "--out",
        &s.at("x"),
        "--preset",
        "torch",
    ])
    .unwrap_err();
    assert_eq!(err.code, "E_CLI_USAGE");
    let err = cli(&["preset", "set", "--project", &proj, "--name", "z"]).unwrap_err();
    assert_eq!(err.code, "E_CLI_USAGE");
    let err = cli(&[
        "preset",
        "set",
        "--project",
        &proj,
        "--name",
        "z",
        "--from-current",
        "--json",
        "x.json",
    ])
    .unwrap_err();
    assert_eq!(err.code, "E_CLI_USAGE");
}

const BUILTIN_NAMES: [&str; 6] = [
    "hit-flash",
    "moonlight",
    "overcast",
    "sunset",
    "torch",
    "underwater",
];

/// Every file under `dir`, keyed by its path relative to `dir`.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    files(dir)
        .into_iter()
        .map(|(p, b)| (p.strip_prefix(dir).unwrap().to_path_buf(), b))
        .collect()
}

fn variant_args<'a>(
    proj: &'a str,
    out: &'a str,
    variants: &'a str,
    extra: &[&'a str],
) -> Vec<&'a str> {
    let mut args = vec![
        "export",
        "--project",
        proj,
        "--out",
        out,
        "--variants",
        variants,
    ];
    args.extend_from_slice(extra);
    args
}

#[test]
fn variants_all_writes_unlit_and_every_preset() {
    let s = scratch("variants-all");
    let proj = imported(&s);
    let out = s.at("var");
    let result = cli(&variant_args(&proj, &out, "all", &["--variant-grid"])).unwrap();
    let mut want: Vec<String> = vec![
        "unlit".into(),
        "variants.json".into(),
        "variant-grid.png".into(),
    ];
    want.extend(BUILTIN_NAMES.iter().map(|n| n.to_string()));
    let mut got: Vec<String> = fs::read_dir(s.0.join("var"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    want.sort();
    got.sort();
    assert_eq!(got, want);
    let manifest: Value =
        serde_json::from_slice(&fs::read(s.0.join("var/variants.json")).unwrap()).unwrap();
    let listed: Vec<&str> = manifest["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect();
    assert_eq!(listed, BUILTIN_NAMES);
    assert!(
        manifest["variants"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["source"] == "builtin")
    );
    assert_eq!(result["variants"].as_array().unwrap().len(), 6);
    assert_eq!(result["grid"], "variant-grid.png");
}

#[test]
fn variant_folders_equal_single_exports() {
    let s = scratch("variants-equal");
    let proj = imported(&s);
    cli(&variant_args(
        &proj,
        &s.at("var"),
        "all",
        &["--variant-grid", "--scale", "2", "--palette", "gpl"],
    ))
    .unwrap();
    cli(&[
        "export",
        "--project",
        &proj,
        "--out",
        &s.at("single-unlit"),
        "--scale",
        "2",
        "--palette",
        "gpl",
    ])
    .unwrap();
    cli(&[
        "export",
        "--project",
        &proj,
        "--out",
        &s.at("single-torch"),
        "--lit",
        "--preset",
        "torch",
        "--scale",
        "2",
        "--palette",
        "gpl",
    ])
    .unwrap();
    assert_eq!(
        tree(&s.0.join("var/unlit")),
        tree(&s.0.join("single-unlit"))
    );
    assert_eq!(
        tree(&s.0.join("var/torch")),
        tree(&s.0.join("single-torch"))
    );
}

#[test]
fn variants_run_twice_is_identical() {
    let s = scratch("variants-twice");
    let proj = imported(&s);
    cli(&variant_args(
        &proj,
        &s.at("a"),
        "all",
        &["--variant-grid", "--scale", "2"],
    ))
    .unwrap();
    cli(&variant_args(
        &proj,
        &s.at("b"),
        "all",
        &["--variant-grid", "--scale", "2"],
    ))
    .unwrap();
    assert_eq!(tree(&s.0.join("a")), tree(&s.0.join("b")));
}

#[test]
fn variants_subset_and_dedup() {
    let s = scratch("variants-subset");
    let proj = imported(&s);
    cli(&variant_args(
        &proj,
        &s.at("sub"),
        "torch,sunset,torch",
        &["--variant-grid", "--columns", "3"],
    ))
    .unwrap();
    let mut dirs: Vec<String> = fs::read_dir(s.0.join("sub"))
        .unwrap()
        .filter(|e| e.as_ref().unwrap().path().is_dir())
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    dirs.sort();
    assert_eq!(dirs, ["sunset", "torch", "unlit"]);
}

#[test]
fn variants_document_preset_is_marked_document() {
    let s = scratch("variants-doc");
    let proj = imported(&s);
    cli(&[
        "preset",
        "set",
        "--project",
        &proj,
        "--name",
        "mine",
        "--from-current",
    ])
    .unwrap();
    cli(&variant_args(&proj, &s.at("doc"), "mine,torch", &[])).unwrap();
    let manifest: Value =
        serde_json::from_slice(&fs::read(s.0.join("doc/variants.json")).unwrap()).unwrap();
    let source = |name: &str| {
        manifest["variants"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == name)
            .unwrap()["source"]
            .clone()
    };
    assert_eq!(source("mine"), "document");
    assert_eq!(source("torch"), "builtin");
}

#[test]
fn variants_errors_write_nothing_and_leave_project_unchanged() {
    let s = scratch("variants-errors");
    let proj = imported(&s);
    let before = fs::read(Path::new(&proj).join("project.kiln.json")).unwrap();
    let err = cli(&variant_args(&proj, &s.at("nope"), "nope", &[])).unwrap_err();
    assert_eq!(err.code, "E_PRESET_NOT_FOUND");
    assert!(!s.0.join("nope").exists());
    for (name, variants, extra) in [
        ("empty", "", vec![]),
        ("mixed", "all,torch", vec![]),
        ("lit", "all", vec!["--lit"]),
        ("preset", "torch", vec!["--preset", "sunset"]),
        ("snap", "torch", vec!["--snap", "rgb"]),
        ("dither", "torch", vec!["--dither", "none"]),
    ] {
        let err = cli(&variant_args(&proj, &s.at(name), variants, &extra)).unwrap_err();
        assert_eq!(err.code, "E_CLI_USAGE", "{name}");
        assert!(!s.0.join(name).exists(), "{name}");
    }
    let err = cli(&[
        "export",
        "--project",
        &proj,
        "--out",
        &s.at("grid"),
        "--variant-grid",
    ])
    .unwrap_err();
    assert_eq!(err.code, "E_CLI_USAGE");
    let out_inside = Path::new(&proj).join("out").display().to_string();
    let err = cli(&variant_args(&proj, &out_inside, "all", &[])).unwrap_err();
    assert_eq!(err.code, "E_OUTPUT_IS_PROJECT");
    assert_eq!(
        fs::read(Path::new(&proj).join("project.kiln.json")).unwrap(),
        before
    );
    assert!(!Path::new(&out_inside).exists());
}

#[test]
fn variants_reserve_the_unlit_name() {
    let s = scratch("variants-reserved");
    let proj = imported(&s);
    cli(&[
        "preset",
        "set",
        "--project",
        &proj,
        "--name",
        "unlit",
        "--from-current",
    ])
    .unwrap();
    let err = cli(&variant_args(&proj, &s.at("out"), "all", &[])).unwrap_err();
    assert_eq!(err.code, "E_INVALID_DOCUMENT");
    assert!(!s.0.join("out").exists());
}

/// Regenerate with `KILN_BLESS=1 cargo test -p kilnlight-cli --test cli variant_grid_matches_golden`, then look at the PNG.
#[test]
fn variant_grid_matches_golden() {
    let s = scratch("variant-grid-golden");
    let proj = imported(&s);
    cli(&variant_args(
        &proj,
        &s.at("var"),
        "all",
        &["--variant-grid"],
    ))
    .unwrap();
    let got = fs::read(s.0.join("var/variant-grid.png")).unwrap();
    let golden =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/variants/variant-grid.png");
    if std::env::var_os("KILN_BLESS").is_some() {
        fs::create_dir_all(golden.parent().unwrap()).unwrap();
        fs::write(&golden, &got).unwrap();
    }
    assert!(
        fs::read(&golden).unwrap() == got,
        "variant grid bytes differ from tests/golden/variants"
    );
}

#[test]
fn variant_grid_tile_is_frame_zero() {
    use kilnlight_core::compose::{GRID_PAD, TILE_BG};
    use kilnlight_core::font::text_width;
    use kilnlight_io::png::decode_png;

    let s = scratch("variant-grid-tile");
    let proj = imported(&s);
    cli(&variant_args(
        &proj,
        &s.at("var"),
        "all",
        &["--variant-grid"],
    ))
    .unwrap();
    let grid = decode_png(&fs::read(s.0.join("var/variant-grid.png")).unwrap()).unwrap();
    let flat = decode_png(&fs::read(s.0.join("var/unlit/flat.png")).unwrap()).unwrap();
    let doc = load_project(Path::new(&proj)).unwrap();
    let (fw, fh) = (doc.width, doc.height);
    // Unlit is the first tile; its cell starts at the grid padding and is as wide as the widest label.
    let names: Vec<&str> = std::iter::once("unlit").chain(BUILTIN_NAMES).collect();
    let cell_w = names.iter().map(|n| text_width(n)).fold(fw, u32::max);
    let tx = GRID_PAD + (cell_w - fw) / 2;
    let ty = GRID_PAD;
    for y in 0..fh {
        for x in 0..fw {
            // Opaque sprite pixels are copied as they are; transparent ones show the tile backdrop.
            let px = flat.get(x, y).unwrap();
            let want = if px.a == 255 { px } else { TILE_BG };
            assert_eq!(grid.get(tx + x, ty + y).unwrap(), want, "pixel ({x}, {y})");
        }
    }
}

const LOSPEC_DUO: &str =
    r#"{"name":"Duo","author":"someone","colors":["1a1c2c","f4f4f4","b13e53"]}"#;

fn duo_colors() -> Vec<kilnlight_core::color::Rgba8> {
    use kilnlight_core::color::Rgba8;
    [(0x1a, 0x1c, 0x2c), (0xf4, 0xf4, 0xf4), (0xb1, 0x3e, 0x53)]
        .into_iter()
        .map(|(r, g, b)| Rgba8 { r, g, b, a: 255 })
        .collect()
}

/// Every `*.png` under `dir` with its bytes, in sorted order.
fn layer_pngs(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    files(dir)
        .into_iter()
        .filter(|(p, _)| p.extension().is_some_and(|e| e == "png"))
        .collect()
}

#[test]
fn palette_import_sets_project_palette_from_lospec_json() {
    let s = scratch("palette-lospec");
    let proj = imported(&s);
    let before_doc = load_project(Path::new(&proj)).unwrap();
    let before_pngs = layer_pngs(Path::new(&proj));
    let file = s.at("duo.json");
    fs::write(&file, LOSPEC_DUO).unwrap();

    let out = cli(&["palette", "import", "--project", &proj, "--file", &file]).unwrap();
    assert_eq!(out["ok"], true);
    assert_eq!(out["action"], "import");
    assert_eq!(out["colors"], 3);

    let doc = load_project(Path::new(&proj)).unwrap();
    assert_eq!(doc.palette.colors(), duo_colors().as_slice());
    assert_eq!(doc.layers.len(), before_doc.layers.len());
    assert_eq!(doc.frames.len(), before_doc.frames.len());
    assert_eq!(layer_pngs(Path::new(&proj)), before_pngs);
}

#[test]
fn palette_import_matches_set_palette_op() {
    let a = scratch("palette-import-a");
    let b = scratch("palette-op-b");
    let proj_a = imported(&a);
    let proj_b = imported(&b);
    let file = a.at("duo.json");
    fs::write(&file, LOSPEC_DUO).unwrap();
    cli(&["palette", "import", "--project", &proj_a, "--file", &file]).unwrap();
    cli(&[
        "op",
        "--project",
        &proj_b,
        "--json-op",
        r##"{"type":"set_palette","params":{"colors":["#1a1c2c","#f4f4f4","#b13e53"]}}"##,
    ])
    .unwrap();
    let relative = |root: &str| -> BTreeMap<PathBuf, Vec<u8>> {
        files(Path::new(root))
            .into_iter()
            .map(|(p, bytes)| (p.strip_prefix(root).unwrap().to_path_buf(), bytes))
            .collect()
    };
    assert_eq!(relative(&proj_a), relative(&proj_b));
}

#[test]
fn palette_import_reads_gpl_and_hex() {
    let s = scratch("palette-gpl-hex");
    let proj = imported(&s);
    let gpl = s.at("duo.gpl");
    fs::write(
        &gpl,
        "GIMP Palette\nName: Duo\nColumns: 3\n#\n26 28 44\tDark\n244 244 244\tLight\n177 62 83\tRed\n",
    )
    .unwrap();
    let out = cli(&["palette", "import", "--project", &proj, "--file", &gpl]).unwrap();
    assert_eq!(out["colors"], 3);
    assert_eq!(
        load_project(Path::new(&proj)).unwrap().palette.colors(),
        duo_colors().as_slice()
    );

    let hex = s.at("duo.hex");
    fs::write(&hex, "1a1c2c\nf4f4f4\nb13e53\n").unwrap();
    let out = cli(&["palette", "import", "--project", &proj, "--file", &hex]).unwrap();
    assert_eq!(out["colors"], 3);
    assert_eq!(
        load_project(Path::new(&proj)).unwrap().palette.colors(),
        duo_colors().as_slice()
    );
}

#[test]
fn palette_import_failures_leave_project_untouched() {
    let s = scratch("palette-failures");
    let proj = imported(&s);
    let before = files(Path::new(&proj));
    let write = |name: &str, text: &str| {
        let p = s.at(name);
        fs::write(&p, text).unwrap();
        p
    };
    let too_many = {
        let colors: Vec<String> = (0..257).map(|i| format!("{i:06x}")).collect();
        format!(
            "{{\"colors\":[{}]}}",
            colors
                .iter()
                .map(|c| format!("\"{c}\""))
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    let huge = " ".repeat((1 << 20) + 1);
    let cases: [(String, &str); 9] = [
        (write("bad.txt", "ff0000\n"), "E_UNKNOWN_FORMAT"),
        (s.at("missing.json"), "E_READ"),
        (
            "http://lospec.example/palette-list/duo.json".into(),
            "E_READ",
        ),
        (write("too-many.json", &too_many), "E_PALETTE_TOO_LARGE"),
        (
            write("badhex.json", r#"{"colors":["ff00zz"]}"#),
            "E_PALETTE_PARSE",
        ),
        (write("empty.json", r#"{"colors":[]}"#), "E_PALETTE_PARSE"),
        (write("huge.json", &huge), "E_READ"),
        (write("nocolors.json", r#"{"name":"x"}"#), "E_PALETTE_PARSE"),
        (
            write("dup.json", r#"{"colors":["ff0000"],"colours":["00ff00"]}"#),
            "E_PALETTE_PARSE",
        ),
    ];
    for (file, code) in cases {
        let err = cli(&["palette", "import", "--project", &proj, "--file", &file]).unwrap_err();
        assert_eq!(err.code, code, "{file}");
        assert_eq!(files(Path::new(&proj)), before, "{file}");
    }
}

#[test]
fn palette_usage_errors() {
    let s = scratch("palette-usage");
    let proj = imported(&s);
    let file = s.at("duo.json");
    fs::write(&file, LOSPEC_DUO).unwrap();
    let cases: [&[&str]; 5] = [
        &["palette"],
        &["palette", "export", "--project", &proj, "--file", &file],
        &["palette", "import", "--project", &proj],
        &[
            "palette",
            "import",
            "--project",
            &proj,
            "--file",
            &file,
            "--file",
            &file,
        ],
        &[
            "palette",
            "import",
            "--project",
            &proj,
            "--file",
            &file,
            "--json",
        ],
    ];
    for args in cases {
        let err = cli(args).unwrap_err();
        assert_eq!(
            (err.code.as_str(), err.exit_code()),
            ("E_CLI_USAGE", 2),
            "{args:?}"
        );
    }
}
