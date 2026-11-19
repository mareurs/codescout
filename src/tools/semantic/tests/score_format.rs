//! The compact text of a `semantic_search` result shows what the JSON says about its own
//! limits and scores.
//!
//! When a result is too large for the inline budget, the caller reads only this text. A field
//! the text omits is invisible to that caller, so `limit_note` (the limit was lowered) and
//! `score_note` (no score, and why) must appear in it, and a result's `score` must reach its row.

use crate::tools::semantic::semantic_search::format_semantic_search;
use serde_json::json;

fn page(extra: serde_json::Value) -> serde_json::Value {
    let mut val = json!({
        "results": [
            { "file_path": "src/a.rs", "start_line": 1, "end_line": 5,
              "score": 0.8312, "content": "fn a() {}" },
            { "file_path": "src/b.rs", "start_line": 7, "end_line": 9,
              "content": "fn b() {}" }
        ],
        "total": 2
    });
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        val[k] = v;
    }
    val
}

#[test]
fn the_text_names_a_lowered_limit() {
    let text = format_semantic_search(&page(
        json!({ "limit_note": "limit 1000 is above the maximum of 100" }),
    ));
    assert!(
        text.contains("limit 1000 is above the maximum of 100"),
        "got: {text}"
    );
}

#[test]
fn the_text_says_why_results_carry_no_score() {
    let text = format_semantic_search(&page(
        json!({ "score_note": "results carry no score: RRF" }),
    ));
    assert!(text.contains("results carry no score: RRF"), "got: {text}");
}

#[test]
fn a_row_shows_its_score_and_a_row_without_one_shows_none() {
    let text = format_semantic_search(&page(json!({})));
    let scored = text
        .lines()
        .find(|l| l.contains("src/a.rs"))
        .expect("row a");
    let plain = text
        .lines()
        .find(|l| l.contains("src/b.rs"))
        .expect("row b");
    assert!(scored.contains("0.83"), "row a: {scored}");
    assert!(!plain.contains("0."), "row b: {plain}");
}
