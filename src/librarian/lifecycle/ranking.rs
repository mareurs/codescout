//! One sortable key per entry, from the readme's `rank` and `sink`, and the status hint.

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};
use serde_json::Value;

use super::entry::{parse_date, revisit_date, EntryMeta};
use super::schema::{FieldType, RankTerm, Ranking, RANK_TIME_FIELDS, VIRTUAL_RANK_UNBLOCKS};
use super::table::EntryRow;

/// The four time fields of one entry, the values a `rank` term may name besides a declared field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryTimes {
    pub created: NaiveDate,
    pub status_since: NaiveDate,
    pub closed: Option<NaiveDate>,
    pub revisit_by: Option<NaiveDate>,
}

impl EntryTimes {
    /// The times of a table row.
    pub fn of_row(row: &EntryRow) -> Self {
        Self {
            created: row.created,
            status_since: row.status_since,
            closed: row.closed,
            revisit_by: row.revisit_by,
        }
    }

    /// The times of a parsed entry in a collection whose `stale_after` is `stale_after_days`:
    /// `revisit_by` is the one revisit date ([`revisit_date`]).
    pub fn of_meta(meta: &EntryMeta, stale_after_days: Option<u32>) -> Self {
        Self {
            created: meta.created,
            status_since: meta.status_since,
            closed: meta.closed,
            revisit_by: revisit_date(
                meta.revisit_by,
                meta.revisit_when.as_deref(),
                meta.status_since,
                stale_after_days,
            ),
        }
    }

    /// The date of the time field `name`; `None` when the entry has none or `name` is no time field.
    pub fn get(&self, name: &str) -> Option<NaiveDate> {
        match name {
            "created" => Some(self.created),
            "status_since" => Some(self.status_since),
            "closed" => self.closed,
            "revisit_by" => self.revisit_by,
            _ => None,
        }
    }
}

/// One term of a key: a missing value sorts after every present one, in both directions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RankPart {
    missing: bool,
    value: i64,
}

impl RankPart {
    const MISSING: Self = Self {
        missing: true,
        value: 0,
    };

    /// A present value; a descending term flips the value, never the `missing` flag.
    fn present(value: i64, descending: bool) -> Self {
        Self {
            missing: false,
            value: if descending { !value } else { value },
        }
    }
}

/// Sorts ascending: non-sink before sink, then each rank term in order, a missing, undeclared or
/// wrong-shaped value after every present one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RankKey {
    pub sink: bool,
    pub ranks: Vec<RankPart>,
}

/// An `f64` as an `i64` that orders as `f64::total_cmp` does (`-0.0` counts as `0.0`).
fn number_order(n: f64) -> i64 {
    let bits = (n + 0.0).to_bits() as i64;
    bits ^ (((bits >> 63) as u64) >> 1) as i64
}

/// A date as its day number; later dates are larger.
fn date_order(d: NaiveDate) -> i64 {
    i64::from(d.num_days_from_ce())
}

/// The part of one term for one entry, given its transitive downstream `unblocks` count.
fn rank_part_with_unblocks(
    term: &RankTerm,
    fields: &BTreeMap<String, FieldType>,
    times: &EntryTimes,
    values: &BTreeMap<String, Value>,
    unblocks: usize,
) -> RankPart {
    let name = term.name.as_str();
    let value = if RANK_TIME_FIELDS.contains(&name) {
        times.get(name).map(date_order)
    } else if !fields.contains_key(name) && name == VIRTUAL_RANK_UNBLOCKS {
        Some(i64::try_from(unblocks).unwrap_or(i64::MAX))
    } else {
        match (fields.get(name), values.get(name)) {
            (Some(FieldType::Enum(declared)), Some(v)) => v
                .as_str()
                .and_then(|v| declared.iter().position(|d| d == v))
                .map(|p| p as i64),
            (Some(FieldType::Number), Some(v)) => v.as_f64().map(number_order),
            (Some(FieldType::Date), Some(v)) => v.as_str().and_then(parse_date).map(date_order),
            _ => None,
        }
    };
    value.map_or(RankPart::MISSING, |v| RankPart::present(v, term.descending))
}

/// The key of one entry: `status` decides the sink, `times`, `values` and virtual `unblocks` the
/// rank terms.
pub fn rank_key_with_unblocks(
    ranking: &Ranking,
    fields: &BTreeMap<String, FieldType>,
    status: &str,
    times: &EntryTimes,
    values: &BTreeMap<String, Value>,
    unblocks: usize,
) -> RankKey {
    RankKey {
        sink: ranking.sink.iter().any(|s| s == status),
        ranks: ranking
            .rank
            .iter()
            .map(|term| rank_part_with_unblocks(term, fields, times, values, unblocks))
            .collect(),
    }
}

/// The key of one entry: `status` decides the sink, `times` and `values` the rank terms.
pub fn rank_key(
    ranking: &Ranking,
    fields: &BTreeMap<String, FieldType>,
    status: &str,
    times: &EntryTimes,
    values: &BTreeMap<String, Value>,
) -> RankKey {
    rank_key_with_unblocks(ranking, fields, status, times, values, 0)
}

/// The value of each term, in `rank` order (for display), including virtual `unblocks` when
/// declared in `ranking.rank`: an enum's declared value, a number or date as written, a time
/// field's date; a missing, undeclared or wrong-shaped value is left out.
pub fn rank_values_with_unblocks(
    ranking: &Ranking,
    fields: &BTreeMap<String, FieldType>,
    times: &EntryTimes,
    values: &BTreeMap<String, Value>,
    unblocks: usize,
) -> Vec<String> {
    ranking
        .rank
        .iter()
        .filter_map(|term| {
            let name = &term.name;
            if RANK_TIME_FIELDS.contains(&name.as_str()) {
                return times.get(name).map(|d| d.to_string());
            }
            if !fields.contains_key(name) && name == VIRTUAL_RANK_UNBLOCKS {
                return Some(format!("unblocks:{unblocks}"));
            }
            let v = values.get(name)?;
            match fields.get(name)? {
                FieldType::Enum(declared) => {
                    let v = v.as_str()?;
                    declared.iter().any(|d| d == v).then(|| v.to_string())
                }
                FieldType::Number => v.as_f64().map(|_| v.to_string()),
                FieldType::Date => {
                    let s = v.as_str()?;
                    parse_date(s).map(|_| s.to_string())
                }
                _ => None,
            }
        })
        .collect()
}

/// The value of each term, in `rank` order (for display): an enum's declared value, a number or
/// date as written, a time field's date; a missing, undeclared or wrong-shaped value is left out.
pub fn rank_values(
    ranking: &Ranking,
    fields: &BTreeMap<String, FieldType>,
    times: &EntryTimes,
    values: &BTreeMap<String, Value>,
) -> Vec<String> {
    rank_values_with_unblocks(ranking, fields, times, values, 0)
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

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn t() -> EntryTimes {
        EntryTimes {
            created: day("2026-01-01"),
            status_since: day("2026-01-01"),
            closed: None,
            revisit_by: None,
        }
    }

    /// Terms as written in a readme: a `-` prefix is descending.
    fn terms(spec: &[&str]) -> Ranking {
        Ranking {
            rank: spec
                .iter()
                .map(|s| RankTerm {
                    name: s.trim_start_matches('-').to_string(),
                    descending: s.starts_with('-'),
                })
                .collect(),
            ..Ranking::default()
        }
    }

    fn typed_fields() -> BTreeMap<String, FieldType> {
        let mut f = fields();
        f.insert("score".into(), FieldType::Number);
        f.insert("due".into(), FieldType::Date);
        f.insert("note".into(), FieldType::Scalar);
        f
    }

    fn one(name: &str, v: Value) -> BTreeMap<String, Value> {
        BTreeMap::from([(name.to_string(), v)])
    }

    /// The order the entries sort into, as their indices.
    fn order(
        r: &Ranking,
        f: &BTreeMap<String, FieldType>,
        entries: &[(EntryTimes, BTreeMap<String, Value>)],
    ) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..entries.len()).collect();
        idx.sort_by_key(|&i| rank_key(r, f, "open", &entries[i].0, &entries[i].1));
        idx
    }

    #[test]
    fn enum_terms_keep_their_order_and_a_minus_reverses_it_with_missing_last() {
        let f = fields();
        let e: Vec<_> = [
            Some("high"),
            None,
            Some("low"),
            Some("medium"),
            Some("bogus"),
        ]
        .iter()
        .map(|s| {
            (
                t(),
                s.map_or_else(BTreeMap::new, |v| one("severity", json!(v))),
            )
        })
        .collect();
        // Declared order high, medium, low; missing and undeclared last, in listed order.
        assert_eq!(order(&terms(&["severity"]), &f, &e), vec![0, 3, 2, 1, 4]);
        assert_eq!(order(&terms(&["-severity"]), &f, &e), vec![2, 3, 0, 1, 4]);
    }

    #[test]
    fn a_date_term_orders_ascending_descending_and_missing_last() {
        let f = typed_fields();
        let e: Vec<_> = [
            Some("2026-03-01"),
            None,
            Some("2025-12-31"),
            Some("2026-11-28"),
        ]
        .iter()
        .map(|s| (t(), s.map_or_else(BTreeMap::new, |v| one("due", json!(v)))))
        .collect();
        assert_eq!(order(&terms(&["due"]), &f, &e), vec![2, 0, 3, 1]);
        assert_eq!(order(&terms(&["-due"]), &f, &e), vec![3, 0, 2, 1]);
    }

    #[test]
    fn a_number_term_orders_negative_zero_and_float_values() {
        let f = typed_fields();
        let e: Vec<_> = [
            Some(json!(0)),
            Some(json!(-3)),
            None,
            Some(json!(0.5)),
            Some(json!(12)),
            Some(json!(-0.5)),
        ]
        .iter()
        .map(|v| {
            (
                t(),
                v.clone().map_or_else(BTreeMap::new, |v| one("score", v)),
            )
        })
        .collect();
        // -3 < -0.5 < 0 < 0.5 < 12, then the missing one.
        assert_eq!(order(&terms(&["score"]), &f, &e), vec![1, 5, 0, 3, 4, 2]);
        assert_eq!(order(&terms(&["-score"]), &f, &e), vec![4, 3, 0, 5, 1, 2]);
    }

    #[test]
    fn negative_zero_ranks_equal_to_zero() {
        let f = typed_fields();
        for spec in [["score"], ["-score"]] {
            let r = terms(&spec);
            assert_eq!(
                rank_key(&r, &f, "open", &t(), &one("score", json!(-0.0))),
                rank_key(&r, &f, "open", &t(), &one("score", json!(0)))
            );
        }
    }

    #[test]
    fn each_time_field_is_a_term() {
        let f = fields();
        let mk = |c: &str, s: &str, closed: Option<&str>, rev: Option<&str>| EntryTimes {
            created: day(c),
            status_since: day(s),
            closed: closed.map(day),
            revisit_by: rev.map(day),
        };
        let e = vec![
            (
                mk(
                    "2026-01-02",
                    "2026-02-01",
                    Some("2026-05-01"),
                    Some("2026-09-01"),
                ),
                BTreeMap::new(),
            ),
            (mk("2026-01-01", "2026-03-01", None, None), BTreeMap::new()),
            (
                mk(
                    "2026-01-03",
                    "2026-01-15",
                    Some("2026-04-01"),
                    Some("2026-08-01"),
                ),
                BTreeMap::new(),
            ),
        ];
        assert_eq!(order(&terms(&["created"]), &f, &e), vec![1, 0, 2]);
        assert_eq!(order(&terms(&["-created"]), &f, &e), vec![2, 0, 1]);
        assert_eq!(order(&terms(&["status_since"]), &f, &e), vec![2, 0, 1]);
        assert_eq!(order(&terms(&["-status_since"]), &f, &e), vec![1, 0, 2]);
        // An absent revisit_by or closed is missing: last in both directions.
        assert_eq!(order(&terms(&["revisit_by"]), &f, &e), vec![2, 0, 1]);
        assert_eq!(order(&terms(&["-revisit_by"]), &f, &e), vec![0, 2, 1]);
        assert_eq!(order(&terms(&["closed"]), &f, &e), vec![2, 0, 1]);
        assert_eq!(order(&terms(&["-closed"]), &f, &e), vec![0, 2, 1]);
    }

    #[test]
    fn a_wrong_shaped_value_ranks_as_missing_and_never_panics() {
        let f = typed_fields();
        let r = |spec: &[&str]| terms(spec);
        let missing = |spec: &[&str]| rank_key(&r(spec), &f, "open", &t(), &BTreeMap::new());
        let cases = [
            ("due", json!(20261128)),
            ("due", json!("2026-02-30")),
            ("due", json!("2026-11-28T10:00:00Z")),
            ("due", json!(["2026-11-28"])),
            ("due", json!(null)),
            ("score", json!("12")),
            ("score", json!(true)),
            ("score", json!([1])),
            ("score", json!({"a": 1})),
            ("severity", json!(["high"])),
            ("severity", json!(1)),
            ("note", json!("x")),
        ];
        for (name, v) in cases {
            for spec in [vec![name], vec![&*format!("-{name}")]] {
                let key = rank_key(&r(&spec), &f, "open", &t(), &one(name, v.clone()));
                assert_eq!(key, missing(&spec), "{name} = {v}");
            }
        }
        // An undeclared name is missing too.
        assert_eq!(
            rank_key(&r(&["ghost"]), &f, "open", &t(), &one("ghost", json!(1))),
            missing(&["ghost"])
        );
    }

    #[test]
    fn two_terms_break_a_tie_in_listed_order() {
        let f = typed_fields();
        let row = |sev: &str, score: i64| {
            let mut m = one("severity", json!(sev));
            m.insert("score".into(), json!(score));
            (t(), m)
        };
        let e = vec![row("low", 1), row("high", 1), row("high", 9), row("low", 5)];
        assert_eq!(
            order(&terms(&["severity", "-score"]), &f, &e),
            vec![2, 1, 3, 0]
        );
        assert_eq!(
            order(&terms(&["-score", "severity"]), &f, &e),
            vec![2, 3, 1, 0]
        );
    }

    #[test]
    fn rank_values_prints_dates_and_numbers() {
        let f = typed_fields();
        let r = terms(&["-due", "score", "severity", "created", "note"]);
        let mut v = one("due", json!("2026-11-28"));
        v.insert("score".into(), json!(-0.5));
        v.insert("severity".into(), json!("low"));
        v.insert("note".into(), json!("x"));
        assert_eq!(
            rank_values(&r, &f, &t(), &v),
            vec!["2026-11-28", "-0.5", "low", "2026-01-01"]
        );
        let mut bad = one("due", json!("2026-02-30"));
        bad.insert("score".into(), json!("12"));
        assert_eq!(rank_values(&r, &f, &t(), &bad), vec!["2026-01-01"]);
        // An entry with no `closed` or `revisit_by` shows nothing for those terms.
        assert!(rank_values(&terms(&["-closed", "revisit_by"]), &f, &t(), &bad).is_empty());
        let due = EntryTimes {
            revisit_by: Some(day("2026-12-01")),
            ..t()
        };
        assert_eq!(
            rank_values(&terms(&["-closed", "revisit_by"]), &f, &due, &bad),
            vec!["2026-12-01"]
        );
        assert_eq!(
            rank_values(&terms(&["score"]), &f, &t(), &one("score", json!(12))),
            vec!["12"]
        );
    }

    #[test]
    fn high_ranks_before_low_and_missing_ranks_last() {
        let r = ranking(&["severity"], &["zombie"]);
        let f = fields();
        let high = rank_key(&r, &f, "open", &t(), &vals(&[("severity", "high")]));
        let low = rank_key(&r, &f, "open", &t(), &vals(&[("severity", "low")]));
        let none = rank_key(&r, &f, "open", &t(), &vals(&[]));
        assert!(high < low && low < none);
    }

    #[test]
    fn a_sink_status_ranks_after_every_other_status() {
        let r = ranking(&["severity"], &["zombie"]);
        let f = fields();
        assert!(
            rank_key(&r, &f, "zombie", &t(), &vals(&[("severity", "high")]))
                > rank_key(&r, &f, "open", &t(), &vals(&[]))
        );
    }

    #[test]
    fn an_undeclared_rank_value_ranks_as_missing() {
        let r = ranking(&["severity"], &[]);
        let f = fields();
        assert_eq!(
            rank_key(&r, &f, "open", &t(), &vals(&[("severity", "High")])),
            rank_key(&r, &f, "open", &t(), &vals(&[]))
        );
        for odd in [json!(1), json!(["high"])] {
            let v = BTreeMap::from([("severity".to_string(), odd)]);
            assert_eq!(
                rank_key(&r, &f, "open", &t(), &v),
                rank_key(&r, &f, "open", &t(), &vals(&[]))
            );
        }
    }

    #[test]
    fn the_second_rank_field_decides_when_the_first_is_missing_everywhere() {
        let r = ranking(&["severity", "area"], &[]);
        let f = fields();
        assert!(
            rank_key(&r, &f, "open", &t(), &vals(&[("area", "core")]))
                < rank_key(&r, &f, "open", &t(), &vals(&[("area", "edge")]))
        );
    }

    #[test]
    fn rank_values_drops_an_undeclared_value() {
        let r = ranking(&["severity"], &[]);
        assert!(rank_values(&r, &fields(), &t(), &vals(&[("severity", "High")])).is_empty());
    }

    #[test]
    fn an_empty_ranking_gives_equal_keys() {
        let r = Ranking::default();
        let f = fields();
        let a = rank_key(&r, &f, "zombie", &t(), &vals(&[("severity", "high")]));
        let b = rank_key(&r, &f, "open", &t(), &vals(&[]));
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
            rank_values(&r, &fields(), &t(), &vals(&[("severity", "high")])),
            vec!["high".to_string()]
        );
        assert_eq!(hint(&r, "landed"), Some("verify"));
        assert_eq!(hint(&r, "open"), None);
    }

    #[test]
    fn virtual_unblocks_term_ranks_descending_and_breaks_ties_after_severity() {
        let f = fields();
        let r = terms(&["severity", "-unblocks"]);
        let items = [
            (vals(&[("severity", "high")]), 1usize),
            (vals(&[("severity", "high")]), 4usize),
            (vals(&[("severity", "low")]), 10usize),
        ];
        let mut idx: Vec<usize> = (0..items.len()).collect();
        idx.sort_by_key(|&i| rank_key_with_unblocks(&r, &f, "open", &t(), &items[i].0, items[i].1));
        assert_eq!(idx, vec![1, 0, 2]);
        assert_eq!(
            rank_values_with_unblocks(&r, &f, &t(), &items[1].0, items[1].1),
            vec!["high", "unblocks:4"]
        );

        // Ascending `unblocks` reverses the virtual term cleanly.
        let asc = terms(&["unblocks"]);
        let k0 = rank_key_with_unblocks(&asc, &f, "open", &t(), &BTreeMap::new(), 0);
        let k3 = rank_key_with_unblocks(&asc, &f, "open", &t(), &BTreeMap::new(), 3);
        assert!(k0 < k3);
    }
}
