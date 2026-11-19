//! What `references` does with `offset`, `detail_level` and a capped result.
//!
//! `references` serves a page of its result: the slice `[offset, offset + limit)` of the
//! round-robin order across files that `file_page::page_grouped` cuts. It has no second output
//! mode, so it refuses `detail_level` by name. These helpers keep that in one place, away from
//! the 300-line `call_with_settle` that calls them.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::tools::RecoverableError;

/// Read `offset` from the tool input: the number of results to skip, `0` when absent or `null`.
///
/// A value that is present and not a non-negative integer is refused: reading it as `0` would
/// answer a request for page 2 with page 1.
pub(super) fn resolve_offset(input: &Value) -> anyhow::Result<usize> {
    if input.get("offset").is_none_or(|v| v.is_null()) {
        return Ok(0);
    }
    match crate::tools::optional_u64_param(input, "offset") {
        Some(n) => Ok(usize::try_from(n).unwrap_or(usize::MAX)),
        None => Err(RecoverableError::with_hint(
            "offset must be a non-negative integer",
            "Omit offset for the first page, or pass 0 or more.",
        )
        .into()),
    }
}

/// Refuse a `detail_level` that is present and not `null`, whatever its value.
///
/// `references` returns each hit with its line of context and has no mode for `detail_level`
/// to select, so a caller who sends one asked for something that does not exist.
pub(super) fn refuse_detail_level(input: &Value) -> anyhow::Result<()> {
    let Some(given) = input.get("detail_level").filter(|v| !v.is_null()) else {
        return Ok(());
    };
    let shown = match given.as_str() {
        Some(text) => format!("'{text}'"),
        None => given.to_string(),
    };
    Err(RecoverableError::with_hint(
        format!("'detail_level' is not a parameter of references — {shown} was not applied"),
        "references has one output shape: each hit with its line of context, grouped by file. \
         Drop detail_level, and use `limit` and `offset` to size the result. Nothing was searched.",
    )
    .into())
}

/// Add `"total"` to each group in `file_groups` whose file holds more results than the group
/// shows, so a renderer can write `(7 of 49)` and not `(7)`.
///
/// `file_groups` is the array [`crate::tools::file_group::groups_to_json`] builds. A group that
/// shows all of its file's results gets no `"total"`.
pub(crate) fn stamp_file_totals(file_groups: &mut Value, totals: &BTreeMap<String, usize>) {
    let Some(groups) = file_groups.as_array_mut() else {
        return;
    };
    for group in groups {
        let Some(file) = group.get("file").and_then(|f| f.as_str()) else {
            continue;
        };
        let shown = group.get("count").and_then(|c| c.as_u64()).unwrap_or(0) as usize;
        let Some(&held) = totals.get(file) else {
            continue;
        };
        if held > shown {
            group["total"] = json!(held);
        }
    }
}

/// The `overflow` object for a page, or `None` when the page is the whole result.
///
/// `shown` is the number of results on this page, `total` the number before paging.
pub(super) fn page_overflow(shown: usize, total: usize, offset: usize) -> Option<Value> {
    if offset == 0 && shown >= total {
        return None;
    }
    let next = offset + shown;
    let mut overflow = json!({ "shown": shown, "total": total, "offset": offset });
    if next < total {
        overflow["next_offset"] = json!(next);
        overflow["hint"] = json!(format!(
            "offset {offset}; pass offset={next} for the next page, or raise `limit`"
        ));
    } else {
        overflow["hint"] = json!(format!("offset {offset}; this is the last page"));
    }
    Some(overflow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn offset_absent_and_null_are_zero() {
        assert_eq!(resolve_offset(&json!({"symbol": "s"})).unwrap(), 0);
        assert_eq!(resolve_offset(&json!({"offset": null})).unwrap(), 0);
        assert_eq!(resolve_offset(&json!({"offset": 0})).unwrap(), 0);
    }

    #[test]
    fn a_non_negative_integer_offset_is_read() {
        assert_eq!(resolve_offset(&json!({"offset": 20})).unwrap(), 20);
    }

    #[test]
    fn a_negative_or_non_integer_offset_is_refused() {
        for bad in [json!(-1), json!("abc"), json!(1.5), json!(true)] {
            let err = resolve_offset(&json!({ "offset": bad })).expect_err("must be refused");
            let said = err.to_string();
            assert!(said.contains("offset"), "got: {said}");
            assert!(said.contains("non-negative integer"), "got: {said}");
        }
    }

    #[test]
    fn detail_level_absent_and_null_are_accepted() {
        assert!(refuse_detail_level(&json!({"symbol": "s"})).is_ok());
        assert!(refuse_detail_level(&json!({"detail_level": null})).is_ok());
    }

    #[test]
    fn any_other_detail_level_is_refused_by_name() {
        for value in [json!("full"), json!("exploring"), json!(""), json!(3)] {
            let err = refuse_detail_level(&json!({ "detail_level": value })).expect_err("refused");
            assert!(
                err.downcast_ref::<crate::tools::RecoverableError>()
                    .is_some(),
                "must be recoverable: {err}"
            );
            let said = err.to_string();
            assert!(said.contains("detail_level"), "got: {said}");
            assert!(said.contains("references"), "got: {said}");
        }
    }

    fn groups() -> Value {
        json!([
            { "file": "a.rs", "count": 2, "items": [{}, {}] },
            { "file": "b.rs", "count": 1, "items": [{}] },
        ])
    }

    #[test]
    fn a_group_that_shows_less_than_its_file_holds_gets_the_file_total() {
        let totals = BTreeMap::from([("a.rs".to_string(), 5), ("b.rs".to_string(), 1)]);
        let mut value = groups();
        stamp_file_totals(&mut value, &totals);
        assert_eq!(value[0]["total"], 5);
        assert!(
            value[1].get("total").is_none(),
            "a group that shows every result of its file carries no total: {value}"
        );
    }

    #[test]
    fn a_group_whose_file_is_unknown_is_left_alone() {
        let mut value = groups();
        stamp_file_totals(&mut value, &BTreeMap::new());
        assert_eq!(value, groups());
    }

    #[test]
    fn the_whole_result_has_no_overflow() {
        assert!(page_overflow(6, 6, 0).is_none());
    }

    #[test]
    fn a_first_page_that_misses_results_names_the_next_offset() {
        let o = page_overflow(200, 389, 0).expect("capped");
        assert_eq!(o["shown"], 200);
        assert_eq!(o["total"], 389);
        assert_eq!(o["offset"], 0);
        assert_eq!(o["next_offset"], 200);
        let hint = o["hint"].as_str().unwrap();
        assert!(hint.contains("offset=200"), "got: {hint}");
        assert!(hint.contains("limit"), "got: {hint}");
        assert!(!hint.contains("detail_level"), "got: {hint}");
    }

    #[test]
    fn a_middle_page_names_the_next_offset_after_its_own_items() {
        let o = page_overflow(100, 389, 100).expect("not the whole result");
        assert_eq!(o["offset"], 100);
        assert_eq!(o["next_offset"], 200);
    }

    #[test]
    fn the_last_page_is_still_not_the_whole_result_and_has_no_next_offset() {
        let o = page_overflow(189, 389, 200).expect("not the whole result");
        assert_eq!(o["shown"], 189);
        assert!(o.get("next_offset").is_none(), "{o}");
        let hint = o["hint"].as_str().unwrap();
        assert!(hint.contains("last page"), "got: {hint}");
    }
}
