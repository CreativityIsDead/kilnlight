//! The committed JSON Schemas in `schemas/` must match the Rust types.
//! Regenerate with: `KILN_BLESS=1 cargo test -p kilnlight-core --test schema`.

use kilnlight_core::{document::Document, ops::Op};
use std::path::PathBuf;

fn check(file: &str, schema: schemars::Schema) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas")
        .join(file);
    let generated = serde_json::to_string_pretty(&schema).unwrap() + "\n";
    if std::env::var_os("KILN_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &generated).unwrap();
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == generated,
        "{file} is stale; rerun with KILN_BLESS=1"
    );
}

#[test]
fn document_schema_is_current() {
    check("document.v1.schema.json", schemars::schema_for!(Document));
}

#[test]
fn op_schema_is_current() {
    check("op.v1.schema.json", schemars::schema_for!(Op));
}
