//! TimeMachine smoke integration test: a plain document that is reviewed reads `fresh` while its
//! text outside the event sections is the text the review saw, however many events follow the
//! review, and reads `stale` once that text changes.
//!
//! Mirrors the context-literal pattern used by the other out-of-crate integration tests
//! (`checkout_ctx` in `tests/librarian/audit_doc_refs/checkout.rs`), inlined here because
//! `TestToolContextBuilder` is `#[cfg(test)]` and therefore unreachable from `tests/`.
use std::sync::Arc;

use codescout::librarian::{
    tools::{create, event_create, get, ToolContext},
    workspace::{Root, WorkspaceConfig},
};
use serde_json::json;
use tempfile::TempDir;

/// A context with the one catalog root `r` at `tmp_root`.
fn ctx_over(
    tmp_root: std::path::PathBuf,
    current_project: Option<Arc<codescout::librarian::current_project::CurrentProject>>,
    umbrellas: Vec<codescout::librarian::workspace::Umbrella>,
) -> ToolContext {
    ToolContext {
        workspace: Arc::new(WorkspaceConfig {
            roots: vec![Root {
                name: "r".into(),
                path: tmp_root,
            }],
            ignore: vec![],
            rules: vec![],
            umbrellas,
        }),
        rules: Arc::new(vec![]),
        embedding: None,
        derived_vectors: None,
        current_project,
        // The four fields below postdate this file's last compilation (2026-05-16).
        // They are the out-of-crate construction seam: `TestToolContextBuilder` is
        // `#[cfg(test)]` and unreachable from `tests/`, so `ToolContext`'s fields are
        // `pub` precisely so this literal can exist. Same shape as `checkout_ctx` in
        // `tests/librarian/audit_doc_refs/checkout.rs`.
        lsp: codescout::lsp::MockLspProvider::with_client(codescout::lsp::MockLspClient::default()),
        // Resolved at the edge, never re-read mid-decision — passing the machine's real
        // env is correct here because this test writes only under its own TempDir.
        progress: None,
        tool_timeout_secs: codescout::config::project::DEFAULT_TOOL_TIMEOUT_SECS,
        write_lock_timeout_secs: codescout::config::project::DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
    }
}

/// Opt the checkout at `root` in to the derived index: a git repository whose committed root
/// `.gitignore` holds the derived catalog's line, with the files made so far committed. Returns a
/// session of that checkout, as production builds one (a current project): what `create`,
/// `event_create` and `link` need to write (E7c-1). Its workspace holds an umbrella with a member
/// that has no git repository.
fn opted_in_session(root: &std::path::Path) -> ToolContext {
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q"]);
    std::fs::write(root.join(".gitignore"), "/.codescout/derived.db*\n").unwrap();
    git(&["add", "-A"]);
    git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.com",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-q",
        "-m",
        "opt in",
    ]);
    ctx_over(
        root.to_path_buf(),
        Some(Arc::new(
            codescout::librarian::current_project::CurrentProject {
                abs_path: root.to_path_buf(),
                git_root: root.to_path_buf(),
                main_root: None,
                umbrella: Some("u".into()),
            },
        )),
        vec![codescout::librarian::workspace::Umbrella {
            name: "u".into(),
            members: vec![root.to_path_buf(), "/no-such-member-of-an-umbrella".into()],
        }],
    )
}

/// Create a document through `writer` (an opted-in session) and return its key, the name every
/// later call takes (H1).
async fn create_artifact(writer: &ToolContext, rel_path: &str, kind: &str, title: &str) -> String {
    let created = create::call(
        writer,
        json!({
            "repo": "r",
            "rel_path": rel_path,
            "kind": kind,
            "title": title,
            "body": "smoke test body"
        }),
    )
    .await
    .expect("artifact_create should succeed");
    created["key"]
        .as_str()
        .expect("a created document has a key")
        .to_string()
}

// A `note` after the review writes its text twin into the document, which moves the file's mtime
// past the review; the sleep makes that so on every run. The review recorded the text it saw, and
// the twin is no part of that text, so the document stays `fresh`. mutation: compare the file's
// mtime with the review (the rule before the fix) and this reads `stale`.
#[tokio::test]
async fn a_plain_document_stays_fresh_when_a_note_follows_its_review() {
    let tmp = TempDir::new().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let writer = opted_in_session(&root);
    let id = create_artifact(&writer, "plain.md", "spec", "Plain Spec").await;

    event_create::call(
        &writer,
        json!({"artifact_id": id, "kind": "reviewed", "payload": {}}),
    )
    .await
    .expect("reviewed event should succeed");
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    let note = event_create::call(
        &writer,
        json!({"artifact_id": id, "kind": "note", "payload": {"text": "after the review"}}),
    )
    .await
    .expect("note event should succeed");
    // The mechanism the comment above names: the note's text twin is written into the document.
    assert_eq!(note["text_twin"], json!("written"), "{note}");

    let got = get::call(&writer, json!({"id": id}))
        .await
        .expect("artifact_get should succeed");
    assert_eq!(got["freshness"].as_str().unwrap_or(""), "fresh", "{got}");
}

// mutation: judge by the digest of the whole file, or never compare it: an edit of the body after
// the review must read `stale` whatever the mtime says.
#[tokio::test]
async fn a_plain_document_reads_stale_when_its_body_changes_after_its_review() {
    let tmp = TempDir::new().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let writer = opted_in_session(&root);
    let id = create_artifact(&writer, "plain.md", "spec", "Plain Spec").await;

    event_create::call(
        &writer,
        json!({"artifact_id": id, "kind": "reviewed", "payload": {}}),
    )
    .await
    .expect("reviewed event should succeed");
    let fresh = get::call(&writer, json!({"id": id})).await.unwrap();
    assert_eq!(
        fresh["freshness"].as_str().unwrap_or(""),
        "fresh",
        "{fresh}"
    );

    let path = root.join("plain.md");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("smoke test body"), "{text}");
    std::fs::write(&path, text.replace("smoke test body", "a changed body")).unwrap();

    let got = get::call(&writer, json!({"id": id})).await.unwrap();
    assert_eq!(got["freshness"].as_str().unwrap_or(""), "stale", "{got}");
}
