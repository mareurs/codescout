//! `search_by_description` takes no `detail_level`: a caller who sends one is told so.
//!
//! The default response already holds the whole chunk in `content`, so there is no second mode
//! for `detail_level="full"` to select. The schema used to declare the key and `call` never read
//! it, which answered the request with a confident result that ignored it.

use serde_json::Value;

/// Refuse a `detail_level` that is present and not `null`.
///
/// `null` counts as "not given", as it does for `offset`. Any other value is refused, whatever
/// it says: the caller asked for a mode that does not exist.
pub(super) fn refuse_detail_level(input: &Value) -> anyhow::Result<()> {
    let Some(given) = input.get("detail_level").filter(|v| !v.is_null()) else {
        return Ok(());
    };
    let shown = match given.as_str() {
        Some(text) => format!("'{text}'"),
        None => given.to_string(),
    };
    Err(crate::error::RecoverableError::with_hint(
        format!("'detail_level' is not a parameter of search_by_description — {shown} was not applied"),
        "search_by_description has one output shape: each result carries its whole chunk in `content`. \
         Drop detail_level, and use `limit` and `offset` to size the result. Nothing was searched.",
    )
    .into())
}

#[cfg(test)]
mod tests {
    use super::refuse_detail_level;
    use serde_json::json;

    #[test]
    fn absent_and_null_are_accepted() {
        assert!(refuse_detail_level(&json!({"query": "q"})).is_ok());
        assert!(refuse_detail_level(&json!({"query": "q", "detail_level": null})).is_ok());
    }

    #[test]
    fn a_string_value_is_refused_and_echoed() {
        let err = refuse_detail_level(&json!({"detail_level": "full"})).unwrap_err();
        let said = err.to_string();
        assert!(said.contains("'full' was not applied"), "got: {said}");
    }

    #[test]
    fn an_empty_string_is_refused() {
        assert!(refuse_detail_level(&json!({"detail_level": ""})).is_err());
    }

    #[test]
    fn a_non_string_value_is_refused_and_echoed_as_json() {
        let err = refuse_detail_level(&json!({"detail_level": 3})).unwrap_err();
        let said = err.to_string();
        assert!(said.contains("3 was not applied"), "got: {said}");
    }
}
