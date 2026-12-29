//! The relevance score of a `semantic_search` result.
//!
//! A result carries `score` only when the number says how relevant the chunk is.
//! The score of a hit has one of three meanings, set by how the stack ranked it:
//!
//! - **Cross-encoder** (`Hit::rerank_score`): present when the reranker ran.
//! - **Similarity** (`Hit::score` on a dense-only stack): cosine, or `1 / (1 + distance)` on
//!   SQLite. It is a function of the chunk and the query alone.
//! - **Rank fusion** (`Hit::score` on the hybrid stack, which is the default): the RRF score
//!   depends on rank position only, so it is `1 / (1 + rank)` for an index of three chunks
//!   and for one of half a million. It cannot tell a match from filler, so it is not shown.
//!
//! When no result carries a score — or when `CODESCOUT_RERANK=1` was active but the
//! reranker failed and fell back — the response says why in `score_note`.
//! Finding A-014 (`docs/issues/archive/2026-11-17-semantic-search-limit-has-no-clamp-or-refusal-and-results-carry-no-score.md`).

use crate::retrieval::search::{Hit, RerankOutcome};
use serde_json::{json, Value};

/// Why a response has no `score` on its results when reranking is disabled. It does not name
/// `CODESCOUT_RERANK`: the shipped reranker found fewer expected files in both measures of it
/// (box `measures/semantic-search`, 2026-12-29).
pub(super) const NO_SCORE_NOTE: &str = "results carry no score: this stack ranks by rank fusion (RRF), where a score depends only on rank position and cannot tell a match from filler.";

/// Strip `user:pass@` credentials from any URL authority (`scheme://...@host`)
/// without disturbing non-URL `@` tokens such as worktree ids (`proj@wt`).
fn strip_url_credentials(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(scheme_end) = rest.find("://") {
        let authority_start = scheme_end + 3;
        out.push_str(&rest[..authority_start]);
        let after_scheme = &rest[authority_start..];
        let authority_len = after_scheme
            .find(|c: char| matches!(c, '/' | '?' | '#' | ')' | '"' | '\'') || c.is_whitespace())
            .unwrap_or(after_scheme.len());
        let authority = &after_scheme[..authority_len];
        match authority.rfind('@') {
            Some(at) => out.push_str(&authority[at + 1..]),
            None => out.push_str(authority),
        }
        rest = &after_scheme[authority_len..];
    }
    out.push_str(rest);
    out
}

/// Normalize a reranker failure chain for display in `score_note`: collapse
/// newlines and whitespace runs to single spaces, strip URL credentials, and
/// cap cleanly at 200 characters.
fn sanitize_rerank_reason(raw: &str) -> String {
    let single_line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let scrubbed = strip_url_credentials(&single_line);
    if scrubbed.chars().count() > 200 {
        let mut capped: String = scrubbed.chars().take(197).collect();
        capped.push_str("...");
        capped
    } else {
        scrubbed
    }
}

/// Honest `score_note` when `CODESCOUT_RERANK=1` is enabled, but the reranker
/// failed and search fell back to un-reranked order.
pub(super) fn rerank_failed_note(reason: &str, dense_only: bool) -> String {
    let reason = sanitize_rerank_reason(reason);
    if dense_only {
        format!(
            "CODESCOUT_RERANK=1 is enabled, but the reranker failed ({reason}); \
             results fell back to un-reranked dense similarity order."
        )
    } else {
        format!(
            "results carry no score: CODESCOUT_RERANK=1 is enabled, but the reranker failed \
             ({reason}); results fell back to un-reranked rank fusion (RRF) order."
        )
    }
}

/// Add `score` to each item of `out["results"]` when the hits carry a relevance score, else
/// add `score_note`. When `CODESCOUT_RERANK=1` was active but reranking failed, `score_note`
/// reports the failure and fallback instead of advising to enable `CODESCOUT_RERANK=1`.
/// `hits` must be the hits `out` was built from, in the same order.
pub(super) fn stamp_scores(
    out: &mut Value,
    hits: &[Hit],
    dense_only: bool,
    rerank_outcome: &RerankOutcome,
) {
    if hits.is_empty() {
        return;
    }
    // One scale per page: a page that mixes cross-encoder and similarity scores would put two
    // meanings in one column, so a page where only some hits were reranked shows none.
    let values: Option<Vec<f32>> = if hits.iter().all(|h| h.rerank_score.is_some()) {
        Some(hits.iter().filter_map(|h| h.rerank_score).collect())
    } else if dense_only {
        Some(hits.iter().map(|h| h.score).collect())
    } else {
        None
    };
    let Some(values) = values else {
        let note = match rerank_outcome {
            RerankOutcome::Failed(reason) => rerank_failed_note(reason, false),
            RerankOutcome::Disabled | RerankOutcome::Applied => NO_SCORE_NOTE.to_string(),
        };
        out["score_note"] = json!(note);
        return;
    };
    if let RerankOutcome::Failed(reason) = rerank_outcome {
        out["score_note"] = json!(rerank_failed_note(reason, true));
    }
    let Some(items) = out["results"].as_array_mut() else {
        return;
    };
    for (item, value) in items.iter_mut().zip(values) {
        let Some(map) = item.as_object_mut() else {
            continue;
        };
        // `content` is the bulk payload and stays the last field.
        let content = map.remove("content");
        map.insert(
            "score".into(),
            json!((f64::from(value) * 10_000.0).round() / 10_000.0),
        );
        if let Some(content) = content {
            map.insert("content".into(), content);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::semantic::semantic_search::format_search_result_item;

    fn hit(score: f32, rerank: Option<f32>) -> Hit {
        Hit {
            chunk_id: "c".to_string(),
            file_path: "src/a.rs".to_string(),
            start_line: 1,
            end_line: 2,
            content: "fn a() {}".to_string(),
            score,
            rerank_score: rerank,
        }
    }

    fn response(hits: &[Hit]) -> Value {
        let items: Vec<Value> = hits
            .iter()
            .map(|h| {
                format_search_result_item(
                    &h.file_path,
                    h.start_line as usize,
                    h.end_line as usize,
                    "project",
                    h.content.clone(),
                )
            })
            .collect();
        json!({ "results": items, "total": hits.len() })
    }

    fn scores(out: &Value) -> Vec<Option<f64>> {
        out["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["score"].as_f64())
            .collect()
    }

    #[test]
    fn a_dense_only_stack_scores_each_result_with_its_similarity() {
        let hits = [hit(0.9231, None), hit(0.5, None)];
        let mut out = response(&hits);
        stamp_scores(&mut out, &hits, true, &RerankOutcome::Disabled);
        assert_eq!(scores(&out), vec![Some(0.9231), Some(0.5)]);
        assert!(
            out.get("score_note").is_none(),
            "scored results need no note"
        );
    }

    #[test]
    fn the_score_sits_before_content_so_content_stays_the_last_field() {
        let hits = [hit(0.75, None)];
        let mut out = response(&hits);
        stamp_scores(&mut out, &hits, true, &RerankOutcome::Disabled);
        let keys: Vec<&str> = out["results"][0]
            .as_object()
            .unwrap()
            .keys()
            .map(|k| k.as_str())
            .collect();
        assert_eq!(keys.last(), Some(&"content"), "key order: {keys:?}");
        assert!(keys.contains(&"score"), "key order: {keys:?}");
    }

    #[test]
    fn a_score_is_rounded_to_four_decimals() {
        let hits = [hit(0.123_456_79, None)];
        let mut out = response(&hits);
        stamp_scores(&mut out, &hits, true, &RerankOutcome::Disabled);
        assert_eq!(scores(&out), vec![Some(0.1235)]);
    }

    #[test]
    fn the_hybrid_stack_shows_no_score_and_says_why() {
        let hits = [hit(0.5, None), hit(0.333, None)];
        let mut out = response(&hits);
        stamp_scores(&mut out, &hits, false, &RerankOutcome::Disabled);
        assert_eq!(scores(&out), vec![None, None]);
        let note = out["score_note"].as_str().expect("score_note");
        assert_eq!(note, NO_SCORE_NOTE);
        assert!(!note.contains("CODESCOUT_RERANK"), "note: {note}");
    }

    #[test]
    fn a_reranked_hybrid_stack_shows_the_cross_encoder_score() {
        let hits = [hit(0.5, Some(0.91)), hit(0.333, Some(0.12))];
        let mut out = response(&hits);
        stamp_scores(&mut out, &hits, false, &RerankOutcome::Applied);
        assert_eq!(scores(&out), vec![Some(0.91), Some(0.12)]);
        assert!(out.get("score_note").is_none());
    }

    #[test]
    fn a_failed_reranker_on_hybrid_stack_reports_degradation_and_does_not_advise_enabling_it() {
        let hits = [hit(0.5, None), hit(0.333, None)];
        let mut out = response(&hits);
        let outcome = RerankOutcome::Failed("rerank send: connection refused".into());
        stamp_scores(&mut out, &hits, false, &outcome);
        assert_eq!(scores(&out), vec![None, None]);
        let note = out["score_note"].as_str().expect("score_note");
        assert!(
            note.contains("CODESCOUT_RERANK=1 is enabled"),
            "must state the switch is already on: {note}"
        );
        assert!(
            note.contains("rerank send: connection refused"),
            "must include the failure reason: {note}"
        );
        assert!(
            note.contains("fell back to un-reranked rank fusion (RRF) order"),
            "must explain the fallback order: {note}"
        );
        assert!(
            !note.contains("Set CODESCOUT_RERANK=1"),
            "must NOT advise setting CODESCOUT_RERANK=1 when it is already set: {note}"
        );
    }

    #[test]
    fn a_failed_reranker_on_dense_only_stack_keeps_similarity_scores_and_reports_degradation() {
        let hits = [hit(0.85, None), hit(0.62, None)];
        let mut out = response(&hits);
        let outcome = RerankOutcome::Failed("rerank status: HTTP 503".into());
        stamp_scores(&mut out, &hits, true, &outcome);
        assert_eq!(scores(&out), vec![Some(0.85), Some(0.62)]);
        let note = out["score_note"].as_str().expect("score_note");
        assert!(
            note.contains("CODESCOUT_RERANK=1 is enabled"),
            "note: {note}"
        );
        assert!(note.contains("rerank status: HTTP 503"), "note: {note}");
        assert!(
            note.contains("fell back to un-reranked dense similarity order"),
            "note: {note}"
        );
        assert!(!note.contains("Set CODESCOUT_RERANK=1"), "note: {note}");
    }

    #[test]
    fn the_cross_encoder_score_wins_over_the_similarity_on_a_dense_only_stack() {
        let hits = [hit(0.4, Some(0.88))];
        let mut out = response(&hits);
        stamp_scores(&mut out, &hits, true, &RerankOutcome::Applied);
        assert_eq!(scores(&out), vec![Some(0.88)]);
        assert!(out.get("score_note").is_none());
    }

    #[test]
    fn a_page_where_only_some_hits_were_reranked_shows_no_score() {
        // Two scales in one page would make the numbers compare across meanings.
        let hits = [hit(0.5, Some(0.9)), hit(0.333, None)];
        let mut out = response(&hits);
        stamp_scores(&mut out, &hits, false, &RerankOutcome::Disabled);
        assert_eq!(scores(&out), vec![None, None]);
        assert!(out.get("score_note").is_some());
    }

    #[test]
    fn an_empty_page_gets_neither_a_score_nor_a_note() {
        let mut out = response(&[]);
        stamp_scores(&mut out, &[], false, &RerankOutcome::Disabled);
        assert!(out.get("score_note").is_none());
        stamp_scores(
            &mut out,
            &[],
            false,
            &RerankOutcome::Failed("rerank send".into()),
        );
        assert!(out.get("score_note").is_none());
    }

    #[test]
    fn rerank_failed_note_collapses_newlines_strips_url_credentials_and_caps_length() {
        let noisy = "rerank send:\nerror sending request for url \
                     (http://alice:s3cr3t@127.0.0.1:8083/rerank)\r\nfor proj@wt";
        let note = rerank_failed_note(noisy, false);
        assert!(!note.contains('\n') && !note.contains('\r'), "note: {note}");
        assert!(
            !note.contains("alice") && !note.contains("s3cr3t"),
            "credentials must be stripped: {note}"
        );
        assert!(
            note.contains("http://127.0.0.1:8083/rerank"),
            "host and path must survive credential stripping: {note}"
        );
        assert!(
            note.contains("proj@wt"),
            "non-URL @ must be preserved: {note}"
        );

        let long_reason = "é".repeat(260);
        let sanitized = sanitize_rerank_reason(&long_reason);
        assert_eq!(sanitized.chars().count(), 200);
        assert!(sanitized.ends_with("..."), "got: {sanitized}");
    }
}
