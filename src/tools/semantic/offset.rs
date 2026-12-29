//! The `offset` of a `semantic_search` call: how many top results to skip.
//!
//! The retrieval backends rank and return the top N; none takes an offset. The tool layer
//! asks for the first `offset + limit` hits and drops the first `offset` of them, so a page is
//! the slice `[offset, offset + limit)` of one ranking, on every backend. A hybrid ranking can
//! change a little with the window: see `alternate` in `src/retrieval/search.rs`.
//!
//! The window `offset + limit` is bounded. The SQLite backend answers a query for `k` neighbours
//! with `k <= 4096`, and the tool asks it for `window * 2 * 4`: the caller's overfetch of 2, and
//! the 4 that `SqliteVecCodeStore::query` adds when it filters by kind. A window of 500 asks
//! for 4000.
//! Finding: `docs/issues/archive/2026-11-18-semantic-search-declares-offset-in-its-schema-and-never-reads-it.md`.

use crate::retrieval::archived::is_document_path;
use crate::retrieval::search::Hit;
use crate::tools::optional_u64_param;
use serde_json::Value;

/// The largest `offset + limit` one call accepts. A request beyond it is refused, so no result
/// is cut.
// cap-class: NOT_A_CAP — a request bound that is refused with a hint, not a bound on a result; a request inside it returns every hit it asks for
pub(super) const MAX_WINDOW: usize = 500;

/// Read `offset` from the tool input: the number of top results to skip, `0` when absent.
///
/// A value that is present and not a non-negative integer is refused: reading it as `0` would
/// answer a request for page 2 with page 1. The window `offset + limit` must not exceed
/// `MAX_WINDOW`.
pub(super) fn resolve_offset(input: &Value, limit: usize) -> anyhow::Result<usize> {
    let offset = match input.get("offset").filter(|v| !v.is_null()) {
        None => 0,
        Some(_) => match optional_u64_param(input, "offset") {
            Some(n) => usize::try_from(n).unwrap_or(usize::MAX),
            None => {
                return Err(crate::error::RecoverableError::with_hint(
                    "offset must be a non-negative integer",
                    "Omit offset for the first page, or pass 0 or more.",
                )
                .into());
            }
        },
    };
    if offset.saturating_add(limit) > MAX_WINDOW {
        return Err(crate::error::RecoverableError::with_hint(
            format!(
                "offset {offset} with limit {limit} reaches past result {MAX_WINDOW}; offset + limit must be at most {MAX_WINDOW}"
            ),
            "Lower offset or limit, or narrow the query instead of paging deeper.",
        )
        .into());
    }
    Ok(offset)
}

/// Turn the ranking into the page that is shown: drop the first `offset` hits (an offset past the
/// end leaves none), then put code before documents. The order inside each group is kept.
///
/// The cut comes first. The ranking alternates code and documents, so a page cut from it holds
/// both.
pub(super) fn turn_to_page(hits: &mut Vec<Hit>, offset: usize) {
    let skipped = offset.min(hits.len());
    hits.drain(..skipped);
    hits.sort_by_key(|h| is_document_path(&h.file_path));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn said(r: anyhow::Result<usize>) -> String {
        r.expect_err("must be refused").to_string()
    }

    fn hit(id: &str) -> Hit {
        Hit {
            chunk_id: id.to_string(),
            file_path: "src/a.rs".to_string(),
            start_line: 1,
            end_line: 2,
            content: String::new(),
            score: 0.5,
            rerank_score: None,
        }
    }

    fn ids(hits: &[Hit]) -> Vec<&str> {
        hits.iter().map(|h| h.chunk_id.as_str()).collect()
    }

    #[test]
    fn an_absent_offset_is_zero() {
        assert_eq!(resolve_offset(&json!({}), 10).unwrap(), 0);
    }

    #[test]
    fn a_null_offset_is_zero() {
        assert_eq!(resolve_offset(&json!({"offset": null}), 10).unwrap(), 0);
    }

    #[test]
    fn an_explicit_zero_is_zero() {
        assert_eq!(resolve_offset(&json!({"offset": 0}), 10).unwrap(), 0);
    }

    #[test]
    fn an_offset_is_read() {
        assert_eq!(resolve_offset(&json!({"offset": 20}), 10).unwrap(), 20);
    }

    #[test]
    fn an_offset_given_as_a_string_is_read() {
        assert_eq!(resolve_offset(&json!({"offset": "20"}), 10).unwrap(), 20);
    }

    #[test]
    fn a_window_of_exactly_the_maximum_is_accepted() {
        assert_eq!(resolve_offset(&json!({"offset": 400}), 100).unwrap(), 400);
    }

    #[test]
    fn a_window_one_past_the_maximum_is_refused_naming_the_maximum() {
        let msg = said(resolve_offset(&json!({"offset": 401}), 100));
        assert!(msg.contains("500"), "got: {msg}");
        assert!(msg.contains("offset"), "got: {msg}");
    }

    #[test]
    fn a_negative_offset_is_refused() {
        let msg = said(resolve_offset(&json!({"offset": -1}), 10));
        assert!(msg.contains("non-negative integer"), "got: {msg}");
    }

    #[test]
    fn a_non_numeric_offset_is_refused() {
        let msg = said(resolve_offset(&json!({"offset": "next"}), 10));
        assert!(msg.contains("non-negative integer"), "got: {msg}");
    }

    #[test]
    fn a_fractional_offset_is_refused() {
        let msg = said(resolve_offset(&json!({"offset": 2.5}), 10));
        assert!(msg.contains("non-negative integer"), "got: {msg}");
    }

    #[test]
    fn skipping_drops_the_first_hits_and_keeps_the_order_of_the_rest() {
        let mut hits = vec![hit("a"), hit("b"), hit("c"), hit("d")];
        turn_to_page(&mut hits, 2);
        assert_eq!(ids(&hits), vec!["c", "d"]);
    }

    #[test]
    fn skipping_zero_changes_nothing() {
        let mut hits = vec![hit("a"), hit("b")];
        turn_to_page(&mut hits, 0);
        assert_eq!(ids(&hits), vec!["a", "b"]);
    }

    #[test]
    fn an_offset_past_the_end_leaves_no_hits() {
        let mut hits = vec![hit("a"), hit("b")];
        turn_to_page(&mut hits, 5);
        assert!(hits.is_empty());
    }

    #[test]
    fn an_offset_equal_to_the_length_leaves_no_hits() {
        let mut hits = vec![hit("a"), hit("b")];
        turn_to_page(&mut hits, 2);
        assert!(hits.is_empty());
    }
}
