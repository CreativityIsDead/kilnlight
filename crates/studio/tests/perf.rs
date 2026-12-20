use kilnlight_studio::build::build_document;
use kilnlight_studio::validate::parse_and_validate;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

fn load(name: &str) -> kilnlight_studio::blueprint::Blueprint {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(format!("studio/blueprints/{name}.blueprint.json"));
    parse_and_validate(&fs::read(path).unwrap()).unwrap()
}

#[test]
#[ignore]
fn golden_scenes_build_under_three_seconds() {
    let start = Instant::now();
    build_document(&load("victorian-greenhouse"), None).unwrap();
    build_document(&load("clocktower-interior"), None).unwrap();
    assert!(start.elapsed().as_secs_f64() < 3.0);
}
