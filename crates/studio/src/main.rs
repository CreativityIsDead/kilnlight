use kilnlight_studio::blueprint::Blueprint;
use kilnlight_studio::build::{build_project, digest_hex};
use kilnlight_studio::error::StudioError;
use kilnlight_studio::patch::{PatchOp, Whitelist, apply_patch};
use kilnlight_studio::validate::parse_and_validate;
use serde_json::{Value, json};
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "\
usage: kilnlight-studio [--json] <command> [options]

commands:
  blueprint validate --in <bp.json>
  blueprint schema
  blueprint new --template greenhouse|clocktower|tavern|shrine|alley|blank --seed <u64> --prompt <text> --out <bp.json>
  blueprint patch --in <bp.json> --patch <ops.json> --out <bp.json> [--critic]
  build --blueprint <bp.json> --out <dir> [--assets <dir>] [--force]

--json prints one JSON object on stdout.
Exit codes: 0 ok, 1 failed, 2 bad arguments, 3 validation ran and found errors.";

fn main() -> ExitCode {
    let mut raw: Vec<_> = env::args_os().skip(1).collect();
    let json = raw
        .first()
        .is_some_and(|a| a.to_str().is_some_and(|v| v == "--json"));
    if json {
        raw.remove(0);
    }
    let args: Result<Vec<String>, _> = raw.into_iter().map(|a| a.into_string()).collect();
    let Ok(args) = args else {
        return ExitCode::from(report(json, usage("arguments must be valid UTF-8")));
    };
    match run(&args) {
        Ok(value) => {
            if json {
                println!("{value}");
            } else {
                println!("{}", text(&value));
            }
            if value["passed"] == false {
                ExitCode::from(3)
            } else {
                ExitCode::from(0)
            }
        }
        Err(Fail::Usage(e)) => ExitCode::from(report_usage(json, e)),
        Err(Fail::Studio(errors)) => {
            if json {
                println!(
                    "{}",
                    json!({"ok": false, "passed": false, "errors": errors.iter().map(StudioError::to_json).collect::<Vec<_>>()})
                );
            } else {
                for e in &errors {
                    eprintln!("error {}: {}\nhint: {}", e.code, e.message, e.hint);
                }
            }
            ExitCode::from(if errors.iter().any(|e| e.code.starts_with("E_BP_")) {
                3
            } else {
                1
            })
        }
    }
}

enum Fail {
    Usage(String),
    Studio(Vec<StudioError>),
}

fn run(args: &[String]) -> Result<Value, Fail> {
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        return Ok(json!({"ok": true, "usage": USAGE}));
    }
    match args[0].as_str() {
        "blueprint" => blueprint(&args[1..]),
        "build" => build(&args[1..]),
        other => Err(Fail::Usage(format!("unknown command {other:?}"))),
    }
}

fn blueprint(args: &[String]) -> Result<Value, Fail> {
    let Some(cmd) = args.first().map(String::as_str) else {
        return Err(Fail::Usage(
            "blueprint needs validate, schema, new or patch".into(),
        ));
    };
    match cmd {
        "validate" => {
            let path = need(args, "--in")?;
            let bytes = read(path)?;
            match parse_and_validate(&bytes) {
                Ok(bp) => Ok(
                    json!({"ok": true, "passed": true, "command": "blueprint validate", "title": bp.meta.title, "layers": bp.layers.len()}),
                ),
                Err(errors) => Err(Fail::Studio(errors)),
            }
        }
        "schema" => {
            let schema = schemars::schema_for!(Blueprint);
            Ok(json!({"ok": true, "command": "blueprint schema", "schema": schema}))
        }
        "new" => {
            let template = need(args, "--template")?;
            let seed: u64 = need(args, "--seed")?
                .parse()
                .map_err(|_| Fail::Usage("--seed must be a whole number".into()))?;
            let prompt = need(args, "--prompt")?;
            let out = need(args, "--out")?;
            let raw = template_json(template)?;
            let mut bp: Blueprint = serde_json::from_str(raw).map_err(|e| {
                Fail::Studio(vec![StudioError::new(
                    "E_BP_PARSE",
                    "",
                    e.to_string(),
                    "the embedded template is invalid",
                )])
            })?;
            bp.meta.seed = seed;
            bp.meta.prompt = prompt.to_string();
            let bytes = serde_json::to_vec_pretty(&bp).unwrap();
            parse_and_validate(&bytes).map_err(Fail::Studio)?;
            fs::write(out, pretty(&bp)).map_err(|e| Fail::Studio(vec![io_err(e)]))?;
            Ok(json!({"ok": true, "command": "blueprint new", "output": out, "template": template}))
        }
        "patch" => {
            let input = need(args, "--in")?;
            let patch = need(args, "--patch")?;
            let out = need(args, "--out")?;
            let critic = args.iter().any(|a| a == "--critic");
            let bp = parse_and_validate(&read(input)?).map_err(Fail::Studio)?;
            let ops: Vec<PatchOp> = serde_json::from_slice(&read(patch)?).map_err(|e| {
                Fail::Studio(vec![StudioError::new(
                    "E_BP_PARSE",
                    "",
                    e.to_string(),
                    "patch file must be a JSON array of {op, path, value}",
                )])
            })?;
            let next = apply_patch(
                &bp,
                &ops,
                if critic {
                    Whitelist::Critic
                } else {
                    Whitelist::Author
                },
            )
            .map_err(Fail::Studio)?;
            fs::write(out, pretty(&next)).map_err(|e| Fail::Studio(vec![io_err(e)]))?;
            Ok(json!({"ok": true, "command": "blueprint patch", "output": out}))
        }
        other => Err(Fail::Usage(format!("unknown blueprint command {other:?}"))),
    }
}

fn build(args: &[String]) -> Result<Value, Fail> {
    let blueprint = need(args, "--blueprint")?;
    let out = need(args, "--out")?;
    let assets = flag(args, "--assets").map(Path::new);
    let force = args.iter().any(|a| a == "--force");
    let bp = parse_and_validate(&read(blueprint)?).map_err(Fail::Studio)?;
    let digest =
        build_project(&bp, assets, Path::new(out), force).map_err(|e| Fail::Studio(vec![e]))?;
    Ok(json!({
        "ok": true,
        "command": "build",
        "output": out,
        "layers": bp.layers.len(),
        "digest": digest_hex(&digest)
    }))
}

fn template_json(name: &str) -> Result<&'static str, Fail> {
    Ok(match name {
        "greenhouse" => {
            include_str!("../../../studio/blueprints/victorian-greenhouse.blueprint.json")
        }
        "clocktower" => {
            include_str!("../../../studio/blueprints/clocktower-interior.blueprint.json")
        }
        "tavern" => include_str!("../../../studio/blueprints/tavern.blueprint.json"),
        "shrine" => include_str!("../../../studio/blueprints/shrine.blueprint.json"),
        "alley" => include_str!("../../../studio/blueprints/rainy-alley.blueprint.json"),
        "blank" => include_str!("../../../studio/blueprints/blank.blueprint.json"),
        other => return Err(Fail::Usage(format!("unknown template {other:?}"))),
    })
}

fn need<'a>(args: &'a [String], flag: &str) -> Result<&'a str, Fail> {
    flag_val(args, flag).ok_or_else(|| Fail::Usage(format!("missing {flag}")))
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    flag_val(args, name)
}

fn flag_val<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].as_str())
}

fn read(path: &str) -> Result<Vec<u8>, Fail> {
    fs::read(path).map_err(|e| Fail::Studio(vec![io_err(e)]))
}

fn pretty(bp: &Blueprint) -> String {
    let mut s = serde_json::to_string_pretty(bp).unwrap();
    s.push('\n');
    s
}

fn io_err(e: std::io::Error) -> StudioError {
    StudioError::new("E_BUILD_IO", "", e.to_string(), "check the file path")
}

fn usage(message: impl Into<String>) -> String {
    message.into()
}

fn report(json: bool, message: String) -> u8 {
    report_usage(json, message)
}

fn report_usage(json: bool, message: String) -> u8 {
    if json {
        println!(
            "{}",
            json!({"ok": false, "error": {"code": "E_CLI_USAGE", "message": message, "hint": "run `kilnlight-studio --help`"}})
        );
    } else {
        eprintln!("error E_CLI_USAGE: {message}\nhint: run `kilnlight-studio --help`");
    }
    2
}

fn text(v: &Value) -> String {
    if let Some(usage) = v["usage"].as_str() {
        return usage.into();
    }
    v.to_string()
}
