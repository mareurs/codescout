//! `semantic_search` applies the `offset` rules of `super::super::offset` itself.
//!
//! The unit tests in `offset.rs` prove `resolve_offset` and `turn_to_page` right. They cannot
//! see whether `SemanticSearch::call` still calls them: removing the call leaves every one of
//! them green. These go through the tool.
//!
//! WHAT THIS DOES NOT COVER: that `call` drops the first `offset` hits of the ranking. That
//! needs a populated retrieval stack, which these tests do not have. A live
//! `semantic_search(limit=3, offset=3)` against a rebuilt binary, compared with `offset=0`, is
//! the observer for it.

use super::project_ctx;
use crate::tools::semantic::SemanticSearch;
use crate::tools::Tool;
use serde_json::json;

/// A window past the maximum is refused by the tool before any search runs. Before the fix
/// `offset` was never read, so the call went on to the search.
#[tokio::test]
async fn a_window_past_the_maximum_is_refused_by_the_tool_before_any_search() {
    let (_dir, ctx) = project_ctx().await;

    let err = SemanticSearch
        .call(
            json!({"query": "runtime", "limit": 100, "offset": 401}),
            &ctx,
        )
        .await
        .expect_err("offset + limit past the maximum must be refused");

    let said = err.to_string();
    assert!(said.contains("offset"), "got: {said}");
    assert!(said.contains("500"), "got: {said}");
}

/// A negative offset is refused by the tool, not read as `0`.
#[tokio::test]
async fn a_negative_offset_is_refused_by_the_tool_before_any_search() {
    let (_dir, ctx) = project_ctx().await;

    let err = SemanticSearch
        .call(json!({"query": "runtime", "offset": -1}), &ctx)
        .await
        .expect_err("a negative offset must be refused");

    let said = err.to_string();
    assert!(said.contains("non-negative integer"), "got: {said}");
}
