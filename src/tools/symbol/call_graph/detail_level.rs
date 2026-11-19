//! `call_graph` reads `detail_level` as a closed set: `exploring` or `full`.

use serde_json::Value;

/// Read `detail_level` and say whether the caller asked for `full`.
///
/// Absent and `null` mean the default, `exploring`. Any other value than the two the schema
/// lists is refused by name; it used to fall back to `exploring` without a word.
pub(super) fn read_detail_level(input: &Value) -> anyhow::Result<bool> {
    let Some(given) = input.get("detail_level").filter(|v| !v.is_null()) else {
        return Ok(false);
    };
    match given.as_str() {
        Some("exploring") => Ok(false),
        Some("full") => Ok(true),
        other => {
            let shown = match other {
                Some(text) => format!("'{text}'"),
                None => given.to_string(),
            };
            Err(crate::tools::RecoverableError::with_hint(
                format!("call_graph: unknown detail_level {shown} — nothing was traversed"),
                "detail_level takes 'exploring' (counts per file; small results show every edge) \
                 or 'full' (every edge, cap 500). Omit it for the default.",
            )
            .into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::read_detail_level;
    use serde_json::json;

    #[test]
    fn absent_and_null_mean_exploring() {
        assert!(!read_detail_level(&json!({"symbol": "s"})).unwrap());
        assert!(!read_detail_level(&json!({"detail_level": null})).unwrap());
    }

    #[test]
    fn the_two_listed_values_are_read() {
        assert!(!read_detail_level(&json!({"detail_level": "exploring"})).unwrap());
        assert!(read_detail_level(&json!({"detail_level": "full"})).unwrap());
    }

    #[test]
    fn an_unknown_string_is_refused_naming_the_value_and_the_accepted_ones() {
        let err = read_detail_level(&json!({"detail_level": "bogus"})).unwrap_err();
        let said = format!(
            "{err} {:?}",
            err.downcast_ref::<crate::tools::RecoverableError>()
        );
        assert!(said.contains("'bogus'"), "got: {said}");
        assert!(
            said.contains("exploring") && said.contains("full"),
            "got: {said}"
        );
    }

    #[test]
    fn a_wrong_case_and_an_empty_string_are_refused() {
        assert!(read_detail_level(&json!({"detail_level": "Full"})).is_err());
        assert!(read_detail_level(&json!({"detail_level": ""})).is_err());
    }

    #[test]
    fn a_non_string_value_is_refused_and_echoed_as_json() {
        let err = read_detail_level(&json!({"detail_level": 3})).unwrap_err();
        assert!(format!("{err}").contains("3"), "got: {err}");
    }
}
