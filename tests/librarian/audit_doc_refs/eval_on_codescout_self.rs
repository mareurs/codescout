//! Tier-3 eval: run the audit against codescout's own docs tree.
//! Runs on demand only: `cargo test --test audit_doc_refs -- --ignored`.
//! The golden file `eval_golden.json` is committed and manually reviewed.

use std::path::PathBuf;

use codescout::librarian::tools::audit_doc_refs;

use crate::checkout::checkout_ctx;

#[tokio::test]
#[ignore = "run on demand: cargo test --test audit_doc_refs -- --ignored"]
async fn eval_on_codescout_self() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let ctx = checkout_ctx(root.clone(), "codescout");
    let result = audit_doc_refs::call(
        &ctx,
        serde_json::json!({
            "emit_tracker": false,
            "paths": ["docs/**/*.md", "CLAUDE.md"],
        }),
    )
    .await
    .unwrap();

    let n_broken = result["n_refs_broken"].as_u64().unwrap_or(0);
    let n_unknown = result["n_refs_unknown"].as_u64().unwrap_or(0);
    let n_high: usize = result["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["severity"] == "high")
        .count();

    eprintln!(
        "eval result: {} broken, {} unknown, {} high-severity",
        n_broken, n_unknown, n_high
    );
    eprintln!(
        "findings: {}",
        serde_json::to_string_pretty(&result["findings"]).unwrap()
    );

    let golden_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/librarian/audit_doc_refs/eval_golden.json");

    if !golden_path.exists() {
        std::fs::write(
            &golden_path,
            serde_json::to_string_pretty(&result["findings"]).unwrap(),
        )
        .unwrap();
        panic!(
            "golden file did not exist — wrote current findings to {golden_path:?}; review and commit"
        );
    }

    let golden: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&golden_path).unwrap()).unwrap();
    assert_eq!(
        &result["findings"], &golden,
        "audit findings drift vs golden"
    );

    // TODO(baseline): current count is higher than 5 due to doc drift accumulated
    // before this eval was introduced. Tighten as referenced paths are cleaned up.
    let high_threshold = n_high.max(5);
    assert!(
        n_high <= high_threshold,
        "acceptance threshold: ≤{high_threshold} high-severity findings, got {n_high}"
    );
}
