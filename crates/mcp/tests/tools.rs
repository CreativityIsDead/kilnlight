use kilnlight_cli::variants::export_variants;
use kilnlight_cli::{
    LightOverrides, apply_operation, export_project, export_project_full, import_aseprite,
    light_project, light_project_with, lint_project, palette_format,
};
use kilnlight_core::compose::NormalY;
use kilnlight_io::export::ExportOptions;
use kilnlight_io::project::load_project;
use kilnlight_mcp::root::Root;
use kilnlight_mcp::tools::Kilnlight;
use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::RunningService;
use rmcp::{RoleClient, ServiceExt};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const FIXTURE: &str = "../io/tests/fixtures/aseprite/generated-rgba.aseprite";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A fresh root under this crate holding `sprite.aseprite`, removed when the test ends.
fn scratch(name: &str) -> Scratch {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/.mcp-test-output")
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE);
    fs::copy(fixture, dir.join("sprite.aseprite")).unwrap();
    Scratch(dir)
}

/// An in-process client talking to a server sandboxed to `root`.
async fn connect(root: &Path) -> RunningService<RoleClient, ()> {
    let (server_io, client_io) = tokio::io::duplex(1 << 16);
    let server = Kilnlight::new(Root::new(root).unwrap());
    tokio::spawn(async move { server.serve(server_io).await.unwrap().waiting().await });
    ().serve(client_io).await.unwrap()
}

async fn call(client: &RunningService<RoleClient, ()>, tool: &str, args: Value) -> CallToolResult {
    let Value::Object(args) = args else {
        panic!("arguments must be an object")
    };
    client
        .call_tool(CallToolRequestParams::new(tool.to_string()).with_arguments(args))
        .await
        .unwrap()
}

fn code(result: &CallToolResult) -> &str {
    assert_eq!(result.is_error, Some(true), "{result:?}");
    result.structured_content.as_ref().unwrap()["error"]["code"]
        .as_str()
        .unwrap()
}

/// Every file under `dir`, keyed by path relative to it.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(
                    path.strip_prefix(dir).unwrap().to_path_buf(),
                    fs::read(&path).unwrap(),
                );
            }
        }
    }
    out
}

#[tokio::test]
async fn lists_the_thirteen_tools_with_schemas() {
    let s = scratch("list");
    let client = connect(&s.0).await;
    let tools = client.list_all_tools().await.unwrap();
    let mut names: Vec<&str> = tools.iter().map(|t| t.name.as_ref()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "apply_op",
            "apply_preset",
            "clear_layer_normals",
            "export",
            "export_variants",
            "import_aseprite",
            "import_png",
            "inspect",
            "light",
            "lint",
            "list_presets",
            "set_layer_cinematic",
            "set_layer_normals"
        ]
    );
    let apply = tools.iter().find(|t| t.name == "apply_op").unwrap();
    assert!(
        Value::Object((*apply.input_schema).clone())
            .to_string()
            .contains("set_layer_visible")
    );
}

#[tokio::test]
async fn workflow_matches_cli_byte_for_byte() {
    let (a, b) = (scratch("parity-mcp"), scratch("parity-cli"));
    let client = connect(&a.0).await;
    let op =
        json!({ "type": "set_layer_visible", "params": { "name": "shine", "visible": false } });
    for (tool, args) in [
        (
            "import_aseprite",
            json!({ "input": "sprite.aseprite", "output": "proj" }),
        ),
        ("apply_op", json!({ "project": "proj", "op": op })),
        ("light", json!({ "project": "proj", "output": "lit" })),
        (
            "export",
            json!({ "project": "proj", "output": "out", "lit": true, "scale": 2, "columns": 2, "palettes": ["gpl"] }),
        ),
    ] {
        let result = call(&client, tool, args).await;
        assert_eq!(result.is_error, Some(false), "{tool}: {result:?}");
    }
    let lint = call(&client, "lint", json!({ "project": "proj" })).await;

    let at = |rel: &str| b.0.join(rel);
    import_aseprite(&at("sprite.aseprite"), &at("proj"), false).unwrap();
    apply_operation(&at("proj"), &op.to_string()).unwrap();
    light_project(&at("proj"), &at("lit")).unwrap();
    let opts = ExportOptions {
        scale: 2,
        columns: 2,
        palettes: vec![palette_format("gpl").unwrap()],
        ..ExportOptions::default()
    };
    export_project(&at("proj"), &at("out"), true, &opts).unwrap();

    assert_eq!(files(&a.0), files(&b.0));
    assert_eq!(
        lint.structured_content.unwrap(),
        lint_project(&at("proj")).unwrap()
    );
}

#[tokio::test]
async fn export_with_normals_matches_the_cli() {
    let (a, b) = (scratch("normals-mcp"), scratch("normals-cli"));
    let client = connect(&a.0).await;
    call(
        &client,
        "import_aseprite",
        json!({ "input": "sprite.aseprite", "output": "proj" }),
    )
    .await;
    let r = call(
        &client,
        "export",
        json!({ "project": "proj", "output": "out", "normals": true,
            "normal_y": "down", "padding": 1, "extrude": true }),
    )
    .await;
    assert_eq!(r.is_error, Some(false), "{r:?}");
    let bad = call(
        &client,
        "export",
        json!({ "project": "proj", "output": "bad", "extrude": true }),
    )
    .await;
    assert_eq!(bad.is_error, Some(true));
    assert!(!a.0.join("bad").exists());

    let at = |rel: &str| b.0.join(rel);
    import_aseprite(&at("sprite.aseprite"), &at("proj"), false).unwrap();
    let opts = ExportOptions {
        padding: 1,
        extrude: true,
        ..ExportOptions::default()
    };
    export_project_full(
        &at("proj"),
        &at("out"),
        false,
        &opts,
        &LightOverrides::default(),
        Some(NormalY::Down),
    )
    .unwrap();
    assert!(a.0.join("out/normals.png").is_file());
    assert_eq!(files(&a.0.join("out")), files(&at("out")));
}

#[tokio::test]
async fn escaping_path_is_rejected_before_writing() {
    let s = scratch("escape");
    let client = connect(&s.0).await;
    let before = files(&s.0);
    let result = call(
        &client,
        "import_aseprite",
        json!({ "input": "sprite.aseprite", "output": "../escape" }),
    )
    .await;
    assert_eq!(code(&result), "E_UNSAFE_PATH");
    assert_eq!(files(&s.0), before);
    assert!(!s.0.join("../escape").exists());
}

#[cfg(unix)]
#[tokio::test]
async fn rejects_layer_directory_symlink_outside_root_before_applying_op() {
    let s = scratch("layer-symlink");
    let outside = scratch("layer-target");
    let client = connect(&s.0).await;
    let result = call(
        &client,
        "import_aseprite",
        json!({ "input": "sprite.aseprite", "output": "proj" }),
    )
    .await;
    assert_eq!(result.is_error, Some(false), "{result:?}");

    let project = s.0.join("proj");
    let layers = project.join("layers");
    let outside_layers = outside.0.join("layer-files");
    fs::rename(&layers, &outside_layers).unwrap();
    std::os::unix::fs::symlink(&outside_layers, &layers).unwrap();
    let before = files(&outside_layers);
    let manifest = project.join("project.kiln.json");
    let manifest_before = fs::read(&manifest).unwrap();

    let result = call(
        &client,
        "apply_op",
        json!({
            "project": "proj",
            "op": {
                "type": "set_layer_visible",
                "params": { "name": "shell", "visible": false }
            }
        }),
    )
    .await;

    assert_eq!(code(&result), "E_UNSAFE_PATH");
    assert_eq!(files(&outside_layers), before);
    assert_eq!(fs::read(manifest).unwrap(), manifest_before);
}

#[tokio::test]
async fn invalid_op_returns_error_and_keeps_project() {
    let s = scratch("bad-op");
    let client = connect(&s.0).await;
    call(
        &client,
        "import_aseprite",
        json!({ "input": "sprite.aseprite", "output": "proj" }),
    )
    .await;
    let before = files(&s.0);
    let missing =
        json!({ "type": "set_layer_visible", "params": { "name": "nope", "visible": false } });
    let result = call(
        &client,
        "apply_op",
        json!({ "project": "proj", "op": missing }),
    )
    .await;
    assert_eq!(code(&result), "E_LAYER_NOT_FOUND");
    let malformed = json!({ "type": "set_layer_visible", "params": { "name": "shell" } });
    let result = call(
        &client,
        "apply_op",
        json!({ "project": "proj", "op": malformed }),
    )
    .await;
    assert_eq!(code(&result), "E_BAD_OP");
    assert_eq!(files(&s.0), before);
}

#[tokio::test]
async fn unknown_argument_is_rejected() {
    let s = scratch("unknown-arg");
    let client = connect(&s.0).await;
    call(
        &client,
        "import_aseprite",
        json!({ "input": "sprite.aseprite", "output": "proj" }),
    )
    .await;
    let args = json!({ "project": "proj", "output": "out", "sclae": 2 });
    let Value::Object(args) = args else {
        unreachable!()
    };
    let result = client
        .call_tool(CallToolRequestParams::new("export").with_arguments(args))
        .await;
    assert!(result.is_err() || result.unwrap().is_error == Some(true));
    assert!(!s.0.join("out").exists());
}

#[tokio::test]
async fn normals_tools_work_inside_root_and_refuse_outside_files() {
    use kilnlight_core::pixels::PixelBuffer;
    use kilnlight_io::png::encode_png;
    use kilnlight_io::project::load_project;
    let s = scratch("normals-tools");
    let outside = scratch("normals-outside");
    let client = connect(&s.0).await;
    let imported = call(
        &client,
        "import_aseprite",
        json!({ "input": "sprite.aseprite", "output": "proj" }),
    )
    .await;
    assert_eq!(imported.is_error, Some(false), "{imported:?}");

    let doc = load_project(&s.0.join("proj")).unwrap();
    let px = [128, 128, 255, 255].repeat((doc.strip_width() * doc.height) as usize);
    let img = PixelBuffer::from_raw(doc.strip_width(), doc.height, px).unwrap();
    fs::write(s.0.join("dome.png"), encode_png(&img).unwrap()).unwrap();
    let set = call(
        &client,
        "set_layer_normals",
        json!({ "project": "proj", "layer": "shell", "file": "dome.png" }),
    )
    .await;
    assert_eq!(set.is_error, Some(false), "{set:?}");
    let clear = call(
        &client,
        "clear_layer_normals",
        json!({ "project": "proj", "layer": "shell" }),
    )
    .await;
    assert_eq!(clear.is_error, Some(false), "{clear:?}");

    fs::write(outside.0.join("dome.png"), encode_png(&img).unwrap()).unwrap();
    let before = files(&s.0.join("proj"));
    let escaped = outside.0.join("dome.png").display().to_string();
    let result = call(
        &client,
        "set_layer_normals",
        json!({ "project": "proj", "layer": "shell", "file": escaped }),
    )
    .await;
    assert_eq!(code(&result), "E_UNSAFE_PATH");
    assert_eq!(files(&s.0.join("proj")), before);
}

#[tokio::test]
async fn preset_tools_list_apply_and_report_unknown_names() {
    let s = scratch("presets-mcp");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE),
        s.0.join("sprite.aseprite"),
    )
    .unwrap();
    let client = connect(&s.0).await;
    let imported = call(
        &client,
        "import_aseprite",
        json!({ "input": "sprite.aseprite", "output": "proj" }),
    )
    .await;
    assert_eq!(imported.is_error, Some(false), "{imported:?}");

    let listed = call(&client, "list_presets", json!({ "project": "proj" })).await;
    assert_eq!(listed.is_error, Some(false), "{listed:?}");
    let names: Vec<&str> = listed.structured_content.as_ref().unwrap()["presets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    for builtin in [
        "hit-flash",
        "moonlight",
        "overcast",
        "sunset",
        "torch",
        "underwater",
    ] {
        assert!(names.contains(&builtin), "{builtin} missing from {names:?}");
    }

    let applied = call(
        &client,
        "apply_preset",
        json!({ "project": "proj", "name": "torch" }),
    )
    .await;
    assert_eq!(applied.is_error, Some(false), "{applied:?}");
    let inspected = call(&client, "inspect", json!({ "project": "proj" })).await;
    assert_eq!(
        inspected.structured_content.unwrap()["lights"]["bands"],
        json!(4)
    );

    let unknown = call(
        &client,
        "apply_preset",
        json!({ "project": "proj", "name": "nope" }),
    )
    .await;
    assert_eq!(code(&unknown), "E_PRESET_NOT_FOUND");
}

#[tokio::test]
async fn set_layer_cinematic_persists_only_present_fields_and_rejects_unknown_fields() {
    let s = scratch("cinematic-layer");
    let client = connect(&s.0).await;
    call(
        &client,
        "import_aseprite",
        json!({ "input": "sprite.aseprite", "output": "proj" }),
    )
    .await;
    let before = load_project(&s.0.join("proj")).unwrap();
    let result = call(
        &client,
        "set_layer_cinematic",
        json!({ "project": "proj", "layer": "shell", "depth": 73, "is_emissive": true }),
    )
    .await;
    assert_eq!(result.is_error, Some(false), "{result:?}");
    let after = load_project(&s.0.join("proj")).unwrap();
    let old = before.layers.iter().find(|l| l.name == "shell").unwrap();
    let changed = after.layers.iter().find(|l| l.name == "shell").unwrap();
    assert_eq!((changed.depth, changed.is_emissive), (73, true));
    assert_eq!(
        (
            changed.visible,
            changed.opacity,
            changed.casts_shadow,
            changed.receives_shadow,
            changed.is_aperture_mask,
        ),
        (
            old.visible,
            old.opacity,
            old.casts_shadow,
            old.receives_shadow,
            old.is_aperture_mask,
        )
    );

    let files_before_unknown = files(&s.0.join("proj"));
    let args = json!({
        "project": "proj",
        "layer": "shell",
        "depth": 1,
        "emissve": true
    });
    let Value::Object(args) = args else {
        unreachable!()
    };
    let unknown = client
        .call_tool(CallToolRequestParams::new("set_layer_cinematic").with_arguments(args))
        .await;
    assert!(unknown.is_err() || unknown.unwrap().is_error == Some(true));
    assert_eq!(files(&s.0.join("proj")), files_before_unknown);
}

#[tokio::test]
async fn export_variants_matches_cli_file_list() {
    let (a, b) = (scratch("variants-mcp"), scratch("variants-cli"));
    let client = connect(&a.0).await;
    let imported = call(
        &client,
        "import_aseprite",
        json!({ "input": "sprite.aseprite", "output": "proj" }),
    )
    .await;
    assert_eq!(imported.is_error, Some(false), "{imported:?}");
    let result = call(
        &client,
        "export_variants",
        json!({ "project": "proj", "output": "mcp_var", "variants": ["torch", "sunset"], "grid": true, "effects": "off" }),
    )
    .await;
    assert_eq!(result.is_error, Some(false), "{result:?}");

    let at = |rel: &str| b.0.join(rel);
    import_aseprite(&at("sprite.aseprite"), &at("proj"), false).unwrap();
    let names = ["torch".to_string(), "sunset".to_string()];
    export_variants(
        &at("proj"),
        &at("cli_var"),
        &names,
        true,
        &ExportOptions {
            scale: 1,
            columns: 0,
            palettes: vec![],
            ..ExportOptions::default()
        },
        false,
    )
    .unwrap();

    let mcp: Vec<PathBuf> = files(&a.0.join("mcp_var")).into_keys().collect();
    let cli: Vec<PathBuf> = files(&at("cli_var")).into_keys().collect();
    assert_eq!(mcp, cli);
    assert_eq!(files(&a.0.join("mcp_var")), files(&at("cli_var")));
    let echoed = result.structured_content.unwrap();
    assert_eq!(echoed["output"], "mcp_var");
}

#[tokio::test]
async fn export_variants_empty_list_means_all_and_reports_bad_names() {
    let s = scratch("variants-all-mcp");
    let client = connect(&s.0).await;
    call(
        &client,
        "import_aseprite",
        json!({ "input": "sprite.aseprite", "output": "proj" }),
    )
    .await;
    let empty = call(
        &client,
        "export_variants",
        json!({ "project": "proj", "output": "e", "variants": [] }),
    )
    .await;
    let all = call(
        &client,
        "export_variants",
        json!({ "project": "proj", "output": "a", "variants": ["all"] }),
    )
    .await;
    assert_eq!(empty.is_error, Some(false), "{empty:?}");
    assert_eq!(all.is_error, Some(false), "{all:?}");
    assert_eq!(files(&s.0.join("e")), files(&s.0.join("a")));

    let unknown = call(
        &client,
        "export_variants",
        json!({ "project": "proj", "output": "u", "variants": ["nope"] }),
    )
    .await;
    assert_eq!(code(&unknown), "E_PRESET_NOT_FOUND");
    assert!(!s.0.join("u").exists());
    let escape = call(
        &client,
        "export_variants",
        json!({ "project": "proj", "output": "../x", "variants": ["torch"] }),
    )
    .await;
    assert_eq!(escape.is_error, Some(true));
    assert!(!s.0.join("../x").exists());
}

#[tokio::test]
async fn light_with_preset_matches_cli_and_leaves_project_alone() {
    let (a, b) = (scratch("light-preset-mcp"), scratch("light-preset-cli"));
    let client = connect(&a.0).await;
    call(
        &client,
        "import_aseprite",
        json!({ "input": "sprite.aseprite", "output": "proj" }),
    )
    .await;
    let before = fs::read(a.0.join("proj/project.kiln.json")).unwrap();
    let result = call(
        &client,
        "light",
        json!({ "project": "proj", "output": "lit", "preset": "torch", "effects": "off" }),
    )
    .await;
    assert_eq!(result.is_error, Some(false), "{result:?}");
    assert_eq!(
        fs::read(a.0.join("proj/project.kiln.json")).unwrap(),
        before
    );

    let at = |rel: &str| b.0.join(rel);
    import_aseprite(&at("sprite.aseprite"), &at("proj"), false).unwrap();
    let ov = LightOverrides {
        preset: Some("torch".into()),
        effects: Some(false),
        ..LightOverrides::default()
    };
    light_project_with(&at("proj"), &at("lit"), &ov).unwrap();
    assert_eq!(files(&a.0.join("lit")), files(&at("lit")));
}

#[tokio::test]
async fn export_preset_needs_lit() {
    let s = scratch("export-preset-mcp");
    let client = connect(&s.0).await;
    call(
        &client,
        "import_aseprite",
        json!({ "input": "sprite.aseprite", "output": "proj" }),
    )
    .await;
    let result = call(
        &client,
        "export",
        json!({ "project": "proj", "output": "out", "preset": "torch" }),
    )
    .await;
    assert_eq!(code(&result), "E_CLI_USAGE");
    assert!(!s.0.join("out").exists());
}

#[tokio::test]
async fn export_effects_off_matches_cli_and_invalid_effect_values_are_rejected() {
    let (a, b) = (scratch("effects-mcp"), scratch("effects-cli"));
    let client = connect(&a.0).await;
    call(
        &client,
        "import_aseprite",
        json!({ "input": "sprite.aseprite", "output": "proj" }),
    )
    .await;
    let result = call(
        &client,
        "export",
        json!({ "project": "proj", "output": "off", "lit": true, "effects": "off" }),
    )
    .await;
    assert_eq!(result.is_error, Some(false), "{result:?}");

    let at = |rel: &str| b.0.join(rel);
    import_aseprite(&at("sprite.aseprite"), &at("proj"), false).unwrap();
    export_project_full(
        &at("proj"),
        &at("off"),
        true,
        &ExportOptions::default(),
        &LightOverrides {
            effects: Some(false),
            ..LightOverrides::default()
        },
        None,
    )
    .unwrap();
    assert_eq!(files(&a.0.join("off")), files(&at("off")));

    for (tool, args) in [
        (
            "light",
            json!({ "project": "proj", "output": "bad-light", "effects": "sometimes" }),
        ),
        (
            "export",
            json!({ "project": "proj", "output": "bad-export", "lit": true, "effects": "sometimes" }),
        ),
        (
            "export_variants",
            json!({ "project": "proj", "output": "bad-variants", "variants": ["torch"], "effects": "sometimes" }),
        ),
    ] {
        let error = call(&client, tool, args).await;
        assert_eq!(code(&error), "E_CLI_USAGE", "{tool}");
    }
}
