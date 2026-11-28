//! One sortable key per entry, from the readme's `rank` and `sink`, and the status hint.

use std::collections::BTreeMap;

use serde_json::Value;

use super::schema::{FieldType, Ranking};

/// Sorts ascending: non-sink before sink, then each rank field by declared value order,
/// a missing or undeclared value after every declared one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RankKey {
    pub sink: bool,
    pub ranks: Vec<usize>,
}

/// The key of one entry: `status` decides the sink, `values` the rank fields.
pub fn rank_key(
    ranking: &Ranking,
    fields: &BTreeMap<String, FieldType>,
    status: &str,
    values: &BTreeMap<String, Value>,
) -> RankKey {
    let ranks = ranking
        .rank
        .iter()
        .map(|term| {
            let name = &term.name;
            let Some(declared) = enum_values(fields, name) else {
                // parse_schema refuses a rank field that is not an enum field.
                return 0;
            };
            values
                .get(name)
                .and_then(Value::as_str)
                .and_then(|v| declared.iter().position(|d| d == v))
                .unwrap_or(declared.len())
        })
        .collect();
    RankKey {
        sink: ranking.sink.iter().any(|s| s == status),
        ranks,
    }
}

/// The declared values of the rank fields an entry has, in `rank` order (for display).
pub fn rank_values(
    ranking: &Ranking,
    fields: &BTreeMap<String, FieldType>,
    values: &BTreeMap<String, Value>,
) -> Vec<String> {
    ranking
        .rank
        .iter()
        .filter_map(|term| {
            let name = &term.name;
            let declared = enum_values(fields, name)?;
            let v = values.get(name)?.as_str()?;
            declared.iter().any(|d| d == v).then(|| v.to_string())
        })
        .collect()
}

/// The declared values of the enum field `name`, if it is one.
fn enum_values<'a>(fields: &'a BTreeMap<String, FieldType>, name: &str) -> Option<&'a [String]> {
    match fields.get(name) {
        Some(FieldType::Enum(d)) => Some(d),
        _ => None,
    }
}

/// The one-phrase hint the readme gives a status.
pub fn hint<'a>(ranking: &'a Ranking, status: &str) -> Option<&'a str> {
    ranking.hints.get(status).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::schema::RankTerm;
    use serde_json::json;

    fn enum_of(vals: &[&str]) -> FieldType {
        FieldType::Enum(vals.iter().map(|s| s.to_string()).collect())
    }

    fn fields() -> BTreeMap<String, FieldType> {
        BTreeMap::from([
            ("severity".to_string(), enum_of(&["high", "medium", "low"])),
            ("area".to_string(), enum_of(&["core", "edge"])),
        ])
    }

    fn ranking(rank: &[&str], sink: &[&str]) -> Ranking {
        Ranking {
            rank: rank
                .iter()
                .map(|s| RankTerm {
                    name: s.to_string(),
                    descending: false,
                })
                .collect(),
            sink: sink.iter().map(|s| s.to_string()).collect(),
            hints: BTreeMap::new(),
        }
    }

    fn vals(pairs: &[(&str, &str)]) -> BTreeMap<String, Value> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), json!(v)))
            .collect()
    }

    #[test]
    fn high_ranks_before_low_and_missing_ranks_last() {
        let r = ranking(&["severity"], &["zombie"]);
        let f = fields();
        let high = rank_key(&r, &f, "open", &vals(&[("severity", "high")]));
        let low = rank_key(&r, &f, "open", &vals(&[("severity", "low")]));
        let none = rank_key(&r, &f, "open", &vals(&[]));
        assert!(high < low && low < none);
    }

    #[test]
    fn a_sink_status_ranks_after_every_other_status() {
        let r = ranking(&["severity"], &["zombie"]);
        let f = fields();
        assert!(
            rank_key(&r, &f, "zombie", &vals(&[("severity", "high")]))
                > rank_key(&r, &f, "open", &vals(&[]))
        );
    }

    #[test]
    fn an_undeclared_rank_value_ranks_as_missing() {
        let r = ranking(&["severity"], &[]);
        let f = fields();
        assert_eq!(
            rank_key(&r, &f, "open", &vals(&[("severity", "High")])),
            rank_key(&r, &f, "open", &vals(&[]))
        );
        for odd in [json!(1), json!(["high"])] {
            let v = BTreeMap::from([("severity".to_string(), odd)]);
            assert_eq!(
                rank_key(&r, &f, "open", &v),
                rank_key(&r, &f, "open", &vals(&[]))
            );
        }
    }

    #[test]
    fn the_second_rank_field_decides_when_the_first_is_missing_everywhere() {
        let r = ranking(&["severity", "area"], &[]);
        let f = fields();
        assert!(
            rank_key(&r, &f, "open", &vals(&[("area", "core")]))
                < rank_key(&r, &f, "open", &vals(&[("area", "edge")]))
        );
    }

    #[test]
    fn rank_values_drops_an_undeclared_value() {
        let r = ranking(&["severity"], &[]);
        assert!(rank_values(&r, &fields(), &vals(&[("severity", "High")])).is_empty());
    }

    #[test]
    fn an_empty_ranking_gives_equal_keys() {
        let r = Ranking::default();
        let f = fields();
        let a = rank_key(&r, &f, "zombie", &vals(&[("severity", "high")]));
        let b = rank_key(&r, &f, "open", &vals(&[]));
        assert_eq!(a, b);
        assert_eq!(
            a,
            RankKey {
                sink: false,
                ranks: vec![]
            }
        );
    }

    #[test]
    fn rank_values_and_hint() {
        let mut r = ranking(&["severity"], &[]);
        r.hints.insert("landed".into(), "verify".into());
        assert_eq!(
            rank_values(&r, &fields(), &vals(&[("severity", "high")])),
            vec!["high".to_string()]
        );
        assert_eq!(hint(&r, "landed"), Some("verify"));
        assert_eq!(hint(&r, "open"), None);
    }
}
