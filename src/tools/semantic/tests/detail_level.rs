//! `semantic_search` has no `detail_level`: the tool refuses the key by name.
//!
//! The schema used to declare `detail_level` and `call` never read it, so `detail_level="full"`
//! returned the default response and said nothing (class `accepted-parameter-silently-dropped`).
//! The default response already carries the whole chunk in `content`, so there is no second mode
//! to switch to.
//!
//! WHAT THIS DOES NOT COVER: that `call` reads each parameter *correctly*. The scan below proves
//! only that the name of every schema property appears somewhere in the code that serves it,
//! outside the schema itself. A read that ignores the value would pass it.

use super::project_ctx;
use crate::error::RecoverableError;
use crate::tools::semantic::SemanticSearch;
use crate::tools::Tool;
use serde_json::json;

/// The schema declares only parameters that `call` serves.
#[test]
fn the_schema_does_not_declare_detail_level() {
    let schema = SemanticSearch.input_schema();
    let props = schema["properties"].as_object().unwrap();
    assert!(
        !props.contains_key("detail_level"),
        "semantic_search has no compact mode, so its schema must not offer one"
    );
}

/// Any value of `detail_level` is refused before a search runs, and the refusal names the key.
#[tokio::test]
async fn detail_level_is_refused_by_name_before_any_search() {
    let (_dir, ctx) = project_ctx().await;

    for value in ["full", "exploring", ""] {
        let err = SemanticSearch
            .call(json!({"query": "runtime", "detail_level": value}), &ctx)
            .await
            .expect_err("detail_level must be refused");

        assert!(
            err.downcast_ref::<RecoverableError>().is_some(),
            "a refusal must be recoverable so sibling calls survive: {err}"
        );
        let said = err.to_string();
        assert!(said.contains("detail_level"), "got: {said}");
        assert!(said.contains("search_by_description"), "got: {said}");
    }
}

/// An explicit `null` means "not given", as it does for `offset`, so it is not refused.
#[tokio::test]
async fn a_null_detail_level_is_not_refused() {
    let (_dir, ctx) = project_ctx().await;

    let outcome = SemanticSearch
        .call(json!({"query": "runtime", "detail_level": null}), &ctx)
        .await;

    // The empty test project may fail for other reasons. It must not fail on this key.
    if let Err(err) = outcome {
        assert!(!err.to_string().contains("detail_level"), "got: {err}");
    }
}

/// Every property in the schema is named again in the code that serves `semantic_search`.
///
/// This catches the class for this tool: a property that is declared and then never mentioned,
/// as `detail_level` was. The code is `semantic_search.rs` before its test modules, plus the two
/// helpers that read `limit` and `offset`.
#[test]
fn every_schema_property_is_named_beyond_the_schema() {
    let call_path = include_str!("../semantic_search.rs");
    let call_path = call_path
        .split("#[cfg(test)]")
        .next()
        .expect("split always yields one part");
    let served = format!(
        "{call_path}\n{}\n{}",
        include_str!("../limit.rs"),
        include_str!("../offset.rs")
    );

    let schema = SemanticSearch.input_schema();
    let mut declared_only: Vec<&str> = Vec::new();
    for key in schema["properties"].as_object().unwrap().keys() {
        let quoted = format!("\"{key}\"");
        // One mention is the schema entry itself. A served parameter has at least one more.
        if served.matches(&quoted).count() < 2 {
            declared_only.push(key);
        }
    }

    assert!(
        declared_only.is_empty(),
        "declared in the schema and never read or refused by name: {declared_only:?}"
    );
}
