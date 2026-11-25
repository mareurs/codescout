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
        .map(|name| {
            let Some(FieldType::Enum(declared)) = fields.get(name) else {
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
pub fn rank_values(ranking: &Ranking, values: &BTreeMap<String, Value>) -> Vec<String> {
    ranking
        .rank
        .iter()
        .filter_map(|name| values.get(name).and_then(Value::as_str))
        .map(str::to_string)
        .collect()
}

/// The one-phrase hint the readme gives a status.
pub fn hint<'a>(ranking: &'a Ranking, status: &str) -> Option<&'a str> {
    ranking.hints.get(status).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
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
            rank: rank.iter().map(|s| s.to_string()).collect(),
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
            rank_values(&r, &vals(&[("severity", "high")])),
            vec!["high".to_string()]
        );
        assert_eq!(hint(&r, "landed"), Some("verify"));
        assert_eq!(hint(&r, "open"), None);
    }
}
