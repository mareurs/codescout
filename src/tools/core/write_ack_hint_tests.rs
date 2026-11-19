//! The hint of an outside-root `pending_ack` said "approve <dir> for this session", and the
//! description of `approve_write` said "for this session ... cleared on server restart". Both
//! promised more than the code keeps: `session_write_roots` is emptied by every activation of
//! the project, so a re-activation asks again. The text now names the real lifetime.
//!
//! Ledger entry A-104 of `albert-feedback`.

use super::*;
use crate::agent::Agent;
use crate::tools::Tool;
use serde_json::json;

async fn ctx() -> (tempfile::TempDir, crate::tools::ToolContext) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let ctx = crate::tools::ToolContext {
        agent: Agent::new(Some(dir.path().to_path_buf())).await.unwrap(),
        lsp: crate::lsp::LspManager::new_arc(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    (dir, ctx)
}

#[tokio::test]
async fn the_pending_ack_hint_names_the_lifetime_of_the_approval() {
    let (_dir, ctx) = ctx().await;
    let input = json!({ "path": "/var/ce_ack_test/plan.md", "content": "x" });
    let outcome = resolve_write_or_capture(&ctx, "create_file", &input, "/var/ce_ack_test/plan.md")
        .await
        .unwrap();
    let WriteOutcome::Pending(env) = outcome else {
        panic!("expected Pending");
    };
    let hint = env["hint"].as_str().expect("hint");
    assert!(
        !hint.contains("for this session"),
        "a re-activation clears the approval, so \"session\" overpromises: {hint}"
    );
    assert!(hint.contains("next activated"), "{hint}");
}

#[test]
fn the_approve_write_description_names_re_activation() {
    let description = crate::tools::approve_write::ApproveWrite.description();
    assert!(
        !description.contains("for this session"),
        "overpromises: {description}"
    );
    assert!(description.contains("activated"), "{description}");
}
