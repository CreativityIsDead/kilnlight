use kilnlight_cli::USAGE as KILN_USAGE;
use kilnlight_studio::research::{PLANS, Research, load_elements};
use kilnlight_studio::scene::{Trait, base_from_look, check_item, check_scene, parse_scene, plan_scene};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn studio_usage() -> String {
    fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/main.rs")).unwrap()
}

fn markdown_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    let agents = root().join("studio/agents");
    for e in fs::read_dir(&agents).unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|s| s.to_str()) == Some("md") {
            files.push(p);
        }
    }
    let skills = root().join("studio/skills");
    for e in fs::read_dir(&skills).unwrap() {
        let dir = e.unwrap().path();
        let skill = dir.join("SKILL.md");
        if skill.is_file() {
            files.push(skill);
        }
    }
    files.sort();
    files
}

fn frontmatter(text: &str) -> &str {
    let rest = text.strip_prefix("---\n").expect("frontmatter");
    rest.split("\n---\n").next().unwrap()
}

fn backticks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('`') {
        rest = &rest[start + 1..];
        if let Some(end) = rest.find('`') {
            out.push(rest[..end].to_string());
            rest = &rest[end + 1..];
        } else {
            break;
        }
    }
    out
}

fn kiln_cmd_ok(cmd: &str) -> bool {
    KILN_USAGE.lines().any(|line| {
        let t = line.trim_start();
        t == cmd || t.starts_with(&format!("{cmd} ")) || t.starts_with(&format!("{cmd}\t"))
    })
}

#[test]
fn agent_and_skills_name_real_commands() {
    let usage = studio_usage();
    let mcp = fs::read_to_string(root().join("crates/mcp/src/tools.rs")).unwrap();
    for path in markdown_files() {
        let text = fs::read_to_string(&path).unwrap();
        let fm = frontmatter(&text);
        assert!(fm.contains("name:"), "{} missing name", path.display());
        assert!(
            fm.contains("description:"),
            "{} missing description",
            path.display()
        );
        for token in backticks(&text) {
            if let Some(rest) = token.strip_prefix("kilnlight-studio ") {
                let sub = rest.split_whitespace().next().unwrap_or("");
                assert!(
                    usage.contains(&format!("  {sub} ")) || usage.contains(&format!("  {sub}\n")),
                    "{} names unknown studio command {sub}",
                    path.display()
                );
            } else if let Some(rest) = token.strip_prefix("kilnlight ") {
                let cmd = rest.split_whitespace().next().unwrap_or("");
                assert!(
                    kiln_cmd_ok(cmd),
                    "{} names unknown kilnlight command {cmd}",
                    path.display()
                );
            } else if let Some(tool) = token.strip_prefix("mcp:") {
                assert!(
                    mcp.contains(&format!("async fn {tool}("))
                        || mcp.contains(&format!("async fn {tool} ")),
                    "{} names unknown MCP tool {tool}",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn agent_lists_every_skill_dir() {
    let agent = fs::read_to_string(root().join("studio/agents/creative-director.md")).unwrap();
    let skills = root().join("studio/skills");
    for e in fs::read_dir(&skills).unwrap() {
        let name = e.unwrap().file_name();
        let name = name.to_string_lossy();
        assert!(
            agent.contains(name.as_ref()),
            "agent file does not mention skill {name}"
        );
    }
}

#[test]
fn skill_dirs_match_plan() {
    let expected = [
        "art-critic",
        "cinematic-relight",
        "element-artist",
        "hybrid-quantizer",
        "procedural-builder",
        "scene-blueprint",
    ];
    let mut got: Vec<String> = fs::read_dir(root().join("studio/skills"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    got.sort();
    assert_eq!(got, expected);
}

/// The `json` code blocks of a markdown file under the repo root.
fn json_blocks(path: &str) -> Vec<String> {
    let text = fs::read_to_string(root().join(path)).unwrap();
    text.split("```json\n").skip(1).map(|b| b.split("```").next().unwrap().to_string()).collect()
}

/// The scene-blueprint skill: its worked `scene.json` and element files, written to disk as they stand.
#[test]
fn the_worked_example_passes_as_written() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("skill-example");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("elements")).unwrap();
    let blocks = json_blocks("studio/skills/scene-blueprint/SKILL.md");
    for (name, block) in ["scene.json", "elements/lantern.json", "elements/snail.json"].into_iter().zip(&blocks[1..]) {
        fs::write(dir.join(name), block).unwrap();
    }
    let mut spec = parse_scene(blocks[1].as_bytes()).unwrap();
    load_elements(&mut spec, &dir).unwrap();
    for id in ["lantern", "snail"] {
        let mut one = spec.clone();
        one.items.retain(|i| i.id == id);
        let (_, row) = check_item(&one).unwrap();
        assert_eq!(row["status"], "ok", "{row}");
    }
    let bp = plan_scene(&spec, &base_from_look(&spec).unwrap(), None).unwrap();
    let report = check_scene(&spec, &bp, None).unwrap();
    assert_eq!(report["passed"], true, "{report}");
}

/// The researcher's example file is valid research, and the skill's posed arm stays attached to the biped.
#[test]
fn the_agent_examples_fit_the_formats() {
    let research: Value = serde_json::from_str(&json_blocks("studio/agents/researcher.md")[0]).unwrap();
    serde_json::from_value::<Research>(research["research"].clone()).unwrap();
    serde_json::from_value::<Vec<Trait>>(research["traits"].clone()).unwrap();

    let arm: Vec<Value> = serde_json::from_str(&json_blocks("studio/skills/element-artist/SKILL.md")[0]).unwrap();
    let plan = PLANS.iter().find(|(n, _)| *n == "biped").unwrap().1;
    let mut element: Value = serde_json::from_str(plan).unwrap();
    for part in element["source"]["parts"].as_array_mut().unwrap() {
        if let Some(new) = arm.iter().find(|a| a["id"] == part["id"]) {
            *part = new.clone();
        }
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("skill-arm");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("elements")).unwrap();
    fs::write(dir.join("elements/a.json"), element.to_string()).unwrap();
    let scene = r##"{"schema": 1, "title": "t", "brief": "a person", "beat": "b",
        "look": {"canvas": [320, 180], "light": "#ffffff", "shade": "#101030", "materials": {
            "main": {"colors": ["#3f7f8f"]}, "accent": {"colors": ["#d89040"]},
            "dark": {"colors": ["#403050"]}, "skin": {"colors": ["#d8a070"]}}},
        "items": [{"id": "a", "subject": "person", "role": "character", "plane": "mid_props", "at": [160, 170], "h": 100, "real_cm": 170, "on": "air"}]}"##;
    let mut spec = parse_scene(scene.as_bytes()).unwrap();
    load_elements(&mut spec, &dir).unwrap();
    let (_, row) = check_item(&spec).unwrap();
    let floating = row["problems"].as_array().unwrap().iter().any(|p| p["check"] == "floating");
    assert!(!floating, "{row}");
}
