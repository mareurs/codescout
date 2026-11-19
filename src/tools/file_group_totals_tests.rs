//! A file group that shows fewer results than its file holds says so: `(7 of 49)`.
//!
//! `references` caps a result across files, so a group shows the share the cap gave it. Its
//! label used to be that share alone, `(7)`, and a reader took it for the file's whole count
//! (Albert A-017 item 1). A group now carries the file's total when it differs.

use serde_json::{json, Value};

use super::file_group::{group_by_file, groups_from_json, render_grouped};

fn line(item: &Value) -> String {
    format!("  {}", item["line"])
}

#[test]
fn a_group_in_json_may_carry_the_total_of_its_file() {
    let groups = vec![
        json!({ "file": "a.rs", "count": 2, "total": 5, "items": [{"line": 1}, {"line": 2}] }),
        json!({ "file": "b.rs", "count": 1, "items": [{"line": 9}] }),
    ];
    let read = groups_from_json(&groups);
    assert_eq!(read[0].total, Some(5));
    assert_eq!(read[1].total, None);
}

#[test]
fn a_total_that_is_not_a_number_is_ignored() {
    let groups =
        vec![json!({ "file": "a.rs", "count": 1, "total": "many", "items": [{"line": 1}] })];
    assert_eq!(groups_from_json(&groups)[0].total, None);
}

#[test]
fn grouping_flat_items_leaves_the_total_unset() {
    let items = vec![json!({ "file": "a.rs", "line": 1 })];
    assert_eq!(group_by_file(&items)[0].total, None);
}

#[test]
fn a_group_with_a_larger_total_is_labelled_n_of_t() {
    let groups = vec![
        json!({ "file": "a.rs", "count": 2, "total": 5, "items": [{"line": 1}, {"line": 2}] }),
        json!({ "file": "b.rs", "count": 1, "items": [{"line": 9}] }),
    ];
    let out = render_grouped(&groups_from_json(&groups), 6, 2, "references", line);
    assert!(out.contains("a.rs (2 of 5)\n"), "got:\n{out}");
    assert!(out.contains("b.rs (1)\n"), "got:\n{out}");
}

#[test]
fn a_total_that_does_not_exceed_the_shown_count_is_not_written() {
    let groups = vec![
        json!({ "file": "a.rs", "count": 2, "total": 2, "items": [{"line": 1}, {"line": 2}] }),
        json!({ "file": "b.rs", "count": 2, "total": 1, "items": [{"line": 8}, {"line": 9}] }),
    ];
    let out = render_grouped(&groups_from_json(&groups), 4, 2, "references", line);
    assert!(out.contains("a.rs (2)\n"), "got:\n{out}");
    assert!(out.contains("b.rs (2)\n"), "got:\n{out}");
    assert!(!out.contains(" of "), "got:\n{out}");
}
