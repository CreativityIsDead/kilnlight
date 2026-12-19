use kilnlight_cli::{CliError, run};
use serde_json::Value;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Result<Vec<String>, _> = std::env::args_os()
        .skip(1)
        .map(|a| a.into_string())
        .collect();
    let Ok(mut args) = args else {
        return ExitCode::from(report(
            false,
            CliError::usage("arguments must be valid UTF-8"),
        ));
    };
    let json = args.first().is_some_and(|a| a == "--json");
    if json {
        args.remove(0);
    }
    let code = match run(&args) {
        Ok(value) => {
            if json {
                println!("{value}");
            } else {
                println!("{}", text(&value));
            }
            0
        }
        Err(e) => report(json, e),
    };
    ExitCode::from(code)
}

fn report(json: bool, e: CliError) -> u8 {
    if json {
        println!("{}", e.to_json());
    } else {
        eprintln!("error {}: {}\nhint: {}", e.code, e.message, e.hint);
    }
    e.exit_code()
}

/// Short text for people; `--json` is the full result.
fn text(v: &Value) -> String {
    if let Some(usage) = v["usage"].as_str() {
        return usage.into();
    }
    if let Some(version) = v["version"].as_str() {
        return format!("kilnlight {version}");
    }
    let mut line = format!("{}: ok", v["command"].as_str().unwrap_or_default());
    if let Some(op) = v["type"].as_str() {
        line += &format!(", applied {op}");
    }
    if let Some(out) = v["output"].as_str() {
        line += &format!(", {out}");
    }
    if let (Some(f), Some(l)) = (v["frame_count"].as_u64(), v["layer_count"].as_u64()) {
        line += &format!(" ({f} frames, {l} layers)");
    }
    line
}
