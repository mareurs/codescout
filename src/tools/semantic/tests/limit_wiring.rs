//! `semantic_search` applies the `limit` rules of `super::super::limit` itself.
//!
//! The unit tests in `limit.rs` prove `resolve_limit` right. They cannot see
//! whether `SemanticSearch::call` still calls it: removing that call leaves
//! every one of them green. These go through the tool.
//!
//! WHAT THIS DOES NOT COVER: the `limit_note` stamped on a response whose
//! limit was lowered. That response needs a populated retrieval stack, which
//! these tests do not have. A live `semantic_search(limit=1000)` against a
//! rebuilt binary is the observer for it.

use super::project_ctx;
use crate::tools::semantic::SemanticSearch;
use crate::tools::Tool;
use serde_json::json;

/// `limit=0` is refused by the tool before any search runs, naming the
/// parameter. Before the fix it reached the backend and came back as
/// `stack search failed: hybrid_query`.
#[tokio::test]
async fn a_zero_limit_is_refused_by_the_tool_before_any_search() {
    let (_dir, ctx) = project_ctx().await;

    let err = SemanticSearch
        .call(json!({"query": "runtime", "limit": 0}), &ctx)
        .await
        .expect_err("limit=0 must be refused");

    let said = err.to_string();
    assert!(said.contains("limit"), "got: {said}");
    assert!(said.contains("at least 1"), "got: {said}");
}
