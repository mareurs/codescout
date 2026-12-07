//! A concept-shaped `grep` gets `search_by_description` hits attached behind
//! `[concept_search] enabled`. These tests hold the wiring in `Tool::call_content`: the switch is
//! read from the project the call resolves to, a failing search never alters the grep's blocks,
//! and the decision lands in the call's `CONCEPT_SINK`.
//!
//! docs/superpowers/specs/2026-12-07-concept-grep-search-design.md

use super::*;
use crate::agent::Agent;
use crate::concept_search::{Decision, Outcome};
use crate::lsp::LspManager;
use crate::tools::ToolContext;
use crate::usage::concept_rows::CONCEPT_SINK;

async fn ctx_for(active: &std::path::Path, pinned: Option<&std::path::Path>) -> ToolContext {
    ToolContext {
        agent: Agent::new(Some(active.to_path_buf())).await.unwrap(),
        lsp: LspManager::new_arc(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(
            crate::tools::guide_ledger::GuideLedger::mid_session(),
        )),
        workspace_override: pinned.map(std::path::Path::to_path_buf),
    }
}

/// A project with matching source lines; `switch` is the `[concept_search]` text (or none), and
/// the embedder port is closed so a search can only fail or find nothing.
fn project(switch: Option<bool>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(
        dir.path().join("src/a.rs"),
        "fn route() {}\nfn forward() {}\nfn resume() {}\nCREATE TABLE t;\n",
    )
    .unwrap();
    let mut toml = String::from(
        "[project]\nname = \"demo\"\n\n[embeddings]\nurl = \"http://127.0.0.1:9/v1\"\n",
    );
    if let Some(on) = switch {
        toml.push_str(&format!("\n[concept_search]\nenabled = {on}\n"));
    }
    std::fs::write(dir.path().join(".codescout/project.toml"), toml).unwrap();
    dir
}

/// The text of every block of a response.
fn texts(blocks: &[rmcp::model::Content]) -> Vec<String> {
    blocks
        .iter()
        .map(|b| serde_json::to_value(b).unwrap()["text"].to_string())
        .collect()
}

/// One `grep` call inside a sink scope: its blocks and the decision it recorded.
async fn grep_with_sink(
    ctx: &ToolContext,
    input: Value,
) -> (Vec<rmcp::model::Content>, Option<Decision>) {
    CONCEPT_SINK
        .scope(std::cell::RefCell::new(None), async {
            let out = Grep.call_content(input, ctx).await.unwrap();
            (out, CONCEPT_SINK.with(|s| s.borrow_mut().take()))
        })
        .await
}

#[tokio::test]
async fn a_concept_grep_whose_search_fails_keeps_its_blocks_and_records_the_failure() {
    let on = project(Some(true));
    let off = project(Some(false));
    let input = json!({ "pattern": "route|forward|resume" });
    let (blocks_on, decision) =
        grep_with_sink(&ctx_for(on.path(), None).await, input.clone()).await;
    let (blocks_off, _) = grep_with_sink(&ctx_for(off.path(), None).await, input).await;
    let d = decision.expect("a decision is recorded for a grep call");
    assert!(d.fired, "{d:?}");
    assert!(
        matches!(
            d.outcome,
            Outcome::SearchError | Outcome::NoHits | Outcome::Timeout
        ),
        "{d:?}"
    );
    assert_eq!(
        texts(&blocks_on),
        texts(&blocks_off),
        "the switch must not change a response with no hits to attach"
    );
}

#[tokio::test]
async fn a_literal_grep_records_not_concept() {
    let on = project(Some(true));
    let off = project(Some(false));
    let input = json!({ "pattern": "CREATE TABLE" });
    let (blocks_on, decision) =
        grep_with_sink(&ctx_for(on.path(), None).await, input.clone()).await;
    let (blocks_off, _) = grep_with_sink(&ctx_for(off.path(), None).await, input).await;
    assert_eq!(decision.unwrap().outcome, Outcome::NotConcept);
    assert_eq!(texts(&blocks_on), texts(&blocks_off));
}

#[tokio::test]
async fn the_switch_is_read_from_the_pinned_project() {
    let active = project(Some(false));
    let pinned = project(Some(true));
    let ctx = ctx_for(active.path(), Some(pinned.path())).await;
    let (_, decision) = grep_with_sink(&ctx, json!({ "pattern": "route|forward|resume" })).await;
    let d = decision.unwrap();
    assert!(d.fired, "{d:?}");
    assert_ne!(d.outcome, Outcome::Off, "the pin has the switch on: {d:?}");

    // And the other way round: a pinned project with the switch off wins over an active one on.
    let ctx = ctx_for(pinned.path(), Some(active.path())).await;
    let (_, decision) = grep_with_sink(&ctx, json!({ "pattern": "route|forward|resume" })).await;
    assert_eq!(decision.unwrap().outcome, Outcome::Off);
}

#[tokio::test]
async fn the_switch_defaults_to_off() {
    let dir = project(None);
    let ctx = ctx_for(dir.path(), None).await;
    let (_, decision) = grep_with_sink(&ctx, json!({ "pattern": "route|forward|resume" })).await;
    let d = decision.unwrap();
    assert!(d.fired, "{d:?}");
    assert_eq!(d.outcome, Outcome::Off);
}

#[test]
fn the_description_names_the_concept_block() {
    assert!(Grep.description().contains(
        "With [concept_search] enabled, a concept-shaped pattern also gets search_by_description hits in a second block."
    ));
}

/// The raw text of a block (`texts` quotes it as JSON).
fn raw(b: &rmcp::model::Content) -> String {
    serde_json::to_value(b).unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn an_attached_search_puts_its_block_right_after_the_untouched_primary_block() {
    use crate::concept_search::attach::CANNED_SEARCH;
    let on = project(Some(true));
    let off = project(Some(false));
    let input = json!({ "pattern": "route|forward|resume" });
    let canned = json!({ "results": [
        { "file_path": "src/elsewhere.rs", "start_line": 3, "end_line": 9, "score": 0.81 }
    ]});
    let ctx_on = ctx_for(on.path(), None).await;
    let (blocks_on, decision) = CANNED_SEARCH
        .scope(canned, grep_with_sink(&ctx_on, input.clone()))
        .await;
    let (blocks_off, _) = grep_with_sink(&ctx_for(off.path(), None).await, input).await;

    assert_eq!(
        blocks_on.len(),
        blocks_off.len() + 1,
        "{:?}",
        texts(&blocks_on)
    );
    assert_eq!(
        raw(&blocks_on[0]),
        raw(&blocks_off[0]),
        "primary byte-identical"
    );
    let second = raw(&blocks_on[1]);
    assert!(
        second.contains("search_by_description(\"route forward resume\")"),
        "{second}"
    );
    assert!(second.contains("src/elsewhere.rs:3-9"), "{second}");
    assert_eq!(
        blocks_on[2..].iter().map(raw).collect::<Vec<_>>(),
        blocks_off[1..].iter().map(raw).collect::<Vec<_>>(),
        "every later block is the switch-off one"
    );
    let d = decision.unwrap();
    assert_eq!(d.outcome, Outcome::Attached, "{d:?}");
    assert_eq!(d.attached_bytes, second.len());
}

#[tokio::test]
async fn a_pin_with_no_project_config_reads_the_switch_as_off_and_the_call_succeeds() {
    // The failed-read arm of the switch (`with_project_at` erroring after a successful grep)
    // cannot be reached from here: the grep resolves the same pin first and would fail itself.
    // The nearest reachable case is a pin with no `project.toml`, which gives the default.
    let active = project(Some(true));
    let bare = tempfile::tempdir().unwrap();
    std::fs::write(bare.path().join("a.rs"), "fn route() {}\nfn forward() {}\n").unwrap();
    let ctx = ctx_for(active.path(), Some(bare.path())).await;
    let (blocks, decision) =
        grep_with_sink(&ctx, json!({ "pattern": "route|forward|resume" })).await;
    assert!(!blocks.is_empty());
    assert_eq!(decision.unwrap().outcome, Outcome::Off);
}
