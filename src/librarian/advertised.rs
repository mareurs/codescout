//! The `doc` schema as `list_tools` advertises it: the full callable schema minus the actions
//! that stay callable but are not listed, and minus the parameters only those actions read.

use serde_json::Value;
use std::collections::BTreeSet;

/// The `doc` actions that stay callable but are not advertised, each with the parameters only
/// that action reads. A parameter that a visible action also reads is absent: `augment` is read
/// by `create`, so it stays although its label names the `augment` action only.
pub(crate) const DOC_HIDDEN: &[(&str, &[&str])] = &[
    ("graft", &["from_id", "into_id"]),
    ("state_at", &["commit", "timestamp"]),
    ("rekey_prefix", &["from", "to"]),
    ("gather", &[]),
    ("link", &["src_id", "dst_id", "rel"]),
    ("graph", &["depth", "rels", "include_events"]),
    ("list_stale", &["threshold_hours"]),
    ("event_list", &["kinds", "since", "until"]),
    ("augment", &["merge"]),
];

/// The schema `list_tools` advertises for `tool_name`: `schema` itself, except for `doc`, which
/// loses the actions of [`DOC_HIDDEN`] and the parameters only they read.
pub(crate) fn advertised_schema(tool_name: &str, schema: Value) -> Value {
    if tool_name == "doc" {
        without_actions(schema, DOC_HIDDEN)
    } else {
        schema
    }
}

/// Remove each hidden action from `properties.action.enum`, remove the listed properties (and
/// their names from `required`), and strip the hidden actions from the label of each remaining
/// property. The label is the text before the first `:` of its `description`, split on `/`; the
/// text after the `:` is left as it was.
///
/// A label that stripping would empty is left whole. That happens to `augment` only: its label
/// names the `augment` action alone, but `create` (advertised) reads it too.
fn without_actions(mut schema: Value, hidden: &[(&str, &[&str])]) -> Value {
    let hidden_actions: BTreeSet<&str> = hidden.iter().map(|(a, _)| *a).collect();
    let removed: BTreeSet<&str> = hidden
        .iter()
        .flat_map(|(_, ps)| ps.iter().copied())
        .collect();

    if let Some(values) = schema
        .pointer_mut("/properties/action/enum")
        .and_then(Value::as_array_mut)
    {
        values.retain(|v| v.as_str().is_none_or(|a| !hidden_actions.contains(a)));
    }
    if let Some(props) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        props.retain(|name, _| !removed.contains(name.as_str()));
        for prop in props.values_mut() {
            strip_label(prop, &hidden_actions);
        }
    }
    if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
        required.retain(|v| v.as_str().is_none_or(|n| !removed.contains(n)));
    }
    schema
}

/// Drop the hidden tokens from the label of `prop`'s description; no-op when there is no label,
/// no hidden token, or no visible token would remain.
fn strip_label(prop: &mut Value, hidden_actions: &BTreeSet<&str>) {
    let Some(description) = prop.get("description").and_then(Value::as_str) else {
        return;
    };
    let Some((label, rest)) = description.split_once(':') else {
        return;
    };
    let tokens: Vec<&str> = label.split('/').collect();
    let visible: Vec<&str> = tokens
        .iter()
        .copied()
        .filter(|t| !hidden_actions.contains(t))
        .collect();
    if visible.is_empty() || visible.len() == tokens.len() {
        return;
    }
    let stripped = format!("{}:{rest}", visible.join("/"));
    prop["description"] = Value::String(stripped);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::tools::artifact::Artifact;
    use crate::librarian::tools::librarian::Librarian;
    use crate::librarian::tools::Tool as _;
    use serde_json::Value;
    use std::collections::BTreeSet;

    fn callable() -> Value {
        Artifact.input_schema()
    }

    fn advertised() -> Value {
        advertised_schema(Artifact.name(), callable())
    }

    fn enum_of(schema: &Value) -> Vec<String> {
        schema["properties"]["action"]["enum"]
            .as_array()
            .expect("action enum")
            .iter()
            .map(|v| v.as_str().expect("enum entry is a string").to_string())
            .collect()
    }

    fn names(schema: &Value) -> BTreeSet<String> {
        schema["properties"]
            .as_object()
            .expect("properties")
            .keys()
            .cloned()
            .collect()
    }

    /// The label of a property: the tokens before the first `:` of its description, split on `/`.
    fn label(schema: &Value, prop: &str) -> Vec<String> {
        let d = schema["properties"][prop]["description"]
            .as_str()
            .unwrap_or("");
        match d.split_once(':') {
            Some((l, _)) => l.split('/').map(str::to_string).collect(),
            None => Vec::new(),
        }
    }

    fn table_params() -> BTreeSet<String> {
        DOC_HIDDEN
            .iter()
            .flat_map(|(_, ps)| ps.iter().map(|p| p.to_string()))
            .collect()
    }

    /// Properties whose label names hidden actions only and that the table does not remove.
    fn label_gap() -> BTreeSet<String> {
        let full = callable();
        let hidden: BTreeSet<&str> = DOC_HIDDEN.iter().map(|(a, _)| *a).collect();
        let in_table = table_params();
        names(&full)
            .into_iter()
            .filter(|p| {
                let l = label(&full, p);
                !l.is_empty()
                    && l.iter().all(|t| hidden.contains(t.as_str()))
                    && !in_table.contains(p)
            })
            .collect()
    }

    #[test]
    fn the_nine_actions_leave_the_enum() {
        assert_eq!(
            enum_of(&advertised()),
            [
                "find",
                "get",
                "create",
                "update",
                "move",
                "delete",
                "append_entry",
                "update_entry",
                "event_create"
            ]
        );
    }

    #[test]
    fn the_removed_properties_are_exactly_the_seventeen() {
        let removed: BTreeSet<String> = names(&callable())
            .difference(&names(&advertised()))
            .cloned()
            .collect();
        let expected: BTreeSet<String> = [
            "from_id",
            "into_id",
            "commit",
            "timestamp",
            "from",
            "to",
            "src_id",
            "dst_id",
            "rel",
            "depth",
            "rels",
            "include_events",
            "threshold_hours",
            "kinds",
            "since",
            "until",
            "merge",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(expected.len(), 17);
        assert_eq!(removed, expected);
    }

    #[test]
    fn a_parameter_a_visible_action_reads_survives() {
        let adv = advertised();
        let adv_names = names(&adv);
        for p in [
            "id", "augment", "event", "scope", "limit", "force", "entry", "patch", "filter",
        ] {
            assert!(adv_names.contains(p), "`{p}` must stay advertised");
        }
        let full = callable();
        let visible: BTreeSet<String> = enum_of(&adv).into_iter().collect();
        let in_table = table_params();
        for p in names(&full) {
            let names_visible = label(&full, &p).iter().any(|t| visible.contains(t));
            if names_visible && !in_table.contains(&p) {
                assert!(
                    adv_names.contains(&p),
                    "`{p}` names a visible action and is not in the table, so it must survive"
                );
            }
        }
    }

    #[test]
    fn the_labels_of_the_advertised_schema_name_only_advertised_actions() {
        let full = callable();
        let all_actions: BTreeSet<String> = enum_of(&full).into_iter().collect();
        let visible: BTreeSet<String> = enum_of(&advertised()).into_iter().collect();
        let adv = advertised();
        let gap = label_gap();
        for p in names(&adv) {
            // A property in the pinned gap (`augment`) keeps its label whole: stripping its
            // hidden token would empty it, and `create`, which stays advertised, reads it.
            if gap.contains(&p) {
                continue;
            }
            for t in label(&adv, &p) {
                assert!(
                    !all_actions.contains(&t) || visible.contains(&t),
                    "`{p}` label names hidden action `{t}`"
                );
            }
        }
        // `scope` read `find/list_stale:` and `force` read `update/delete/graft/rekey_prefix:`.
        assert_eq!(label(&adv, "scope"), ["find"]);
        assert_eq!(label(&adv, "force"), ["update", "delete"]);
        // The text after the label is untouched.
        let before = full["properties"]["scope"]["description"].as_str().unwrap();
        let after = adv["properties"]["scope"]["description"].as_str().unwrap();
        assert_eq!(
            after.split_once(':').unwrap().1,
            before.split_once(':').unwrap().1
        );
    }

    #[test]
    fn the_one_known_label_gap_is_pinned() {
        let expected: BTreeSet<String> = ["augment".to_string()].into();
        assert_eq!(
            label_gap(),
            expected,
            "a property labelled with hidden actions only is absent from DOC_HIDDEN: read R2 \
             (the spec's rule for which parameters leave) and add it to the table, or pin it \
             here if a visible action reads it"
        );
    }

    #[test]
    fn every_hidden_entry_is_a_callable_action() {
        assert!(!DOC_HIDDEN.is_empty());
        let all: BTreeSet<String> = enum_of(&callable()).into_iter().collect();
        for (action, _) in DOC_HIDDEN {
            assert!(all.contains(*action), "`{action}` is not a callable action");
        }
    }

    /// Odd shapes on a synthetic schema: a hidden property that is also `required` leaves
    /// `required` with it, and a schema with no `properties`, no `action.enum`, or a
    /// non-string description passes through without a panic and unchanged where nothing applies.
    #[test]
    fn odd_schema_shapes_do_not_panic() {
        use serde_json::json;
        let hidden: &[(&str, &[&str])] = &[("graft", &["from_id"])];

        let out = without_actions(
            json!({
                "required": ["action", "from_id"],
                "properties": {
                    "action": {"enum": ["find", "graft"]},
                    "from_id": {"description": "graft: source"},
                    "note": {"description": 7}
                }
            }),
            hidden,
        );
        assert_eq!(out["required"], json!(["action"]));
        assert_eq!(out["properties"]["action"]["enum"], json!(["find"]));
        assert!(out["properties"].get("from_id").is_none());
        assert_eq!(out["properties"]["note"]["description"], json!(7));

        let no_props = json!({"type": "object", "required": ["from_id"]});
        assert_eq!(
            without_actions(no_props, hidden),
            json!({"type": "object", "required": []})
        );
        let no_enum = json!({"properties": {"action": {"type": "string"}}});
        assert_eq!(without_actions(no_enum.clone(), hidden), no_enum);
        assert_eq!(without_actions(json!({}), hidden), json!({}));
    }

    #[test]
    fn other_tools_pass_through() {
        let s = Librarian.input_schema();
        assert_eq!(advertised_schema("librarian", s.clone()), s);
    }
    /// The reverse direction of `every_required_param_is_advertised`, on the schema that goes
    /// over the wire: every parameter a VISIBLE action requires must still be advertised after
    /// the subtraction. The check and the per-action `required` table are the callable
    /// schema's own (`artifact::tests`); only the action list is narrowed to the visible nine.
    #[test]
    fn every_param_a_visible_action_requires_is_still_advertised() {
        let adv = advertised();
        let visible = enum_of(&adv);
        assert_eq!(visible.len(), 9, "anti-vacuity: nine visible actions");
        let actions: Vec<&str> = visible.iter().map(String::as_str).collect();
        let spec = crate::tools::param_probe::Spec {
            actions: &actions,
            accepts_any_json: &[],
            required: crate::librarian::tools::artifact::tests::probe_required,
        };
        crate::tools::param_probe::assert_required_are_advertised("doc", &adv, &spec);
    }

    /// The table's own claim, checked against the schema: a parameter in `DOC_HIDDEN` leaves
    /// because only hidden actions read it, and the label of its description (the property's
    /// own statement of who reads it) must say the same.
    #[test]
    fn every_table_parameter_is_labelled_for_hidden_actions_only() {
        let full = callable();
        let hidden: BTreeSet<&str> = DOC_HIDDEN.iter().map(|(a, _)| *a).collect();
        for (action, params) in DOC_HIDDEN {
            for p in *params {
                let l = label(&full, p);
                assert!(
                    !l.is_empty(),
                    "`{p}` (listed under `{action}`) has no label to check"
                );
                for t in &l {
                    assert!(
                        hidden.contains(t.as_str()),
                        "`{p}` (listed under `{action}`) is labelled for `{t}`, which is not hidden: {l:?}"
                    );
                }
            }
        }
    }
}
