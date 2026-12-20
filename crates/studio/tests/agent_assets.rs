use kilnlight_cli::USAGE as KILN_USAGE;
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
