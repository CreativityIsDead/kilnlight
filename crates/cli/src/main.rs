use kilnlight_cli::{CliError, run};
use serde_json::Value;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut raw_args: Vec<_> = std::env::args_os().skip(1).collect();
    let json = raw_args
        .first()
        .is_some_and(|arg| arg.to_str().is_some_and(|value| value == "--json"));
    if json {
        raw_args.remove(0);
    }
    let args: Result<Vec<String>, _> = raw_args.into_iter().map(|arg| arg.into_string()).collect();
    let Ok(args) = args else {
        return ExitCode::from(report(
            json,
            CliError::usage("arguments must be valid UTF-8"),
        ));
    };
    let code = match run(&args) {
        Ok(value) => {
            if json {
                println!("{value}");
            } else {
                println!("{}", text(&value));
            }
            if value["passed"] == false { 3 } else { 0 }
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
    if let Some(checks) = v["report"]["checks"].as_array() {
        let mut lines: Vec<String> = checks
            .iter()
            .filter(|c| c["status"] == "fail")
            .map(|c| {
                format!(
                    "{} {}: {} (threshold {}) - {}",
                    c["severity"].as_str().unwrap_or_default(),
                    c["id"].as_str().unwrap_or_default(),
                    c["measured"],
                    c["threshold"],
                    c["hint"].as_str().unwrap_or_default()
                )
            })
            .collect();
        lines.push(
            if v["passed"] == true {
                "lint passed"
            } else {
                "lint failed"
            }
            .into(),
        );
        return lines.join("\n");
    }
    if let (Some(frames), Some(layers)) = (v["frames"].as_array(), v["layers"].as_array()) {
        let names: Vec<&str> = layers.iter().filter_map(|l| l["name"].as_str()).collect();
        return format!(
            "{}x{}, {} frames, {} layers: {}",
            v["width"],
            v["height"],
            frames.len(),
            layers.len(),
            names.join(", ")
        );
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
