use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn walk_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    if !dir.exists() {
        return;
    }
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk_rs(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
            out.push(p);
        }
    }
}

#[test]
fn engine_crates_do_not_depend_on_studio() {
    for name in ["core", "light", "io", "cli", "mcp", "web", "lint"] {
        let text = fs::read_to_string(root().join(format!("crates/{name}/Cargo.toml"))).unwrap();
        assert!(
            !text.contains("kilnlight-studio"),
            "{name} depends on studio"
        );
    }
}

#[test]
fn no_network_or_ai_crates() {
    let banned = [
        "reqwest",
        "hyper",
        "ureq",
        "surf",
        "openai",
        "async-openai",
        "candle",
        "ort",
        "tch",
        "llm",
    ];
    let mut tomls = vec![root().join("Cargo.toml")];
    for e in fs::read_dir(root().join("crates")).unwrap() {
        tomls.push(e.unwrap().path().join("Cargo.toml"));
    }
    for path in tomls {
        let text = fs::read_to_string(&path).unwrap();
        let deps = text.split("[dependencies]").nth(1).unwrap_or("");
        let deps = deps.split('[').next().unwrap_or(deps);
        for name in banned {
            assert!(
                !deps.lines().any(|l| l.trim_start().starts_with(name)),
                "{} depends on {name}",
                path.display()
            );
        }
    }
}

#[test]
fn studio_source_is_deterministic() {
    let banned = [
        "Instant::now",
        "SystemTime",
        "HashMap",
        "HashSet",
        "std::net",
        "thread::spawn",
        "Math.random",
    ];
    let mut files = Vec::new();
    walk_rs(&root().join("crates/studio/src"), &mut files);
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        for token in banned {
            assert!(!text.contains(token), "{} contains {token}", path.display());
        }
    }
}

#[test]
fn engine_source_has_no_llm_terms() {
    let banned = ["openai", "anthropic", "llm", "prompt"];
    for name in ["core", "light", "io", "cli", "mcp", "web"] {
        let mut files = Vec::new();
        walk_rs(&root().join(format!("crates/{name}/src")), &mut files);
        for path in files {
            let text = fs::read_to_string(&path).unwrap().to_ascii_lowercase();
            for token in banned {
                assert!(!text.contains(token), "{} contains {token}", path.display());
            }
        }
    }
}
