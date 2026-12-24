//! Closed-world YAML relation shapes (`relations:` on `TypeDef` and `CollectionSchema`, § 5.3).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::ontology::{non_canonical_core_relation, normalize_rel_token};
use crate::librarian::text::link_text::label_for_rel;

/// Closed-world shape constraint for one outgoing relation on live entries of a collection.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationShape {
    /// Allowed target entry kinds / core types / document kinds (empty = any).
    pub to_types: Vec<String>,
    /// Allowed target collections by `<box>/<collection>` or leaf name (empty = any).
    pub to_collections: Vec<String>,
    /// Allowed target statuses (empty = any).
    pub to_status: Vec<String>,
    /// Minimum required outgoing edges of this relation when active (default 0).
    pub min: u32,
    /// Maximum allowed outgoing edges of this relation when active (`None` = unbounded).
    pub max: Option<u32>,
    /// Source entry statuses where this shape applies (empty = every live non-terminal status).
    pub when_status: Vec<String>,
}

impl RelationShape {
    /// Whether this shape applies to a live entry whose status is `status`.
    pub fn applies_to_status(&self, status: &str) -> bool {
        self.when_status.is_empty() || self.when_status.iter().any(|s| s == status)
    }
}

const SHAPE_KEYS: [&str; 6] = [
    "to_types",
    "to_collections",
    "to_status",
    "min",
    "max",
    "when_status",
];

/// Parse the `relations:` frontmatter value of a collection readme or `TypeDef`.
///
/// Returns `Err(details)` collecting every human-readable problem detail so `parse_schema` wraps
/// each into `SchemaError::Malformed { key: KEY_RELATIONS, detail }`.
pub fn parse_relation_shapes(
    v: &Value,
    declared_statuses: Option<&[String]>,
) -> Result<BTreeMap<String, RelationShape>, Vec<String>> {
    let Some(map) = v.as_object() else {
        return Err(vec![
            "`relations` must map a relation name to its shape".to_owned()
        ]);
    };
    let mut out = BTreeMap::new();
    let mut errs = Vec::new();

    for (raw_name, body) in map {
        let normalized = normalize_rel_token(raw_name);
        if raw_name.trim().is_empty() || raw_name != &normalized {
            errs.push(format!(
                "relation name {raw_name:?} must be snake_case lowercase words (such as `provides` or `depends_on`)"
            ));
            continue;
        }
        if let Err(why) = label_for_rel(raw_name) {
            errs.push(format!(
                "relation name {raw_name:?} cannot form a relation label: {why}"
            ));
            continue;
        }
        if let Some((role, canonical)) = non_canonical_core_relation(raw_name) {
            errs.push(format!(
                "relation name {raw_name:?} is {role} of core relation `{canonical}`; declare `{canonical}` under `relations:` instead"
            ));
            continue;
        }
        let Some(spec) = body.as_object() else {
            errs.push(format!(
                "the shape of relation {raw_name:?} must be a mapping (allowed keys: {})",
                SHAPE_KEYS.join(", ")
            ));
            continue;
        };

        let before = errs.len();
        for key in spec.keys() {
            if !SHAPE_KEYS.contains(&key.as_str()) {
                errs.push(format!(
                    "{raw_name}: unknown shape key {key:?} (allowed keys: {})",
                    SHAPE_KEYS.join(", ")
                ));
            }
        }

        let to_types = parse_optional_list(spec.get("to_types"), raw_name, "to_types", &mut errs);
        let to_collections = parse_optional_list(
            spec.get("to_collections"),
            raw_name,
            "to_collections",
            &mut errs,
        );
        let to_status =
            parse_optional_list(spec.get("to_status"), raw_name, "to_status", &mut errs);
        let when_status =
            parse_optional_list(spec.get("when_status"), raw_name, "when_status", &mut errs);

        if let Some(declared) = declared_statuses {
            for st in &when_status {
                if !declared.contains(st) {
                    errs.push(format!(
                        "{raw_name}: `when_status` {st:?} is not among the declared statuses"
                    ));
                }
            }
        }

        let min = match spec.get("min") {
            None | Some(Value::Null) => 0,
            Some(val) => match val.as_u64().and_then(|n| u32::try_from(n).ok()) {
                Some(n) => n,
                None => {
                    errs.push(format!(
                        "{raw_name}: `min` must be a whole number from 0 to {}",
                        u32::MAX
                    ));
                    0
                }
            },
        };

        let max = match spec.get("max") {
            None | Some(Value::Null) => None,
            Some(val) => match val.as_u64().and_then(|n| u32::try_from(n).ok()) {
                Some(n) => {
                    if n < min {
                        errs.push(format!(
                            "{raw_name}: `max` ({n}) must be at least `min` ({min})"
                        ));
                    }
                    Some(n)
                }
                None => {
                    errs.push(format!(
                        "{raw_name}: `max` must be null or a whole number from 0 to {}",
                        u32::MAX
                    ));
                    None
                }
            },
        };

        if errs.len() == before {
            out.insert(
                raw_name.clone(),
                RelationShape {
                    to_types,
                    to_collections,
                    to_status,
                    min,
                    max,
                    when_status,
                },
            );
        }
    }

    if errs.is_empty() {
        Ok(out)
    } else {
        Err(errs)
    }
}

fn parse_optional_list(
    v: Option<&Value>,
    rel_name: &str,
    field: &str,
    errs: &mut Vec<String>,
) -> Vec<String> {
    let Some(v) = v.filter(|v| !v.is_null()) else {
        return Vec::new();
    };
    let Some(items) = v.as_array() else {
        errs.push(format!("{rel_name}: `{field}` must be a list of strings"));
        return Vec::new();
    };
    if items.is_empty() {
        errs.push(format!("{rel_name}: `{field}` must not be empty"));
        return Vec::new();
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        match item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => out.push(s.to_owned()),
            None => {
                errs.push(format!(
                    "{rel_name}: `{field}` must hold non-empty strings only"
                ));
                return Vec::new();
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn valid_relation_shapes_parse_all_fields() {
        let declared = vec![
            "draft".to_owned(),
            "current".to_owned(),
            "dropped".to_owned(),
        ];
        let val = json!({
            "provides": {
                "to_types": ["feature"],
                "to_status": ["current"],
                "min": 1,
                "max": null,
                "when_status": ["current"]
            },
            "part_of": {
                "to_collections": ["context-engineering/context-map"],
                "max": 2
            }
        });
        let shapes = parse_relation_shapes(&val, Some(&declared)).unwrap();
        assert_eq!(shapes.len(), 2);
        assert_eq!(
            shapes["provides"],
            RelationShape {
                to_types: vec!["feature".to_owned()],
                to_collections: Vec::new(),
                to_status: vec!["current".to_owned()],
                min: 1,
                max: None,
                when_status: vec!["current".to_owned()],
            }
        );
        assert!(shapes["provides"].applies_to_status("current"));
        assert!(!shapes["provides"].applies_to_status("draft"));
        assert_eq!(shapes["part_of"].min, 0);
        assert_eq!(shapes["part_of"].max, Some(2));
        assert!(shapes["part_of"].applies_to_status("draft"));
    }

    #[test]
    fn each_malformed_shape_guard_fires_independently() {
        let declared = vec!["open".to_owned(), "done".to_owned()];

        // 1. Not an object at top level
        assert!(parse_relation_shapes(&json!(["provides"]), Some(&declared)).is_err());

        // 2. Non-snake_case or invalid label relation name (every other field valid)
        let bad_name =
            parse_relation_shapes(&json!({"Provides-Feature": {"min": 1}}), Some(&declared))
                .unwrap_err();
        assert_eq!(bad_name.len(), 1);
        assert!(bad_name[0].contains("snake_case"), "{bad_name:?}");

        let digit_name =
            parse_relation_shapes(&json!({"rel2": {"min": 1}}), Some(&declared)).unwrap_err();
        assert_eq!(digit_name.len(), 1);
        assert!(digit_name[0].contains("label"), "{digit_name:?}");

        // 3. Unknown key inside shape object
        let unknown_key = parse_relation_shapes(
            &json!({"provides": {"min": 1, "target_types": ["feature"]}}),
            Some(&declared),
        )
        .unwrap_err();
        assert_eq!(unknown_key.len(), 1);
        assert!(unknown_key[0].contains("target_types"), "{unknown_key:?}");

        // 4. Undeclared status in `when_status`
        let bad_when = parse_relation_shapes(
            &json!({"provides": {"when_status": ["current"]}}),
            Some(&declared),
        )
        .unwrap_err();
        assert_eq!(bad_when.len(), 1);
        assert!(bad_when[0].contains("when_status"), "{bad_when:?}");

        // 5. `max < min`
        let bad_bounds =
            parse_relation_shapes(&json!({"provides": {"min": 2, "max": 1}}), Some(&declared))
                .unwrap_err();
        assert_eq!(bad_bounds.len(), 1);
        assert!(bad_bounds[0].contains("at least `min`"), "{bad_bounds:?}");

        // 6. Negative `min`
        let neg_min =
            parse_relation_shapes(&json!({"provides": {"min": -1}}), Some(&declared)).unwrap_err();
        assert_eq!(neg_min.len(), 1);
        assert!(neg_min[0].contains("`min`"), "{neg_min:?}");

        // 7. Core inverse or alias names under `relations:` are rejected naming the canonical key.
        for (bad_rel, canonical) in [
            ("blocks", "depends_on"),
            ("supports", "rests_on"),
            ("contains", "part_of"),
            ("superseded_by", "supersedes"),
            ("waits_on", "depends_on"),
            ("blocked_by", "depends_on"),
            ("related", "relates_to"),
            ("contradicts", "conflicts_with"),
        ] {
            let err =
                parse_relation_shapes(&json!({bad_rel: {"min": 1}}), Some(&declared)).unwrap_err();
            assert_eq!(err.len(), 1, "{bad_rel}: {err:?}");
            assert!(
                err[0].contains(canonical),
                "{bad_rel} must name canonical `{canonical}`: {err:?}"
            );
        }
    }
}
