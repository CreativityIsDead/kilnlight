use kilnlight_cli::{
    apply_operation, export_project, import_aseprite, light_project, lint_project, palette_format,
};
use kilnlight_io::export::ExportOptions;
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
async fn lists_the_seven_tools_with_schemas() {
    let s = scratch("list");
    let client = connect(&s.0).await;
    let tools = client.list_all_tools().await.unwrap();
    let mut names: Vec<&str> = tools.iter().map(|t| t.name.as_ref()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "apply_op",
            "export",
            "import_aseprite",
            "import_png",
            "inspect",
            "light",
            "lint"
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
    import_aseprite(&at("sprite.aseprite"), &at("proj")).unwrap();
    apply_operation(&at("proj"), &op.to_string()).unwrap();
    light_project(&at("proj"), &at("lit")).unwrap();
    let opts = ExportOptions {
        scale: 2,
        columns: 2,
        palettes: vec![palette_format("gpl").unwrap()],
    };
    export_project(&at("proj"), &at("out"), true, &opts).unwrap();

    assert_eq!(files(&a.0), files(&b.0));
    assert_eq!(
        lint.structured_content.unwrap(),
        lint_project(&at("proj")).unwrap()
    );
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
