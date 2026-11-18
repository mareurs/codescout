//! The `limit` of a `semantic_search` call.
//!
//! A bound that reaches the retrieval backend unchecked fails differently on
//! each backend: Qdrant answers `limit=0` with `stack search failed:
//! hybrid_query`, and SQLite answers `limit=1000` with a k-NN error. And
//! `limit=1000` on Qdrant succeeds and returns a 784 KB buffer. This module
//! states the range once, in the tool layer (Albert's finding A-014,
//! `docs/issues/archive/2026-11-17-semantic-search-limit-has-no-clamp-or-refusal-and-results-carry-no-score.md`).

use crate::tools::{optional_u64_param, refuse_zero_bound};
use serde_json::Value;

/// Results returned when the caller gives no `limit`.
// cap-class: NOT_A_CAP — the result count when the caller gives no `limit`; the caller reads more by passing `limit`, up to MAX_LIMIT
pub(super) const DEFAULT_LIMIT: usize = 10;

/// The most results one call returns. A larger request runs with this value
/// and the response says so.
// cap-class: RESULT_CAP semantic_search.max_limit — probed
pub(super) const MAX_LIMIT: usize = 100;

/// Read `limit` from the tool input.
///
/// Returns the limit to run with, and a note when it differs from the one
/// requested. `limit=0` is refused: it returns nothing by construction.
pub(super) fn resolve_limit(input: &Value) -> anyhow::Result<(usize, Option<String>)> {
    refuse_zero_bound(input, "limit")?;
    let requested = optional_u64_param(input, "limit")
        .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
        .unwrap_or(DEFAULT_LIMIT);
    if requested > MAX_LIMIT {
        let note = format!(
            "limit {requested} is above the maximum of {MAX_LIMIT}, so the search ran with \
             limit {MAX_LIMIT}. Narrow the query instead of raising limit."
        );
        return Ok((MAX_LIMIT, Some(note)));
    }
    Ok((requested, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_absent_limit_runs_with_the_default_and_no_note() {
        let (limit, note) = resolve_limit(&json!({"query": "q"})).unwrap();
        assert_eq!(limit, DEFAULT_LIMIT);
        assert!(note.is_none(), "{note:?}");
    }

    #[test]
    fn a_limit_inside_the_range_is_kept_as_given() {
        let (limit, note) = resolve_limit(&json!({"limit": 25})).unwrap();
        assert_eq!(limit, 25);
        assert!(note.is_none(), "{note:?}");
    }

    /// The boundary: exactly the maximum is not "above" it. A fix that clamps
    /// with `>=` instead of `>` fails here and passes every other test.
    #[test]
    fn a_limit_equal_to_the_maximum_is_kept_without_a_note() {
        let (limit, note) = resolve_limit(&json!({ "limit": MAX_LIMIT })).unwrap();
        assert_eq!(limit, MAX_LIMIT);
        assert!(note.is_none(), "{note:?}");
    }

    /// One above the maximum is the smallest request that must be clamped. A
    /// fix that clamps only far above the maximum fails here.
    #[test]
    fn a_limit_one_above_the_maximum_is_lowered_and_the_note_names_both_values() {
        let (limit, note) = resolve_limit(&json!({ "limit": MAX_LIMIT + 1 })).unwrap();
        assert_eq!(limit, MAX_LIMIT);
        let note = note.expect("a lowered limit must say so");
        assert!(note.contains("101"), "the note names the request: {note}");
        assert!(
            note.contains(&MAX_LIMIT.to_string()),
            "the note names the maximum: {note}"
        );
    }

    /// Albert's repro: `limit=1000` returned 1000 results in a 784 KB buffer.
    #[test]
    fn a_limit_of_one_thousand_is_lowered_to_the_maximum() {
        let (limit, note) = resolve_limit(&json!({"limit": 1000})).unwrap();
        assert_eq!(limit, MAX_LIMIT);
        assert!(note.is_some());
    }

    /// `optional_u64_param` accepts a string-encoded integer. The clamp must
    /// see the coerced value, or a string `"1000"` slips past it.
    #[test]
    fn a_string_encoded_limit_above_the_maximum_is_lowered_too() {
        let (limit, note) = resolve_limit(&json!({"limit": "1000"})).unwrap();
        assert_eq!(limit, MAX_LIMIT);
        assert!(note.is_some());
    }

    /// Albert's repro: `limit=0` answered `stack search failed: hybrid_query`.
    /// It is refused before any backend call, naming the parameter.
    #[test]
    fn a_zero_limit_is_refused_naming_the_parameter() {
        let err = resolve_limit(&json!({"limit": 0})).expect_err("limit=0 must be refused");
        let said = err.to_string();
        assert!(said.contains("limit"), "got: {said}");
        assert!(said.contains("at least 1"), "got: {said}");
    }

    /// A value `optional_u64_param` cannot read keeps the old behavior: the
    /// default, with no note. This pins that the fix did not widen into a
    /// refusal of every odd value.
    #[test]
    fn an_unreadable_limit_falls_back_to_the_default() {
        let (limit, note) = resolve_limit(&json!({"limit": "many"})).unwrap();
        assert_eq!(limit, DEFAULT_LIMIT);
        assert!(note.is_none(), "{note:?}");
    }
}
