//! `schemas/export.v1.schema.json` must match the Rust types.
//! Regenerate with: `KILN_BLESS=1 cargo test -p kilnlight-io --test schema`.

use kilnlight_io::export::ExportManifest;
use std::path::PathBuf;

#[test]
fn export_schema_is_current() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/export.v1.schema.json");
    let generated =
        serde_json::to_string_pretty(&schemars::schema_for!(ExportManifest)).unwrap() + "\n";
    if std::env::var_os("KILN_BLESS").is_some() {
        std::fs::write(&path, &generated).unwrap();
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == generated,
        "export.v1.schema.json is stale; rerun with KILN_BLESS=1"
    );
}
