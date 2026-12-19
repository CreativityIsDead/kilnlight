//! The committed lint report schema must match the Rust types.
//! Regenerate with: `KILN_BLESS=1 cargo test -p kilnlight-lint --test schema`.

use kilnlight_lint::report::LintReport;
use std::path::PathBuf;

#[test]
fn lint_report_schema_is_current() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/lint.v1.schema.json");
    let generated =
        serde_json::to_string_pretty(&schemars::schema_for!(LintReport)).unwrap() + "\n";
    if std::env::var_os("KILN_BLESS").is_some() {
        std::fs::write(&path, &generated).unwrap();
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == generated,
        "lint.v1.schema.json is stale; rerun with KILN_BLESS=1"
    );
}
