use kilnlight_core::lights::SnapMode;
use kilnlight_core::palette::Palette;
use kilnlight_io::palette_formats::{PaletteFormat, parse_palette};
use kilnlight_io::png::{decode_png, encode_png};
use kilnlight_studio::animate::animate;
use kilnlight_studio::blueprint::{Blueprint, Source};
use kilnlight_studio::build::{build_project_warnings, digest_hex};
use kilnlight_studio::critic::diff::diff_snapshots;
use kilnlight_studio::critic::repair::repair_project;
use kilnlight_studio::critic::{gate, restore};
use kilnlight_studio::error::StudioError;
use kilnlight_studio::next;
use kilnlight_studio::patch::{PatchOp, Whitelist, apply_patch};
use kilnlight_studio::quantize::{Options, quantize, report_json};
use kilnlight_studio::run::{RunOptions, Stage, run as run_studio};
use kilnlight_studio::scene::{
    SceneSpec, base_from_look, check_item, check_scene, element_sheet, plan_scene,
};
use kilnlight_studio::validate::parse_and_validate;
use kilnlight_studio::validate_scene::{load_scene, validate_scene};
use serde_json::{Value, json};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
usage: kilnlight-studio [--json] <command> [options]

commands:
  blueprint validate --in <bp.json>
  blueprint schema
  blueprint new --template greenhouse|clocktower|tavern|shrine|alley|blank|dusk-coast --seed <u64> --prompt <text> --out <bp.json>
  blueprint patch --in <bp.json> --patch <ops.json> --out <bp.json> [--critic]
  build --blueprint <bp.json> --out <dir> [--assets <dir>] [--force]
  quantize --in <png> --blueprint <bp.json> --layer <id> --out <png> [--report <json>] [--grid k] [--no-clean]
  quantize --in <png> --palette <gpl|hex|json> --size WxH --out <png> [--outline]
  run --blueprint <bp.json> --out <dir> [--assets <dir>] --stage preview|export|all
  animate --blueprint <bp.json> --motion <motion.json> --out <dir> [--assets <dir>]   (a seamless loop: loop.gif, a sprite sheet and frame hashes)
  next --scene <s.json> [--assets <dir>]   (the one thing to do now in the scene's work folder, or DONE)
  scene plan --scene <s.json> [--base <bp.json>] --out <bp.json> [--assets <dir>]   (--base may be left out when the scene has a look)
  scene sheet --scene <s.json> --blueprint <bp.json> --out <png>
  scene sheet --scene <s.json> --item <id> --out <png>   (one element with its problems; needs a look, no blueprint)
  scene check --scene <s.json> --blueprint <bp.json> [--assets <dir>]
  scene plan-check --layout <layout-plan.json> --scale <scale-table.json>   (faults of the layout, before drawing)
  scene repair --scene <s.json> [--assets <dir>] [--apply]   (applies the exact fixes of a failed check, lists the rest)
  scene validate --scene <s.json> [--item <id>]   (every fault of the scene and element files at once, no drawing)
  scene schema
  scene bodies   (every body plan with its joints, part ids, ramps and variants)
  critic gate --project <dir> --blueprint <bp.json> --report <critic-report.json> --state <state.json> [--snapshots <dir>]
  critic repair --project <dir>
  critic diff --a <snapshot-dir> --b <snapshot-dir>
  critic restore --snapshots <dir> --iter N --project <dir> --blueprint <bp.json>
  eval calibrate --in <calibration.json>   (can a model judge stand in for the owner's scores)

--json prints one JSON object on stdout; `<command> --help` shows one command with an example.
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
            ExitCode::from(
                if errors.iter().any(|e| {
                    ["E_BP_", "E_SCENE_", "E_ELEMENT_", "E_MOTION"]
                        .iter()
                        .any(|p| e.code.starts_with(p))
                }) {
                    3
                } else if errors
                    .iter()
                    .any(|e| ["E_CRITIC_REPORT", "E_EVAL_INPUT", "E_CLI_USAGE"].contains(&e.code))
                {
                    2
                } else {
                    1
                },
            )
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
    if args.iter().any(|a| a == "--help" || a == "-h") {
        if let Some(help) = command_help(args) {
            return Ok(json!({"ok": true, "usage": help}));
        }
    }
    match args[0].as_str() {
        "blueprint" => blueprint(&args[1..]),
        "build" => build(&args[1..]),
        "quantize" => quantize_cmd(&args[1..]),
        "run" => run_cmd(&args[1..]),
        "animate" => {
            let bp = parse_and_validate(&read(need(args, "--blueprint")?)?).map_err(Fail::Studio)?;
            let motion = read(need(args, "--motion")?)?;
            let assets = flag(args, "--assets").map(Path::new);
            animate(&bp, &motion, assets, Path::new(need(args, "--out")?)).map_err(Fail::Studio)
        }
        "critic" => critic_cmd(&args[1..]),
        "scene" => scene_cmd(&args[1..]),
        "eval" => match args.get(1).map(String::as_str) {
            Some("calibrate") => {
                kilnlight_studio::eval_calibrate::calibrate_file(Path::new(need(args, "--in")?))
                    .map_err(|e| Fail::Studio(vec![e]))
            }
            _ => Err(Fail::Usage("eval needs calibrate".into())),
        },
        "next" => {
            let tool = env::args()
                .next()
                .unwrap_or_else(|| "kilnlight-studio".into());
            Ok(next::next(
                Path::new(need(args, "--scene")?),
                flag(args, "--assets").map(Path::new),
                &tool,
            ))
        }
        other => Err(Fail::Usage(format!("unknown command {other:?}"))),
    }
}

/// Two-line examples for `<command> --help`.
const EXAMPLES: &[(&str, &str)] = &[
    (
        "blueprint validate",
        "kilnlight-studio blueprint validate --in bp.json\nkilnlight-studio --json blueprint validate --in bp.json",
    ),
    (
        "blueprint schema",
        "kilnlight-studio blueprint schema\nkilnlight-studio --json blueprint schema > blueprint.schema.json",
    ),
    (
        "blueprint new",
        "kilnlight-studio blueprint new --template blank --seed 1 --prompt \"a pond\" --out bp.json\nkilnlight-studio blueprint validate --in bp.json",
    ),
    (
        "blueprint patch",
        "kilnlight-studio blueprint patch --in bp.json --patch ops.json --out next.json\nkilnlight-studio blueprint validate --in next.json",
    ),
    (
        "build",
        "kilnlight-studio build --blueprint bp.json --out out/project\nkilnlight lint --project out/project",
    ),
    (
        "quantize",
        "kilnlight-studio quantize --in art.png --palette p.gpl --size 320x180 --out art-q.png\nkilnlight-studio quantize --in art.png --blueprint bp.json --layer hero --out hero.png",
    ),
    (
        "run",
        "kilnlight-studio run --blueprint bp.json --out out --stage preview\nkilnlight-studio run --blueprint bp.json --out out --stage export",
    ),
    (
        "animate",
        "kilnlight-studio animate --blueprint bp.json --motion motion.json --out loop\nkilnlight-studio --json animate --blueprint bp.json --motion motion.json --out loop",
    ),
    (
        "next",
        "kilnlight-studio next --scene scene.json\nkilnlight-studio --json next --scene work/scene.json",
    ),
    (
        "scene plan",
        "kilnlight-studio scene plan --scene scene.json --out bp.json\nkilnlight-studio scene check --scene scene.json --blueprint bp.json",
    ),
    (
        "scene sheet",
        "kilnlight-studio scene sheet --scene scene.json --item crate --out crate.png\nkilnlight-studio scene sheet --scene scene.json --blueprint bp.json --out sheet.png",
    ),
    (
        "scene check",
        "kilnlight-studio scene check --scene scene.json --blueprint bp.json\nkilnlight-studio --json scene check --scene scene.json --blueprint bp.json",
    ),
    (
        "scene plan-check",
        "kilnlight-studio scene plan-check --layout layout-plan.json --scale scale-table.json\nkilnlight-studio --json scene plan-check --layout layout-plan.json --scale scale-table.json",
    ),
    (
        "scene repair",
        "kilnlight-studio scene repair --scene scene.json\nkilnlight-studio scene repair --scene scene.json --apply",
    ),
    (
        "scene validate",
        "kilnlight-studio scene validate --scene scene.json\nkilnlight-studio scene validate --scene scene.json --item crate",
    ),
    (
        "scene schema",
        "kilnlight-studio scene schema\nkilnlight-studio --json scene schema > scene.schema.json",
    ),
    (
        "scene bodies",
        "kilnlight-studio scene bodies\nkilnlight-studio --json scene bodies",
    ),
    (
        "critic gate",
        "kilnlight-studio critic gate --project out/project --blueprint bp.json --report critic-report.json --state state.json\nkilnlight-studio critic restore --snapshots snapshots --iter 1 --project out/project --blueprint bp.json",
    ),
    (
        "critic repair",
        "kilnlight-studio critic repair --project out/project\nkilnlight lint --project out/project",
    ),
    (
        "critic diff",
        "kilnlight-studio critic diff --a snapshots/iter_1 --b snapshots/iter_2\nkilnlight-studio --json critic diff --a snapshots/iter_1 --b snapshots/iter_2",
    ),
    (
        "critic restore",
        "kilnlight-studio critic restore --snapshots snapshots --iter 1 --project out/project --blueprint bp.json\nkilnlight-studio run --blueprint bp.json --out out --stage preview",
    ),
    (
        "eval calibrate",
        "kilnlight-studio eval calibrate --in calibration.json\nkilnlight-studio --json eval calibrate --in calibration.json",
    ),
];

/// The usage lines and examples of the command in `args`; a group such as `scene` lists all of its commands.
fn command_help(args: &[String]) -> Option<String> {
    let words: Vec<&str> = args
        .iter()
        .take_while(|a| !a.starts_with('-'))
        .map(String::as_str)
        .take(2)
        .collect();
    let named = |line: &str, words: &[&str]| {
        line.split_whitespace()
            .take(words.len())
            .eq(words.iter().copied())
    };
    let words = if EXAMPLES.iter().any(|(c, _)| named(c, &words)) {
        &words[..]
    } else {
        &words[..words.len().min(1)]
    };
    let usage: Vec<&str> = USAGE
        .lines()
        .filter(|l| !words.is_empty() && named(l, words))
        .collect();
    let examples: Vec<&str> = EXAMPLES
        .iter()
        .filter(|(c, _)| named(c, words))
        .flat_map(|(_, e)| e.lines())
        .collect();
    (!usage.is_empty()).then(|| {
        format!(
            "usage:\n{}\nexample:\n  {}",
            usage.join("\n"),
            examples.join("\n  ")
        )
    })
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
    let (digest, warnings) = build_project_warnings(&bp, assets, Path::new(out), force)
        .map_err(|e| Fail::Studio(vec![e]))?;
    for w in &warnings {
        eprintln!("warning: {w}");
    }
    Ok(json!({
        "ok": true,
        "command": "build",
        "output": out,
        "layers": bp.layers.len(),
        "digest": digest_hex(&digest),
        "warnings": warnings
    }))
}

fn quantize_cmd(args: &[String]) -> Result<Value, Fail> {
    let input = need(args, "--in")?;
    let out = need(args, "--out")?;
    let bytes = read(input)?;
    let img = decode_png(&bytes).map_err(|e| {
        Fail::Studio(vec![StudioError::new(
            "E_QUANTIZE",
            "",
            e.to_string(),
            " --in must be a PNG",
        )])
    })?;
    let grid = flag(args, "--grid")
        .map(|s| {
            s.parse::<u32>()
                .map_err(|_| Fail::Usage("--grid must be a whole number".into()))
        })
        .transpose()?;
    let clean = !args.iter().any(|a| a == "--no-clean");
    let (palette, ramp, target, outline) = if let Some(bp_path) = flag(args, "--blueprint") {
        let bp = parse_and_validate(&read(bp_path)?).map_err(Fail::Studio)?;
        let id = need(args, "--layer")?;
        let layer = bp
            .layers
            .iter()
            .find(|l| l.id == id)
            .ok_or_else(|| Fail::Usage(format!("no layer {id:?}")))?;
        let Source::Raster { bbox, outline, .. } = &layer.source else {
            return Err(Fail::Usage(format!("layer {id:?} is not a raster source")));
        };
        let palette = Palette::new(bp.palette.colors.clone()).map_err(|e| {
            Fail::Studio(vec![StudioError::new(
                "E_BP_LIMIT",
                "",
                e.to_string(),
                "fix the blueprint palette",
            )])
        })?;
        (palette, None, [bbox[2], bbox[3]], *outline)
    } else {
        let pal_path = need(args, "--palette")?;
        let size = need(args, "--size")?;
        let (w, h) = parse_size(size)?;
        let text = String::from_utf8(read(pal_path)?).map_err(|_| {
            Fail::Studio(vec![StudioError::new(
                "E_QUANTIZE",
                "",
                "palette file is not UTF-8",
                "use a gpl, hex or json palette",
            )])
        })?;
        let format = PaletteFormat::from_path(Path::new(pal_path)).map_err(|e| {
            Fail::Studio(vec![StudioError::new(
                "E_QUANTIZE",
                "",
                e.to_string(),
                "palette path must end in .gpl, .hex or .json",
            )])
        })?;
        let palette = parse_palette(&text, format).map_err(|e| {
            Fail::Studio(vec![StudioError::new(
                "E_QUANTIZE",
                "",
                e.to_string(),
                "fix the palette file",
            )])
        })?;
        (palette, None, [w, h], args.iter().any(|a| a == "--outline"))
    };
    let (pixels, report) = quantize(
        &img,
        &palette,
        ramp,
        &Options {
            target,
            grid,
            outline,
            clean,
            min_island: 4,
            snap: SnapMode::Oklab,
        },
    )
    .map_err(|e| Fail::Studio(vec![e]))?;
    fs::write(
        out,
        encode_png(&pixels).map_err(|e| {
            Fail::Studio(vec![StudioError::new(
                "E_QUANTIZE",
                "",
                e.to_string(),
                "could not encode the output PNG",
            )])
        })?,
    )
    .map_err(|e| Fail::Studio(vec![io_err(e)]))?;
    if let Some(path) = flag(args, "--report") {
        fs::write(path, report_json(&report)).map_err(|e| Fail::Studio(vec![io_err(e)]))?;
    }
    Ok(json!({
        "ok": true,
        "command": "quantize",
        "output": out,
        "report": report
    }))
}

fn run_cmd(args: &[String]) -> Result<Value, Fail> {
    let blueprint = need(args, "--blueprint")?;
    let out = need(args, "--out")?;
    let stage = Stage::parse(need(args, "--stage")?).map_err(|e| Fail::Usage(e.message))?;
    let assets = flag(args, "--assets").map(Path::new);
    run_studio(&RunOptions {
        blueprint: Path::new(blueprint),
        out: Path::new(out),
        assets,
        stage,
    })
    .map_err(|e| Fail::Studio(vec![e]))
}

fn critic_cmd(args: &[String]) -> Result<Value, Fail> {
    let Some(cmd) = args.first().map(String::as_str) else {
        return Err(Fail::Usage(
            "critic needs gate, repair, diff or restore".into(),
        ));
    };
    match cmd {
        "gate" => {
            let project = need(args, "--project")?;
            let blueprint = need(args, "--blueprint")?;
            let report = need(args, "--report")?;
            let state = need(args, "--state")?;
            let snapshots = flag(args, "--snapshots")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    Path::new(state)
                        .parent()
                        .unwrap_or(Path::new("."))
                        .join("snapshots")
                });
            let value = gate(
                Path::new(project),
                Path::new(blueprint),
                Path::new(report),
                Path::new(state),
                &snapshots,
            )
            .map_err(|e| Fail::Studio(vec![e]))?;
            next::note_gate(Path::new(state), Path::new(project), &value)
                .map_err(|e| Fail::Studio(vec![e]))?;
            Ok(value)
        }
        "repair" => {
            repair_project(Path::new(need(args, "--project")?)).map_err(|e| Fail::Studio(vec![e]))
        }
        "diff" => diff_snapshots(Path::new(need(args, "--a")?), Path::new(need(args, "--b")?))
            .map_err(|e| Fail::Studio(vec![e])),
        "restore" => {
            let iter: u8 = need(args, "--iter")?
                .parse()
                .map_err(|_| Fail::Usage("--iter must be a whole number".into()))?;
            restore(
                Path::new(need(args, "--snapshots")?),
                iter,
                Path::new(need(args, "--project")?),
                Path::new(need(args, "--blueprint")?),
            )
            .map_err(|e| Fail::Studio(vec![e]))
        }
        other => Err(Fail::Usage(format!("unknown critic command {other:?}"))),
    }
}

fn scene_cmd(args: &[String]) -> Result<Value, Fail> {
    let Some(cmd) = args.first().map(String::as_str) else {
        return Err(Fail::Usage(
            "scene needs plan, sheet, check, plan-check, repair, validate, bodies or schema".into(),
        ));
    };
    match cmd {
        "repair" => {
            let path = Path::new(need(args, "--scene")?);
            let assets = flag(args, "--assets").map(Path::new);
            let apply = args.iter().any(|a| a == "--apply");
            kilnlight_studio::repair_scene::repair(path, assets, apply).map_err(Fail::Studio)
        }
        "plan-check" => {
            let layout = Path::new(need(args, "--layout")?);
            let scale = Path::new(need(args, "--scale")?);
            kilnlight_studio::plan_check::check_files(layout, scale).map_err(Fail::Studio)
        }
        "plan" => {
            let spec = scene(args, None)?;
            let base = match (flag(args, "--base"), &spec.look) {
                (Some(path), _) => parse_and_validate(&read(path)?).map_err(Fail::Studio)?,
                (None, Some(look)) => {
                    look.palette("scene-look").map_err(Fail::Studio)?;
                    base_from_look(&spec).expect("the look was just checked")
                }
                (None, None) => {
                    return Err(Fail::Usage(
                        "scene plan needs --base when the scene has no look".into(),
                    ));
                }
            };
            let out = need(args, "--out")?;
            let assets = flag(args, "--assets").map(Path::new);
            let next = plan_scene(&spec, &base, assets).map_err(Fail::Studio)?;
            fs::write(out, pretty(&next)).map_err(|e| Fail::Studio(vec![io_err(e)]))?;
            Ok(json!({
                "ok": true,
                "passed": true,
                "command": "scene plan",
                "output": out,
                "layers": next.layers.len()
            }))
        }
        "check" => {
            let spec = scene(args, None)?;
            let file = need(args, "--blueprint")?;
            let bp = parse_and_validate(&read(file)?).map_err(Fail::Studio)?;
            let assets = flag(args, "--assets").map(Path::new);
            let report = check_scene(&spec, &bp, assets).map_err(Fail::Studio)?;
            next::note_check(
                Path::new(need(args, "--scene")?),
                Path::new(file),
                &bp,
                &report,
            )
            .map_err(|e| Fail::Studio(vec![e]))?;
            Ok(report)
        }
        "sheet" => {
            if let Some(id) = flag(args, "--item") {
                let path = Path::new(need(args, "--scene")?);
                let element = next::element_hash(path, id);
                let spec = scene(args, Some(id))?;
                let out = need(args, "--out")?;
                let (sheet, row) = check_item(&spec).map_err(Fail::Studio)?;
                write_png(out, &sheet)?;
                next::note_sheet(path, id, element, Path::new(out))
                    .map_err(|e| Fail::Studio(vec![e]))?;
                let mut value = json!({
                    "ok": true,
                    "passed": row["status"] == "ok",
                    "command": "scene sheet",
                    "output": out,
                    "id": id,
                    "status": row["status"],
                    "problems": row["problems"]
                });
                // Canvas pixels of hands, feet and aimed tools.
                if !row["ends"].is_null() {
                    value["ends"] = row["ends"].clone();
                }
                return Ok(value);
            }
            let spec = scene(args, None)?;
            let bp =
                parse_and_validate(&read(need(args, "--blueprint")?)?).map_err(Fail::Studio)?;
            let out = need(args, "--out")?;
            let sheet = element_sheet(&spec, &bp).map_err(|e| Fail::Studio(vec![e]))?;
            write_png(out, &sheet)?;
            Ok(json!({"ok": true, "command": "scene sheet", "output": out}))
        }
        "validate" => {
            let path = Path::new(need(args, "--scene")?);
            let faults = validate_scene(path, flag(args, "--item")).map_err(|e| match e.code {
                "E_CLI_USAGE" => Fail::Usage(e.message),
                _ => Fail::Studio(vec![e]),
            })?;
            Ok(
                json!({"ok": true, "passed": faults.is_empty(), "command": "scene validate", "faults": faults}),
            )
        }
        "bodies" => Ok(kilnlight_studio::rig::catalog()),
        "schema" => Ok(json!({
            "ok": true,
            "command": "scene schema",
            "schema": schemars::schema_for!(kilnlight_studio::scene::SceneSpec)
        })),
        other => Err(Fail::Usage(format!("unknown scene command {other:?}"))),
    }
}

/// The scene spec with its element files merged in. With `item`, only that item and its file are read.
fn scene(args: &[String], item: Option<&str>) -> Result<SceneSpec, Fail> {
    load_scene(Path::new(need(args, "--scene")?), item).map_err(|errors| match errors.first() {
        Some(e) if e.code == "E_CLI_USAGE" => Fail::Usage(e.message.clone()),
        _ => Fail::Studio(errors),
    })
}

fn write_png(out: &str, image: &kilnlight_core::pixels::PixelBuffer) -> Result<(), Fail> {
    let png = encode_png(image).map_err(|e| {
        Fail::Studio(vec![StudioError::new(
            "E_BUILD_IO",
            "",
            e.to_string(),
            "use fewer items",
        )])
    })?;
    fs::write(out, png).map_err(|e| Fail::Studio(vec![io_err(e)]))
}

fn parse_size(s: &str) -> Result<(u32, u32), Fail> {
    let (w, h) = s
        .split_once('x')
        .ok_or_else(|| Fail::Usage("--size must be WxH".into()))?;
    let w = w
        .parse()
        .map_err(|_| Fail::Usage("--size width must be a whole number".into()))?;
    let h = h
        .parse()
        .map_err(|_| Fail::Usage("--size height must be a whole number".into()))?;
    Ok((w, h))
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
        "dusk-coast" => include_str!("../../../studio/scenes/pirate-cove.base.blueprint.json"),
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

fn next_line(v: &Value) -> String {
    v["next"]
        .as_str()
        .map_or_else(String::new, |n| format!("\nnext: {n}"))
}

fn text(v: &Value) -> String {
    if let Some(usage) = v["usage"].as_str() {
        return usage.into();
    }
    if v["command"] == "next" {
        return next::text(v);
    }
    if let Some(faults) = v["faults"].as_array() {
        let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let rows = faults.iter().enumerate().map(|(i, f)| {
            let allowed = f["allowed"]
                .as_str()
                .map_or_else(String::new, |a| format!("\n   allowed: {a}"));
            format!(
                "\n{}. {} {}: {}{allowed}\n   fix: {}",
                i + 1,
                s(&f["file"]),
                s(&f["path"]),
                s(&f["message"]),
                s(&f["fix"])
            )
        });
        return format!(
            "passed: {}\n{} faults{}",
            faults.is_empty(),
            faults.len(),
            rows.collect::<String>()
        );
    }
    // A scene check with problems reads better as a list; `--json` gives the whole report.
    if let (Some(summary), Some(problems)) = (v["summary"].as_str(), v["problems"].as_array()) {
        let listed = v["command"] == "scene check" || v["command"] == "scene plan-check";
        if listed && !problems.is_empty() {
            let rows = problems.iter().enumerate().map(|(i, p)| {
                let warning = if p["severity"] == "warning" {
                    ", warning"
                } else {
                    ""
                };
                format!(
                    "\n{}. [{}{warning}] {}: {}",
                    i + 1,
                    p["check"].as_str().unwrap_or_default(),
                    p["item"].as_str().unwrap_or_default(),
                    p["message"].as_str().unwrap_or_default()
                )
            });
            return format!(
                "passed: {}\n{summary}{}{}",
                v["passed"] == true,
                rows.collect::<String>(),
                next_line(v)
            );
        }
    }
    format!("{v}{}", next_line(v))
}
