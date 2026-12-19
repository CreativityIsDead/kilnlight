use kilnlight_cli::{CliError, run};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::aseprite::read_aseprite;
use kilnlight_io::png::encode_png;
use kilnlight_io::project::load_project;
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
    for command in ["import-aseprite", "import-png", "op", "light", "export"] {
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
        let golden = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden")
            .join(mode);
        let rel = |dir: &Path| -> BTreeMap<PathBuf, Vec<u8>> {
            files(dir)
                .into_iter()
                .map(|(p, b)| (p.strip_prefix(dir).unwrap().to_path_buf(), b))
                .collect()
        };
        let got = rel(&out);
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
}
